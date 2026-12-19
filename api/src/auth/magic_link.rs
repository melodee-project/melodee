//! One-time email magic links and verified contacts (S3-01).
//!
//! Requesting a link never reveals whether an address is registered: the public
//! endpoint returns the same accepted response for unknown, unverified,
//! rate-limited and successful requests. Only a verified contact receives a
//! message, and a delivery failure is logged without changing the response.
//!
//! Tokens are stored only as SHA-256 digests and consumed atomically. An optional
//! client binding digest must match at confirmation. Request budgets are shared
//! fixed windows.

use std::sync::Arc;

use futures_util::future::BoxFuture;
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sha2::{Digest, Sha256};
use sqlx::types::Uuid;
use sqlx::{PgPool, Postgres, Transaction};

use super::session::AccountId;
use super::token::{SessionToken, TokenDigest};
use crate::store::StoreError;

/// Why a one-time link was delivered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MagicLinkPurpose {
    /// Sign in to an existing account.
    SignIn,
    /// Prove ownership of an email contact.
    VerifyContact,
    /// Recover access to an existing account.
    Recovery,
}

impl MagicLinkPurpose {
    /// Stable database/log purpose name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SignIn => "sign_in",
            Self::VerifyContact => "verify_contact",
            Self::Recovery => "recovery",
        }
    }
}

/// Asynchronous email delivery used by the auth flow.
pub type MagicLinkDelivery = Arc<
    dyn Fn(String, String, MagicLinkPurpose, Timestamp) -> BoxFuture<'static, Result<(), String>>
        + Send
        + Sync,
>;

/// Fixed-window request policy for magic-link requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagicLinkPolicy {
    /// Link lifetime.
    pub link_ttl_ms: u64,
    /// Budget window.
    pub window_ms: u64,
    /// Maximum requests per window.
    pub max_requests: u32,
}

impl MagicLinkPolicy {
    /// Conservative reference policy (10 minutes, 5 per hour).
    #[must_use]
    pub const fn reference() -> Self {
        Self {
            link_ttl_ms: 10 * 60 * 1_000,
            window_ms: 60 * 60 * 1_000,
            max_requests: 5,
        }
    }
}

/// Magic-link failure.
#[derive(Debug)]
pub enum MagicLinkError {
    /// Database failure.
    Store(StoreError),
    /// Malformed email/token/binding.
    Invalid(String),
    /// Request budget exhausted.
    RateLimited,
    /// Unknown, expired, consumed or binding-mismatched link.
    Unauthorized,
}

impl MagicLinkError {
    /// Stable reason code.
    #[must_use]
    pub fn reason_code(&self) -> &'static str {
        match self {
            Self::Store(error) => error.reason_code(),
            Self::Invalid(_) => "auth.magic_link.invalid",
            Self::RateLimited => "auth.magic_link.rate_limited",
            Self::Unauthorized => "auth.magic_link.unauthorized",
        }
    }
}

impl core::fmt::Display for MagicLinkError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Store(error) => write!(formatter, "{error}"),
            Self::Invalid(detail) => write!(formatter, "invalid magic-link input: {detail}"),
            Self::RateLimited => formatter.write_str("magic-link request budget exhausted"),
            Self::Unauthorized => formatter.write_str("magic link is not valid"),
        }
    }
}

impl core::error::Error for MagicLinkError {}

impl From<StoreError> for MagicLinkError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

/// Contact-retirement failure.
#[derive(Debug)]
pub enum RetireError {
    /// Database failure.
    Store(StoreError),
    /// Not an active contact owned by the caller (unknown or another account).
    NotFound,
    /// Retiring this verified contact would leave no usable sign-in path.
    LastUsablePath,
}

impl core::fmt::Display for RetireError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Store(error) => write!(formatter, "{error}"),
            Self::NotFound => formatter.write_str("contact not found"),
            Self::LastUsablePath => {
                formatter.write_str("retiring would remove the last usable sign-in path")
            }
        }
    }
}

impl core::error::Error for RetireError {}

impl From<StoreError> for RetireError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<sqlx::Error> for RetireError {
    fn from(error: sqlx::Error) -> Self {
        Self::Store(StoreError::Database(error))
    }
}

impl From<sqlx::Error> for MagicLinkError {
    fn from(error: sqlx::Error) -> Self {
        Self::Store(StoreError::Database(error))
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
}

/// Normalize and validate an email address for lookup/storage.
///
/// This is deliberately conservative shape validation, not RFC 5322 completeness;
/// actual deliverability is established by the one-time verification link.
///
/// # Errors
/// Returns [`MagicLinkError::Invalid`] for empty/oversized/obviously malformed
/// addresses.
pub fn normalize_email(value: &str) -> Result<String, MagicLinkError> {
    let address = value.trim().to_lowercase();
    if !(3..=320).contains(&address.len()) {
        return Err(MagicLinkError::Invalid(
            "email length is invalid".to_owned(),
        ));
    }
    if address.chars().any(char::is_control) || address.chars().any(char::is_whitespace) {
        return Err(MagicLinkError::Invalid(
            "email contains whitespace or control characters".to_owned(),
        ));
    }
    let Some((local, domain)) = address.split_once('@') else {
        return Err(MagicLinkError::Invalid("email has no domain".to_owned()));
    };
    if local.is_empty() || domain.is_empty() || !domain.contains('.') {
        return Err(MagicLinkError::Invalid("email shape is invalid".to_owned()));
    }
    Ok(address)
}

/// Add a contact; `verified` is for a controlled administrative/test path only.
/// Ordinary enrollment must verify through a delivered one-time link.
///
/// # Errors
/// Returns [`MagicLinkError`] for invalid input, an unknown account or a duplicate
/// address.
pub async fn add_contact(
    pool: &PgPool,
    account: AccountId,
    email: &str,
    verified: bool,
    now: Timestamp,
) -> Result<PublicId<kind::Account>, MagicLinkError> {
    let address = normalize_email(email)?;
    let account_key: Option<(i64,)> = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
        .bind(account.public_id().as_uuid())
        .fetch_optional(pool)
        .await?;
    let (account_key,) = account_key.ok_or(MagicLinkError::Unauthorized)?;
    let public_id = PublicId::<kind::Account>::generate();
    sqlx::query(
        "INSERT INTO auth_contact \
         (public_id, account_id, kind, address, verified_at, created_at) \
         VALUES ($1, $2, 'email', $3, CASE WHEN $4 THEN to_timestamp($5::bigint / 1000.0) \
                                           ELSE NULL END, now())",
    )
    .bind(public_id.as_uuid())
    .bind(account_key)
    .bind(&address)
    .bind(verified)
    .bind(millis(now))
    .execute(pool)
    .await
    .map_err(|error| {
        if let sqlx::Error::Database(database_error) = &error
            && database_error.constraint() == Some("auth_contact_address_unique")
        {
            return MagicLinkError::Invalid("email is already registered".to_owned());
        }
        MagicLinkError::Store(StoreError::Database(error))
    })?;
    Ok(public_id)
}

/// A contact as exposed to its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactInfo {
    /// Public contact id.
    pub public_id: PublicId<kind::Account>,
    /// Internal key used by challenge rows.
    pub contact_id: i64,
    /// Normalized email.
    pub email: String,
    /// Whether a one-time verification completed.
    pub verified: bool,
}

struct VerifiedContact {
    account: AccountId,
    contact_id: i64,
    email: String,
}

async fn verified_contact(
    pool: &PgPool,
    address: &str,
) -> Result<Option<VerifiedContact>, MagicLinkError> {
    let row: Option<(Uuid, i64, String)> = sqlx::query_as(
        "SELECT a.public_id, c.id, c.address \
         FROM auth_contact c JOIN account a ON a.id = c.account_id \
         WHERE c.kind = 'email' AND c.address = $1 AND c.verified_at IS NOT NULL \
           AND c.retired_at IS NULL AND a.status = 'active'",
    )
    .bind(address)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(account, contact_id, email)| VerifiedContact {
        account: AccountId::from_public(PublicId::from_uuid(account)),
        contact_id,
        email,
    }))
}

async fn consume_budget(
    tx: &mut Transaction<'_, Postgres>,
    scope: &str,
    key: &str,
    policy: &MagicLinkPolicy,
    now: Timestamp,
) -> Result<bool, MagicLinkError> {
    let now_ms = millis(now);
    let window = (u64::try_from(now_ms).unwrap_or(0) / policy.window_ms) * policy.window_ms;
    let row: Option<(i32,)> = sqlx::query_as(
        "INSERT INTO auth_request_budget (scope, budget_key, window_start, requests) \
         VALUES ($4, $1, to_timestamp($2::bigint / 1000.0), 1) \
         ON CONFLICT (scope, budget_key, window_start) DO UPDATE \
         SET requests = auth_request_budget.requests + 1 \
         WHERE auth_request_budget.requests < $3 RETURNING requests",
    )
    .bind(key)
    .bind(i64::try_from(window).unwrap_or(i64::MAX))
    .bind(i32::try_from(policy.max_requests).unwrap_or(i32::MAX))
    .bind(scope)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.is_some())
}

/// Ensure an unverified contact for the account, or return the existing one.
///
/// A different account already owning the address is rejected.
///
/// # Errors
/// Returns [`MagicLinkError`] for invalid input, an unknown account, another
/// owner or database failure.
pub async fn ensure_contact(
    pool: &PgPool,
    account: AccountId,
    email: &str,
    now: Timestamp,
) -> Result<ContactInfo, MagicLinkError> {
    let address = normalize_email(email)?;
    let account_key: Option<(i64,)> = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
        .bind(account.public_id().as_uuid())
        .fetch_optional(pool)
        .await?;
    let (account_key,) = account_key.ok_or(MagicLinkError::Unauthorized)?;
    let existing: Option<(i64, Uuid, i64, bool, bool)> = sqlx::query_as(
        "SELECT c.id, c.public_id, c.account_id, c.verified_at IS NOT NULL, \
                c.retired_at IS NOT NULL \
         FROM auth_contact c WHERE c.kind = 'email' AND c.address = $1",
    )
    .bind(&address)
    .fetch_optional(pool)
    .await?;
    if let Some((contact_id, public_id, owner, verified, retired)) = existing {
        if owner != account_key {
            return Err(MagicLinkError::Invalid(
                "email is already registered to another account".to_owned(),
            ));
        }
        if retired {
            // Re-enrolling a retired address revives the same owning row, so the
            // global address uniqueness prevents another account from taking an
            // address the owner may later re-add. A fresh verification is required.
            sqlx::query(
                "UPDATE auth_contact SET retired_at = NULL, verified_at = NULL WHERE id = $1",
            )
            .bind(contact_id)
            .execute(pool)
            .await?;
            return Ok(ContactInfo {
                public_id: PublicId::from_uuid(public_id),
                contact_id,
                email: address,
                verified: false,
            });
        }
        return Ok(ContactInfo {
            public_id: PublicId::from_uuid(public_id),
            contact_id,
            email: address,
            verified,
        });
    }
    let public_id = PublicId::<kind::Account>::generate();
    let (contact_id,): (i64,) = sqlx::query_as(
        "INSERT INTO auth_contact (public_id, account_id, kind, address, created_at) \
         VALUES ($1, $2, 'email', $3, to_timestamp($4::bigint / 1000.0)) RETURNING id",
    )
    .bind(public_id.as_uuid())
    .bind(account_key)
    .bind(&address)
    .bind(millis(now))
    .fetch_one(pool)
    .await
    .map_err(|error| {
        if let sqlx::Error::Database(database_error) = &error
            && database_error.constraint() == Some("auth_contact_address_unique")
        {
            return MagicLinkError::Invalid(
                "email is already registered to another account".to_owned(),
            );
        }
        MagicLinkError::Store(StoreError::Database(error))
    })?;
    Ok(ContactInfo {
        public_id,
        contact_id,
        email: address,
        verified: false,
    })
}

/// List an account's contacts.
///
/// # Errors
/// Returns [`MagicLinkError`] for database failure.
pub async fn contacts(
    pool: &PgPool,
    account: AccountId,
) -> Result<Vec<ContactInfo>, MagicLinkError> {
    let rows: Vec<(Uuid, i64, String, bool)> = sqlx::query_as(
        "SELECT c.public_id, c.id, c.address, c.verified_at IS NOT NULL \
         FROM auth_contact c JOIN account a ON a.id = c.account_id \
         WHERE a.public_id = $1 AND c.retired_at IS NULL \
         ORDER BY c.created_at, c.id",
    )
    .bind(account.public_id().as_uuid())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(public_id, contact_id, email, verified)| ContactInfo {
            public_id: PublicId::from_uuid(public_id),
            contact_id,
            email,
            verified,
        })
        .collect())
}

/// Retire one active contact owned by the account.
///
/// Retired contacts receive no new sign-in, recovery or verification links, and
/// every pending one-time link for the contact is consumed in the same
/// transaction. A verified contact is protected by the last-usable-path rule:
/// retiring it is refused when no other verified contact, linked identity or
/// active passkey would remain. A per-account advisory lock serializes
/// concurrent retirements so two simultaneous requests cannot both consume the
/// final path.
///
/// # Errors
/// Returns [`RetireError::NotFound`] for an unknown or other-account contact,
/// [`RetireError::LastUsablePath`] for the final usable path or a database
/// failure.
pub async fn retire_contact(
    pool: &PgPool,
    account: AccountId,
    contact: PublicId<kind::Account>,
    now: Timestamp,
) -> Result<(), RetireError> {
    let at = millis(now);
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(account.public_id().to_hyphenated())
        .execute(&mut *tx)
        .await?;
    let row: Option<(i64, bool)> = sqlx::query_as(
        "SELECT c.id, c.verified_at IS NOT NULL \
         FROM auth_contact c JOIN account a ON a.id = c.account_id \
         WHERE c.public_id = $1 AND a.public_id = $2 AND c.retired_at IS NULL",
    )
    .bind(contact.as_uuid())
    .bind(account.public_id().as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((contact_id, verified)) = row else {
        return Err(RetireError::NotFound);
    };
    if verified {
        let remaining: (i64,) = sqlx::query_as(
            "SELECT \
               (SELECT count(*) FROM auth_contact c JOIN account a ON a.id = c.account_id \
                WHERE a.public_id = $1 AND c.verified_at IS NOT NULL \
                  AND c.retired_at IS NULL AND c.id <> $2) \
             + (SELECT count(*) FROM auth_external_identity i \
                JOIN account a ON a.id = i.account_id \
                WHERE a.public_id = $1 AND i.unlinked_at IS NULL) \
             + (SELECT count(*) FROM auth_passkey_credential c \
                JOIN account a ON a.id = c.account_id \
                WHERE a.public_id = $1 AND c.revoked_at IS NULL)",
        )
        .bind(account.public_id().as_uuid())
        .bind(contact_id)
        .fetch_one(&mut *tx)
        .await?;
        if remaining.0 == 0 {
            return Err(RetireError::LastUsablePath);
        }
    }
    sqlx::query(
        "UPDATE auth_contact SET retired_at = to_timestamp($2::bigint / 1000.0) \
         WHERE id = $1 AND retired_at IS NULL",
    )
    .bind(contact_id)
    .bind(at)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE auth_magic_link SET consumed_at = to_timestamp($2::bigint / 1000.0) \
         WHERE contact_id = $1 AND consumed_at IS NULL",
    )
    .bind(contact_id)
    .bind(at)
    .execute(&mut *tx)
    .await?;
    // ADR-0095: a retired contact must never remain the public profile's
    // displayed email. Clear the selection and switch display off atomically.
    sqlx::query(
        "UPDATE account_public_profile \
         SET public_email_contact_id = NULL, show_email = FALSE, updated_at = now() \
         WHERE public_email_contact_id = $1",
    )
    .bind(contact_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    super::management::record_event(
        pool,
        Some(account),
        &account.public_id().to_hyphenated(),
        "auth.contact.retire",
        Some(&contact.to_hyphenated()),
        "success",
        None,
    )
    .await?;
    Ok(())
}

/// Request a contact-verification link.
///
/// Returns `None` when the contact is already verified or the budget is exhausted.
///
/// # Errors
/// Returns [`MagicLinkError`] for invalid input or database failure.
pub async fn request_contact_verification(
    pool: &PgPool,
    account: AccountId,
    email: &str,
    policy: &MagicLinkPolicy,
    now: Timestamp,
) -> Result<Option<(String, String, Timestamp)>, MagicLinkError> {
    let contact = ensure_contact(pool, account, email, now).await?;
    if contact.verified {
        return Ok(None);
    }
    let mut tx = pool.begin().await?;
    if !consume_budget(
        &mut tx,
        "contact_verification",
        &contact.contact_id.to_string(),
        policy,
        now,
    )
    .await?
    {
        return Ok(None);
    }
    let token =
        SessionToken::generate().map_err(|error| MagicLinkError::Invalid(error.to_string()))?;
    let expires_at = Timestamp::from_millis(now.as_millis().saturating_add(policy.link_ttl_ms));
    sqlx::query(
        "INSERT INTO auth_magic_link \
         (public_id, account_id, contact_id, purpose, token_digest, binding_digest, \
          created_at, expires_at) \
         SELECT $1, a.id, $2, 'verify_contact', $3, NULL, \
                to_timestamp($4::bigint / 1000.0), to_timestamp($5::bigint / 1000.0) \
         FROM account a WHERE a.public_id = $6",
    )
    .bind(PublicId::<kind::Session>::generate().as_uuid())
    .bind(contact.contact_id)
    .bind(token.digest().to_hex())
    .bind(millis(now))
    .bind(millis(expires_at))
    .bind(account.public_id().as_uuid())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some((contact.email, token.expose().to_owned(), expires_at)))
}

/// Consume a contact-verification link and mark the contact verified.
///
/// # Errors
/// Returns [`MagicLinkError::Unauthorized`] for an unknown/expired/consumed or
/// wrong-purpose link and [`MagicLinkError`] for database failure.
pub async fn confirm_contact_verification(
    pool: &PgPool,
    token: &str,
    now: Timestamp,
) -> Result<(AccountId, String), MagicLinkError> {
    let digest = TokenDigest::of(token).to_hex();
    let mut tx = pool.begin().await?;
    let row: Option<(Uuid, i64, String)> = sqlx::query_as(
        "SELECT a.public_id, c.id, c.address FROM auth_magic_link l \
         JOIN account a ON a.id = l.account_id \
         JOIN auth_contact c ON c.id = l.contact_id \
         WHERE l.token_digest = $1 AND l.purpose = 'verify_contact' \
           AND l.consumed_at IS NULL AND c.verified_at IS NULL \
           AND c.retired_at IS NULL \
           AND l.expires_at > to_timestamp($2::bigint / 1000.0) \
         FOR UPDATE OF l",
    )
    .bind(&digest)
    .bind(millis(now))
    .fetch_optional(&mut *tx)
    .await?;
    let Some((account, contact_id, email)) = row else {
        return Err(MagicLinkError::Unauthorized);
    };
    sqlx::query(
        "UPDATE auth_magic_link SET consumed_at = to_timestamp($2::bigint / 1000.0) \
         WHERE token_digest = $1",
    )
    .bind(&digest)
    .bind(millis(now))
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE auth_contact SET verified_at = to_timestamp($2::bigint / 1000.0) WHERE id = $1",
    )
    .bind(contact_id)
    .bind(millis(now))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((AccountId::from_public(PublicId::from_uuid(account)), email))
}

/// Request a sign-in link for an email address.
///
/// Returns `Ok(None)` for unknown/unverified addresses or exhausted budget without
/// revealing which condition applied. Only a verified contact yields a token for
/// delivery.
///
/// # Errors
/// Returns [`MagicLinkError`] for malformed input or database failure.
pub async fn request_sign_in(
    pool: &PgPool,
    email: &str,
    binding: Option<&str>,
    policy: &MagicLinkPolicy,
    now: Timestamp,
) -> Result<Option<(String, String, Timestamp)>, MagicLinkError> {
    let address = normalize_email(email)?;
    let Some(contact) = verified_contact(pool, &address).await? else {
        return Ok(None);
    };
    let mut tx = pool.begin().await?;
    if !consume_budget(
        &mut tx,
        "magic_link_email",
        &contact.contact_id.to_string(),
        policy,
        now,
    )
    .await?
    {
        return Ok(None);
    }
    let token =
        SessionToken::generate().map_err(|error| MagicLinkError::Invalid(error.to_string()))?;
    let public_id = PublicId::<kind::Session>::generate();
    let binding_digest = binding.map(|value| sha256_hex(value.as_bytes()));
    if let Some(value) = &binding_digest
        && value.len() != 64
    {
        return Err(MagicLinkError::Invalid("binding is invalid".to_owned()));
    }
    let expires_at = Timestamp::from_millis(now.as_millis().saturating_add(policy.link_ttl_ms));
    sqlx::query(
        "INSERT INTO auth_magic_link \
         (public_id, account_id, contact_id, purpose, token_digest, binding_digest, \
          created_at, expires_at) \
         SELECT $1, a.id, $2, 'sign_in', $3, $4, to_timestamp($5::bigint / 1000.0), \
                to_timestamp($6::bigint / 1000.0) \
         FROM account a WHERE a.public_id = $7",
    )
    .bind(public_id.as_uuid())
    .bind(contact.contact_id)
    .bind(token.digest().to_hex())
    .bind(binding_digest)
    .bind(millis(now))
    .bind(millis(expires_at))
    .bind(contact.account.public_id().as_uuid())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some((contact.email, token.expose().to_owned(), expires_at)))
}

/// Request an account-recovery link for a verified contact.
///
/// Returns `None` for unknown/unverified addresses or exhausted budget.
///
/// # Errors
/// Returns [`MagicLinkError`] for malformed input or database failure.
pub async fn request_recovery(
    pool: &PgPool,
    email: &str,
    binding: Option<&str>,
    policy: &MagicLinkPolicy,
    now: Timestamp,
) -> Result<Option<(String, String, Timestamp)>, MagicLinkError> {
    let address = normalize_email(email)?;
    let Some(contact) = verified_contact(pool, &address).await? else {
        return Ok(None);
    };
    let mut tx = pool.begin().await?;
    if !consume_budget(
        &mut tx,
        "recovery_email",
        &contact.contact_id.to_string(),
        policy,
        now,
    )
    .await?
    {
        return Ok(None);
    }
    let token =
        SessionToken::generate().map_err(|error| MagicLinkError::Invalid(error.to_string()))?;
    let binding_digest = binding.map(|value| sha256_hex(value.as_bytes()));
    let expires_at = Timestamp::from_millis(now.as_millis().saturating_add(policy.link_ttl_ms));
    sqlx::query(
        "INSERT INTO auth_magic_link \
         (public_id, account_id, contact_id, purpose, token_digest, binding_digest, \
          created_at, expires_at) \
         SELECT $1, a.id, $2, 'recovery', $3, $4, to_timestamp($5::bigint / 1000.0), \
                to_timestamp($6::bigint / 1000.0) \
         FROM account a WHERE a.public_id = $7",
    )
    .bind(PublicId::<kind::Session>::generate().as_uuid())
    .bind(contact.contact_id)
    .bind(token.digest().to_hex())
    .bind(binding_digest)
    .bind(millis(now))
    .bind(millis(expires_at))
    .bind(contact.account.public_id().as_uuid())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some((contact.email, token.expose().to_owned(), expires_at)))
}

/// Consume a recovery link and return its account.
///
/// # Errors
/// Returns [`MagicLinkError::Unauthorized`] for unknown/expired/consumed or
/// binding-mismatched links and [`MagicLinkError`] for database failure.
pub async fn confirm_recovery(
    pool: &PgPool,
    token: &str,
    binding: Option<&str>,
    now: Timestamp,
) -> Result<AccountId, MagicLinkError> {
    let mut tx = pool.begin().await?;
    let account = consume_recovery_in_tx(&mut tx, token, binding, now).await?;
    tx.commit().await?;
    Ok(account)
}

/// Consume a recovery link inside an existing transaction.
///
/// The row is locked and validated against an active account, so a caller can
/// consume the link, revoke prior families and issue the replacement session in
/// one transaction. No restoration is needed: any later failure rolls the
/// consumption back.
///
/// # Errors
/// Returns [`MagicLinkError::Unauthorized`] for unknown/expired/consumed,
/// wrong-purpose or binding-mismatched links and [`MagicLinkError`] for database
/// failure.
pub async fn consume_recovery_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    token: &str,
    binding: Option<&str>,
    now: Timestamp,
) -> Result<AccountId, MagicLinkError> {
    let digest = TokenDigest::of(token).to_hex();
    let binding_digest = binding.map(|value| sha256_hex(value.as_bytes()));
    let row: Option<(Uuid,)> = sqlx::query_as(
        "SELECT a.public_id FROM auth_magic_link l \
         JOIN account a ON a.id = l.account_id \
         JOIN auth_contact c ON c.id = l.contact_id \
         WHERE l.token_digest = $1 AND l.purpose = 'recovery' AND l.consumed_at IS NULL \
           AND c.retired_at IS NULL AND a.status = 'active' \
           AND l.expires_at > to_timestamp($2::bigint / 1000.0) \
           AND ((l.binding_digest IS NULL AND $3::text IS NULL) \
                OR l.binding_digest = $3) \
         FOR UPDATE OF l",
    )
    .bind(&digest)
    .bind(millis(now))
    .bind(&binding_digest)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((account,)) = row else {
        return Err(MagicLinkError::Unauthorized);
    };
    sqlx::query(
        "UPDATE auth_magic_link SET consumed_at = to_timestamp($2::bigint / 1000.0) \
         WHERE token_digest = $1 AND consumed_at IS NULL",
    )
    .bind(&digest)
    .bind(millis(now))
    .execute(&mut **tx)
    .await?;
    Ok(AccountId::from_public(PublicId::from_uuid(account)))
}

/// Consume a sign-in link and return its account.
///
/// # Errors
/// Returns [`MagicLinkError::Unauthorized`] for unknown, expired, consumed or
/// binding-mismatched links and [`MagicLinkError`] for database failure.
pub async fn confirm_sign_in(
    pool: &PgPool,
    token: &str,
    binding: Option<&str>,
    now: Timestamp,
) -> Result<AccountId, MagicLinkError> {
    let mut tx = pool.begin().await?;
    let account = consume_sign_in_in_tx(&mut tx, token, binding, now).await?;
    tx.commit().await?;
    Ok(account)
}

/// Consume a sign-in link inside an existing transaction.
///
/// # Errors
/// Returns [`MagicLinkError::Unauthorized`] for unknown/expired/consumed,
/// wrong-purpose, retired-contact or binding-mismatched links, and
/// [`MagicLinkError`] for database failure.
pub async fn consume_sign_in_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    token: &str,
    binding: Option<&str>,
    now: Timestamp,
) -> Result<AccountId, MagicLinkError> {
    let digest = TokenDigest::of(token).to_hex();
    let binding_digest = binding.map(|value| sha256_hex(value.as_bytes()));
    let row: Option<(Uuid,)> = sqlx::query_as(
        "SELECT a.public_id FROM auth_magic_link l \
         JOIN account a ON a.id = l.account_id \
         JOIN auth_contact c ON c.id = l.contact_id \
         WHERE l.token_digest = $1 AND l.purpose = 'sign_in' AND l.consumed_at IS NULL \
           AND c.retired_at IS NULL AND a.status = 'active' \
           AND l.expires_at > to_timestamp($2::bigint / 1000.0) \
           AND ((l.binding_digest IS NULL AND $3::text IS NULL) \
                OR l.binding_digest = $3) \
         FOR UPDATE OF l",
    )
    .bind(&digest)
    .bind(millis(now))
    .bind(&binding_digest)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((account,)) = row else {
        return Err(MagicLinkError::Unauthorized);
    };
    sqlx::query(
        "UPDATE auth_magic_link SET consumed_at = to_timestamp($2::bigint / 1000.0) \
         WHERE token_digest = $1 AND consumed_at IS NULL",
    )
    .bind(&digest)
    .bind(millis(now))
    .execute(&mut **tx)
    .await?;
    Ok(AccountId::from_public(PublicId::from_uuid(account)))
}
