//! Fresh-installation bootstrap (A5).
//!
//! An empty installation has no sign-in path, so a supported operator workflow
//! must provision the first administrator without hand-written SQL, a permanent
//! unauthenticated endpoint or a hard-coded password. The model is a one-time
//! console-issued challenge:
//!
//! 1. the local `melodee-api bootstrap` command (run by the operator with local
//!    database access) creates the initial administrator account and the
//!    administrative capabilities, then prints a 256-bit challenge exactly once;
//! 2. PostgreSQL stores only the SHA-256 digest, so reading the database cannot
//!    reproduce the challenge;
//! 3. `POST /api/v1/auth/bootstrap` consumes the challenge atomically and issues
//!    one normal interactive session, after which the administrator enrolls a
//!    verified contact, passkey or Google identity;
//! 4. the endpoint is inert once the installation is complete.
//!
//! Re-running the command replaces a pending challenge (the previous code stops
//! working), which is how an interrupted bootstrap resumes. A completed
//! installation can only be re-opened when it still has no verified sign-in path
//! — the exact state of a bootstrap interrupted after completion.

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;

/// Capabilities granted to the first administrator.
pub const BOOTSTRAP_CAPABILITIES: [&str; 6] = [
    "admin_jobs",
    "admin_catalog",
    "admin_storage",
    "admin_providers",
    "admin_reports",
    "admin_accounts",
];

/// Bootstrap lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootstrapState {
    /// No bootstrap row: the installation has never been provisioned.
    Uninitialized,
    /// An account and challenge exist; completion is possible.
    Pending,
    /// The challenge was consumed.
    Complete,
}

/// Issued bootstrap challenge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootstrapChallenge {
    /// One-time code, printed to the operator console only.
    pub code: String,
    /// Provisioned account public id.
    pub account_id: String,
    /// Challenge expiry epoch milliseconds.
    pub expires_at_ms: u64,
    /// Whether an existing pending bootstrap was resumed.
    pub resumed: bool,
}

/// Bootstrap failure.
#[derive(Debug)]
pub enum BootstrapError {
    /// Database failure.
    Store(StoreError),
    /// The installation is complete and has a verified sign-in path.
    AlreadyComplete,
    /// The supplied challenge is unknown, consumed, stale or mismatched.
    InvalidChallenge,
    /// The account is not able to be bootstrapped.
    Unavailable,
}

impl core::fmt::Display for BootstrapError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Store(error) => write!(formatter, "{error}"),
            Self::AlreadyComplete => formatter.write_str("installation is already bootstrapped"),
            Self::InvalidChallenge => formatter.write_str("the bootstrap challenge is not valid"),
            Self::Unavailable => formatter.write_str("the bootstrap account is unavailable"),
        }
    }
}

impl core::error::Error for BootstrapError {}

impl From<StoreError> for BootstrapError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<sqlx::Error> for BootstrapError {
    fn from(error: sqlx::Error) -> Self {
        Self::Store(StoreError::Database(error))
    }
}

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
}

fn digest_of(code: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(code.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use core::fmt::Write;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Current bootstrap state.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn state(pool: &PgPool) -> Result<BootstrapState, StoreError> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT status FROM installation_bootstrap WHERE id = 1")
            .fetch_optional(pool)
            .await?;
    Ok(match row.as_ref().map(|(status,)| status.as_str()) {
        Some("pending") => BootstrapState::Pending,
        Some("complete") => BootstrapState::Complete,
        _ => BootstrapState::Uninitialized,
    })
}

/// Whether the installation has at least one verified sign-in path.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn has_verified_sign_in_path(pool: &PgPool) -> Result<bool, StoreError> {
    let row: Option<(i64,)> = sqlx::query_as(
        "SELECT ( \
            (SELECT count(*) FROM auth_contact WHERE verified_at IS NOT NULL AND retired_at IS NULL) \
          + (SELECT count(*) FROM auth_passkey_credential WHERE revoked_at IS NULL) \
          + (SELECT count(*) FROM auth_external_identity WHERE unlinked_at IS NULL) \
         )::bigint",
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some_and(|(count,)| count > 0))
}

/// Create or resume the installation bootstrap and issue a fresh challenge.
///
/// `reset` explicitly permits re-opening a completed installation that has no
/// verified sign-in path (recovery from an interrupted bootstrap). A completed
/// installation with a sign-in path is never re-opened.
///
/// # Errors
/// Returns [`BootstrapError::AlreadyComplete`], [`BootstrapError::Unavailable`],
/// [`BootstrapError::Store`] or [`StoreError`] for database failure.
pub async fn provision(
    pool: &PgPool,
    display_name: &str,
    now: Timestamp,
    ttl_ms: u64,
    reset: bool,
) -> Result<BootstrapChallenge, BootstrapError> {
    let display_name = display_name.trim();
    if display_name.is_empty() || display_name.chars().count() > 200 {
        return Err(BootstrapError::Store(StoreError::InvalidInput(
            "administrator display name must be 1..=200 characters".to_owned(),
        )));
    }
    let code = crate::auth::SessionToken::generate()
        .map_err(|error| BootstrapError::Store(StoreError::InvalidInput(error.to_string())))?
        .expose()
        .to_owned();
    let digest = digest_of(&code);
    let expires = millis(Timestamp::from_millis(
        now.as_millis().saturating_add(ttl_ms),
    ));
    let mut tx = pool.begin().await?;
    let existing: Option<(String, Option<i64>)> = sqlx::query_as(
        "SELECT status, account_id FROM installation_bootstrap WHERE id = 1 FOR UPDATE",
    )
    .fetch_optional(&mut *tx)
    .await?;
    let (account_key, resumed) = match existing {
        None => (create_administrator(&mut tx, display_name).await?, false),
        Some((status, account)) => {
            let Some(account_key) = account else {
                return Err(BootstrapError::Unavailable);
            };
            if status == "complete" {
                if !reset {
                    return Err(BootstrapError::AlreadyComplete);
                }
                let verified: (bool,) = sqlx::query_as(
                    "SELECT EXISTS (SELECT 1 FROM auth_contact WHERE verified_at IS NOT NULL AND retired_at IS NULL) \
                     OR EXISTS (SELECT 1 FROM auth_passkey_credential WHERE revoked_at IS NULL) \
                     OR EXISTS (SELECT 1 FROM auth_external_identity WHERE unlinked_at IS NULL)",
                )
                .fetch_one(&mut *tx)
                .await?;
                if verified.0 {
                    return Err(BootstrapError::AlreadyComplete);
                }
            }
            let active: Option<(String,)> =
                sqlx::query_as("SELECT status FROM account WHERE id = $1")
                    .bind(account_key)
                    .fetch_optional(&mut *tx)
                    .await?;
            if !matches!(
                active.as_ref().map(|(status,)| status.as_str()),
                Some("active")
            ) {
                return Err(BootstrapError::Unavailable);
            }
            (account_key, true)
        }
    };
    sqlx::query("UPDATE account SET display_name = $2, updated_at = to_timestamp($3::bigint / 1000.0) WHERE id = $1")
        .bind(account_key)
        .bind(display_name)
        .bind(millis(now))
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO installation_bootstrap \
         (id, status, account_id, challenge_digest, challenge_expires_at, updated_at) \
         VALUES (1, 'pending', $1, $2, to_timestamp($3::bigint / 1000.0), \
                 to_timestamp($4::bigint / 1000.0)) \
         ON CONFLICT (id) DO UPDATE SET status = 'pending', \
             account_id = EXCLUDED.account_id, \
             challenge_digest = EXCLUDED.challenge_digest, \
             challenge_expires_at = EXCLUDED.challenge_expires_at, \
             completed_at = NULL, updated_at = EXCLUDED.updated_at",
    )
    .bind(account_key)
    .bind(&digest)
    .bind(expires)
    .bind(millis(now))
    .execute(&mut *tx)
    .await?;
    let account_public: (Uuid,) = sqlx::query_as("SELECT public_id FROM account WHERE id = $1")
        .bind(account_key)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(BootstrapChallenge {
        code,
        account_id: PublicId::<kind::Account>::from_uuid(account_public.0).to_hyphenated(),
        expires_at_ms: u64::try_from(expires).unwrap_or(0),
        resumed,
    })
}

/// Insert the first administrator and its administrative capabilities.
async fn create_administrator(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    display_name: &str,
) -> Result<i64, StoreError> {
    let public_id = PublicId::<kind::Account>::generate();
    let account_key: (i64,) = sqlx::query_as(
        "INSERT INTO account (public_id, display_name, status) VALUES ($1, $2, 'active') \
         RETURNING id",
    )
    .bind(public_id.as_uuid())
    .bind(display_name)
    .fetch_one(&mut **tx)
    .await?;
    for capability in BOOTSTRAP_CAPABILITIES {
        sqlx::query(
            "INSERT INTO account_capability (account_id, capability, granted_by) \
             VALUES ($1, $2, 'bootstrap')",
        )
        .bind(account_key.0)
        .bind(capability)
        .execute(&mut **tx)
        .await?;
    }
    // The first administrator receives the operational/security inbox by
    // default. Every other channel stays opt-in.
    sqlx::query(
        "INSERT INTO notification_subscription \
         (account_id, channel, minimum_severity, enabled) \
         VALUES ($1, 'in_app', 'warning', TRUE) \
         ON CONFLICT (account_id, channel) DO NOTHING",
    )
    .bind(account_key.0)
    .execute(&mut **tx)
    .await?;
    Ok(account_key.0)
}

/// Consume a bootstrap challenge and mark the installation complete.
///
/// The update is a single atomic statement: exactly one caller can consume a
/// given challenge, and an expired, consumed or mismatched digest resolves to
/// [`BootstrapError::InvalidChallenge`].
///
/// # Errors
/// Returns [`BootstrapError::InvalidChallenge`] for a bad challenge,
/// [`BootstrapError::AlreadyComplete`] when already complete and
/// [`BootstrapError::Store`] for database failure.
pub async fn complete(
    pool: &PgPool,
    code: &str,
    now: Timestamp,
) -> Result<PublicId<kind::Account>, BootstrapError> {
    let code = code.trim();
    if code.len() != 64 || !code.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(BootstrapError::InvalidChallenge);
    }
    let digest = digest_of(&code.to_ascii_lowercase());
    let row: Option<(Uuid,)> = sqlx::query_as(
        "UPDATE installation_bootstrap b SET status = 'complete', \
                completed_at = to_timestamp($2::bigint / 1000.0), challenge_digest = NULL, \
                challenge_expires_at = NULL, updated_at = to_timestamp($2::bigint / 1000.0) \
         FROM account a \
         WHERE b.id = 1 AND b.status = 'pending' AND b.account_id = a.id \
           AND b.challenge_digest = $1 \
           AND b.challenge_expires_at > to_timestamp($2::bigint / 1000.0) \
           AND a.status = 'active' \
         RETURNING a.public_id",
    )
    .bind(&digest)
    .bind(millis(now))
    .fetch_optional(pool)
    .await?;
    if let Some((public_id,)) = row {
        return Ok(PublicId::<kind::Account>::from_uuid(public_id));
    }
    let state = self::state(pool).await?;
    Err(match state {
        BootstrapState::Complete => BootstrapError::AlreadyComplete,
        _ => BootstrapError::InvalidChallenge,
    })
}
