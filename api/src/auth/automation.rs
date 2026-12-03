//! Scoped automation credentials (S3-01/S3-03).
//!
//! A scoped token is a bearer credential independent of interactive sessions,
//! intended for scripts and the CLI. Only the digest is stored; the raw token is
//! returned once. Scopes are a fixed vocabulary and are enforced by the API
//! transport; a token with no scope is unusable. Automation tokens cannot mint
//! other tokens or reach administrative routes in this iteration (documented in
//! the S3-01 evidence).

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::session::AccountId;
use super::token::{SessionToken, TokenDigest};
use crate::store::StoreError;

/// Allowed automation scopes.
///
/// Reporting/operations/catalog-admin scopes are separate from mutating
/// administrative permissions. Every admin route additionally requires the
/// account capability; a token can never exceed the account's grants.
pub const SCOPES: [&str; 12] = [
    "catalog.read",
    "catalog.favorite.write",
    "playback.report",
    "reporting.read",
    "operations.read",
    "operations.write",
    "catalog.admin.read",
    "catalog.admin.write",
    "providers.read",
    "providers.write",
    "listener.read",
    "listener.write",
];
/// Maximum credential lifetime accepted by this iteration (366 days).
pub const MAX_LIFETIME_MS: u64 = 366 * 24 * 60 * 60 * 1_000;

/// Failure of an automation credential operation.
#[derive(Debug)]
pub enum AutomationError {
    /// Database failure.
    Store(StoreError),
    /// Invalid input or scope.
    Invalid(String),
    /// The credential is unknown, revoked or expired.
    Unauthorized,
    /// The account may not delegate the requested scope.
    Forbidden(String),
}

impl AutomationError {
    /// Stable reason code.
    #[must_use]
    pub fn reason_code(&self) -> &'static str {
        match self {
            Self::Store(error) => error.reason_code(),
            Self::Invalid(_) => "auth.automation.invalid",
            Self::Unauthorized => "auth.automation.unauthorized",
            Self::Forbidden(_) => "auth.automation.forbidden",
        }
    }
}

impl core::fmt::Display for AutomationError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Store(error) => write!(formatter, "{error}"),
            Self::Invalid(detail) => write!(formatter, "invalid automation credential: {detail}"),
            Self::Unauthorized => formatter.write_str("automation credential is not valid"),
            Self::Forbidden(detail) => {
                write!(formatter, "automation scope is not delegable: {detail}")
            }
        }
    }
}

impl core::error::Error for AutomationError {}

impl From<StoreError> for AutomationError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<sqlx::Error> for AutomationError {
    fn from(error: sqlx::Error) -> Self {
        Self::Store(StoreError::Database(error))
    }
}

/// One issued credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuedAutomationToken {
    /// Public id.
    pub public_id: PublicId<kind::Session>,
    /// Raw token, returned once.
    pub token: SessionToken,
    /// Granted scopes.
    pub scopes: Vec<String>,
}

/// A listed credential (no digest).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomationTokenInfo {
    /// Public id.
    pub public_id: PublicId<kind::Session>,
    /// Name.
    pub name: String,
    /// Purpose.
    pub purpose: String,
    /// Scopes.
    pub scopes: Vec<String>,
    /// Expiry epoch milliseconds.
    pub expires_at_ms: i64,
    /// Revoked.
    pub revoked: bool,
    /// Last use epoch milliseconds.
    pub last_used_at_ms: Option<i64>,
}

/// Successful authentication result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomationAuth {
    /// Public token id.
    pub public_id: PublicId<kind::Session>,
    /// Account identity.
    pub account: AccountId,
    /// Account database key.
    pub account_key: i64,
    /// Granted scopes.
    pub scopes: Vec<String>,
}

fn validate_scope(scope: &str) -> Result<(), AutomationError> {
    if SCOPES.contains(&scope) {
        Ok(())
    } else {
        Err(AutomationError::Invalid(format!("unknown scope {scope:?}")))
    }
}

/// Administrative capability an automation scope depends on.
///
/// Delegation policy: a credential's scopes are a ceiling granted when it is
/// issued or when a device grant is approved. A scope that depends on an
/// administrative capability may only be delegated while the account holds that
/// capability. Effective authority at request time is the intersection of the
/// credential's scopes and the account's current capabilities, so a later
/// capability revocation takes effect immediately while a later grant can never
/// exceed the scopes already issued.
#[must_use]
pub fn required_capability(scope: &str) -> Option<&'static str> {
    match scope {
        "operations.read" | "operations.write" => Some("admin_jobs"),
        "reporting.read" => Some("admin_reports"),
        "catalog.admin.read" | "catalog.admin.write" => Some("admin_catalog"),
        "providers.read" | "providers.write" => Some("admin_providers"),
        _ => None,
    }
}

/// Reject scopes the account cannot currently delegate.
///
/// # Errors
/// Returns [`AutomationError::Forbidden`] naming the first undelegable scope and
/// [`AutomationError`] for database failure.
pub async fn ensure_delegable(
    pool: &PgPool,
    account_key: i64,
    scopes: &[String],
) -> Result<(), AutomationError> {
    for scope in scopes {
        let Some(capability) = required_capability(scope) else {
            continue;
        };
        match crate::store::operations::has_capability(pool, account_key, capability).await {
            Ok(true) => {}
            Ok(false) => {
                return Err(AutomationError::Forbidden(format!(
                    "scope {scope} requires the {capability} capability"
                )));
            }
            Err(error) => return Err(AutomationError::from(error)),
        }
    }
    Ok(())
}

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
}

/// Issue a scoped automation credential.
///
/// # Errors
/// Returns [`AutomationError`] for empty/oversized/unknown scopes, an invalid
/// lifetime or database failure.
#[allow(clippy::too_many_arguments)] // explicit credential policy inputs
pub async fn issue(
    pool: &PgPool,
    account: AccountId,
    name: &str,
    purpose: &str,
    scopes: &[String],
    expires_at: Timestamp,
    created_by: &str,
    now: Timestamp,
) -> Result<IssuedAutomationToken, AutomationError> {
    let mut tx = pool.begin().await?;
    let issued = issue_in_tx(
        &mut tx, account, name, purpose, scopes, expires_at, created_by, now,
    )
    .await?;
    tx.commit().await?;
    Ok(issued)
}

/// Issue a scoped credential inside an existing transaction.
///
/// Account eligibility, capability delegation, the token row and its scopes are
/// all written through `tx`. A caller that consumes a device approval in the same
/// transaction rolls the approval back if issuance fails instead of restoring a
/// credential whose grant may already have committed.
///
/// # Errors
/// Same as [`issue`].
#[allow(clippy::too_many_arguments)] // explicit credential policy inputs
pub async fn issue_in_tx(
    tx: &mut sqlx::PgConnection,
    account: AccountId,
    name: &str,
    purpose: &str,
    scopes: &[String],
    expires_at: Timestamp,
    created_by: &str,
    now: Timestamp,
) -> Result<IssuedAutomationToken, AutomationError> {
    if name.trim().is_empty() || name.len() > 200 {
        return Err(AutomationError::Invalid(
            "name is blank or too long".to_owned(),
        ));
    }
    if purpose.trim().is_empty() || purpose.len() > 500 {
        return Err(AutomationError::Invalid(
            "purpose is blank or too long".to_owned(),
        ));
    }
    if scopes.is_empty() {
        return Err(AutomationError::Invalid(
            "at least one scope is required".to_owned(),
        ));
    }
    let mut unique: Vec<String> = Vec::new();
    for scope in scopes {
        validate_scope(scope)?;
        if !unique.contains(scope) {
            unique.push(scope.clone());
        }
    }
    if now.as_millis() >= expires_at.as_millis() {
        return Err(AutomationError::Invalid(
            "expiry must be after the issue instant".to_owned(),
        ));
    }
    if expires_at.as_millis().saturating_sub(now.as_millis()) > MAX_LIFETIME_MS {
        return Err(AutomationError::Invalid(
            "expiry exceeds the accepted lifetime".to_owned(),
        ));
    }
    let account_row: Option<(i64, String)> =
        sqlx::query_as("SELECT id, status FROM account WHERE public_id = $1")
            .bind(account.public_id().as_uuid())
            .fetch_optional(&mut *tx)
            .await?;
    let (account_key, status) = account_row.ok_or(AutomationError::Unauthorized)?;
    if status != "active" {
        return Err(AutomationError::Unauthorized);
    }
    ensure_delegable_in_tx(tx, account_key, &unique).await?;
    let token =
        SessionToken::generate().map_err(|error| AutomationError::Invalid(error.to_string()))?;
    let public_id = PublicId::<kind::Session>::generate();
    let (id,): (i64,) = sqlx::query_as(
        "INSERT INTO auth_automation_token \
         (public_id, account_id, name, purpose, token_digest, created_by, created_at, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, to_timestamp($7::bigint / 1000.0), \
                 to_timestamp($8::bigint / 1000.0)) RETURNING id",
    )
    .bind(public_id.as_uuid())
    .bind(account_key)
    .bind(name)
    .bind(purpose)
    .bind(token.digest().to_hex())
    .bind(created_by)
    .bind(millis(now))
    .bind(millis(expires_at))
    .fetch_one(&mut *tx)
    .await?;
    for scope in &unique {
        sqlx::query("INSERT INTO auth_automation_scope (token_id, scope) VALUES ($1, $2)")
            .bind(id)
            .bind(scope)
            .execute(&mut *tx)
            .await?;
    }
    Ok(IssuedAutomationToken {
        public_id,
        token,
        scopes: unique,
    })
}

/// Delegation check inside an existing transaction.
async fn ensure_delegable_in_tx(
    tx: &mut sqlx::PgConnection,
    account_key: i64,
    scopes: &[String],
) -> Result<(), AutomationError> {
    for scope in scopes {
        let Some(capability) = required_capability(scope) else {
            continue;
        };
        let row: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM account_capability \
             WHERE account_id = $1 AND capability = $2 AND revoked_at IS NULL",
        )
        .bind(account_key)
        .bind(capability)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| AutomationError::from(StoreError::Database(error)))?;
        if row.is_none() {
            return Err(AutomationError::Forbidden(format!(
                "scope {scope} requires the {capability} capability"
            )));
        }
    }
    Ok(())
}

/// Authenticate a scoped token and update its last-use instant.
///
/// # Errors
/// Returns [`AutomationError`] for revoked/expired/unknown tokens or database
/// failure.
pub async fn authenticate(
    pool: &PgPool,
    token: &str,
    now: Timestamp,
) -> Result<AutomationAuth, AutomationError> {
    let digest = TokenDigest::of(token).to_hex();
    let row: Option<(i64, Uuid, Uuid, i64, bool)> = sqlx::query_as(
        "SELECT t.id, t.public_id, a.public_id, a.id, \
                t.revoked_at IS NOT NULL \
                OR t.expires_at <= to_timestamp($2::bigint / 1000.0) \
                OR a.status <> 'active' \
         FROM auth_automation_token t JOIN account a ON a.id = t.account_id \
         WHERE t.token_digest = $1",
    )
    .bind(&digest)
    .bind(millis(now))
    .fetch_optional(pool)
    .await?;
    let Some((id, token_public, account_public, account_key, unusable)) = row else {
        return Err(AutomationError::Unauthorized);
    };
    if unusable {
        return Err(AutomationError::Unauthorized);
    }
    let scopes: Vec<(String,)> = sqlx::query_as(
        "SELECT scope FROM auth_automation_scope WHERE token_id = $1 ORDER BY scope",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    let scopes: Vec<String> = scopes.into_iter().map(|(scope,)| scope).collect();
    if scopes.is_empty() {
        return Err(AutomationError::Unauthorized);
    }
    sqlx::query(
        "UPDATE auth_automation_token SET last_used_at = to_timestamp($2::bigint / 1000.0) \
         WHERE id = $1",
    )
    .bind(id)
    .bind(millis(now))
    .execute(pool)
    .await?;
    Ok(AutomationAuth {
        public_id: PublicId::from_uuid(token_public),
        account: AccountId::from_public(PublicId::from_uuid(account_public)),
        account_key,
        scopes,
    })
}

/// List an account's credentials.
///
/// # Errors
/// Returns [`AutomationError`] for database failure.
pub async fn list(
    pool: &PgPool,
    account: AccountId,
) -> Result<Vec<AutomationTokenInfo>, AutomationError> {
    let rows: Vec<(Uuid, String, String, i64, bool, Option<i64>)> = sqlx::query_as(
        "SELECT t.public_id, t.name, t.purpose, \
                (EXTRACT(EPOCH FROM t.expires_at) * 1000)::bigint, \
                t.revoked_at IS NOT NULL, \
                (EXTRACT(EPOCH FROM t.last_used_at) * 1000)::bigint \
         FROM auth_automation_token t JOIN account a ON a.id = t.account_id \
         WHERE a.public_id = $1 ORDER BY t.created_at DESC, t.id DESC",
    )
    .bind(account.public_id().as_uuid())
    .fetch_all(pool)
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for (public_id, name, purpose, expires_at_ms, revoked, last_used) in rows {
        let scopes: Vec<(String,)> = sqlx::query_as(
            "SELECT s.scope FROM auth_automation_scope s \
             JOIN auth_automation_token t ON t.id = s.token_id \
             WHERE t.public_id = $1 ORDER BY s.scope",
        )
        .bind(public_id)
        .fetch_all(pool)
        .await?;
        items.push(AutomationTokenInfo {
            public_id: PublicId::from_uuid(public_id),
            name,
            purpose,
            scopes: scopes.into_iter().map(|(scope,)| scope).collect(),
            expires_at_ms,
            revoked,
            last_used_at_ms: last_used,
        });
    }
    Ok(items)
}

/// Revoke one credential owned by the account.
///
/// # Errors
/// Returns [`AutomationError`] for database failure.
pub async fn revoke(
    pool: &PgPool,
    account: AccountId,
    public_id: PublicId<kind::Session>,
) -> Result<bool, AutomationError> {
    let updated = sqlx::query(
        "UPDATE auth_automation_token t SET revoked_at = now() FROM account a \
         WHERE a.id = t.account_id AND a.public_id = $1 AND t.public_id = $2 \
           AND t.revoked_at IS NULL",
    )
    .bind(account.public_id().as_uuid())
    .bind(public_id.as_uuid())
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() > 0)
}

/// Seed a fixed-token automation credential for a disposable CLI test.
///
/// This is only called from explicit, guarded test configuration. It is
/// idempotent for the same account/token and rejects a token owned by another
/// account.
///
/// # Errors
/// Returns [`AutomationError`] for invalid scope/lifetime, ownership conflict or
/// database failure.
#[allow(clippy::too_many_arguments)] // explicit test bootstrap policy
pub async fn issue_fixed(
    pool: &PgPool,
    account: AccountId,
    token: &str,
    name: &str,
    purpose: &str,
    scopes: &[String],
    expires_at: Timestamp,
    created_by: &str,
    now: Timestamp,
) -> Result<PublicId<kind::Session>, AutomationError> {
    let token = SessionToken::parse(token)
        .map_err(|_| AutomationError::Invalid("token must be 64 lowercase hex".to_owned()))?;
    let mut unique: Vec<String> = Vec::new();
    for scope in scopes {
        validate_scope(scope)?;
        if !unique.contains(scope) {
            unique.push(scope.clone());
        }
    }
    if unique.is_empty() {
        return Err(AutomationError::Invalid(
            "at least one scope is required".to_owned(),
        ));
    }
    if now.as_millis() >= expires_at.as_millis() {
        return Err(AutomationError::Invalid(
            "expiry must be after the issue instant".to_owned(),
        ));
    }
    let account_key: Option<(i64,)> = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
        .bind(account.public_id().as_uuid())
        .fetch_optional(pool)
        .await?;
    let (account_key,) = account_key.ok_or(AutomationError::Unauthorized)?;
    let digest = token.digest().to_hex();
    let mut tx = pool.begin().await?;
    let existing: Option<(i64, i64, Uuid)> = sqlx::query_as(
        "SELECT t.id, t.account_id, t.public_id FROM auth_automation_token t \
         WHERE t.token_digest = $1",
    )
    .bind(&digest)
    .fetch_optional(&mut *tx)
    .await?;
    let public_id = if let Some((id, owner, public_id)) = existing {
        if owner != account_key {
            return Err(AutomationError::Unauthorized);
        }
        sqlx::query(
            "UPDATE auth_automation_token SET name = $2, purpose = $3, created_by = $4, \
                    created_at = to_timestamp($5::bigint / 1000.0), \
                    expires_at = to_timestamp($6::bigint / 1000.0), revoked_at = NULL \
             WHERE id = $1",
        )
        .bind(id)
        .bind(name)
        .bind(purpose)
        .bind(created_by)
        .bind(millis(now))
        .bind(millis(expires_at))
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM auth_automation_scope WHERE token_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO auth_automation_scope (token_id, scope) \
                     SELECT $1, unnest($2::text[])",
        )
        .bind(id)
        .bind(&unique)
        .execute(&mut *tx)
        .await?;
        PublicId::from_uuid(public_id)
    } else {
        let public_id = PublicId::<kind::Session>::generate();
        let (id,): (i64,) = sqlx::query_as(
            "INSERT INTO auth_automation_token \
             (public_id, account_id, name, purpose, token_digest, created_by, created_at, expires_at) \
             VALUES ($1, $2, $3, $4, $5, $6, to_timestamp($7::bigint / 1000.0), \
                     to_timestamp($8::bigint / 1000.0)) RETURNING id",
        )
        .bind(public_id.as_uuid())
        .bind(account_key)
        .bind(name)
        .bind(purpose)
        .bind(&digest)
        .bind(created_by)
        .bind(millis(now))
        .bind(millis(expires_at))
        .fetch_one(&mut *tx)
        .await?;
        for scope in &unique {
            sqlx::query("INSERT INTO auth_automation_scope (token_id, scope) VALUES ($1, $2)")
                .bind(id)
                .bind(scope)
                .execute(&mut *tx)
                .await?;
        }
        public_id
    };
    tx.commit().await?;
    Ok(public_id)
}

/// Provision the explicit disposable CLI account and its fixed credential.
///
/// # Errors
/// Returns [`AutomationError`] for an invalid account UUID or database failure.
#[cfg(debug_assertions)]
pub async fn seed_test_credential(
    pool: &PgPool,
    account: &str,
    token: &str,
    scopes: &[String],
    now: Timestamp,
) -> Result<AccountId, AutomationError> {
    let account_uuid = Uuid::parse_str(account)
        .map_err(|_| AutomationError::Invalid("test account must be a UUID".to_owned()))?;
    let account_id = AccountId::from_public(PublicId::from_uuid(account_uuid));
    crate::store::favorites::ensure_account(pool, account_id.public_id(), "CLI Test Account")
        .await?;
    issue_fixed(
        pool,
        account_id,
        token,
        "cli-test",
        "initial secured CLI integration (disposable test only)",
        scopes,
        Timestamp::from_millis(now.as_millis().saturating_add(365 * 24 * 60 * 60 * 1_000)),
        "test-bootstrap",
        now,
    )
    .await?;
    Ok(account_id)
}
