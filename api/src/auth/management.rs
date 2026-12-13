//! Account session/device management and compact auth events (S3-01).
//!
//! Listing and revocation are account-scoped: a session public id from another
//! account is indistinguishable from an unknown id. Revocation advances the
//! family state, so every token in that family stops authenticating immediately.
//! Events contain metadata only.

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sqlx::types::Uuid;
use sqlx::{PgPool, Postgres, Transaction};

use super::session::{AccountId, FamilyId, SessionId};
use crate::store::StoreError;

/// One active session/device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionInfo {
    /// Session public id.
    pub public_id: PublicId<kind::Session>,
    /// Family public id.
    pub family_public: PublicId<kind::Session>,
    /// Method.
    pub method: String,
    /// Issued epoch milliseconds.
    pub issued_at_ms: i64,
    /// Rotation deadline epoch milliseconds.
    pub rotate_at_ms: i64,
    /// Absolute expiry epoch milliseconds.
    pub absolute_expiry_ms: i64,
    /// Whether the current access token in the family is still inside its
    /// rotation window. A family remains refreshable after this is false.
    pub access_valid: bool,
    /// Whether this is the caller's session.
    pub current: bool,
}

/// Cleanup counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CleanupReport {
    /// Session rows deleted.
    pub sessions: u64,
    /// Link rows deleted.
    pub links: u64,
    /// Budget rows deleted.
    pub budgets: u64,
}

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
}

/// Record a compact auth security event.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn record_event(
    pool: &PgPool,
    account: Option<AccountId>,
    actor: &str,
    kind: &str,
    target: Option<&str>,
    outcome: &str,
    reason_code: Option<&str>,
) -> Result<(), StoreError> {
    let account_key: Option<i64> = match account {
        Some(account) => {
            let row: Option<(i64,)> = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
                .bind(account.public_id().as_uuid())
                .fetch_optional(pool)
                .await?;
            row.map(|(id,)| id)
        }
        None => None,
    };
    sqlx::query(
        "INSERT INTO auth_event (account_id, actor, kind, target, outcome, reason_code) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(account_key)
    .bind(actor)
    .bind(kind)
    .bind(target)
    .bind(outcome)
    .bind(reason_code)
    .execute(pool)
    .await?;
    // Security-relevant credential/session/identity changes reach the
    // administrators' in-app inbox. Delivery is best-effort and never fails the
    // audit write; no secret or contact address is copied into the summary.
    if let Some((event_kind, severity)) = crate::notify::security_event_for(kind, outcome) {
        let summary = format!("Security event {kind} ({outcome})");
        let dedupe = format!("security:{kind}:{outcome}:{actor}");
        let _ = crate::notify::emit_security(pool, event_kind, severity, &summary, &dedupe).await;
    }
    Ok(())
}

/// List active sessions for the account.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list_sessions(
    pool: &PgPool,
    account: AccountId,
    current: Option<SessionId>,
    now: Timestamp,
) -> Result<Vec<SessionInfo>, StoreError> {
    // Inventory is by session family, not by access-token validity: a family
    // remains a live, refreshable sign-in after its access token passes
    // `rotate_at`, so it must stay listed and individually revocable until its
    // absolute expiry or revocation.
    let rows: Vec<(Uuid, Uuid, String, i64, i64, i64, bool)> = sqlx::query_as(
        "SELECT latest.public_id, latest.family_public, latest.method, latest.issued_at_ms, \
                latest.rotate_at_ms, latest.absolute_expiry_ms, latest.access_valid \
         FROM ( \
             SELECT DISTINCT ON (f.id) s.public_id, f.public_id AS family_public, s.method, \
                    (EXTRACT(EPOCH FROM s.issued_at) * 1000)::bigint AS issued_at_ms, \
                    (EXTRACT(EPOCH FROM s.rotate_at) * 1000)::bigint AS rotate_at_ms, \
                    (EXTRACT(EPOCH FROM f.absolute_expiry) * 1000)::bigint \
                        AS absolute_expiry_ms, \
                    s.rotate_at > to_timestamp($2::bigint / 1000.0) AS access_valid \
             FROM auth_session s JOIN auth_session_family f ON f.id = s.family_id \
             JOIN account a ON a.id = s.account_id \
             WHERE a.public_id = $1 AND f.revoked_at IS NULL \
               AND f.absolute_expiry > to_timestamp($2::bigint / 1000.0) \
             ORDER BY f.id, s.generation DESC \
         ) latest \
         ORDER BY latest.issued_at_ms DESC, latest.public_id DESC",
    )
    .bind(account.public_id().as_uuid())
    .bind(millis(now))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(public_id, family, method, issued, rotate, absolute, access_valid)| SessionInfo {
                public_id: PublicId::from_uuid(public_id),
                family_public: PublicId::from_uuid(family),
                method,
                issued_at_ms: issued,
                rotate_at_ms: rotate,
                absolute_expiry_ms: absolute,
                access_valid,
                current: current.is_some_and(|id| id.public_id().as_uuid() == public_id),
            },
        )
        .collect())
}

/// Revoke one session family owned by the account.
///
/// Returns `false` when the session is not owned by the account (or unknown).
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn revoke_session(
    pool: &PgPool,
    account: AccountId,
    session: PublicId<kind::Session>,
    now: Timestamp,
) -> Result<bool, StoreError> {
    let mut tx = pool.begin().await?;
    let family: Option<(Uuid,)> = sqlx::query_as(
        "SELECT f.public_id FROM auth_session s \
         JOIN auth_session_family f ON f.id = s.family_id \
         JOIN account a ON a.id = s.account_id \
         WHERE s.public_id = $1 AND a.public_id = $2",
    )
    .bind(session.as_uuid())
    .bind(account.public_id().as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((family,)) = family else {
        return Ok(false);
    };
    revoke_family_tx(&mut tx, family, now).await?;
    tx.commit().await?;
    record_event(
        pool,
        Some(account),
        &account.public_id().to_hyphenated(),
        "auth.session.revoke",
        Some(&session.to_hyphenated()),
        "success",
        None,
    )
    .await?;
    Ok(true)
}

/// Revoke every session family except the caller's current family.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn revoke_others(
    pool: &PgPool,
    account: AccountId,
    current_family: FamilyId,
    now: Timestamp,
) -> Result<u64, StoreError> {
    let rows: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT f.public_id FROM auth_session_family f JOIN account a ON a.id = f.account_id \
         WHERE a.public_id = $1 AND f.public_id <> $2 AND f.revoked_at IS NULL",
    )
    .bind(account.public_id().as_uuid())
    .bind(current_family.public_id().as_uuid())
    .fetch_all(pool)
    .await?;
    let mut tx = pool.begin().await?;
    for (family,) in &rows {
        revoke_family_tx(&mut tx, *family, now).await?;
    }
    tx.commit().await?;
    record_event(
        pool,
        Some(account),
        &account.public_id().to_hyphenated(),
        "auth.session.revoke_others",
        None,
        "success",
        Some(&format!("families={}", rows.len())),
    )
    .await?;
    Ok(u64::try_from(rows.len()).unwrap_or(u64::MAX))
}

/// Revoke every session family for an account (recovery/security action).
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn revoke_all(
    pool: &PgPool,
    account: AccountId,
    now: Timestamp,
) -> Result<u64, StoreError> {
    let mut tx = pool.begin().await?;
    let count = revoke_all_in_tx(&mut tx, account, now).await?;
    tx.commit().await?;
    record_event(
        pool,
        Some(account),
        &account.public_id().to_hyphenated(),
        "auth.recovery",
        None,
        "success",
        Some(&format!("families={count}")),
    )
    .await?;
    Ok(count)
}

/// Revoke every session family for an account inside an existing transaction.
///
/// Used by recovery so that account-status validation, one-time credential
/// consumption, prior-session revocation and the replacement grant commit or
/// roll back as one unit.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn revoke_all_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    account: AccountId,
    now: Timestamp,
) -> Result<u64, StoreError> {
    let rows: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT f.public_id FROM auth_session_family f JOIN account a ON a.id = f.account_id \
         WHERE a.public_id = $1 AND f.revoked_at IS NULL",
    )
    .bind(account.public_id().as_uuid())
    .fetch_all(&mut **tx)
    .await?;
    for (family,) in &rows {
        revoke_family_tx(tx, *family, now).await?;
    }
    Ok(u64::try_from(rows.len()).unwrap_or(u64::MAX))
}

async fn revoke_family_tx(
    tx: &mut Transaction<'_, Postgres>,
    family: Uuid,
    now: Timestamp,
) -> Result<(), StoreError> {
    let at = millis(now);
    sqlx::query(
        "UPDATE auth_session_family SET revoked_at = COALESCE(revoked_at, to_timestamp($2::bigint / 1000.0)) \
         WHERE public_id = $1",
    )
    .bind(family)
    .bind(at)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "UPDATE auth_session s SET state = 'revoked', \
                state_changed_at = to_timestamp($2::bigint / 1000.0) \
         FROM auth_session_family f \
         WHERE f.id = s.family_id AND f.public_id = $1 AND s.state <> 'revoked'",
    )
    .bind(family)
    .bind(at)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Delete expired/old session, link and budget rows.
///
/// Retention is deliberately conservative (24 hours after expiry) and deletion is
/// set-based; no authentication decision depends on a row being present.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn cleanup(pool: &PgPool, now: Timestamp) -> Result<CleanupReport, StoreError> {
    let at = millis(now);
    let sessions = sqlx::query(
        "DELETE FROM auth_session s USING auth_session_family f \
         WHERE f.id = s.family_id AND f.absolute_expiry < to_timestamp($1::bigint / 1000.0) - interval '24 hours'",
    )
    .bind(at)
    .execute(pool)
    .await?
    .rows_affected();
    let families = sqlx::query(
        "DELETE FROM auth_session_family f \
         WHERE f.absolute_expiry < to_timestamp($1::bigint / 1000.0) - interval '24 hours' \
           AND NOT EXISTS (SELECT 1 FROM auth_session s WHERE s.family_id = f.id)",
    )
    .bind(at)
    .execute(pool)
    .await?
    .rows_affected();
    let links = sqlx::query(
        "DELETE FROM auth_magic_link WHERE expires_at < to_timestamp($1::bigint / 1000.0) - interval '24 hours'",
    )
    .bind(at)
    .execute(pool)
    .await?
    .rows_affected();
    let budgets = sqlx::query(
        "DELETE FROM auth_request_budget WHERE window_start < to_timestamp($1::bigint / 1000.0) - interval '2 days'",
    )
    .bind(at)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(CleanupReport {
        sessions: sessions.saturating_add(families),
        links,
        budgets,
    })
}
