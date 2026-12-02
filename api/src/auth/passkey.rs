//! Passkey credential registry and protected public-key objects (S3-01).
//!
//! WebAuthn assertion/attestation validation is not implemented yet. This module
//! establishes the storage and lifecycle boundary: public-key bytes are protected
//! files, PostgreSQL stores only digest/path/dimensions, and credential ids are
//! opaque non-secret lookup keys.

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::session::AccountId;
use super::token::SessionToken;
use crate::storage::Volume;
use crate::store::StoreError;

/// Protected object reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtectedObject {
    /// Public id.
    pub public_id: PublicId<kind::AuthObject>,
    /// Account owner.
    pub account: AccountId,
    /// Digest.
    pub digest: String,
    /// Volume key.
    pub volume_id: i64,
    /// Relative path.
    pub relative_path: String,
    /// Byte size.
    pub byte_size: u64,
}

/// Credential metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasskeyInfo {
    /// Public id.
    pub public_id: PublicId<kind::PasskeyCredential>,
    /// Opaque credential id.
    pub credential_id: String,
    /// Protected object key.
    pub object_id: PublicId<kind::AuthObject>,
    /// Signature counter.
    pub sign_count: i64,
    /// Transports.
    pub transports: Option<String>,
    /// AAGUID.
    pub aaguid: Option<String>,
    /// Backup eligibility/state.
    pub backed_up: bool,
    /// Revoked.
    pub revoked: bool,
    /// Account/operator supplied label.
    pub label: Option<String>,
    /// Creation epoch milliseconds.
    pub created_at_ms: i64,
    /// Last verified assertion epoch milliseconds.
    pub last_used_at_ms: Option<i64>,
}

/// Passkey storage failure.
#[derive(Debug)]
pub enum PasskeyError {
    /// Database failure.
    Store(StoreError),
    /// Invalid input.
    Invalid(String),
    /// Unknown object/credential.
    NotFound,
    /// Duplicate credential id or unavailable object.
    Conflict,
    /// Removing this credential would leave no usable authentication path.
    LastUsablePath,
}

impl core::fmt::Display for PasskeyError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Store(error) => write!(formatter, "{error}"),
            Self::Invalid(detail) => write!(formatter, "invalid passkey input: {detail}"),
            Self::NotFound => formatter.write_str("passkey object/credential not found"),
            Self::Conflict => formatter.write_str("passkey credential/object conflict"),
            Self::LastUsablePath => {
                formatter.write_str("removing this passkey would remove the last usable path")
            }
        }
    }
}

impl core::error::Error for PasskeyError {}

impl From<StoreError> for PasskeyError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<sqlx::Error> for PasskeyError {
    fn from(error: sqlx::Error) -> Self {
        Self::Store(StoreError::Database(error))
    }
}

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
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

fn hex_16(value: &str) -> Option<[u8; 16]> {
    if value.len() != 32 {
        return None;
    }
    let mut out = [0_u8; 16];
    let mut bytes = value.as_bytes().iter();
    for byte in &mut out {
        let pair = [*bytes.next()?, *bytes.next()?];
        *byte = u8::from_str_radix(std::str::from_utf8(&pair).ok()?, 16).ok()?;
    }
    Some(out)
}

fn valid_credential_id(value: &str) -> bool {
    (8..=512).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

async fn account_key(pool: &PgPool, account: AccountId) -> Result<i64, PasskeyError> {
    let row: Option<(i64,)> = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
        .bind(account.public_id().as_uuid())
        .fetch_optional(pool)
        .await?;
    row.map(|(id,)| id).ok_or(PasskeyError::NotFound)
}

/// Publish a protected passkey public-key object and reference it.
///
/// # Errors
/// Returns [`PasskeyError`] for storage, invalid account or database failure.
pub async fn store_object(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    account: AccountId,
    bytes: &[u8],
    now: Timestamp,
) -> Result<ProtectedObject, PasskeyError> {
    if bytes.is_empty() || bytes.len() > 16 * 1024 {
        return Err(PasskeyError::Invalid(
            "protected object must be 1..16 KiB".to_owned(),
        ));
    }
    let key = account_key(pool, account).await?;
    let digest = sha256_hex(bytes);
    let published = volume
        .publish_auxiliary(volume.owner_epoch(), "auth", "cbor", &digest, bytes)
        .map_err(|error| PasskeyError::Invalid(error.to_string()))?;
    let public_id = PublicId::<kind::AuthObject>::generate();
    sqlx::query(
        "INSERT INTO auth_protected_object \
         (public_id, account_id, purpose, content_digest, storage_volume_id, \
          relative_path, byte_size, created_at) \
         VALUES ($1, $2, 'passkey', $3, $4, $5, $6, to_timestamp($7::bigint / 1000.0))",
    )
    .bind(public_id.as_uuid())
    .bind(key)
    .bind(&digest)
    .bind(volume_id)
    .bind(&published.relative_path)
    .bind(i64::try_from(bytes.len()).unwrap_or(i64::MAX))
    .bind(millis(now))
    .execute(pool)
    .await?;
    Ok(ProtectedObject {
        public_id,
        account,
        digest,
        volume_id,
        relative_path: published.relative_path,
        byte_size: u64::try_from(bytes.len()).unwrap_or(0),
    })
}

/// Retire a protected object that was published for a registration which then
/// failed. The row is retired so no credential can reference it; storage garbage
/// collection reclaims the unreferenced auxiliary file.
///
/// # Errors
/// Returns [`PasskeyError`] for database failure.
pub async fn retire_object(
    pool: &PgPool,
    public_id: PublicId<kind::AuthObject>,
    now: Timestamp,
) -> Result<bool, PasskeyError> {
    let updated = sqlx::query(
        "UPDATE auth_protected_object SET retired_at = to_timestamp($2::bigint / 1000.0) \
         WHERE public_id = $1 AND retired_at IS NULL",
    )
    .bind(public_id.as_uuid())
    .bind(millis(now))
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

/// Register a credential pointing at a protected public-key object.
///
/// # Errors
/// Returns [`PasskeyError::Conflict`] for a duplicate credential id or an object
/// not owned by the account, and [`PasskeyError`] for invalid input/database
/// failure.
#[allow(clippy::too_many_arguments)] // explicit credential metadata
pub async fn register(
    pool: &PgPool,
    account: AccountId,
    credential_id: &str,
    object: PublicId<kind::AuthObject>,
    transports: Option<&str>,
    aaguid: Option<&str>,
    backed_up: bool,
    sign_count: i64,
    now: Timestamp,
) -> Result<PasskeyInfo, PasskeyError> {
    if !valid_credential_id(credential_id) {
        return Err(PasskeyError::Invalid(
            "credential id must be base64url-like (8..512)".to_owned(),
        ));
    }
    let key = account_key(pool, account).await?;
    let object_key: Option<(i64,)> = sqlx::query_as(
        "SELECT id FROM auth_protected_object \
         WHERE public_id = $1 AND account_id = $2 AND purpose = 'passkey' \
           AND retired_at IS NULL",
    )
    .bind(object.as_uuid())
    .bind(key)
    .fetch_optional(pool)
    .await?;
    let Some((object_key,)) = object_key else {
        return Err(PasskeyError::Conflict);
    };
    let public_id = PublicId::<kind::PasskeyCredential>::generate();
    let result = sqlx::query(
        "INSERT INTO auth_passkey_credential \
         (public_id, account_id, credential_id, public_key_object_id, transports, \
          aaguid, backed_up, sign_count, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, to_timestamp($9::bigint / 1000.0))",
    )
    .bind(public_id.as_uuid())
    .bind(key)
    .bind(credential_id)
    .bind(object_key)
    .bind(transports)
    .bind(aaguid)
    .bind(backed_up)
    .bind(sign_count)
    .bind(millis(now))
    .execute(pool)
    .await;
    if let Err(error) = result {
        if let sqlx::Error::Database(database_error) = &error
            && database_error.constraint() == Some("auth_passkey_credential_id_unique")
        {
            return Err(PasskeyError::Conflict);
        }
        return Err(PasskeyError::Store(StoreError::Database(error)));
    }
    Ok(PasskeyInfo {
        public_id,
        credential_id: credential_id.to_owned(),
        object_id: object,
        sign_count,
        transports: transports.map(str::to_owned),
        aaguid: aaguid.map(str::to_owned),
        backed_up,
        revoked: false,
        label: None,
        created_at_ms: millis(now),
        last_used_at_ms: None,
    })
}

/// List active credentials for an account.
///
type RawCredential = (
    Uuid,
    String,
    Uuid,
    i64,
    Option<String>,
    Option<String>,
    bool,
    Option<String>,
    i64,
    Option<i64>,
);

/// # Errors
/// Returns [`PasskeyError`] for database failure.
pub async fn list(pool: &PgPool, account: AccountId) -> Result<Vec<PasskeyInfo>, PasskeyError> {
    let rows: Vec<RawCredential> = sqlx::query_as(
        "SELECT c.public_id, c.credential_id, o.public_id, c.sign_count, \
                    c.transports, c.aaguid, c.backed_up, c.label, \
                    (EXTRACT(EPOCH FROM c.created_at) * 1000)::bigint, \
                    (EXTRACT(EPOCH FROM c.last_used_at) * 1000)::bigint \
             FROM auth_passkey_credential c \
             JOIN auth_protected_object o ON o.id = c.public_key_object_id \
             JOIN account a ON a.id = c.account_id \
             WHERE a.public_id = $1 AND c.revoked_at IS NULL ORDER BY c.created_at, c.id",
    )
    .bind(account.public_id().as_uuid())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                public_id,
                credential_id,
                object_id,
                sign_count,
                transports,
                aaguid,
                backed_up,
                label,
                created_at_ms,
                last_used_at_ms,
            )| {
                PasskeyInfo {
                    public_id: PublicId::from_uuid(public_id),
                    credential_id,
                    object_id: PublicId::from_uuid(object_id),
                    sign_count,
                    transports,
                    aaguid,
                    backed_up,
                    revoked: false,
                    label,
                    created_at_ms,
                    last_used_at_ms,
                }
            },
        )
        .collect())
}

/// Revoke one credential and retire its protected object.
///
/// # Errors
/// Returns [`PasskeyError::NotFound`] when the account does not own an active
/// credential and [`PasskeyError`] for database failure.
pub async fn revoke(
    pool: &PgPool,
    account: AccountId,
    credential: PublicId<kind::PasskeyCredential>,
    now: Timestamp,
) -> Result<(), PasskeyError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(account.public_id().to_hyphenated())
        .execute(&mut *tx)
        .await?;
    let row: Option<(i64, i64)> = sqlx::query_as(
        "SELECT c.id, c.public_key_object_id FROM auth_passkey_credential c \
         JOIN account a ON a.id = c.account_id \
         WHERE c.public_id = $1 AND a.public_id = $2 AND c.revoked_at IS NULL",
    )
    .bind(credential.as_uuid())
    .bind(account.public_id().as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((id, object_id)) = row else {
        return Err(PasskeyError::NotFound);
    };
    // Serialize every authentication-method removal on the same per-account key
    // used by contact retirement and identity unlinking, then re-count inside the
    // transaction. Two concurrent removals can no longer each observe the other
    // method and collectively remove every usable path.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(account.public_id().to_hyphenated())
        .execute(&mut *tx)
        .await?;
    let remaining: (i64,) = sqlx::query_as(
        "SELECT \
           (SELECT count(*) FROM auth_contact c JOIN account a ON a.id = c.account_id \
            WHERE a.public_id = $1 AND c.verified_at IS NOT NULL \
              AND c.retired_at IS NULL) \
         + (SELECT count(*) FROM auth_external_identity i \
            JOIN account a ON a.id = i.account_id \
            WHERE a.public_id = $1 AND i.unlinked_at IS NULL) \
         + (SELECT count(*) FROM auth_passkey_credential c \
            JOIN account a ON a.id = c.account_id \
            WHERE a.public_id = $1 AND c.revoked_at IS NULL AND c.id <> $2)",
    )
    .bind(account.public_id().as_uuid())
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if remaining.0 == 0 {
        return Err(PasskeyError::LastUsablePath);
    }
    let at = millis(now);
    sqlx::query(
        "UPDATE auth_passkey_credential SET revoked_at = to_timestamp($2::bigint / 1000.0) \
         WHERE id = $1",
    )
    .bind(id)
    .bind(at)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE auth_protected_object SET retired_at = to_timestamp($2::bigint / 1000.0) \
         WHERE id = $1",
    )
    .bind(object_id)
    .bind(at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Read protected public-key bytes for verification.
///
/// # Errors
/// Returns [`PasskeyError::NotFound`] for a missing object and [`PasskeyError`] for
/// storage/I/O failure.
pub async fn read_object(
    pool: &PgPool,
    volume_lookup: impl FnOnce(i64) -> Option<Volume>,
    object: PublicId<kind::AuthObject>,
) -> Result<Vec<u8>, PasskeyError> {
    let row: Option<(i64, String)> = sqlx::query_as(
        "SELECT storage_volume_id, relative_path FROM auth_protected_object \
         WHERE public_id = $1",
    )
    .bind(object.as_uuid())
    .fetch_optional(pool)
    .await?;
    let Some((volume_id, relative_path)) = row else {
        return Err(PasskeyError::NotFound);
    };
    let volume = volume_lookup(volume_id).ok_or(PasskeyError::NotFound)?;
    volume
        .read_object(&relative_path)
        .map_err(|error| PasskeyError::Invalid(error.to_string()))
}

/// Store a short-lived WebAuthn ceremony state, replacing an active one.
///
/// # Errors
/// Returns [`PasskeyError`] for unknown account/database failure.
pub async fn store_ceremony(
    pool: &PgPool,
    account: AccountId,
    purpose: &str,
    state_json: &str,
    now: Timestamp,
    ttl_ms: u64,
) -> Result<(), PasskeyError> {
    if !matches!(purpose, "register" | "authenticate" | "step_up") {
        return Err(PasskeyError::Invalid("unknown ceremony purpose".to_owned()));
    }
    let key = account_key(pool, account).await?;
    let expires = Timestamp::from_millis(now.as_millis().saturating_add(ttl_ms));
    let mut tx = pool.begin().await?;
    sqlx::query(
        "UPDATE auth_passkey_ceremony SET consumed_at = now() \
         WHERE account_id = $1 AND purpose = $2 AND consumed_at IS NULL",
    )
    .bind(key)
    .bind(purpose)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO auth_passkey_ceremony \
         (public_id, account_id, purpose, state_json, created_at, expires_at) \
         VALUES ($1, $2, $3, $4, to_timestamp($5::bigint / 1000.0), \
                 to_timestamp($6::bigint / 1000.0))",
    )
    .bind(PublicId::<kind::PasskeyCredential>::generate().as_uuid())
    .bind(key)
    .bind(purpose)
    .bind(state_json)
    .bind(millis(now))
    .bind(millis(expires))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Consume the active ceremony state for an account/purpose.
///
/// # Errors
/// Returns [`PasskeyError`] for database failure.
pub async fn consume_ceremony(
    pool: &PgPool,
    account: AccountId,
    purpose: &str,
    now: Timestamp,
) -> Result<Option<String>, PasskeyError> {
    let row: Option<(String,)> = sqlx::query_as(
        "UPDATE auth_passkey_ceremony c SET consumed_at = to_timestamp($3::bigint / 1000.0) \
         FROM account a WHERE a.id = c.account_id AND a.public_id = $1 AND c.purpose = $2 \
           AND c.consumed_at IS NULL AND c.expires_at > to_timestamp($3::bigint / 1000.0) \
         RETURNING c.state_json",
    )
    .bind(account.public_id().as_uuid())
    .bind(purpose)
    .bind(millis(now))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(state,)| state))
}

type RawCredentialRow = (String, i64, Option<String>, Option<String>, i64, String);

/// Load active credentials in the shape required by passkey-auth.
///
/// # Errors
/// Returns [`PasskeyError`] for database/storage failure.
pub async fn webauthn_credentials(
    pool: &PgPool,
    account: AccountId,
    volume_lookup: impl Fn(i64) -> Option<Volume>,
) -> Result<Vec<passkey_auth::PasskeyCredential>, PasskeyError> {
    let rows: Vec<RawCredentialRow> = sqlx::query_as(
        "SELECT c.credential_id, c.sign_count, c.transports, c.aaguid, \
                o.storage_volume_id, o.relative_path \
         FROM auth_passkey_credential c \
         JOIN auth_protected_object o ON o.id = c.public_key_object_id \
         JOIN account a ON a.id = c.account_id \
         WHERE a.public_id = $1 AND c.revoked_at IS NULL AND o.retired_at IS NULL",
    )
    .bind(account.public_id().as_uuid())
    .fetch_all(pool)
    .await?;
    let mut credentials = Vec::with_capacity(rows.len());
    for (credential_id, counter, transports, aaguid, volume_id, relative_path) in rows {
        let id = passkey_auth::CredentialId::from_b64url(&credential_id)
            .map_err(|error| PasskeyError::Invalid(error.to_string()))?;
        let volume = volume_lookup(volume_id).ok_or(PasskeyError::NotFound)?;
        let bytes = volume
            .read_object(&relative_path)
            .map_err(|error| PasskeyError::Invalid(error.to_string()))?;
        let mut credential = passkey_auth::PasskeyCredential::new(
            id,
            passkey_auth::CosePublicKey(bytes),
            u32::try_from(counter).unwrap_or(0),
        );
        credential.transports = transports.map_or_else(Vec::new, |value| {
            value.split(',').map(str::to_owned).collect()
        });
        if let Some(fixed) = aaguid.as_deref().and_then(hex_16) {
            credential.aaguid = fixed;
        }
        credentials.push(credential);
    }
    Ok(credentials)
}

/// Persist the counter/backup flags after a verified assertion.
///
/// # Errors
/// Returns [`PasskeyError::NotFound`] for an unknown active credential and
/// [`PasskeyError`] for database failure.
pub async fn update_authentication(
    pool: &PgPool,
    account: AccountId,
    credential_id: &str,
    sign_count: i64,
    backed_up: bool,
    now: Timestamp,
) -> Result<(), PasskeyError> {
    let mut tx = pool.begin().await?;
    update_authentication_in_tx(&mut tx, account, credential_id, sign_count, backed_up, now)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Advance a credential counter inside an existing transaction.
///
/// The caller issues the replacement session in the same transaction, so a
/// failed grant does not advance the counter and a committed grant always has
/// its counter update.
///
/// # Errors
/// Returns [`PasskeyError::NotFound`] for an unknown active credential and
/// [`PasskeyError`] for database failure.
pub async fn update_authentication_in_tx(
    executor: &mut sqlx::PgConnection,
    account: AccountId,
    credential_id: &str,
    sign_count: i64,
    backed_up: bool,
    now: Timestamp,
) -> Result<(), PasskeyError> {
    let updated = sqlx::query(
        "UPDATE auth_passkey_credential c SET sign_count = $3, backed_up = $4, \
                last_used_at = to_timestamp($5::bigint / 1000.0) \
         FROM account a WHERE a.id = c.account_id AND a.public_id = $1 \
           AND c.credential_id = $2 AND c.revoked_at IS NULL",
    )
    .bind(account.public_id().as_uuid())
    .bind(credential_id)
    .bind(sign_count)
    .bind(backed_up)
    .bind(millis(now))
    .execute(&mut *executor)
    .await?;
    if updated.rows_affected() == 1 {
        Ok(())
    } else {
        Err(PasskeyError::NotFound)
    }
}

/// Set or clear the display label of an active credential owned by the account.
///
/// # Errors
/// Returns [`PasskeyError::Invalid`] for an over-long label,
/// [`PasskeyError::NotFound`] for an unknown credential and [`PasskeyError`] for
/// database failure.
pub async fn set_label(
    pool: &PgPool,
    account: AccountId,
    credential: PublicId<kind::PasskeyCredential>,
    label: Option<&str>,
) -> Result<(), PasskeyError> {
    let label = label.map(str::trim).filter(|value| !value.is_empty());
    if let Some(value) = label
        && value.chars().count() > 100
    {
        return Err(PasskeyError::Invalid(
            "label must be at most 100 characters".to_owned(),
        ));
    }
    let updated = sqlx::query(
        "UPDATE auth_passkey_credential c SET label = $3 \
         FROM account a WHERE a.id = c.account_id AND a.public_id = $1 \
           AND c.public_id = $2 AND c.revoked_at IS NULL",
    )
    .bind(account.public_id().as_uuid())
    .bind(credential.as_uuid())
    .bind(label)
    .execute(pool)
    .await?;
    if updated.rows_affected() == 1 {
        Ok(())
    } else {
        Err(PasskeyError::NotFound)
    }
}

/// Store a discoverable sign-in ceremony keyed by its cookie token digest.
///
/// # Errors
/// Returns [`PasskeyError`] for database failure.
pub async fn store_sign_in_ceremony(
    pool: &PgPool,
    token: &str,
    state_json: &str,
    now: Timestamp,
    ttl_ms: u64,
) -> Result<(), PasskeyError> {
    let token = SessionToken::parse(token)
        .map_err(|_| PasskeyError::Invalid("ceremony token must be 64 hex".to_owned()))?;
    let expires = Timestamp::from_millis(now.as_millis().saturating_add(ttl_ms));
    sqlx::query(
        "INSERT INTO auth_passkey_sign_in \
         (public_id, state_digest, state_json, created_at, expires_at) \
         VALUES ($1, $2, $3, to_timestamp($4::bigint / 1000.0), \
                 to_timestamp($5::bigint / 1000.0))",
    )
    .bind(PublicId::<kind::PasskeyCredential>::generate().as_uuid())
    .bind(token.digest().to_hex())
    .bind(state_json)
    .bind(millis(now))
    .bind(millis(expires))
    .execute(pool)
    .await?;
    Ok(())
}

/// Consume a discoverable sign-in ceremony by cookie token.
///
/// # Errors
/// Returns [`PasskeyError`] for database failure.
pub async fn consume_sign_in_ceremony(
    pool: &PgPool,
    token: &str,
    now: Timestamp,
) -> Result<Option<String>, PasskeyError> {
    let token = SessionToken::parse(token)
        .map_err(|_| PasskeyError::Invalid("ceremony token must be 64 hex".to_owned()))?;
    let row: Option<(String,)> = sqlx::query_as(
        "UPDATE auth_passkey_sign_in SET consumed_at = to_timestamp($2::bigint / 1000.0) \
         WHERE state_digest = $1 AND consumed_at IS NULL \
           AND expires_at > to_timestamp($2::bigint / 1000.0) \
         RETURNING state_json",
    )
    .bind(token.digest().to_hex())
    .bind(millis(now))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(state,)| state))
}

type SignInCredentialRow = (Uuid, i64, Option<String>, Option<String>, i64, String);

/// Load one active credential by wire id across accounts for discoverable sign-in.
///
/// # Errors
/// Returns [`PasskeyError`] for database/storage failure.
pub async fn webauthn_credential_by_id(
    pool: &PgPool,
    credential_id: &str,
    volume_lookup: impl Fn(i64) -> Option<Volume>,
) -> Result<Option<(AccountId, passkey_auth::PasskeyCredential)>, PasskeyError> {
    let row: Option<SignInCredentialRow> = sqlx::query_as(
        "SELECT a.public_id, c.sign_count, c.transports, c.aaguid, \
                o.storage_volume_id, o.relative_path \
         FROM auth_passkey_credential c \
         JOIN auth_protected_object o ON o.id = c.public_key_object_id \
         JOIN account a ON a.id = c.account_id \
         WHERE c.credential_id = $1 AND c.revoked_at IS NULL AND o.retired_at IS NULL",
    )
    .bind(credential_id)
    .fetch_optional(pool)
    .await?;
    let Some((account, counter, transports, aaguid, volume_id, relative_path)) = row else {
        return Ok(None);
    };
    let id = passkey_auth::CredentialId::from_b64url(credential_id)
        .map_err(|error| PasskeyError::Invalid(error.to_string()))?;
    let volume = volume_lookup(volume_id).ok_or(PasskeyError::NotFound)?;
    let bytes = volume
        .read_object(&relative_path)
        .map_err(|error| PasskeyError::Invalid(error.to_string()))?;
    let mut credential = passkey_auth::PasskeyCredential::new(
        id,
        passkey_auth::CosePublicKey(bytes),
        u32::try_from(counter).unwrap_or(0),
    );
    credential.transports = transports.map_or_else(Vec::new, |value| {
        value.split(',').map(str::to_owned).collect()
    });
    if let Some(fixed) = aaguid.as_deref().and_then(hex_16) {
        credential.aaguid = fixed;
    }
    Ok(Some((
        AccountId::from_public(PublicId::from_uuid(account)),
        credential,
    )))
}
