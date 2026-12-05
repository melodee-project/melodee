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
    call_headers(client, method, path, query, body, &[])
}

/// Execute one JSON API operation with explicit request headers (for example
/// `Idempotency-Key`) while preserving the server error contract.
pub fn call_headers(
    client: &ApiClient,
    method: &str,
    path: &str,
    query: &[(String, String)],
    body: Option<&Value>,
    headers: &[(&str, &str)],
) -> Result<Value> {
    client
        .admin_request_headers(method, path, query, body, headers)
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

/// Create a private temporary file in the destination directory. The file is
/// renamed onto the destination only after a complete, flushed write, so a
/// partial artifact is never visible under the requested name.
fn private_temp_output(path: &Path) -> Result<tempfile::NamedTempFile> {
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let file = tempfile::Builder::new()
        .prefix(".melodee-output-")
        .tempfile_in(parent)
        .map_err(|_| CliError::io("cannot create private output file"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(|_| CliError::io("cannot secure private output file"))?;
    }
    Ok(file)
}

fn persist_output(file: tempfile::NamedTempFile, path: &Path) -> Result<()> {
    file.persist(path)
        .map(|_| ())
        .map_err(|_| CliError::io("cannot commit output file"))
}

pub(crate) fn write_value_file(path: &Path, value: &Value, format: Output) -> Result<()> {
    let mut file = private_temp_output(path)?;
    {
        let mut writer = io::BufWriter::new(file.as_file_mut());
        output::write(value, format, &mut writer)?;
        writer
            .flush()
            .map_err(|_| CliError::io("cannot flush output file"))?;
    }
    file.as_file()
        .sync_all()
        .map_err(|_| CliError::io("cannot sync output file"))?;
    persist_output(file, path)
}

pub(crate) fn write_stream(mut response: impl Read, destination: Option<&Path>) -> Result<()> {
    match destination {
        Some(path) => {
            let mut file = private_temp_output(path)?;
            {
                let mut writer = io::BufWriter::new(file.as_file_mut());
                io::copy(&mut response, &mut writer).map_err(|error| {
                    if error.kind() == std::io::ErrorKind::BrokenPipe {
                        CliError::broken_pipe()
                    } else {
                        CliError::io("cannot write streamed report")
                    }
                })?;
                writer
                    .flush()
                    .map_err(|_| CliError::io("cannot flush streamed report"))?;
            }
            file.as_file()
                .sync_all()
                .map_err(|_| CliError::io("cannot sync streamed report"))?;
            persist_output(file, path)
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
