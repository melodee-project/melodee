//! Bounded external-command execution.
//!
//! Output is drained concurrently into bounded buffers. The child is polled for
//! timeout/cancellation and killed/reaped; retained output never grows past the
//! caller's limits even when the child writes indefinitely.
//!
//! Children run with a null stdin. On Unix each child is placed in its own
//! process group and a cancellation boundary kills the whole group, so a
//! descendant launched by a tool cannot outlive the job. Other platforms
//! terminate only the direct child; that limitation is explicit and covered by
//! the module's platform-gated tests.

use std::io::Read;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Output limits for one command.
#[derive(Debug, Clone, Copy)]
pub struct OutputLimits {
    /// Maximum retained stdout bytes.
    pub stdout: usize,
    /// Maximum retained stderr bytes.
    pub stderr: usize,
}

/// Why a bounded command did not complete normally.
#[derive(Debug)]
pub enum BoundedError {
    /// Spawn, wait or pipe I/O failure.
    Io(std::io::Error),
    /// The deadline elapsed; the child was killed and reaped.
    Timeout,
    /// The caller's cancellation predicate fired; the child was killed and reaped.
    Cancelled,
    /// A descendant kept an output pipe open after the child exited.
    DrainTimeout,
}

/// Completed command output with truncation state.
#[derive(Debug)]
pub struct BoundedOutput {
    /// Exit status.
    pub status: ExitStatus,
    /// Retained stdout.
    pub stdout: Vec<u8>,
    /// Retained stderr.
    pub stderr: Vec<u8>,
    /// Whether either stream was truncated.
    pub truncated: bool,
}

impl BoundedOutput {
    /// Convert into the standard library output, preserving retained bytes.
    #[must_use]
    pub fn into_output(self) -> Output {
        Output {
            status: self.status,
            stdout: self.stdout,
            stderr: self.stderr,
        }
    }
}

fn read_bounded<R: Read + Send + 'static>(
    mut reader: R,
    limit: usize,
    is_stdout: bool,
    sender: &mpsc::Sender<(bool, Vec<u8>, bool)>,
) {
    let mut retained = Vec::new();
    let mut buffer = [0_u8; 8 * 1024];
    let mut truncated = false;
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                let remaining = limit.saturating_sub(retained.len());
                if remaining == 0 {
                    truncated = true;
                } else {
                    let take = remaining.min(read);
                    retained.extend_from_slice(&buffer[..take]);
                    if take < read {
                        truncated = true;
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    let _ = sender.send((is_stdout, retained, truncated));
}

/// Kill the child's process group (Unix) and reap the direct child.
///
/// The child is made a group leader before spawn, so the group identifier is the
/// child's pid. Platforms without process groups fall back to terminating the
/// direct child; their descendant behaviour is explicitly scoped in the module
/// documentation rather than silently assumed.
fn terminate(child: &mut Child) {
    #[cfg(unix)]
    {
        // Numeric `-9` with a negated group id is the one kill form dash and
        // bash both accept; `kill -KILL -- -PGID` (verified on Ubuntu 24.04)
        // exits 2 in dash without signalling anyone, which silently spared
        // descendants on bash-vs-dash CI hosts. Keep this form shell-tested.
        let group = child.id();
        let _ = Command::new("sh")
            .args(["-c", "kill -9 -\"$1\" 2>/dev/null", "sh"])
            .arg(group.to_string())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Run a command with bounded output, timeout and cancellation.
///
/// # Errors
/// Returns [`BoundedError`] for spawn/wait/pipe failure, timeout, cancellation
/// or a descendant holding a pipe after the child exits.
pub fn run<F>(
    mut command: Command,
    limits: OutputLimits,
    timeout: Duration,
    cancelled: &F,
) -> Result<BoundedOutput, BoundedError>
where
    F: Fn() -> bool,
{
    // Unattended media work must never read the operator's terminal. A null
    // stdin also turns an accidental interactive prompt into an immediate EOF
    // instead of a hang.
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Put the child in its own process group so a timeout/cancel can terminate
    // descendants it spawned (encoders, shells, decoders), not only the direct
    // child. The direct kill below remains as a fallback.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0);
    }
    let mut child = command.spawn().map_err(BoundedError::Io)?;
    let stdout = child.stdout.take().ok_or_else(|| {
        BoundedError::Io(std::io::Error::other("child stdout pipe is unavailable"))
    })?;
    let stderr = child.stderr.take().ok_or_else(|| {
        BoundedError::Io(std::io::Error::other("child stderr pipe is unavailable"))
    })?;
    let (sender, receiver) = mpsc::channel();
    let stdout_sender = sender.clone();
    let stderr_sender = sender;
    std::thread::spawn(move || read_bounded(stdout, limits.stdout, true, &stdout_sender));
    std::thread::spawn(move || read_bounded(stderr, limits.stderr, false, &stderr_sender));

    let deadline = Instant::now() + timeout;
    let status = loop {
        if cancelled() {
            terminate(&mut child);
            return Err(BoundedError::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                terminate(&mut child);
                return Err(BoundedError::Timeout);
            }
            Err(error) => {
                terminate(&mut child);
                return Err(BoundedError::Io(error));
            }
        }
    };
    let drain_timeout = Duration::from_secs(1);
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut truncated = false;
    for _ in 0..2 {
        let (is_stdout, bytes, stream_truncated) = receiver
            .recv_timeout(drain_timeout)
            .map_err(|_| BoundedError::DrainTimeout)?;
        truncated |= stream_truncated;
        if is_stdout {
            stdout = bytes;
        } else {
            stderr = bytes;
        }
    }
    Ok(BoundedOutput {
        status,
        stdout,
        stderr,
        truncated,
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::process::Command;

    fn limits(stdout: usize, stderr: usize) -> OutputLimits {
        OutputLimits { stdout, stderr }
    }

    fn shell(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.arg("-c").arg(script);
        command
    }

    #[test]
    fn excessive_stdout_is_bounded_and_drained() {
        let output = run(
            shell("head -c 1000000 /dev/zero"),
            limits(1024, 64),
            Duration::from_secs(5),
            &|| false,
        )
        .expect("run");
        assert!(output.truncated);
        assert_eq!(output.stdout.len(), 1024);
        assert_eq!(output.stderr.len(), 0);
    }

    #[test]
    fn excessive_stderr_is_bounded() {
        let output = run(
            shell("head -c 1000000 /dev/zero >&2"),
            limits(64, 512),
            Duration::from_secs(5),
            &|| false,
        )
        .expect("run");
        assert!(output.truncated);
        assert_eq!(output.stdout.len(), 0);
        assert_eq!(output.stderr.len(), 512);
    }

    #[test]
    fn simultaneous_long_lines_are_bounded() {
        let output = run(
            shell(
                "yes AAAAAAAAAAAAAAAAAAAAAAAAAAAAAA | head -c 500000 & \
                   yes BBBBBBBBBBBBBBBBBBBBBBBBBBBBBB | head -c 500000 >&2; wait",
            ),
            limits(1024, 256),
            Duration::from_secs(5),
            &|| false,
        )
        .expect("run");
        assert!(output.truncated);
        assert!(output.stdout.len() <= 1024);
        assert!(output.stderr.len() <= 256);
    }

    #[test]
    fn timeout_kills_and_reaps_the_child() {
        let started = Instant::now();
        let error = run(
            shell("trap '' TERM; sleep 5"),
            limits(1024, 1024),
            Duration::from_millis(150),
            &|| false,
        )
        .expect_err("timeout");
        assert!(matches!(error, BoundedError::Timeout));
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn cancellation_kills_and_reaps_the_child() {
        let error = run(
            shell("sleep 5"),
            limits(1024, 1024),
            Duration::from_secs(5),
            &|| true,
        )
        .expect_err("cancelled");
        assert!(matches!(error, BoundedError::Cancelled));
    }

    #[test]
    fn stdin_is_closed_so_a_tool_cannot_block_on_operator_input() {
        let output = run(
            shell("if read line; then printf 'read:%s' \"$line\"; else printf eof; fi"),
            limits(1024, 1024),
            Duration::from_secs(5),
            &|| false,
        )
        .expect("run");
        assert_eq!(output.stdout, b"eof");
    }

    #[cfg(unix)]
    #[test]
    fn timeout_terminates_descendant_processes() {
        let directory = std::env::temp_dir();
        let pid_file = directory.join(format!(
            "melodee-descendant-{}-{}.pid",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        let mut command = Command::new("sh");
        command.args([
            "-c",
            "sleep 30 & child=$!; printf '%s' \"$child\" > \"$1\"; wait",
            "sh",
        ]);
        command.arg(&pid_file);
        let error = run(
            command,
            limits(1024, 1024),
            Duration::from_millis(300),
            &|| false,
        )
        .expect_err("timeout");
        assert!(matches!(error, BoundedError::Timeout));
        let pid = std::fs::read_to_string(&pid_file)
            .expect("descendant pid file")
            .trim()
            .to_owned();
        assert_ne!(pid, "");
        for _ in 0..40 {
            if !process_alive(&pid) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(
            !process_alive(&pid),
            "descendant {pid} survived the cancellation boundary"
        );
        let _ = std::fs::remove_file(&pid_file);
    }

    #[cfg(unix)]
    fn process_alive(pid: &str) -> bool {
        // A SIGKILLED process can linger as a zombie until its reaper collects
        // it, and `kill -0` succeeds on a zombie. A zombie runs nothing and
        // holds no pipes or memory, so it has not survived the cancellation
        // boundary; count only a live (non-zombie) process as alive. Platforms
        // without procfs fall back to the kill probe.
        if let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) {
            // Format: "pid (comm) state ..."; comm may contain spaces and
            // parentheses, so parse after the final ')'.
            return match stat.rsplit_once(')') {
                Some((_, rest)) => !rest.trim_start().starts_with('Z'),
                None => true,
            };
        }
        Command::new("sh")
            .args(["-c", "kill -0 \"$1\" 2>/dev/null", "sh", pid])
            .status()
            .is_ok_and(|status| status.success())
    }

    #[test]
    fn unsuccessful_status_and_output_are_preserved() {
        let output = run(
            shell("printf err >&2; exit 7"),
            limits(1024, 1024),
            Duration::from_secs(5),
            &|| false,
        )
        .expect("run");
        assert_eq!(output.status.code(), Some(7));
        assert_eq!(output.stderr, b"err");
        assert!(!output.truncated);
    }
}
