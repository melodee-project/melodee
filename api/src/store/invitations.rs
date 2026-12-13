//! Supported account provisioning through one-time invitations (PROD-01).
//!
//! An administrator creates the account, its initial capability grants and a
//! single high-entropy enrollment token in one transaction. Only the SHA-256
//! digest of the token is stored; the raw token is returned once, delivered out
//! of band by the administrator and consumed exactly once. The account therefore
//! never starts with a shared or transport-visible password.
//!
//! Lifecycle states are derived from timestamps, so a duplicate, expired,
//! consumed or cancelled invitation is always the same consistent account row:
//!
//! * pending  — no terminal timestamp and not yet expired;
//! * expired  — pending but past `expires_at`;
//! * consumed — `consumed_at IS NOT NULL`;
//! * cancelled — `cancelled_at IS NOT NULL`.
//!
//! Cancelling an invitation disables the never-onboarded account so an abandoned
//! provisioning attempt cannot be signed into. Listing never returns the token or
//! its digest.

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use melodee_domain::text::search_key;
use sqlx::types::Uuid;
use sqlx::{PgPool, Postgres, Transaction};

use super::StoreError;

/// Administrative capabilities understood by this API.
pub const CAPABILITIES: [&str; 6] = [
    "admin_jobs",
    "admin_catalog",
    "admin_storage",
    "admin_providers",
    "admin_reports",
    "admin_accounts",
];

/// How long a provisioning invitation is valid.
pub const INVITATION_TTL_MS: u64 = 7 * 24 * 60 * 60 * 1_000;

/// One invitation projection (never includes the token or its digest).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvitationRow {
    /// Invitation public id (used by the administrator to cancel it).
    pub public_id: PublicId<kind::Account>,
    /// Provisioned account public id.
    pub account_id: PublicId<kind::Account>,
    /// Display name of the provisioned account.
    pub display_name: String,
    /// Account status.
    pub account_status: String,
    /// Initial capability grants.
    pub capabilities: Vec<String>,
    /// Administrator actor.
    pub invited_by: String,
    /// Creation epoch milliseconds.
    pub created_at_ms: i64,
    /// Expiry epoch milliseconds.
    pub expires_at_ms: i64,
    /// `pending`, `expired`, `consumed` or `cancelled`.
    pub status: &'static str,
    /// Whether the provisioned account has a verified sign-in method.
    pub sign_in_ready: bool,
}

type RawInvitation = (
    Uuid,
    Uuid,
    String,
    String,
    Option<Vec<String>>,
    String,
    i64,
    i64,
    Option<i64>,
    Option<i64>,
    bool,
);

fn invitation_status(
    expires_at_ms: i64,
    consumed_at: Option<i64>,
    cancelled_at: Option<i64>,
    now_ms: i64,
) -> &'static str {
    if cancelled_at.is_some() {
        "cancelled"
    } else if consumed_at.is_some() {
        "consumed"
    } else if expires_at_ms <= now_ms {
        "expired"
    } else {
        "pending"
    }
}

fn summarize(row: RawInvitation, now_ms: i64) -> InvitationRow {
    let (
        public_id,
        account_id,
        display_name,
        account_status,
        capabilities,
        invited_by,
        created_at_ms,
        expires_at_ms,
        consumed_at_ms,
        cancelled_at_ms,
        sign_in_ready,
    ) = row;
    InvitationRow {
        public_id: PublicId::from_uuid(public_id),
        account_id: PublicId::from_uuid(account_id),
        display_name,
        account_status,
        capabilities: capabilities.unwrap_or_default(),
        invited_by,
        created_at_ms,
        expires_at_ms,
        status: invitation_status(expires_at_ms, consumed_at_ms, cancelled_at_ms, now_ms),
        sign_in_ready,
    }
}

/// A created invitation and the one-time secret returned to the administrator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedInvitation {
    /// Catalog projection of the invitation.
    pub invitation: InvitationRow,
    /// Raw one-time token. It is never stored and never logged.
    pub token: String,
}

/// Validate an initial capability set.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for an unknown or duplicated capability.
pub fn validate_capabilities(capabilities: &[String]) -> Result<(), StoreError> {
    let mut seen = std::collections::BTreeSet::new();
    for capability in capabilities {
        if !CAPABILITIES.contains(&capability.as_str()) {
            return Err(StoreError::InvalidInput(format!(
                "unknown capability {capability:?}"
            )));
        }
        if !seen.insert(capability.as_str()) {
            return Err(StoreError::InvalidInput(format!(
                "duplicate capability {capability:?}"
            )));
        }
    }
    Ok(())
}

/// Validate an account display name and derive its search key.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] when the name is blank, too long or has
/// no usable normalized search key.
pub fn validate_display_name(display_name: &str) -> Result<String, StoreError> {
    let trimmed = display_name.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 200 {
        return Err(StoreError::InvalidInput(
            "displayName must be 1-200 characters".to_owned(),
        ));
    }
    if search_key(trimmed).is_none() {
        return Err(StoreError::InvalidInput(
            "displayName must contain a usable letter or digit".to_owned(),
        ));
    }
    Ok(trimmed.to_owned())
}

/// Create an account, its initial grants and a one-time invitation.
///
/// # Errors
/// Returns [`StoreError::AccountExists`] when an active account already uses the
/// same normalized display name, [`StoreError::InvalidInput`] for invalid input
/// and [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)] // one transactional provisioning boundary
pub async fn create(
    pool: &PgPool,
    display_name: &str,
    capabilities: &[String],
    invited_by: &str,
    now: Timestamp,
    ttl_ms: u64,
) -> Result<CreatedInvitation, StoreError> {
    let display_name = validate_display_name(display_name)?;
    validate_capabilities(capabilities)?;
    if invited_by.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "the inviting actor is required".to_owned(),
        ));
    }
    let token = crate::auth::SessionToken::generate()
        .map_err(|_| StoreError::InvalidInput("entropy is unavailable".to_owned()))?;
    let digest = token.digest().to_hex();
    let now_ms = now.as_millis();
    let expires_at_ms = now_ms.saturating_add(ttl_ms);

    let mut tx = pool.begin().await?;
    let existing: Option<(i64,)> = sqlx::query_as(
        "SELECT id FROM account WHERE lower(btrim(display_name)) = lower(btrim($1)) \
           AND status = 'active' LIMIT 1",
    )
    .bind(&display_name)
    .fetch_optional(&mut *tx)
    .await?;
    if existing.is_some() {
        return Err(StoreError::AccountExists {
            display_name: display_name.clone(),
        });
    }
    let account_public = PublicId::<kind::Account>::generate();
    let (account_key,): (i64,) = sqlx::query_as(
        "INSERT INTO account (public_id, display_name, status) VALUES ($1, $2, 'active') \
         RETURNING id",
    )
    .bind(account_public.as_uuid())
    .bind(&display_name)
    .fetch_one(&mut *tx)
    .await?;
    for capability in capabilities {
        sqlx::query(
            "INSERT INTO account_capability (account_id, capability, granted_by) \
             VALUES ($1, $2, $3)",
        )
        .bind(account_key)
        .bind(capability)
        .bind(invited_by.trim())
        .execute(&mut *tx)
        .await?;
    }
    let invitation_public = PublicId::<kind::Account>::generate();
    let (invitation_key,): (i64,) = sqlx::query_as(
        "INSERT INTO account_invitation \
         (public_id, account_id, token_digest, invited_by, expires_at) \
         VALUES ($1, $2, $3, $4, to_timestamp($5::bigint / 1000.0)) RETURNING id",
    )
    .bind(invitation_public.as_uuid())
    .bind(account_key)
    .bind(&digest)
    .bind(invited_by.trim())
    .bind(i64::try_from(expires_at_ms).unwrap_or(i64::MAX))
    .fetch_one(&mut *tx)
    .await?;
    // Default the in-app inbox to warnings so an invited administrator sees
    // failures and security events without first visiting preferences.
    sqlx::query(
        "INSERT INTO notification_subscription \
         (account_id, channel, minimum_severity, enabled) \
         VALUES ($1, 'in_app', 'warning', TRUE) \
         ON CONFLICT (account_id, channel) DO NOTHING",
    )
    .bind(account_key)
    .execute(&mut *tx)
    .await?;
    for capability in capabilities {
        sqlx::query(
            "INSERT INTO account_invitation_capability (invitation_id, capability) \
             VALUES ($1, $2)",
        )
        .bind(invitation_key)
        .bind(capability)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "INSERT INTO operations_audit (actor, action, target, detail) VALUES ($1, $2, $3, $4)",
    )
    .bind(invited_by.trim())
    .bind("account.invite")
    .bind(account_public.to_hyphenated())
    .bind(format!(
        "invitation={} capabilities={}",
        invitation_public.to_hyphenated(),
        capabilities.join(",")
    ))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(CreatedInvitation {
        invitation: InvitationRow {
            public_id: invitation_public,
            account_id: account_public,
            display_name,
            account_status: "active".to_owned(),
            capabilities: capabilities.to_vec(),
            invited_by: invited_by.trim().to_owned(),
            created_at_ms: i64::try_from(now_ms).unwrap_or(i64::MAX),
            expires_at_ms: i64::try_from(expires_at_ms).unwrap_or(i64::MAX),
            status: "pending",
            sign_in_ready: false,
        },
        token: token.expose().to_owned(),
    })
}

/// Why an existing account cannot receive a replacement enrollment invitation.
#[derive(Debug)]
pub enum ReissueError {
    /// No account has that public id.
    UnknownAccount,
    /// The account already has a verified sign-in path.
    AlreadyEnrolled,
    /// The account is not active.
    NotActive,
    /// Database failure.
    Store(StoreError),
}

impl From<StoreError> for ReissueError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<sqlx::Error> for ReissueError {
    fn from(error: sqlx::Error) -> Self {
        Self::Store(StoreError::from(error))
    }
}

impl core::fmt::Display for ReissueError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnknownAccount => formatter.write_str("unknown account"),
            Self::AlreadyEnrolled => {
                formatter.write_str("the account already has a verified sign-in path")
            }
            Self::NotActive => formatter.write_str("the account is not active"),
            Self::Store(error) => write!(formatter, "store failure: {error:?}"),
        }
    }
}

/// Issue a replacement one-time enrollment invitation for an existing account.
///
/// The supported case is an account provisioned earlier whose recipient never
/// completed enrollment: the account exists, holds its imported listener state
/// and capability grants, and has no verified contact, passkey or linked
/// identity. Re-issuing keeps the same account row, applies no capability
/// change and supersedes any still-pending invitation, so exactly one live
/// token exists at a time.
///
/// An account that already has a verified sign-in path is refused. An
/// invitation is a way into an account that has never had one; it must never
/// become an administrative credential for an account whose owner already
/// controls a sign-in method.
///
/// # Errors
/// Returns [`ReissueError::UnknownAccount`], [`ReissueError::AlreadyEnrolled`],
/// [`ReissueError::NotActive`] or [`ReissueError::Store`] for database failure.
pub async fn reissue(
    pool: &PgPool,
    account: PublicId<kind::Account>,
    invited_by: &str,
    now: Timestamp,
    ttl_ms: u64,
) -> Result<CreatedInvitation, ReissueError> {
    if invited_by.trim().is_empty() {
        return Err(ReissueError::Store(StoreError::InvalidInput(
            "the inviting actor is required".to_owned(),
        )));
    }
    let token = crate::auth::SessionToken::generate()
        .map_err(|_| StoreError::InvalidInput("entropy is unavailable".to_owned()))?;
    let digest = token.digest().to_hex();
    let now_ms = now.as_millis();
    let expires_at_ms = now_ms.saturating_add(ttl_ms);

    let mut tx = pool.begin().await?;
    let row: Option<(i64, String, String)> = sqlx::query_as(
        "SELECT id, display_name, status FROM account WHERE public_id = $1 FOR UPDATE",
    )
    .bind(account.as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((account_key, display_name, status)) = row else {
        return Err(ReissueError::UnknownAccount);
    };
    if status != "active" {
        return Err(ReissueError::NotActive);
    }
    if account_has_sign_in_path(&mut tx, account_key).await? {
        return Err(ReissueError::AlreadyEnrolled);
    }
    let superseded: i64 = sqlx::query_scalar(
        "WITH superseded AS ( \
             UPDATE account_invitation SET cancelled_at = now() \
             WHERE account_id = $1 AND consumed_at IS NULL AND cancelled_at IS NULL \
             RETURNING 1) \
         SELECT count(*)::bigint FROM superseded",
    )
    .bind(account_key)
    .fetch_one(&mut *tx)
    .await?;
    let capabilities: Vec<String> = sqlx::query_scalar(
        "SELECT capability FROM account_capability WHERE account_id = $1 ORDER BY capability",
    )
    .bind(account_key)
    .fetch_all(&mut *tx)
    .await?;
    let invitation_public = PublicId::<kind::Account>::generate();
    let (invitation_key,): (i64,) = sqlx::query_as(
        "INSERT INTO account_invitation \
         (public_id, account_id, token_digest, invited_by, expires_at) \
         VALUES ($1, $2, $3, $4, to_timestamp($5::bigint / 1000.0)) RETURNING id",
    )
    .bind(invitation_public.as_uuid())
    .bind(account_key)
    .bind(&digest)
    .bind(invited_by.trim())
    .bind(i64::try_from(expires_at_ms).unwrap_or(i64::MAX))
    .fetch_one(&mut *tx)
    .await?;
    for capability in &capabilities {
        sqlx::query(
            "INSERT INTO account_invitation_capability (invitation_id, capability) \
             VALUES ($1, $2)",
        )
        .bind(invitation_key)
        .bind(capability)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "INSERT INTO operations_audit (actor, action, target, detail) VALUES ($1, $2, $3, $4)",
    )
    .bind(invited_by.trim())
    .bind("account.invitation_reissue")
    .bind(account.to_hyphenated())
    .bind(format!(
        "invitation={} superseded_pending={superseded} capabilities={}",
        invitation_public.to_hyphenated(),
        capabilities.join(",")
    ))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(CreatedInvitation {
        invitation: InvitationRow {
            public_id: invitation_public,
            account_id: account,
            display_name,
            account_status: "active".to_owned(),
            capabilities,
            invited_by: invited_by.trim().to_owned(),
            created_at_ms: i64::try_from(now_ms).unwrap_or(i64::MAX),
            expires_at_ms: i64::try_from(expires_at_ms).unwrap_or(i64::MAX),
            status: "pending",
            sign_in_ready: false,
        },
        token: token.expose().to_owned(),
    })
}

/// Whether one account already holds a verified contact, an unrevoked passkey
/// or a linked external identity.
async fn account_has_sign_in_path(
    tx: &mut Transaction<'_, Postgres>,
    account_key: i64,
) -> Result<bool, sqlx::Error> {
    let (enrolled,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM auth_contact \
                          WHERE account_id = $1 AND verified_at IS NOT NULL \
                            AND retired_at IS NULL) \
             OR EXISTS (SELECT 1 FROM auth_passkey_credential \
                          WHERE account_id = $1 AND revoked_at IS NULL) \
             OR EXISTS (SELECT 1 FROM auth_external_identity \
                          WHERE account_id = $1 AND unlinked_at IS NULL)",
    )
    .bind(account_key)
    .fetch_one(&mut **tx)
    .await?;
    Ok(enrolled)
}

/// List invitations in reverse creation order.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list(
    pool: &PgPool,
    limit: i64,
    after: Option<PublicId<kind::Account>>,
    now: Timestamp,
) -> Result<Vec<InvitationRow>, StoreError> {
    let rows: Vec<RawInvitation> = sqlx::query_as(
        "SELECT i.public_id, a.public_id, a.display_name, a.status, \
                (SELECT array_agg(c.capability ORDER BY c.capability) \
                   FROM account_invitation_capability c WHERE c.invitation_id = i.id), \
                i.invited_by, \
                (EXTRACT(EPOCH FROM i.created_at) * 1000)::bigint, \
                (EXTRACT(EPOCH FROM i.expires_at) * 1000)::bigint, \
                (EXTRACT(EPOCH FROM i.consumed_at) * 1000)::bigint, \
                (EXTRACT(EPOCH FROM i.cancelled_at) * 1000)::bigint, \
                EXISTS (SELECT 1 FROM auth_passkey_credential p \
                          WHERE p.account_id = a.id AND p.revoked_at IS NULL) \
                  OR EXISTS (SELECT 1 FROM auth_contact c2 \
                          WHERE c2.account_id = a.id AND c2.verified_at IS NOT NULL \
                            AND c2.retired_at IS NULL) \
         FROM account_invitation i JOIN account a ON a.id = i.account_id \
         WHERE ($1::uuid IS NULL OR i.id < (SELECT id FROM account_invitation \
                                             WHERE public_id = $1)) \
         ORDER BY i.id DESC LIMIT $2",
    )
    .bind(after.map(PublicId::as_uuid))
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| summarize(row, i64::try_from(now.as_millis()).unwrap_or(i64::MAX)))
        .collect())
}

/// Cancel a pending invitation and disable the never-onboarded account.
///
/// Returns `false` when the invitation is unknown or already terminal; the
/// account state is never changed by a second cancellation.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn cancel(
    pool: &PgPool,
    invitation: PublicId<kind::Account>,
    actor: &str,
) -> Result<bool, StoreError> {
    let mut tx = pool.begin().await?;
    let row: Option<(i64, i64)> = sqlx::query_as(
        "SELECT id, account_id FROM account_invitation \
         WHERE public_id = $1 AND consumed_at IS NULL AND cancelled_at IS NULL \
         FOR UPDATE",
    )
    .bind(invitation.as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((invitation_key, account_key)) = row else {
        return Ok(false);
    };
    sqlx::query("UPDATE account_invitation SET cancelled_at = now() WHERE id = $1")
        .bind(invitation_key)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE account SET status = 'disabled', updated_at = now() WHERE id = $1")
        .bind(account_key)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO operations_audit (actor, action, target, detail) VALUES ($1, $2, $3, $4)",
    )
    .bind(actor)
    .bind("account.invitation_cancel")
    .bind(invitation.to_hyphenated())
    .bind("pending invitation cancelled; provisioned account disabled")
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

/// Why a one-time enrollment token was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvitationError {
    /// Unknown, expired, consumed or cancelled token.
    Invalid,
    /// The provisioned account is no longer active.
    AccountUnavailable,
    /// Database failure.
    Store,
}

/// Consume a one-time invitation token and return the provisioned account.
///
/// The token is consumed atomically, so concurrent acceptance has exactly one
/// winner. No information distinguishes an unknown token from an expired,
/// consumed or cancelled one.
///
/// # Errors
/// Returns [`InvitationError::Invalid`] for an unusable token,
/// [`InvitationError::AccountUnavailable`] for a disabled account and
/// [`InvitationError::Store`] for database failure.
pub async fn consume(
    pool: &PgPool,
    token: &str,
    now: Timestamp,
) -> Result<PublicId<kind::Account>, InvitationError> {
    let mut tx = begin(pool).await?;
    let account = consume_in_tx(&mut tx, token, now).await?;
    tx.commit().await.map_err(|_| InvitationError::Store)?;
    Ok(account)
}

/// Consume an enrollment token inside an existing transaction.
///
/// A caller that issues the replacement session in the same transaction rolls
/// the consumption back if issuance fails, so a token can never be consumed
/// without a grant and an ambiguous commit cannot mint two grants.
///
/// # Errors
/// Returns [`InvitationError::Invalid`] for an unknown/expired/consumed token,
/// [`InvitationError::AccountUnavailable`] for a disabled account and
/// [`InvitationError::Store`] for database failure.
pub async fn consume_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    token: &str,
    now: Timestamp,
) -> Result<PublicId<kind::Account>, InvitationError> {
    let presented =
        crate::auth::SessionToken::parse(token).map_err(|_| InvitationError::Invalid)?;
    let digest = presented.digest().to_hex();
    let row: Option<(i64, i64, Uuid, String)> = sqlx::query_as(
        "SELECT i.id, i.account_id, a.public_id, a.status \
         FROM account_invitation i JOIN account a ON a.id = i.account_id \
         WHERE i.token_digest = $1 AND i.consumed_at IS NULL AND i.cancelled_at IS NULL \
           AND i.expires_at > to_timestamp($2::bigint / 1000.0) \
         FOR UPDATE",
    )
    .bind(&digest)
    .bind(i64::try_from(now.as_millis()).unwrap_or(i64::MAX))
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| {
        tracing::error!(reason = error.to_string(), "invitation lookup failed");
        InvitationError::Store
    })?;
    let Some((invitation_key, account_key, account_public, status)) = row else {
        return Err(InvitationError::Invalid);
    };
    if status != "active" {
        return Err(InvitationError::AccountUnavailable);
    }
    sqlx::query("UPDATE account_invitation SET consumed_at = now() WHERE id = $1")
        .bind(invitation_key)
        .execute(&mut **tx)
        .await
        .map_err(|_| InvitationError::Store)?;
    sqlx::query(
        "INSERT INTO operations_audit (actor, action, target, detail) VALUES ($1, $2, $3, $4)",
    )
    .bind(account_public.to_string())
    .bind("account.invitation_accept")
    .bind(account_public.to_string())
    .bind("one-time enrollment token consumed")
    .execute(&mut **tx)
    .await
    .map_err(|_| InvitationError::Store)?;
    let _ = account_key;
    Ok(PublicId::<kind::Account>::from_uuid(account_public))
}

async fn begin(pool: &PgPool) -> Result<Transaction<'_, Postgres>, InvitationError> {
    pool.begin().await.map_err(|error| {
        tracing::error!(reason = error.to_string(), "invitation transaction failed");
        InvitationError::Store
    })
}
