//! Command-line release version output.
//!
//! The binary is the operator-facing release surface; `--version` must report the
//! compiled package version without requiring configuration, a database or a
//! listening socket. This suite runs the real binary rather than a mocked parser.

use std::process::Command;

fn run(argument: &str) -> (String, String, bool) {
    let output = Command::new(env!("CARGO_BIN_EXE_melodee-api"))
        .arg(argument)
        .output()
        .expect("the compiled binary must be executable");
    (
        String::from_utf8(output.stdout).expect("stdout must be UTF-8"),
        String::from_utf8(output.stderr).expect("stderr must be UTF-8"),
        output.status.success(),
    )
}

#[test]
fn version_flags_report_the_compiled_package_version() {
    let expected = format!("melodee-api {}\n", env!("CARGO_PKG_VERSION"));
    for argument in ["--version", "-V"] {
        let (stdout, stderr, success) = run(argument);
        assert!(
            success,
            "{argument} must exit successfully; stderr: {stderr}"
        );
        assert_eq!(
            stdout, expected,
            "{argument} must print exactly one version line"
        );
        assert!(
            stderr.is_empty(),
            "{argument} must not write to stderr: {stderr}"
        );
    }
}
