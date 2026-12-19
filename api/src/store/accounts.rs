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
    /// Current custom avatar revision, if one has been uploaded.
    pub avatar_revision: Option<i32>,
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
    Option<i32>,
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
        avatar_revision,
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
        avatar_revision,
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
                   AND c.verified_at IS NOT NULL AND c.retired_at IS NULL)::bigint, \
                (SELECT count(*) FROM auth_passkey_credential p WHERE p.account_id = a.id \
                   AND p.revoked_at IS NULL)::bigint, \
                (SELECT array_agg(cap.capability ORDER BY cap.capability) \
                   FROM account_capability cap \
                   WHERE cap.account_id = a.id AND cap.revoked_at IS NULL), \
                (SELECT av.revision FROM artwork av \
                   WHERE av.owner_kind = 'account' AND av.owner_public_id = a.public_id \
                     AND av.retired_at IS NULL LIMIT 1) \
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
                   AND c.verified_at IS NOT NULL AND c.retired_at IS NULL)::bigint, \
                (SELECT count(*) FROM auth_passkey_credential p WHERE p.account_id = a.id \
                   AND p.revoked_at IS NULL)::bigint, \
                (SELECT array_agg(cap.capability ORDER BY cap.capability) \
                   FROM account_capability cap \
                   WHERE cap.account_id = a.id AND cap.revoked_at IS NULL), \
                (SELECT av.revision FROM artwork av \
                   WHERE av.owner_kind = 'account' AND av.owner_public_id = a.public_id \
                     AND av.retired_at IS NULL LIMIT 1) \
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
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(ADMINISTRATION_LOCK)
        .execute(&mut *tx)
        .await?;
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
    // Consent/status changes share the privacy-epoch lock order: epoch row lock
    // first, then the affected account row, then increment the epoch.
    sqlx::query("SELECT revision FROM playlist_privacy_epoch WHERE id = 1 FOR UPDATE")
        .execute(&mut *tx)
        .await?;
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
        "UPDATE playlist_privacy_epoch SET revision = revision + 1, updated_at = now() WHERE id = 1",
    )
    .execute(&mut *tx)
    .await?;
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

/// Update an account's display name.
///
/// The normalized duplicate rule matches account provisioning: an active
/// account's display name stays unique, while the account itself may be
/// re-saved without colliding with its own row.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for an invalid name,
/// [`StoreError::AccountExists`] for an active duplicate and
/// [`StoreError::NotFound`] for an unknown account.
pub async fn update_display_name(
    pool: &PgPool,
    account: PublicId<kind::Account>,
    display_name: &str,
    actor: &str,
) -> Result<(), StoreError> {
    let display_name = super::invitations::validate_display_name(display_name)?;
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(ADMINISTRATION_LOCK)
        .execute(&mut *tx)
        .await?;
    update_display_name_locked(&mut tx, account, &display_name, actor).await?;
    tx.commit().await?;
    Ok(())
}

/// Update an already-validated display name inside an open transaction.
///
/// The caller holds [`ADMINISTRATION_LOCK`], so the normalized active-account
/// duplicate rule and the audit row stay atomic with any larger profile update.
pub(crate) async fn update_display_name_locked(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    account: PublicId<kind::Account>,
    display_name: &str,
    actor: &str,
) -> Result<(), StoreError> {
    let duplicate: Option<(i64,)> = sqlx::query_as(
        "SELECT id FROM account WHERE lower(btrim(display_name)) = lower(btrim($1)) \
           AND status = 'active' AND public_id <> $2 LIMIT 1",
    )
    .bind(display_name)
    .bind(account.as_uuid())
    .fetch_optional(&mut **tx)
    .await?;
    if duplicate.is_some() {
        return Err(StoreError::AccountExists {
            display_name: display_name.to_owned(),
        });
    }
    let updated = sqlx::query(
        "UPDATE account SET display_name = $2, updated_at = now() WHERE public_id = $1",
    )
    .bind(account.as_uuid())
    .bind(display_name)
    .execute(&mut **tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(StoreError::NotFound);
    }
    sqlx::query(
        "INSERT INTO operations_audit (actor, action, target, detail) \
         VALUES ($1, 'account.display_name', $2, $3)",
    )
    .bind(actor)
    .bind(account.to_hyphenated())
    .bind(format!("displayName={display_name}"))
    .execute(&mut **tx)
    .await?;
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
