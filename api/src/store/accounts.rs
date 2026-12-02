//! Administrative account lifecycle queries (A4).
//!
//! Account administration is deliberately narrow: list, inspect, enable/disable
//! and grant/revoke the six capabilities the rest of the administrative surface
//! already understands. Credentials are never readable: the row reports counts
//! and sign-in path availability, not secrets, protected paths or token digests.

use melodee_domain::public_id::{PublicId, kind};
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;

/// One account summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountSummary {
    /// Public id.
    pub public_id: PublicId<kind::Account>,
    /// Display name.
    pub display_name: String,
    /// `active` or `disabled`.
    pub status: String,
    /// Creation epoch milliseconds.
    pub created_at_ms: i64,
    /// Unexpired, unrevoked session families.
    pub active_sessions: i64,
    /// Verified contact addresses.
    pub verified_contacts: i64,
    /// Active passkeys.
    pub passkeys: i64,
    /// Active capabilities, sorted.
    pub capabilities: Vec<String>,
}

type RawAccount = (
    Uuid,
    String,
    String,
    i64,
    i64,
    i64,
    i64,
    Option<Vec<String>>,
);

fn summarize(row: RawAccount) -> AccountSummary {
    let (
        public_id,
        display_name,
        status,
        created_at_ms,
        active_sessions,
        verified_contacts,
        passkeys,
        capabilities,
    ) = row;
    AccountSummary {
        public_id: PublicId::from_uuid(public_id),
        display_name,
        status,
        created_at_ms,
        active_sessions,
        verified_contacts,
        passkeys,
        capabilities: capabilities.unwrap_or_default(),
    }
}

/// List accounts with an optional substring filter and keyset pagination.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list(
    pool: &PgPool,
    query: Option<&str>,
    limit: u32,
    after: Option<PublicId<kind::Account>>,
) -> Result<Vec<AccountSummary>, StoreError> {
    let query = query.map(str::trim).filter(|value| !value.is_empty());
    let after = after.map(PublicId::as_uuid);
    let rows: Vec<RawAccount> = sqlx::query_as(
        "SELECT a.public_id, a.display_name, a.status, \
                (EXTRACT(EPOCH FROM a.created_at) * 1000)::bigint, \
                (SELECT count(*) FROM auth_session_family f WHERE f.account_id = a.id \
                   AND f.revoked_at IS NULL AND f.absolute_expiry > now())::bigint, \
                (SELECT count(*) FROM auth_contact c WHERE c.account_id = a.id \
                   AND c.verified_at IS NOT NULL)::bigint, \
                (SELECT count(*) FROM auth_passkey_credential p WHERE p.account_id = a.id \
                   AND p.revoked_at IS NULL)::bigint, \
                (SELECT array_agg(cap.capability ORDER BY cap.capability) \
                   FROM account_capability cap \
                   WHERE cap.account_id = a.id AND cap.revoked_at IS NULL) \
         FROM account a \
         WHERE ($1::text IS NULL OR a.display_name ILIKE '%' || $1 || '%') \
           AND ($2::uuid IS NULL OR a.id > (SELECT id FROM account WHERE public_id = $2)) \
         ORDER BY a.id LIMIT $3",
    )
    .bind(query)
    .bind(after)
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(summarize).collect())
}

/// Fetch one account summary.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn detail(
    pool: &PgPool,
    account: PublicId<kind::Account>,
) -> Result<Option<AccountSummary>, StoreError> {
    let rows: Vec<RawAccount> = sqlx::query_as(
        "SELECT a.public_id, a.display_name, a.status, \
                (EXTRACT(EPOCH FROM a.created_at) * 1000)::bigint, \
                (SELECT count(*) FROM auth_session_family f WHERE f.account_id = a.id \
                   AND f.revoked_at IS NULL AND f.absolute_expiry > now())::bigint, \
                (SELECT count(*) FROM auth_contact c WHERE c.account_id = a.id \
                   AND c.verified_at IS NOT NULL)::bigint, \
                (SELECT count(*) FROM auth_passkey_credential p WHERE p.account_id = a.id \
                   AND p.revoked_at IS NULL)::bigint, \
                (SELECT array_agg(cap.capability ORDER BY cap.capability) \
                   FROM account_capability cap \
                   WHERE cap.account_id = a.id AND cap.revoked_at IS NULL) \
         FROM account a WHERE a.public_id = $1",
    )
    .bind(account.as_uuid())
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(summarize).next())
}

/// Set an account's status.
///
/// # Errors
/// Returns [`StoreError`] for an unknown account, invalid status or database
/// failure.
pub async fn set_status(
    pool: &PgPool,
    account: PublicId<kind::Account>,
    status: &str,
    actor: &str,
) -> Result<(), StoreError> {
    if !matches!(status, "active" | "disabled") {
        return Err(StoreError::InvalidInput(
            "status must be active or disabled".to_owned(),
        ));
    }
    let mut tx = pool.begin().await?;
    // Serialize account-administration changes so concurrent revocations or
    // disablements cannot each observe another administrator and together commit
    // a state with none usable.
    if std::env::var("MELODEE_DEBUG_ADMIN").is_ok() {
        let pid: (i32,) = sqlx::query_as("SELECT pg_backend_pid()")
            .fetch_one(&mut *tx)
            .await?;
        eprintln!(
            "set_status LOCK require target={} pid={}",
            account.to_hyphenated(),
            pid.0
        );
    }
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(ADMINISTRATION_LOCK)
        .execute(&mut *tx)
        .await?;
    if std::env::var("MELODEE_DEBUG_ADMIN").is_ok() {
        eprintln!(
            "set_status LOCK acquired target={} status={}",
            account.to_hyphenated(),
            status
        );
    }
    if status == "disabled" {
        // Disabling an administrator is only safe when another usable
        // administrator remains. Non-administrator accounts are unaffected.
        let holds_admin: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM account_capability c JOIN account a ON a.id = c.account_id \
             WHERE a.public_id = $1 AND c.capability = 'admin_accounts' \
               AND c.revoked_at IS NULL",
        )
        .bind(account.as_uuid())
        .fetch_optional(&mut *tx)
        .await?;
        if holds_admin.is_some() {
            let others: (i64,) = sqlx::query_as(
                "SELECT count(DISTINCT c.account_id)::bigint FROM account_capability c \
                 JOIN account a ON a.id = c.account_id \
                 WHERE c.capability = 'admin_accounts' AND c.revoked_at IS NULL \
                   AND a.status = 'active' AND a.public_id <> $1",
            )
            .bind(account.as_uuid())
            .fetch_one(&mut *tx)
            .await?;
            if others.0 == 0 {
                return Err(StoreError::LastAdministrator);
            }
        }
    }
    let updated =
        sqlx::query("UPDATE account SET status = $2, updated_at = now() WHERE public_id = $1")
            .bind(account.as_uuid())
            .bind(status)
            .execute(&mut *tx)
            .await?;
    if updated.rows_affected() == 0 {
        return Err(StoreError::NotFound);
    }
    sqlx::query(
        "INSERT INTO operations_audit (actor, action, target, detail) \
         VALUES ($1, 'account.status', $2, $3)",
    )
    .bind(actor)
    .bind(account.to_hyphenated())
    .bind(format!("status={status}"))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Advisory-lock key serializing account administration changes.
pub(crate) const ADMINISTRATION_LOCK: i64 = 0x006D_656C_6F64_6565;

/// Count accounts that hold an active administrative capability.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn count_with_capability(pool: &PgPool, capability: &str) -> Result<i64, StoreError> {
    let count: (i64,) = sqlx::query_as(
        "SELECT count(DISTINCT c.account_id)::bigint FROM account_capability c \
         JOIN account a ON a.id = c.account_id \
         WHERE c.capability = $1 AND c.revoked_at IS NULL AND a.status = 'active'",
    )
    .bind(capability)
    .fetch_one(pool)
    .await?;
    Ok(count.0)
}

/// Require an existing active account.
///
/// # Errors
/// Returns [`StoreError::NotFound`] when the account is absent or disabled.
pub async fn require_active(
    pool: &PgPool,
    account: PublicId<kind::Account>,
) -> Result<(), StoreError> {
    let row: Option<(String,)> = sqlx::query_as("SELECT status FROM account WHERE public_id = $1")
        .bind(account.as_uuid())
        .fetch_optional(pool)
        .await?;
    match row.as_ref().map(|(status,)| status.as_str()) {
        Some("active") => Ok(()),
        _ => Err(StoreError::NotFound),
    }
}
