//! Persistent provider fetch circuit state (S2-03).
//!
//! A host opens after five consecutive failed fetches and remains open for five
//! minutes; a success closes/resets the circuit.

use melodee_domain::reporting::Timestamp;
use sqlx::PgPool;

use crate::store::StoreError;

/// Failure threshold before the circuit opens.
pub const FAILURE_THRESHOLD: i32 = 5;
/// Cooldown duration.
pub const COOLDOWN_MS: u64 = 5 * 60 * 1_000;

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
}

/// Whether a provider host may be attempted now.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn allow(pool: &PgPool, host: &str, now: Timestamp) -> Result<bool, StoreError> {
    let row: Option<(bool,)> = sqlx::query_as(
        "SELECT opened_until IS NULL OR opened_until <= to_timestamp($2::bigint / 1000.0) \
         FROM provider_circuit WHERE host = $1",
    )
    .bind(host)
    .bind(millis(now))
    .fetch_optional(pool)
    .await?;
    Ok(row.is_none_or(|(allowed,)| allowed))
}

/// Record a failed fetch, opening the circuit at the threshold.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn record_failure(pool: &PgPool, host: &str, now: Timestamp) -> Result<(), StoreError> {
    let opened_until = Timestamp::from_millis(now.as_millis().saturating_add(COOLDOWN_MS));
    sqlx::query(
        "INSERT INTO provider_circuit \
         (host, consecutive_failures, opened_until, updated_at) \
         VALUES ($1, 1, NULL, to_timestamp($2::bigint / 1000.0)) \
         ON CONFLICT (host) DO UPDATE SET \
           consecutive_failures = provider_circuit.consecutive_failures + 1, \
           opened_until = CASE \
             WHEN provider_circuit.consecutive_failures + 1 >= $3 \
               THEN to_timestamp($4::bigint / 1000.0) \
             ELSE provider_circuit.opened_until END, \
           updated_at = to_timestamp($2::bigint / 1000.0)",
    )
    .bind(host)
    .bind(millis(now))
    .bind(FAILURE_THRESHOLD)
    .bind(millis(opened_until))
    .execute(pool)
    .await?;
    Ok(())
}

/// Reset a host circuit after a successful fetch.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn record_success(pool: &PgPool, host: &str) -> Result<(), StoreError> {
    sqlx::query("DELETE FROM provider_circuit WHERE host = $1")
        .bind(host)
        .execute(pool)
        .await?;
    Ok(())
}

/// Circuit state row.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CircuitInfo {
    /// Provider host.
    pub host: String,
    /// Consecutive failures.
    pub consecutive_failures: i32,
    /// Open-until epoch milliseconds, when open.
    pub opened_until_ms: Option<i64>,
}

/// List all circuit rows.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list(pool: &PgPool) -> Result<Vec<CircuitInfo>, StoreError> {
    let rows: Vec<(String, i32, Option<i64>)> = sqlx::query_as(
        "SELECT host, consecutive_failures, \
                (EXTRACT(EPOCH FROM opened_until) * 1000)::bigint \
         FROM provider_circuit ORDER BY host",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(host, consecutive_failures, opened_until_ms)| CircuitInfo {
                host,
                consecutive_failures,
                opened_until_ms,
            },
        )
        .collect())
}

/// Reset one host circuit.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn reset(pool: &PgPool, host: &str) -> Result<bool, StoreError> {
    let deleted = sqlx::query("DELETE FROM provider_circuit WHERE host = $1")
        .bind(host)
        .execute(pool)
        .await?
        .rows_affected();
    Ok(deleted == 1)
}
