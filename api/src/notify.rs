//! Bounded Telegram operational notifications.
//!
//! Delivery is queued in PostgreSQL and drained by a background worker. Payloads
//! are sanitized summaries; bot tokens never appear in rows, logs or responses.

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use sqlx::types::Uuid;

/// Supported operational event categories.
pub const EVENT_KINDS: [&str; 18] = [
    "test",
    "job.failure",
    "ingestion.completed",
    "ingestion.failed",
    "normalize.failed",
    "storage.unavailable",
    "storage.capacity",
    "quarantine.summary",
    "review.backlog",
    "provider.circuit_open",
    "provider.recovered",
    "backup.failed",
    "notifications.recovered",
    "security.auth_event",
    "security.capability_changed",
    "curation.refresh",
    "curation.completed",
    "curation.wanted",
];

/// Telegram delivery configuration.
#[derive(Debug, Clone)]
pub struct TelegramConfig {
    /// Bot token.
    token: String,
    /// Destination chat.
    chat_id: String,
    /// Bot API base URL (overridable only for controlled tests).
    api_base: String,
    /// Minimum severity (`info`, `warning`, `critical`).
    min_severity: &'static str,
    /// Optional event allowlist.
    events: Option<Vec<String>>,
    /// Per-minute sent ceiling.
    max_per_minute: i64,
}

impl TelegramConfig {
    /// Read configuration from the environment. Disabled when token or chat is
    /// absent.
    #[must_use]
    pub fn from_env() -> Option<Self> {
        let token = std::env::var("MELODEE_TELEGRAM_BOT_TOKEN").ok()?;
        let chat_id = std::env::var("MELODEE_TELEGRAM_CHAT_ID").ok()?;
        let api_base = std::env::var("MELODEE_TELEGRAM_API_BASE")
            .unwrap_or_else(|_| "https://api.telegram.org".to_owned());
        let mut config = Self::from_parts(&token, &chat_id, &api_base)?;
        config.min_severity = match std::env::var("MELODEE_TELEGRAM_MIN_SEVERITY").as_deref() {
            Ok("critical") => "critical",
            Ok("warning") => "warning",
            _ => "info",
        };
        if let Ok(events) = std::env::var("MELODEE_TELEGRAM_EVENTS") {
            let events: Vec<String> = events
                .split(',')
                .map(str::trim)
                .filter(|event| !event.is_empty())
                .map(ToOwned::to_owned)
                .collect();
            if !events.is_empty() {
                config.events = Some(events);
            }
        }
        config.max_per_minute = std::env::var("MELODEE_TELEGRAM_MAX_PER_MINUTE")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(20)
            .clamp(1, 60);
        Some(config)
    }

    /// Construct and validate configuration from explicit values.
    #[must_use]
    pub fn from_parts(token: &str, chat_id: &str, api_base: &str) -> Option<Self> {
        if token.trim().is_empty() || chat_id.trim().is_empty() {
            return None;
        }
        let parsed = Url::parse(api_base).ok()?;
        let loopback = parsed
            .host_str()
            .is_some_and(|host| matches!(host, "127.0.0.1" | "::1" | "localhost"));
        if parsed.scheme() != "https" && !loopback {
            return None;
        }
        Some(Self {
            token: token.to_owned(),
            chat_id: chat_id.to_owned(),
            api_base: api_base.to_owned(),
            min_severity: "info",
            events: None,
            max_per_minute: 20,
        })
    }

    /// Override the minimum severity for tests/embedding.
    #[must_use]
    pub fn with_minimum_severity(mut self, severity: &'static str) -> Self {
        self.min_severity = severity;
        self
    }

    /// Redacted endpoint label for diagnostics.
    #[must_use]
    pub fn endpoint_label(&self) -> &'static str {
        "telegram"
    }
}

/// Queue one sanitized notification.
///
/// # Errors
/// Returns an error for an unknown event/severity or database failure.
pub async fn enqueue(
    pool: &PgPool,
    event_kind: &str,
    severity: &str,
    summary: &str,
    dedupe_key: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let inserted = publish_telegram_only(pool, event_kind, severity, summary, dedupe_key).await?;
    let event_id = last_event_id(pool, dedupe_key, event_kind, summary).await?;
    if let Some(event_id) = event_id {
        fanout(
            pool, event_id, event_kind, severity, summary, dedupe_key, false,
        )
        .await?;
    }
    Ok(inserted)
}

/// Validate an event/severity pair.
fn validate_event(event_kind: &str, severity: &str) -> Result<(), sqlx::Error> {
    if !EVENT_KINDS.contains(&event_kind) {
        return Err(sqlx::Error::Protocol(format!(
            "unknown notification event {event_kind:?}"
        )));
    }
    if !matches!(severity, "info" | "warning" | "critical") {
        return Err(sqlx::Error::Protocol(format!(
            "unknown notification severity {severity:?}"
        )));
    }
    Ok(())
}

async fn insert_event(
    pool: &PgPool,
    event_kind: &str,
    severity: &str,
    summary: &str,
    dedupe_key: Option<&str>,
) -> Result<i64, sqlx::Error> {
    validate_event(event_kind, severity)?;
    let summary: String = summary.chars().take(2000).collect();
    let row: (i64,) = sqlx::query_as(
        "INSERT INTO notification_event (public_id, event_kind, severity, summary, dedupe_key) \
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(PublicId::<kind::Operation>::generate().as_uuid())
    .bind(event_kind)
    .bind(severity)
    .bind(summary)
    .bind(dedupe_key)
    .fetch_one(pool)
    .await?;
    Ok(row.0)
}

async fn publish_telegram_only(
    pool: &PgPool,
    event_kind: &str,
    severity: &str,
    summary: &str,
    dedupe_key: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let event_id = insert_event(pool, event_kind, severity, summary, dedupe_key).await?;
    let summary: String = summary.chars().take(2000).collect();
    let inserted = sqlx::query(
        "INSERT INTO notification_delivery \
         (public_id, event_kind, severity, summary, dedupe_key, channel, event_id, \
          occurrences, last_occurred_at) \
         VALUES ($1, $2, $3, $4, $5, 'telegram', $6, 1, now()) \
         ON CONFLICT (dedupe_key, channel, COALESCE(account_id, 0)) WHERE dedupe_key IS NOT NULL \
         DO NOTHING",
    )
    .bind(PublicId::<kind::Operation>::generate().as_uuid())
    .bind(event_kind)
    .bind(severity)
    .bind(summary)
    .bind(dedupe_key)
    .bind(event_id)
    .execute(pool)
    .await?;
    Ok(inserted.rows_affected() == 1)
}

async fn last_event_id(
    pool: &PgPool,
    dedupe_key: Option<&str>,
    event_kind: &str,
    summary: &str,
) -> Result<Option<i64>, sqlx::Error> {
    let row: Option<(i64,)> = if let Some(key) = dedupe_key {
        sqlx::query_as(
            "SELECT id FROM notification_event WHERE dedupe_key = $1 AND event_kind = $2 \
             ORDER BY id DESC LIMIT 1",
        )
        .bind(key)
        .bind(event_kind)
        .fetch_optional(pool)
        .await?
    } else {
        sqlx::query_as(
            "SELECT id FROM notification_event WHERE event_kind = $1 AND summary = $2 \
             ORDER BY id DESC LIMIT 1",
        )
        .bind(event_kind)
        .bind(summary.chars().take(2000).collect::<String>())
        .fetch_optional(pool)
        .await?
    };
    Ok(row.map(|(id,)| id))
}

/// Severity rank for subscription filtering.
#[must_use]
pub fn severity_rank(value: &str) -> u8 {
    match value {
        "critical" => 3,
        "warning" => 2,
        _ => 1,
    }
}

/// Whether Telegram delivery is configured in this process.
#[must_use]
pub fn telegram_configured() -> bool {
    std::env::var("MELODEE_TELEGRAM_BOT_TOKEN").is_ok()
        && std::env::var("MELODEE_TELEGRAM_CHAT_ID").is_ok()
}

/// Map an `auth_event` kind/outcome to an administrative security notification.
///
/// Routine successful sign-ins are deliberately not notified; credential,
/// session, recovery and identity changes are. Every non-success outcome is
/// notified at warning severity so a failed authentication path is visible.
#[must_use]
pub fn security_event_for(kind: &str, outcome: &str) -> Option<(&'static str, &'static str)> {
    let event = match kind {
        "auth.replay_detected" | "auth.recovery" => ("security.auth_event", "critical"),
        "auth.revoked"
        | "auth.session.revoke"
        | "auth.session.revoke_others"
        | "auth.identity.link"
        | "auth.identity.unlink"
        | "auth.contact.retire" => ("security.auth_event", "warning"),
        _ if outcome != "success" => ("security.auth_event", "warning"),
        _ => return None,
    };
    Some(event)
}

/// Emit one security notification from a durable authentication event.
///
/// This is deliberately best-effort: an audit event must never fail because the
/// notification fan-out failed. No token, contact address or credential value is
/// included in the summary.
///
/// # Errors
/// Returns a database error from the notification queue.
pub async fn emit_security(
    pool: &PgPool,
    event_kind: &str,
    severity: &str,
    summary: &str,
    dedupe_key: &str,
) -> Result<u64, sqlx::Error> {
    publish(
        pool,
        event_kind,
        severity,
        summary,
        Some(dedupe_key),
        telegram_configured(),
        smtp_configured_from_env(),
    )
    .await
}

/// Whether SMTP looks configured from the process environment.
///
/// Configuration is validated at startup, so a host and sender mean the delivery
/// loop was configured. This avoids threading the transport through the auth
/// store while still recording an explicit failure class instead of a false
/// `channel_unconfigured` for a working relay.
fn smtp_configured_from_env() -> bool {
    let present = |name: &str| std::env::var(name).is_ok_and(|value| !value.trim().is_empty());
    present(crate::config::ENV_SMTP_HOST) && present(crate::config::ENV_SMTP_FROM)
}

/// Publish one operational event to subscriptions and the configured Telegram chat.
///
/// `smtp_enabled` controls whether email subscriptions become queued deliveries or
/// immediately recorded `channel_unconfigured` failures. Returns the number of
/// deliveries inserted or aggregated.
///
/// # Errors
/// Returns a database error for unknown events/severity or store failure.
pub async fn publish(
    pool: &PgPool,
    event_kind: &str,
    severity: &str,
    summary: &str,
    dedupe_key: Option<&str>,
    telegram_enabled: bool,
    smtp_enabled: bool,
) -> Result<u64, sqlx::Error> {
    let event_id = insert_event(pool, event_kind, severity, summary, dedupe_key).await?;
    let mut deliveries = if telegram_enabled {
        u64::from(publish_telegram_only(pool, event_kind, severity, summary, dedupe_key).await?)
    } else {
        0
    };
    deliveries = deliveries.saturating_add(
        fanout(
            pool,
            event_id,
            event_kind,
            severity,
            summary,
            dedupe_key,
            smtp_enabled,
        )
        .await?,
    );
    Ok(deliveries)
}

#[allow(clippy::too_many_arguments)] // fanout needs the event context explicitly
async fn fanout(
    pool: &PgPool,
    event_id: i64,
    event_kind: &str,
    severity: &str,
    summary: &str,
    dedupe_key: Option<&str>,
    smtp_enabled: bool,
) -> Result<u64, sqlx::Error> {
    type Row = (i64, Uuid, String, String, bool, Option<String>);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT s.account_id, a.public_id, s.channel, s.minimum_severity, s.enabled, \
                (SELECT string_agg(e.event_kind, ',' ORDER BY e.event_kind) \
                   FROM notification_subscription_event e \
                  WHERE e.account_id = s.account_id AND e.channel = s.channel) \
         FROM notification_subscription s JOIN account a ON a.id = s.account_id \
         WHERE s.enabled AND a.status = 'active'",
    )
    .fetch_all(pool)
    .await?;
    let summary: String = summary.chars().take(2000).collect();
    let mut delivered = 0_u64;
    for (account_key, _account_public, channel, minimum, _enabled, allowlist) in rows {
        if severity_rank(severity) < severity_rank(&minimum) {
            continue;
        }
        if let Some(allowlist) = &allowlist {
            let allowed = allowlist.split(',').any(|kind| kind == event_kind);
            if !allowed {
                continue;
            }
        }
        match channel.as_str() {
            "in_app" => {
                let inserted = sqlx::query(
                    "INSERT INTO notification_delivery \
                     (public_id, event_kind, severity, summary, dedupe_key, channel, account_id, \
                      event_id, state, sent_at, occurrences, last_occurred_at) \
                     VALUES ($1, $2, $3, $4, $5, 'in_app', $6, $7, 'sent', now(), 1, now()) \
                     ON CONFLICT (dedupe_key, channel, COALESCE(account_id, 0)) \
                       WHERE dedupe_key IS NOT NULL \
                     DO UPDATE SET occurrences = notification_delivery.occurrences + 1, \
                                   last_occurred_at = now(), summary = EXCLUDED.summary, \
                                   read_at = NULL \
                     RETURNING id",
                )
                .bind(PublicId::<kind::Operation>::generate().as_uuid())
                .bind(event_kind)
                .bind(severity)
                .bind(&summary)
                .bind(dedupe_key)
                .bind(account_key)
                .bind(event_id)
                .fetch_optional(pool)
                .await?;
                if inserted.is_some() {
                    delivered = delivered.saturating_add(1);
                }
            }
            "email" => {
                let recipient: Option<(String,)> = sqlx::query_as(
                    "SELECT address FROM auth_contact WHERE account_id = $1 \
                       AND verified_at IS NOT NULL AND retired_at IS NULL AND kind = 'email' \
                     ORDER BY verified_at, id LIMIT 1",
                )
                .bind(account_key)
                .fetch_optional(pool)
                .await?;
                let recipient = recipient.map(|(address,)| address);
                let (state, recipient, error_class) = match (&recipient, smtp_enabled) {
                    (Some(address), true) => ("queued", Some(address.clone()), None),
                    (Some(_), false) => ("failed", None, Some("channel_unconfigured")),
                    (None, _) => ("failed", None, Some("no_verified_contact")),
                };
                let inserted = sqlx::query(
                    "INSERT INTO notification_delivery \
                     (public_id, event_kind, severity, summary, dedupe_key, channel, account_id, \
                      event_id, state, recipient, last_error_class, occurrences, last_occurred_at) \
                     VALUES ($1, $2, $3, $4, $5, 'email', $6, $7, $8, $9, $10, 1, now()) \
                     ON CONFLICT (dedupe_key, channel, COALESCE(account_id, 0)) \
                       WHERE dedupe_key IS NOT NULL \
                     DO UPDATE SET occurrences = notification_delivery.occurrences + 1, \
                                   last_occurred_at = now() \
                     RETURNING id",
                )
                .bind(PublicId::<kind::Operation>::generate().as_uuid())
                .bind(event_kind)
                .bind(severity)
                .bind(&summary)
                .bind(dedupe_key)
                .bind(account_key)
                .bind(event_id)
                .bind(state)
                .bind(recipient)
                .bind(error_class)
                .fetch_optional(pool)
                .await?;
                if inserted.is_some() {
                    delivered = delivered.saturating_add(1);
                }
            }
            // Telegram is a single configured operational chat; per-account routing is
            // not supported and is documented. The global row is inserted by publish.
            _ => {}
        }
    }
    Ok(delivered)
}

/// Queue a failure notification for a job result, deduplicated by job/state.
///
/// # Errors
/// Returns a database error.
pub async fn emit_job_failure(
    pool: &PgPool,
    job: melodee_domain::jobs::JobId,
    state: &str,
) -> Result<bool, sqlx::Error> {
    if state != "failed" {
        return Ok(false);
    }
    let dedupe = format!("job:{}:{state}", job.public_id().to_hyphenated());
    // Terminal job failure is emitted once. The delivery unique index is the
    // final guard; this read keeps repeated calls from adding duplicate event
    // rows and duplicate fan-out work in the common case.
    let existing: Option<(i64,)> = sqlx::query_as(
        "SELECT id FROM notification_event WHERE event_kind = 'job.failure' \
           AND dedupe_key = $1 LIMIT 1",
    )
    .bind(&dedupe)
    .fetch_optional(pool)
    .await?;
    if existing.is_some() {
        return Ok(false);
    }
    enqueue(
        pool,
        "job.failure",
        "warning",
        &format!("Operational job {} failed", job.public_id().to_hyphenated()),
        Some(&dedupe),
    )
    .await
}

/// One delivery row returned by the worker.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationRow {
    /// Public id.
    pub id: String,
    /// Event kind.
    pub event_kind: String,
    /// Severity.
    pub severity: String,
    /// Sanitized summary.
    pub summary: String,
    /// State.
    pub state: String,
    /// Attempts.
    pub attempts: i32,
    /// Last error class.
    pub last_error_class: Option<String>,
    /// Creation epoch ms.
    pub created_at_ms: i64,
    /// Sent epoch ms.
    pub sent_at_ms: Option<i64>,
    /// Delivery channel.
    pub channel: String,
    /// Aggregated occurrences.
    pub occurrences: i32,
}

/// Recent delivery rows for administrative visibility.
///
/// # Errors
/// Returns a database error.
pub async fn recent(pool: &PgPool, limit: i64) -> Result<Vec<NotificationRow>, sqlx::Error> {
    type Row = (
        Uuid,
        String,
        String,
        String,
        String,
        i32,
        Option<String>,
        i64,
        Option<i64>,
        String,
        i32,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT public_id, event_kind, severity, summary, state, attempts, \
                    last_error_class, (EXTRACT(EPOCH FROM created_at) * 1000)::bigint, \
                    (EXTRACT(EPOCH FROM sent_at) * 1000)::bigint, channel, occurrences \
               FROM notification_delivery ORDER BY id DESC LIMIT $1",
    )
    .bind(limit.clamp(1, 100))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| NotificationRow {
            id: PublicId::<kind::Operation>::from_uuid(row.0).to_hyphenated(),
            event_kind: row.1,
            severity: row.2,
            summary: row.3,
            state: row.4,
            attempts: row.5,
            last_error_class: row.6,
            created_at_ms: row.7,
            sent_at_ms: row.8,
            channel: row.9,
            occurrences: row.10,
        })
        .collect())
}

async fn post(client: &reqwest::Client, config: &TelegramConfig, text: &str) -> Result<(), String> {
    let url = format!(
        "{}/bot{}/sendMessage",
        config.api_base.trim_end_matches('/'),
        config.token
    );
    let response = client
        .post(url)
        .json(&serde_json::json!({"chat_id": config.chat_id, "text": text, "disable_web_page_preview": true}))
        .send()
        .await
        .map_err(|_| "transport".to_owned())?;
    let status = response.status();
    let mut body = Vec::new();
    let mut stream = response;
    while let Some(chunk) = stream.chunk().await.map_err(|_| "body".to_owned())? {
        if body.len() >= 64 * 1024 {
            break;
        }
        body.extend_from_slice(&chunk);
    }
    if status.is_success() {
        Ok(())
    } else if status.as_u16() == 429 {
        Err("rate_limited".to_owned())
    } else if status.is_server_error() {
        Err("server_error".to_owned())
    } else {
        Err("permanent_rejection".to_owned())
    }
}

/// Drain due notifications, returning the number delivered/attempted.
///
/// The queue is claimed with `FOR UPDATE SKIP LOCKED` and marked `sending` before
/// the external call. A crash leaves it recoverable by [`reset_sending`].
///
/// # Errors
/// Returns a database error; individual delivery failures are recorded per row.
pub async fn deliver_due(
    pool: &PgPool,
    config: &TelegramConfig,
    now: Timestamp,
) -> Result<u64, sqlx::Error> {
    let _ = pool;
    let sent_last_minute: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notification_delivery \
          WHERE channel = 'telegram' AND account_id IS NULL AND state = 'sent' \
            AND sent_at > now() - interval '1 minute'",
    )
    .fetch_one(pool)
    .await?;
    if sent_last_minute >= config.max_per_minute {
        return Ok(0);
    }
    let rows: Vec<(i64, String, String, String, i32)> = sqlx::query_as(
        "UPDATE notification_delivery SET state = 'sending' \
          WHERE id IN (SELECT id FROM notification_delivery \
                       WHERE channel = 'telegram' AND account_id IS NULL \
                         AND state = 'queued' \
                         AND next_attempt_at <= to_timestamp($1::bigint / 1000.0) \
                       ORDER BY id LIMIT 20 FOR UPDATE SKIP LOCKED) \
          RETURNING id, event_kind, severity, summary, occurrences",
    )
    .bind(i64::try_from(now.as_millis()).unwrap_or(i64::MAX))
    .fetch_all(pool)
    .await?;
    if rows.is_empty() {
        return Ok(0);
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|error| sqlx::Error::Protocol(error.to_string()))?;
    let mut delivered = 0_u64;
    let severity_rank = |value: &str| match value {
        "critical" => 3,
        "warning" => 2,
        _ => 1,
    };
    for (id, event_kind, severity, summary, occurrences) in &rows {
        let allowed_event = config
            .events
            .as_ref()
            .is_none_or(|events| events.iter().any(|event| event == event_kind));
        if !allowed_event || severity_rank(severity) < severity_rank(config.min_severity) {
            sqlx::query(
                "UPDATE notification_delivery SET state = 'suppressed', \
                        last_error_class = 'filtered' WHERE id = $1",
            )
            .bind(id)
            .execute(pool)
            .await?;
            continue;
        }
        let text = if *occurrences > 1 {
            format!("{summary} (x{occurrences})")
        } else {
            summary.clone()
        };
        let result = post(&client, config, &text).await;
        match result {
            Ok(()) => {
                sqlx::query(
                    "UPDATE notification_delivery SET state = 'sent', sent_at = now(), \
                            attempts = attempts + 1, last_error_class = NULL WHERE id = $1",
                )
                .bind(id)
                .execute(pool)
                .await?;
                delivered += 1;
            }
            Err(class) => {
                let transient = matches!(
                    class.as_str(),
                    "transport" | "body" | "rate_limited" | "server_error"
                );
                sqlx::query(
                    "UPDATE notification_delivery SET state = CASE \
                        WHEN $2 AND attempts + 1 < max_attempts THEN 'queued' ELSE 'failed' END, \
                     attempts = attempts + 1, last_error_class = $3, \
                     next_attempt_at = now() + make_interval(secs => LEAST(60, (attempts + 1) * (attempts + 1))) \
                     WHERE id = $1",
                )
                .bind(id)
                .bind(transient)
                .bind(class)
                .execute(pool)
                .await?;
            }
        }
    }
    Ok(delivered)
}

/// Reset rows left `sending` by a crash/restart.
///
/// # Errors
/// Returns a database error.
pub async fn reset_sending(pool: &PgPool) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE notification_delivery SET state = 'queued', last_error_class = 'interrupted' \
         WHERE state = 'sending'",
    )
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// One notification subscription.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subscription {
    /// `in_app`, `email` or `telegram`.
    pub channel: String,
    /// Minimum severity (`info`, `warning`, `critical`).
    pub minimum_severity: String,
    /// Whether the subscription is active.
    pub enabled: bool,
    /// Optional event allowlist; empty means every event.
    pub event_kinds: Vec<String>,
}

/// Subscription validation/storage failure.
#[derive(Debug)]
pub enum SubscriptionError {
    /// Invalid channel, severity or event kind.
    Invalid(String),
    /// Unknown account.
    NotFound,
    /// Database failure.
    Store(sqlx::Error),
}

impl core::fmt::Display for SubscriptionError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Invalid(detail) => write!(formatter, "invalid subscription: {detail}"),
            Self::NotFound => formatter.write_str("account not found"),
            Self::Store(error) => write!(formatter, "{error}"),
        }
    }
}

impl core::error::Error for SubscriptionError {}

impl From<sqlx::Error> for SubscriptionError {
    fn from(error: sqlx::Error) -> Self {
        Self::Store(error)
    }
}

/// Read an account's notification subscriptions.
///
/// # Errors
/// Returns a database error.
pub async fn subscriptions(pool: &PgPool, account: Uuid) -> Result<Vec<Subscription>, sqlx::Error> {
    type Row = (String, String, bool, Option<String>);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT s.channel, s.minimum_severity, s.enabled, \
                (SELECT string_agg(e.event_kind, ',' ORDER BY e.event_kind) \
                   FROM notification_subscription_event e \
                  WHERE e.account_id = s.account_id AND e.channel = s.channel) \
         FROM notification_subscription s JOIN account a ON a.id = s.account_id \
         WHERE a.public_id = $1 ORDER BY s.channel",
    )
    .bind(account)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(channel, minimum_severity, enabled, kinds)| Subscription {
            channel,
            minimum_severity,
            enabled,
            event_kinds: kinds.map_or_else(Vec::new, |value| {
                value.split(',').map(str::to_owned).collect()
            }),
        })
        .collect())
}

/// Replace an account's subscriptions atomically.
///
/// # Errors
/// Returns [`SubscriptionError::Invalid`] for an unknown channel/severity/event and
/// [`SubscriptionError`] for a missing account or database failure.
pub async fn set_subscriptions(
    pool: &PgPool,
    account: Uuid,
    subscriptions: &[Subscription],
) -> Result<(), SubscriptionError> {
    if subscriptions.len() > 3 {
        return Err(SubscriptionError::Invalid(
            "at most one subscription per channel is accepted".to_owned(),
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for subscription in subscriptions {
        if !matches!(
            subscription.channel.as_str(),
            "in_app" | "email" | "telegram"
        ) {
            return Err(SubscriptionError::Invalid(
                "channel must be in_app, email or telegram".to_owned(),
            ));
        }
        if !seen.insert(subscription.channel.clone()) {
            return Err(SubscriptionError::Invalid(
                "duplicate channel subscription".to_owned(),
            ));
        }
        if !matches!(
            subscription.minimum_severity.as_str(),
            "info" | "warning" | "critical"
        ) {
            return Err(SubscriptionError::Invalid(
                "minimumSeverity must be info, warning or critical".to_owned(),
            ));
        }
        if subscription.event_kinds.len() > 50 {
            return Err(SubscriptionError::Invalid(
                "at most 50 event kinds per subscription".to_owned(),
            ));
        }
        for kind in &subscription.event_kinds {
            if !EVENT_KINDS.contains(&kind.as_str()) {
                return Err(SubscriptionError::Invalid(format!(
                    "unknown event kind {kind:?}"
                )));
            }
        }
    }
    let mut tx = pool.begin().await?;
    let account_key: Option<(i64,)> = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
        .bind(account)
        .fetch_optional(&mut *tx)
        .await?;
    let Some((account_key,)) = account_key else {
        return Err(SubscriptionError::NotFound);
    };
    sqlx::query("DELETE FROM notification_subscription WHERE account_id = $1")
        .bind(account_key)
        .execute(&mut *tx)
        .await?;
    for subscription in subscriptions {
        sqlx::query(
            "INSERT INTO notification_subscription \
             (account_id, channel, minimum_severity, enabled) VALUES ($1, $2, $3, $4)",
        )
        .bind(account_key)
        .bind(&subscription.channel)
        .bind(&subscription.minimum_severity)
        .bind(subscription.enabled)
        .execute(&mut *tx)
        .await?;
        for kind in &subscription.event_kinds {
            sqlx::query(
                "INSERT INTO notification_subscription_event (account_id, channel, event_kind) \
                 VALUES ($1, $2, $3)",
            )
            .bind(account_key)
            .bind(&subscription.channel)
            .bind(kind)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// One in-app inbox notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxNotification {
    /// Public id.
    pub id: String,
    /// Event kind.
    pub event_kind: String,
    /// Severity.
    pub severity: String,
    /// Sanitized summary.
    pub summary: String,
    /// Aggregated occurrences.
    pub occurrences: i32,
    /// Created epoch milliseconds.
    pub created_at_ms: i64,
    /// Last occurrence epoch milliseconds.
    pub last_occurred_at_ms: Option<i64>,
    /// Read epoch milliseconds.
    pub read_at_ms: Option<i64>,
}

/// Read an account's in-app inbox.
///
/// # Errors
/// Returns a database error.
pub async fn inbox(
    pool: &PgPool,
    account: Uuid,
    limit: i32,
    unread_only: bool,
) -> Result<Vec<InboxNotification>, sqlx::Error> {
    type Row = (
        Uuid,
        String,
        String,
        String,
        i32,
        i64,
        Option<i64>,
        Option<i64>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT d.public_id, d.event_kind, d.severity, d.summary, d.occurrences, \
                (EXTRACT(EPOCH FROM d.created_at) * 1000)::bigint, \
                (EXTRACT(EPOCH FROM d.last_occurred_at) * 1000)::bigint, \
                (EXTRACT(EPOCH FROM d.read_at) * 1000)::bigint \
         FROM notification_delivery d JOIN account a ON a.id = d.account_id \
         WHERE a.public_id = $1 AND d.channel = 'in_app' \
           AND (NOT $2 OR d.read_at IS NULL) \
         ORDER BY d.id DESC LIMIT $3",
    )
    .bind(account)
    .bind(unread_only)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(public_id, event_kind, severity, summary, occurrences, created, last, read)| {
                InboxNotification {
                    id: PublicId::<kind::Operation>::from_uuid(public_id).to_hyphenated(),
                    event_kind,
                    severity,
                    summary,
                    occurrences,
                    created_at_ms: created,
                    last_occurred_at_ms: last,
                    read_at_ms: read,
                }
            },
        )
        .collect())
}

/// Mark one in-app notification read.
///
/// # Errors
/// Returns a database error; `false` means the notification is unknown or not the
/// caller's.
pub async fn mark_read(
    pool: &PgPool,
    account: Uuid,
    notification: Uuid,
    now: Timestamp,
) -> Result<bool, sqlx::Error> {
    let updated = sqlx::query(
        "UPDATE notification_delivery d SET read_at = to_timestamp($3::bigint / 1000.0) \
         FROM account a WHERE a.id = d.account_id AND a.public_id = $1 \
           AND d.public_id = $2 AND d.channel = 'in_app' AND d.read_at IS NULL",
    )
    .bind(account)
    .bind(notification)
    .bind(i64::try_from(now.as_millis()).unwrap_or(i64::MAX))
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() > 0)
}

/// Mark every in-app notification read.
///
/// # Errors
/// Returns a database error.
pub async fn mark_all_read(
    pool: &PgPool,
    account: Uuid,
    now: Timestamp,
) -> Result<u64, sqlx::Error> {
    let updated = sqlx::query(
        "UPDATE notification_delivery d SET read_at = to_timestamp($2::bigint / 1000.0) \
         FROM account a WHERE a.id = d.account_id AND a.public_id = $1 \
           AND d.channel = 'in_app' AND d.read_at IS NULL",
    )
    .bind(account)
    .bind(i64::try_from(now.as_millis()).unwrap_or(i64::MAX))
    .execute(pool)
    .await?;
    Ok(updated.rows_affected())
}

/// Deliver queued email notifications through the configured SMTP relay.
///
/// # Errors
/// Returns a database error for queue failures; individual delivery failures are
/// recorded per row.
pub async fn deliver_email_due(
    pool: &PgPool,
    smtp: &crate::config::SmtpSettings,
    now: Timestamp,
) -> Result<u64, sqlx::Error> {
    let sent_last_minute: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notification_delivery \
          WHERE channel = 'email' AND state = 'sent' AND sent_at > now() - interval '1 minute'",
    )
    .fetch_one(pool)
    .await?;
    if sent_last_minute >= 30 {
        return Ok(0);
    }
    let rows: Vec<(i64, String, String, String, String)> = sqlx::query_as(
        "UPDATE notification_delivery SET state = 'sending' \
          WHERE id IN (SELECT id FROM notification_delivery \
                       WHERE channel = 'email' AND state = 'queued' \
                         AND recipient IS NOT NULL \
                         AND next_attempt_at <= to_timestamp($1::bigint / 1000.0) \
                       ORDER BY id LIMIT 10 FOR UPDATE SKIP LOCKED) \
          RETURNING id, event_kind, severity, summary, recipient",
    )
    .bind(i64::try_from(now.as_millis()).unwrap_or(i64::MAX))
    .fetch_all(pool)
    .await?;
    let mut delivered = 0_u64;
    for (id, event_kind, severity, summary, recipient) in &rows {
        let subject = format!("Melodee {severity} notification: {event_kind}");
        match crate::mail::send_notification(smtp, recipient, &subject, summary).await {
            Ok(()) => {
                sqlx::query(
                    "UPDATE notification_delivery SET state = 'sent', sent_at = now(), \
                            attempts = attempts + 1, last_error_class = NULL WHERE id = $1",
                )
                .bind(id)
                .execute(pool)
                .await?;
                delivered = delivered.saturating_add(1);
            }
            Err(error) => {
                let class = error.reason_code();
                let transient = !matches!(error, crate::mail::MailError::Config(_));
                sqlx::query(
                    "UPDATE notification_delivery SET state = CASE \
                        WHEN $2 AND attempts + 1 < max_attempts THEN 'queued' ELSE 'failed' END, \
                     attempts = attempts + 1, last_error_class = $3, \
                     next_attempt_at = now() + make_interval(secs => LEAST(60, \
                        (attempts + 1) * (attempts + 1))) \
                     WHERE id = $1",
                )
                .bind(id)
                .bind(transient)
                .bind(class)
                .execute(pool)
                .await?;
            }
        }
    }
    Ok(delivered)
}
