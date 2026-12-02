//! Shared command outcome and API-call helpers for native command groups.

use crate::{
    client::{self, ApiClient},
    error::{CliError, Result},
    output::{self, Output},
};
use serde_json::Value;
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
};

/// Result of one command that does not return a normal report.
pub enum Outcome {
    /// Render the value through the selected output format.
    Report(Value),
    /// Render the value and exit with the given status (for verification gates).
    ReportExit(Value, u8),
    /// The command already wrote its output (stream/file) or has no report.
    Done,
    /// A report was written directly (CSV file/stdout or JSON/table file).
    Written,
}

/// Map the API's generic `forbidden` envelope onto stable, scriptable CLI codes
/// while preserving the upstream code, status and correlation id.
pub fn forbidden_context(error: CliError) -> CliError {
    if error.server_code.as_deref() != Some("forbidden") {
        return error;
    }
    let lower = error.message.to_ascii_lowercase();
    let code = if lower.contains("scope") {
        "SCOPE_REQUIRED"
    } else if lower.contains("capability") {
        "CAPABILITY_REQUIRED"
    } else if lower.contains("interactive session") || lower.contains("credential type") {
        "INTERACTIVE_SESSION_REQUIRED"
    } else {
        "AUTHORIZATION_DENIED"
    };
    CliError::new(code, error.exit, error.message).with_server_context(
        error.server_code,
        error.http_status,
        error.request_id,
    )
}

trait ErrorContext {
    fn with_server_context(
        self,
        server_code: Option<String>,
        http_status: Option<u16>,
        request_id: Option<String>,
    ) -> Self;
}

impl ErrorContext for CliError {
    fn with_server_context(
        mut self,
        server_code: Option<String>,
        http_status: Option<u16>,
        request_id: Option<String>,
    ) -> Self {
        self.server_code = server_code;
        self.http_status = http_status;
        self.request_id = request_id;
        self
    }
}

/// Execute one JSON API operation, preserving the server error contract.
pub fn call(
    client: &ApiClient,
    method: &str,
    path: &str,
    query: &[(String, String)],
    body: Option<&Value>,
) -> Result<Value> {
    client
        .admin_request(method, path, query, body)
        .map_err(forbidden_context)
}

/// Require explicit intent for a destructive or sensitive operation.
pub fn confirm(operation: &str, resource: &str, yes: bool) -> Result<()> {
    if !yes {
        return Err(CliError::new(
            "CONFIRMATION_REQUIRED",
            4,
            format!("{operation} on {resource} requires --yes; no request was sent"),
        ));
    }
    eprintln!("{}: {}", operation, output::safe_text(resource));
    Ok(())
}

pub fn public_id(value: &str) -> Result<&str> {
    client::validate_id(value)?;
    Ok(value)
}

pub fn segment(value: &str) -> Result<&str> {
    if value.is_empty()
        || value.len() > 128
        || value
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | '?' | '#'))
    {
        return Err(CliError::input("invalid path segment"));
    }
    Ok(value)
}

pub fn read_json_file(path: &Path, limit: u64) -> Result<Value> {
    let metadata = fs::metadata(path).map_err(|_| CliError::io("cannot read JSON input"))?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(CliError::io(
            "JSON input must be a regular file within the size bound",
        ));
    }
    let bytes = fs::read(path).map_err(|_| CliError::io("cannot read JSON input"))?;
    serde_json::from_slice(&bytes).map_err(|_| CliError::input("JSON input is malformed"))
}

pub(crate) fn create_output(path: &Path) -> Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(path)
        .map_err(|_| CliError::io("cannot create output file"))
}

pub(crate) fn write_value_file(path: &Path, value: &Value, format: Output) -> Result<()> {
    let file = create_output(path)?;
    let mut writer = io::BufWriter::new(file);
    output::write(value, format, &mut writer)
}

pub(crate) fn write_stream(mut response: impl Read, destination: Option<&Path>) -> Result<()> {
    match destination {
        Some(path) => {
            let file = create_output(path)?;
            let mut writer = io::BufWriter::new(file);
            io::copy(&mut response, &mut writer).map_err(|error| {
                if error.kind() == std::io::ErrorKind::BrokenPipe {
                    CliError::broken_pipe()
                } else {
                    CliError::io("cannot write streamed report")
                }
            })?;
            writer
                .flush()
                .map_err(|_| CliError::io("cannot flush streamed report"))
        }
        None => {
            let stdout = io::stdout();
            let mut writer = stdout.lock();
            io::copy(&mut response, &mut writer).map_err(|error| {
                if error.kind() == std::io::ErrorKind::BrokenPipe {
                    CliError::broken_pipe()
                } else {
                    CliError::io("cannot write streamed report")
                }
            })?;
            writer
                .flush()
                .map_err(|_| CliError::io("cannot flush stdout"))
        }
    }
}

/// Read a bounded private text file (queries, one-time link tokens).
pub fn read_private_text(path: &Path, limit: u64) -> Result<String> {
    let metadata =
        fs::symlink_metadata(path).map_err(|_| CliError::io("cannot read input file"))?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(CliError::io(
            "input must be a regular file within the size bound",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(CliError::config(
                "sensitive input file must not be group/world readable",
            ));
        }
    }
    let bytes = fs::read(path).map_err(|_| CliError::io("cannot read input file"))?;
    String::from_utf8(bytes).map_err(|_| CliError::io("input file is not UTF-8"))
}
