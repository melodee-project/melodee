//! Logging and tracing setup.
//!
//! Logs are written to stderr and mirrored into a bounded in-memory ring buffer
//! for the administrative log viewer. General application logs never enter
//! PostgreSQL (requirement OPS-05, decision D36).

use std::collections::{BTreeMap, VecDeque};
use std::error::Error;
use std::fmt;
use std::io::IsTerminal;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};
use tracing_subscriber::util::SubscriberInitExt;

use crate::config::{DEFAULT_LOG_BUFFER_CAPACITY, DEFAULT_LOG_FILTER, LogFormat, LogSettings};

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

/// One structured log event retained in the in-memory ring buffer.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    /// Monotonic per-process sequence number (used as a stable pagination cursor).
    pub seq: u64,
    /// Event timestamp in epoch milliseconds.
    pub timestamp_millis: i64,
    /// Severity level (`ERROR`, `WARN`, `INFO`, `DEBUG`, `TRACE`).
    pub level: String,
    /// Rust tracing target (module/component path).
    pub target: String,
    /// Human-readable event message.
    pub message: String,
    /// Structured key-value fields attached to the event (secrets redacted).
    pub fields: BTreeMap<String, String>,
}

/// Filter and pagination parameters for querying retained log entries.
#[derive(Debug, Clone, Default)]
pub struct LogQuery {
    /// Case-insensitive substring match against message, target, or structured fields.
    pub q: Option<String>,
    /// Optional exact level filter (`ERROR`, `WARN`, `INFO`, `DEBUG`, `TRACE`).
    pub level: Option<String>,
    /// Optional case-insensitive substring match against `target`.
    pub target: Option<String>,
    /// Return entries strictly older than this sequence number.
    pub before_seq: Option<u64>,
    /// Maximum number of entries to return.
    pub limit: usize,
}

/// One page of retained log entries (newest first).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LogPage {
    /// Matching log entries ordered newest-first.
    pub items: Vec<LogEntry>,
    /// Opaque sequence cursor for the next (older) page, when more matches exist.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// Total entries currently in the buffer that match the active filters.
    pub total_matched: u64,
    /// Total entries currently retained in the ring buffer.
    pub buffer_count: u64,
    /// Maximum entries the ring buffer retains before evicting the oldest.
    pub buffer_capacity: u64,
    /// Effective tracing filter directive string.
    pub log_filter: String,
    /// Response generation epoch milliseconds.
    pub generated_at_millis: i64,
}

struct RingState {
    entries: VecDeque<LogEntry>,
    next_seq: u64,
    capacity: usize,
    log_filter: String,
}

struct LogRingBuffer {
    inner: Mutex<RingState>,
}

impl LogRingBuffer {
    fn new(capacity: usize, log_filter: String) -> Self {
        Self {
            inner: Mutex::new(RingState {
                entries: VecDeque::with_capacity(capacity.min(4_096)),
                next_seq: 1,
                capacity: capacity.max(1),
                log_filter,
            }),
        }
    }

    fn push(
        &self,
        level: String,
        target: String,
        message: String,
        fields: BTreeMap<String, String>,
    ) {
        let timestamp_millis = now_millis();
        let Ok(mut state) = self.inner.lock() else {
            return;
        };
        let seq = state.next_seq;
        state.next_seq = state.next_seq.saturating_add(1);
        if state.entries.len() >= state.capacity {
            state.entries.pop_front();
        }
        state.entries.push_back(LogEntry {
            seq,
            timestamp_millis,
            level,
            target,
            message,
            fields,
        });
    }

    fn query(&self, query: &LogQuery) -> LogPage {
        let q_lower = query
            .q
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_lowercase);
        let level_upper = query
            .level
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_uppercase);
        let target_lower = query
            .target
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_lowercase);

        let Ok(state) = self.inner.lock() else {
            return LogPage {
                items: Vec::new(),
                next_cursor: None,
                total_matched: 0,
                buffer_count: 0,
                buffer_capacity: 0,
                log_filter: DEFAULT_LOG_FILTER.to_owned(),
                generated_at_millis: now_millis(),
            };
        };

        let limit = query.limit.max(1);
        let mut items = Vec::with_capacity(limit.min(state.entries.len()));
        let mut total_matched: u64 = 0;
        let mut has_more = false;

        for entry in state.entries.iter().rev() {
            if let Some(ref lvl) = level_upper
                && &entry.level != lvl
            {
                continue;
            }
            if let Some(ref tgt) = target_lower
                && !entry.target.to_ascii_lowercase().contains(tgt)
            {
                continue;
            }
            if let Some(ref needle) = q_lower
                && !entry_matches(entry, needle)
            {
                continue;
            }
            total_matched = total_matched.saturating_add(1);

            if let Some(before) = query.before_seq
                && entry.seq >= before
            {
                continue;
            }
            if items.len() < limit {
                items.push(entry.clone());
            } else {
                has_more = true;
            }
        }

        let next_cursor = if has_more {
            items.last().map(|entry| entry.seq.to_string())
        } else {
            None
        };

        LogPage {
            items,
            next_cursor,
            total_matched,
            buffer_count: u64::try_from(state.entries.len()).unwrap_or(u64::MAX),
            buffer_capacity: u64::try_from(state.capacity).unwrap_or(u64::MAX),
            log_filter: state.log_filter.clone(),
            generated_at_millis: now_millis(),
        }
    }
}

fn entry_matches(entry: &LogEntry, needle_lower: &str) -> bool {
    if entry.message.to_ascii_lowercase().contains(needle_lower)
        || entry.target.to_ascii_lowercase().contains(needle_lower)
        || entry.level.to_ascii_lowercase().contains(needle_lower)
    {
        return true;
    }
    entry.fields.iter().any(|(k, v)| {
        k.to_ascii_lowercase().contains(needle_lower)
            || v.to_ascii_lowercase().contains(needle_lower)
    })
}

fn is_sensitive_field(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("secret")
        || lower.contains("token")
        || lower.contains("password")
        || lower.contains("passphrase")
        || lower.contains("authorization")
        || lower.contains("cookie")
        || lower.contains("credential")
        || lower.contains("api_key")
        || lower.contains("apikey")
}

struct EventFieldVisitor {
    message: String,
    fields: BTreeMap<String, String>,
}

impl EventFieldVisitor {
    fn record_pair(&mut self, name: &str, value: String) {
        if name == "message" {
            self.message = value;
        } else if is_sensitive_field(name) {
            self.fields.insert(name.to_owned(), "<redacted>".to_owned());
        } else {
            self.fields.insert(name.to_owned(), value);
        }
    }
}

impl Visit for EventFieldVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.record_pair(field.name(), format!("{value:?}"));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.record_pair(field.name(), value.to_owned());
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.record_pair(field.name(), value.to_string());
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.record_pair(field.name(), value.to_string());
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.record_pair(field.name(), value.to_string());
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        self.record_pair(field.name(), value.to_string());
    }

    fn record_error(&mut self, field: &Field, value: &(dyn Error + 'static)) {
        self.record_pair(field.name(), value.to_string());
    }
}

struct RingBufferLayer;

impl<S: Subscriber> Layer<S> for RingBufferLayer {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let Some(buffer) = LOG_BUFFER.get() else {
            return;
        };
        let metadata = event.metadata();
        let mut visitor = EventFieldVisitor {
            message: String::new(),
            fields: BTreeMap::new(),
        };
        event.record(&mut visitor);
        let message = if visitor.message.is_empty() {
            metadata.name().to_owned()
        } else {
            visitor.message
        };
        buffer.push(
            metadata.level().as_str().to_owned(),
            metadata.target().to_owned(),
            message,
            visitor.fields,
        );
    }
}

static LOG_BUFFER: OnceLock<LogRingBuffer> = OnceLock::new();

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

/// Query retained in-memory application logs.
#[must_use]
pub fn query_logs(query: &LogQuery) -> LogPage {
    if let Some(buffer) = LOG_BUFFER.get() {
        buffer.query(query)
    } else {
        LogPage {
            items: Vec::new(),
            next_cursor: None,
            total_matched: 0,
            buffer_count: 0,
            buffer_capacity: u64::try_from(DEFAULT_LOG_BUFFER_CAPACITY).unwrap_or(10_000),
            log_filter: DEFAULT_LOG_FILTER.to_owned(),
            generated_at_millis: now_millis(),
        }
    }
}

/// Install the global tracing subscriber described by `settings`.
///
/// # Errors
///
/// Returns [`TelemetryError`] if the subscriber is already installed or the
/// filter cannot be rebuilt. Startup treats either as fatal.
pub fn init(settings: &LogSettings) -> Result<(), TelemetryError> {
    let filter = EnvFilter::try_new(settings.filter().as_str())
        .map_err(|err| TelemetryError::InvalidFilter(err.to_string()))?;
    let _ = LOG_BUFFER.set(LogRingBuffer::new(
        settings.buffer_capacity(),
        settings.filter().as_str().to_owned(),
    ));

    let registry = tracing_subscriber::registry()
        .with(filter)
        .with(RingBufferLayer);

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_evicts_oldest_and_paginates_newest_first() {
        let buf = LogRingBuffer::new(3, "info".to_owned());
        buf.push(
            "INFO".into(),
            "api::a".into(),
            "first".into(),
            BTreeMap::new(),
        );
        buf.push(
            "WARN".into(),
            "api::b".into(),
            "second".into(),
            BTreeMap::new(),
        );
        buf.push(
            "ERROR".into(),
            "api::c".into(),
            "third".into(),
            BTreeMap::new(),
        );
        buf.push(
            "INFO".into(),
            "api::d".into(),
            "fourth".into(),
            BTreeMap::new(),
        );

        let page1 = buf.query(&LogQuery {
            limit: 2,
            ..Default::default()
        });
        assert_eq!(page1.buffer_count, 3);
        assert_eq!(page1.buffer_capacity, 3);
        assert_eq!(page1.total_matched, 3);
        assert_eq!(page1.items.len(), 2);
        assert_eq!(page1.items[0].message, "fourth");
        assert_eq!(page1.items[1].message, "third");
        let cursor = page1.next_cursor.expect("should have next cursor");

        let page2 = buf.query(&LogQuery {
            before_seq: Some(cursor.parse().unwrap()),
            limit: 2,
            ..Default::default()
        });
        assert_eq!(page2.items.len(), 1);
        assert_eq!(page2.items[0].message, "second");
        assert!(page2.next_cursor.is_none());
    }

    #[test]
    fn ring_buffer_filters_by_search_level_and_target() {
        let buf = LogRingBuffer::new(10, "debug".to_owned());
        let mut fields = BTreeMap::new();
        fields.insert("release_id".into(), "rel-42".into());
        buf.push(
            "INFO".into(),
            "melodee_api::artwork_manager".into(),
            "cover fetched".into(),
            fields,
        );
        buf.push(
            "ERROR".into(),
            "melodee_api::jobs_runtime".into(),
            "job failed".into(),
            BTreeMap::new(),
        );

        let by_field = buf.query(&LogQuery {
            q: Some("REL-42".into()),
            limit: 10,
            ..Default::default()
        });
        assert_eq!(by_field.items.len(), 1);
        assert_eq!(by_field.items[0].message, "cover fetched");

        let by_level = buf.query(&LogQuery {
            level: Some("error".into()),
            limit: 10,
            ..Default::default()
        });
        assert_eq!(by_level.items.len(), 1);
        assert_eq!(by_level.items[0].message, "job failed");

        let by_target = buf.query(&LogQuery {
            target: Some("artwork".into()),
            limit: 10,
            ..Default::default()
        });
        assert_eq!(by_target.items.len(), 1);
    }

    #[test]
    fn sensitive_fields_are_redacted() {
        let mut visitor = EventFieldVisitor {
            message: String::new(),
            fields: BTreeMap::new(),
        };
        visitor.record_pair("api_key", "super-secret".into());
        visitor.record_pair("authorization", "Bearer xyz".into());
        visitor.record_pair("provider", "cover_art_archive".into());
        assert_eq!(
            visitor.fields.get("api_key").map(String::as_str),
            Some("<redacted>")
        );
        assert_eq!(
            visitor.fields.get("authorization").map(String::as_str),
            Some("<redacted>")
        );
        assert_eq!(
            visitor.fields.get("provider").map(String::as_str),
            Some("cover_art_archive")
        );
    }
}
