use serde::Serialize;
use std::fmt;

pub type Result<T> = std::result::Result<T, CliError>;

#[derive(Debug, Serialize)]
pub struct CliError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    #[serde(skip)]
    pub exit: u8,
}

impl CliError {
    pub fn new(code: impl Into<String>, exit: u8, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            server_code: None,
            http_status: None,
            request_id: None,
            exit,
        }
    }
    pub fn config(message: impl Into<String>) -> Self {
        Self::new("CONFIG_ERROR", 3, message)
    }
    pub fn input(message: impl Into<String>) -> Self {
        Self::new("INVALID_INPUT", 4, message)
    }
    /// A command-line usage error that mirrors clap's exit status for required
    /// flags that became conditionally required when the new import formats
    /// were added. Existing scripts still see exit 2.
    pub fn usage(message: impl Into<String>) -> Self {
        Self::new("USAGE_ERROR", 2, message)
    }
    pub fn io(message: impl Into<String>) -> Self {
        Self::new("IO_ERROR", 5, message)
    }
    /// A consumer closed the output pipe. This is normal Unix behavior and is
    /// not a command failure; `main` exits successfully without diagnostics.
    pub fn broken_pipe() -> Self {
        Self::new("BROKEN_PIPE", 0, "output pipe closed by the consumer")
    }
    pub fn transport(message: impl Into<String>) -> Self {
        Self::new("TRANSPORT_ERROR", 6, message)
    }
    pub fn contract(message: impl Into<String>) -> Self {
        Self::new("CONTRACT_ERROR", 7, message)
    }

    /// Build a structured server/HTTP failure while preserving the server's
    /// machine code and correlation id. The server message is bounded and
    /// treated as untrusted display text.
    pub fn server(
        status: u16,
        server_code: String,
        message: String,
        request_id: Option<String>,
    ) -> Self {
        let (code, exit) = match status {
            401 | 403 => ("AUTH_ERROR", 6),
            404 => ("NOT_FOUND", 6),
            409 => ("CONFLICT", 6),
            400 | 422 => ("REQUEST_REJECTED", 6),
            500..=599 => ("SERVER_ERROR", 6),
            _ => ("HTTP_ERROR", 6),
        };
        Self {
            code: code.to_owned(),
            message,
            server_code: Some(server_code),
            http_status: Some(status),
            request_id,
            exit,
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}
impl std::error::Error for CliError {}
