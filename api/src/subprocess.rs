//! Bounded external-command execution.
//!
//! Output is drained concurrently into bounded buffers. The child is polled for
//! timeout/cancellation and killed/reaped; retained output never grows past the
//! caller's limits even when the child writes indefinitely.

use std::io::Read;
use std::process::{Command, ExitStatus, Output, Stdio};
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
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(BoundedError::Io)?;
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
            let _ = child.kill();
            let _ = child.wait();
            return Err(BoundedError::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(BoundedError::Timeout);
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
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
