//! Bounded, redacted authentication-mail delivery health (SEC-28).
//!
//! The public sign-in and recovery endpoints never reveal whether a recipient
//! exists or whether delivery succeeded. Authorized operators instead read one
//! durable state row that records only:
//!
//! * the timestamp of the last successful authentication-mail delivery,
//! * the timestamp, stable reason code and purpose of the last failure,
//! * a derived degraded/stale state.
//!
//! No recipient address, one-time token, link URL or relay credential is stored
//! or returned. A single upserted row keeps storage bounded; there is no
//! per-message event history.

use melodee_domain::reporting::Timestamp;
use sqlx::PgPool;

use crate::store::StoreError;

/// A delivery failure older than this is reported as stale, so an operator knows
/// the recorded failure may no longer describe the current relay.
pub const STALE_AFTER_MS: u64 = 60 * 60 * 1_000;

/// Maximum retained reason-code length.
const MAX_REASON_CHARS: usize = 80;
/// Maximum retained delivery-purpose length.
const MAX_OPERATION_CHARS: usize = 40;

type StateRow = (Option<i64>, Option<i64>, Option<String>, Option<String>);

/// Operator-facing delivery health. Every field is non-secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailDeliveryHealth {
    /// Whether authentication mail delivery is configured in this process.
    pub configured: bool,
    /// `unconfigured`, `unknown`, `healthy` or `degraded`.
    pub state: &'static str,
    /// A failure is newer than the last success.
    pub degraded: bool,
    /// The degraded record is older than [`STALE_AFTER_MS`].
    pub stale: bool,
    /// Staleness threshold in milliseconds.
    pub stale_after_ms: u64,
    /// Last successful delivery, epoch milliseconds.
    pub last_success_at_ms: Option<i64>,
    /// Last failed delivery, epoch milliseconds.
    pub last_failure_at_ms: Option<i64>,
    /// Stable non-secret failure reason code.
    pub last_failure_reason: Option<String>,
    /// Delivery purpose that failed (`sign_in`, `recovery`, `verify_contact`).
    pub last_failure_operation: Option<String>,
}

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
}

/// Reduce a stored/derived token to a safe bounded code.
fn bounded_code(value: &str, fallback: &'static str, max_chars: usize) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > max_chars
        || !trimmed
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || "._-".contains(ch))
    {
        return fallback.to_owned();
    }
    trimmed.to_owned()
}

/// Record a successful authentication-mail delivery.
///
/// A success becomes the newest delivery timestamp, which clears the degraded
/// comparison while keeping the last failure for operator context.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn record_success(pool: &PgPool, now: Timestamp) -> Result<(), StoreError> {
    let at = millis(now);
    sqlx::query(
        "INSERT INTO auth_mail_delivery_state (singleton, last_success_at, updated_at) \
         VALUES (TRUE, to_timestamp($1::bigint / 1000.0), to_timestamp($1::bigint / 1000.0)) \
         ON CONFLICT (singleton) DO UPDATE SET \
           last_success_at = EXCLUDED.last_success_at, updated_at = EXCLUDED.updated_at",
    )
    .bind(at)
    .execute(pool)
    .await?;
    Ok(())
}

/// Record a failed authentication-mail delivery.
///
/// Only a stable reason code and the delivery purpose are stored; caller-supplied
/// error detail must already be classified and must never contain an address,
/// token or URL.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn record_failure(
    pool: &PgPool,
    reason: &str,
    operation: &str,
    now: Timestamp,
) -> Result<(), StoreError> {
    let at = millis(now);
    let reason = bounded_code(reason, "mail.failed", MAX_REASON_CHARS);
    let operation = bounded_code(operation, "delivery", MAX_OPERATION_CHARS);
    sqlx::query(
        "INSERT INTO auth_mail_delivery_state \
         (singleton, last_failure_at, last_failure_reason, last_failure_operation, updated_at) \
         VALUES (TRUE, to_timestamp($1::bigint / 1000.0), $2, $3, \
                 to_timestamp($1::bigint / 1000.0)) \
         ON CONFLICT (singleton) DO UPDATE SET \
           last_failure_at = EXCLUDED.last_failure_at, \
           last_failure_reason = EXCLUDED.last_failure_reason, \
           last_failure_operation = EXCLUDED.last_failure_operation, \
           updated_at = EXCLUDED.updated_at",
    )
    .bind(at)
    .bind(reason)
    .bind(operation)
    .execute(pool)
    .await?;
    Ok(())
}

/// Read the bounded delivery health.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn health(
    pool: &PgPool,
    configured: bool,
    now: Timestamp,
) -> Result<MailDeliveryHealth, StoreError> {
    let row: Option<StateRow> = sqlx::query_as(
        "SELECT (EXTRACT(EPOCH FROM last_success_at) * 1000)::bigint, \
                (EXTRACT(EPOCH FROM last_failure_at) * 1000)::bigint, \
                last_failure_reason, last_failure_operation \
         FROM auth_mail_delivery_state WHERE singleton",
    )
    .fetch_optional(pool)
    .await?;
    let (last_success_at_ms, last_failure_at_ms, last_failure_reason, last_failure_operation) =
        row.unwrap_or_default();
    let degraded = match (last_success_at_ms, last_failure_at_ms) {
        (Some(success), Some(failure)) => failure > success,
        (None, Some(_)) => true,
        _ => false,
    };
    let failure_age = last_failure_at_ms.map_or(0, |failure| millis(now).saturating_sub(failure));
    let is_stale = degraded && failure_age > i64::try_from(STALE_AFTER_MS).unwrap_or(i64::MAX);
    let state = if !configured {
        "unconfigured"
    } else if degraded {
        "degraded"
    } else if last_success_at_ms.is_some() {
        "healthy"
    } else {
        "unknown"
    };
    Ok(MailDeliveryHealth {
        configured,
        state,
        degraded,
        stale: is_stale,
        stale_after_ms: STALE_AFTER_MS,
        last_success_at_ms,
        last_failure_at_ms,
        last_failure_reason: last_failure_reason
            .map(|value| bounded_code(&value, "mail.failed", MAX_REASON_CHARS)),
        last_failure_operation,
    })
}
