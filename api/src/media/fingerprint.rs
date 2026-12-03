//! Audio fingerprint evidence (S1-02 / V04).
//!
//! An audio fingerprint is evidence for *candidate* Track equivalence, never a
//! merge or deletion decision by itself (architecture 04 §4). This module runs
//! `fpcalc` (Chromaprint) with a bounded analysis length and returns a compact,
//! log-safe description:
//!
//! * the algorithm name and the measured tool version;
//! * the analysed duration;
//! * the opaque payload, which callers publish through the storage boundary —
//!   PostgreSQL stores only the payload digest, path, size and algorithm version
//!   (AGENTS.md absolute storage rule; architecture 04 §4).
//!
//! A missing tool is an explicit error like the rest of the media module: the
//! gate treats fingerprint evidence as required, so it fails instead of silently
//! reporting success without it. Similarity thresholds are deliberately **not**
//! defined here; calibrating them is V04/V23 work.

use super::MediaError;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

/// Fingerprint algorithm identifier, mirrored by the database check.
pub const ALGORITHM: &str = "chromaprint";
/// Bounded analysis length passed to `fpcalc`, in seconds.
pub const ANALYSIS_LENGTH_SECONDS: u32 = 120;
/// Maximum accepted payload size; a fingerprint is a few kilobytes at most.
pub const MAX_PAYLOAD_BYTES: usize = 100_000;

const HEX: &[u8; 16] = b"0123456789abcdef";

/// Verified fingerprint evidence for one audio file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioFingerprint {
    /// Algorithm identifier (`chromaprint`).
    pub algorithm: &'static str,
    /// Measured tool version, for comparable revisions.
    pub algorithm_version: String,
    /// Duration analysed/reported by the tool, in milliseconds.
    pub duration_ms: u64,
    /// Opaque fingerprint payload. Never store this in PostgreSQL.
    pub payload: String,
    /// Lowercase SHA-256 hex of the payload bytes.
    pub payload_digest: String,
    /// Payload size in bytes.
    pub payload_byte_size: u64,
}

impl AudioFingerprint {
    /// Storage category for the auxiliary payload object.
    pub const STORAGE_CATEGORY: &'static str = "fingerprint";
    /// Storage path extension for the auxiliary payload object.
    pub const STORAGE_EXTENSION: &'static str = "txt";
}

/// Run `fpcalc` with bounded output, timeout and tool-error mapping.
fn run_fpcalc<F>(
    command: Command,
    operation: &'static str,
    timeout_secs: u64,
    cancelled: &F,
) -> Result<std::process::Output, MediaError>
where
    F: Fn() -> bool,
{
    let bounded = crate::subprocess::run(
        command,
        crate::subprocess::OutputLimits {
            stdout: 1024 * 1024,
            stderr: 64 * 1024,
        },
        std::time::Duration::from_secs(timeout_secs),
        cancelled,
    )
    .map_err(|error| match error {
        crate::subprocess::BoundedError::Io(error)
            if error.kind() == std::io::ErrorKind::NotFound =>
        {
            MediaError::ToolMissing { tool: "fpcalc" }
        }
        crate::subprocess::BoundedError::Io(error) => MediaError::Io(error),
        other => MediaError::ToolFailed {
            operation,
            detail: format!("bounded fpcalc execution failed: {other:?}"),
        },
    })?;
    if bounded.truncated {
        return Err(MediaError::ToolFailed {
            operation,
            detail: "fpcalc output exceeded the bounded retention limit".to_owned(),
        });
    }
    Ok(bounded.into_output())
}

/// Capture fingerprint evidence for a file.
///
/// `fpcalc` analyses at most [`ANALYSIS_LENGTH_SECONDS`] seconds, so a damaged
/// or very long input cannot make fingerprinting unbounded.
///
/// # Errors
/// Returns [`MediaError::ToolMissing`] when `fpcalc` is not installed,
/// [`MediaError::Unsupported`] when the tool rejects the file, and
/// [`MediaError::FingerprintInvalid`] when the output cannot be trusted.
pub fn capture(path: &Path) -> Result<AudioFingerprint, MediaError> {
    capture_with_cancel(path, &|| false)
}

/// Capture fingerprint evidence, observing cancellation while `fpcalc` runs.
///
/// # Errors
/// Same as [`capture`], plus [`MediaError::ToolFailed`] when cancellation stops
/// the bounded subprocess.
pub fn capture_with_cancel<F>(path: &Path, cancelled: &F) -> Result<AudioFingerprint, MediaError>
where
    F: Fn() -> bool,
{
    crate::metrics::WORK.record_fingerprint();
    let version = tool_version()?;
    let mut command = Command::new("fpcalc");
    command
        .args(["-json", "-length", &ANALYSIS_LENGTH_SECONDS.to_string()])
        .arg(path);
    let output = run_fpcalc(command, "fpcalc", 60, cancelled)?;
    // Some Chromaprint/FFmpeg combinations report a non-zero exit after a
    // benign trailing decode error at the end of an otherwise valid file, while
    // still writing a complete JSON fingerprint to stdout. Treat the JSON as the
    // evidence and only reject a non-zero exit when it produced no usable
    // fingerprint. A genuinely unsupported input has no valid fingerprint.
    let document: Value = match serde_json::from_slice(&output.stdout) {
        Ok(document) => document,
        Err(error) => {
            return Err(if output.status.success() {
                MediaError::FingerprintInvalid {
                    detail: format!("fpcalc output is not JSON: {error}"),
                }
            } else {
                MediaError::Unsupported {
                    detail: format!(
                        "fpcalc rejected the input: {}",
                        stderr_tail(&output.stderr)
                    ),
                }
            });
        }
    };
    let payload = document["fingerprint"]
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            if output.status.success() {
                MediaError::FingerprintInvalid {
                    detail: "no fingerprint payload in tool output".to_owned(),
                }
            } else {
                MediaError::Unsupported {
                    detail: format!(
                        "fpcalc produced no fingerprint: {}",
                        stderr_tail(&output.stderr)
                    ),
                }
            }
        })?
        .to_owned();
    validate_payload(&payload)?;

    let seconds = document["duration"]
        .as_f64()
        .filter(|value| value.is_finite() && *value > 0.0)
        .ok_or_else(|| {
            if output.status.success() {
                MediaError::FingerprintInvalid {
                    detail: "missing or non-positive analysed duration".to_owned(),
                }
            } else {
                MediaError::Unsupported {
                    detail: format!(
                        "fpcalc produced no duration: {}",
                        stderr_tail(&output.stderr)
                    ),
                }
            }
        })?;
    let duration = std::time::Duration::try_from_secs_f64(seconds).map_err(|error| {
        MediaError::FingerprintInvalid {
            detail: format!("unusable analysed duration: {error}"),
        }
    })?;
    let duration_ms = u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);

    Ok(AudioFingerprint {
        algorithm: ALGORITHM,
        algorithm_version: version,
        duration_ms,
        payload_digest: sha256_hex(payload.as_bytes()),
        payload_byte_size: u64::try_from(payload.len()).unwrap_or(u64::MAX),
        payload,
    })
}

/// Measured `fpcalc` version, or a typed tool error.
///
/// # Errors
/// Returns [`MediaError::ToolMissing`] when the tool is absent and
/// [`MediaError::ToolFailed`] when its version cannot be parsed.
pub fn tool_version() -> Result<String, MediaError> {
    static VERSION: OnceLock<Option<String>> = OnceLock::new();
    let cached = VERSION.get_or_init(|| {
        let mut version = Command::new("fpcalc");
        version.arg("-version");
        let output = run_fpcalc(version, "fpcalc -version", 10, &|| false).ok()?;
        if !output.status.success() {
            return None;
        }
        parse_version(&String::from_utf8_lossy(&output.stdout))
    });
    if let Some(version) = cached {
        Ok(version.clone())
    } else {
        // Distinguish a missing executable from an unparsable version so the
        // caller can tell an installation problem from a broken tool.
        let mut version = Command::new("fpcalc");
        version.arg("-version");
        match run_fpcalc(version, "fpcalc -version", 10, &|| false) {
            Err(MediaError::ToolMissing { .. }) => Err(MediaError::ToolMissing { tool: "fpcalc" }),
            _ => Err(MediaError::ToolFailed {
                operation: "fpcalc -version",
                detail: "version output did not contain a version token".to_owned(),
            }),
        }
    }
}

fn parse_version(stdout: &str) -> Option<String> {
    let tokens: Vec<&str> = stdout.split_whitespace().collect();
    let index = tokens.iter().position(|token| *token == "version")?;
    let version = tokens.get(index + 1)?;
    if version.is_empty()
        || version.len() > 64
        || !version
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-')
    {
        return None;
    }
    Some((*version).to_owned())
}

fn validate_payload(payload: &str) -> Result<(), MediaError> {
    let valid = payload.len() <= MAX_PAYLOAD_BYTES
        && payload
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && byte != b'"' && byte != b'\\');
    if valid {
        Ok(())
    } else {
        Err(MediaError::FingerprintInvalid {
            detail: format!(
                "payload must be 1..={MAX_PAYLOAD_BYTES} printable bytes, got {}",
                payload.len()
            ),
        })
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push(char::from(HEX[usize::from(byte >> 4)]));
        out.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    out
}

fn stderr_tail(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    text.trim()
        .chars()
        .rev()
        .take(300)
        .collect::<String>()
        .chars()
        .rev()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_parsed_without_the_rest_of_the_banner() {
        assert_eq!(
            parse_version("fpcalc version 1.6.1 (FFmpeg Lavc63)\n"),
            Some("1.6.1".to_owned())
        );
        assert_eq!(parse_version("fpcalc\n"), None);
    }

    #[test]
    fn payload_validation_rejects_control_characters_and_oversized_input() {
        assert!(validate_payload("AQAAAAIAAAA").is_ok());
        assert!(validate_payload("bad\npayload").is_err());
        assert!(validate_payload(&"a".repeat(MAX_PAYLOAD_BYTES + 1)).is_err());
    }

    #[test]
    fn digest_is_lowercase_sha256_hex() {
        let digest = sha256_hex(b"abc");
        assert_eq!(
            digest,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
