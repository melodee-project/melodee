//! Logging and tracing setup.
//!
//! Logs are written to stderr only. General application logs never enter
//! PostgreSQL (requirement OPS-05, decision D36); the database stores selected
//! audit and operation summaries with a defined product purpose, and no such
//! table exists yet in this packet.

use std::error::Error;
use std::fmt;
use std::io::IsTerminal;

use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use crate::config::{LogFormat, LogSettings};

/// A logging initialization problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TelemetryError {
    /// The global subscriber was already installed in this process.
    AlreadyInitialized,
    /// The filter accepted by configuration was rejected by the subscriber.
    InvalidFilter(String),
}

impl fmt::Display for TelemetryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyInitialized => formatter
                .write_str("a global tracing subscriber is already installed in this process"),
            Self::InvalidFilter(reason) => {
                write!(formatter, "invalid tracing filter directives: {reason}")
            }
        }
    }
}

impl Error for TelemetryError {}

/// Install the global tracing subscriber described by `settings`.
///
/// # Errors
///
/// Returns [`TelemetryError`] if the subscriber is already installed or the
/// filter cannot be rebuilt. Startup treats either as fatal.
pub fn init(settings: &LogSettings) -> Result<(), TelemetryError> {
    let filter = EnvFilter::try_new(settings.filter().as_str())
        .map_err(|err| TelemetryError::InvalidFilter(err.to_string()))?;
    let registry = tracing_subscriber::registry().with(filter);

    // Escape sequences are useful on a terminal and noise in collected logs.
    let ansi = std::io::stderr().is_terminal();
    let result = match settings.format() {
        LogFormat::Text => registry
            .with(
                tracing_subscriber::fmt::layer()
                    .with_ansi(ansi)
                    .with_writer(std::io::stderr),
            )
            .try_init(),
        LogFormat::Json => registry
            .with(
                tracing_subscriber::fmt::layer()
                    .json()
                    .with_ansi(false)
                    .with_writer(std::io::stderr),
            )
            .try_init(),
    };

    result.map_err(|_err| TelemetryError::AlreadyInitialized)
}
