//! Compatibility credential storage for protocol adapters.

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;

/// Maximum active credentials per account and protocol.
pub const MAX_ACTIVE_PER_PROTOCOL: i64 = 20;

/// Created credential; the secret is returned once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedCredential {
    /// Public id.
    pub public_id: PublicId<kind::Operation>,
    /// One-time secret.
    pub secret: String,
    /// Account username (public id).
    pub username: String,
    /// Protocol.
    pub protocol: String,
    /// Label.
    pub label: String,
    /// Created epoch milliseconds.
    pub created_at_ms: i64,
}

/// Credential inventory row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialSummary {
    /// Public id.
    pub public_id: PublicId<kind::Operation>,
    /// Protocol.
    pub protocol: String,
    /// Label.
    pub label: String,
    /// Created epoch milliseconds.
    pub created_at_ms: i64,
    /// Last used epoch milliseconds.
    pub last_used_ms: Option<i64>,
    /// Revoked.
    pub revoked: bool,
}

fn digest(secret: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(secret.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in hasher.finalize() {
        use core::fmt::Write;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
}

/// Generate a 256-bit secret encoded as 64 lowercase hex characters.
fn generate_secret() -> Result<String, StoreError> {
    let token = crate::auth::SessionToken::generate()
        .map_err(|error| StoreError::InvalidInput(error.to_string()))?;
    Ok(token.expose().to_owned())
}

/// Create a credential for one account and protocol.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for a bad protocol/label/budget and
/// [`StoreError`] for database failure.
pub async fn create(
    pool: &PgPool,
    account: Uuid,
    protocol: &str,
    label: &str,
    now: Timestamp,
) -> Result<CreatedCredential, StoreError> {
    if !matches!(protocol, "subsonic" | "jellyfin") {
        return Err(StoreError::InvalidInput(
            "protocol must be subsonic or jellyfin".to_owned(),
        ));
    }
    let label = label.trim();
    if label.is_empty() || label.chars().count() > 100 {
        return Err(StoreError::InvalidInput(
            "label must be 1-100 characters".to_owned(),
        ));
    }
    let account_key: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM account WHERE public_id = $1 AND status = 'active'")
            .bind(account)
            .fetch_optional(pool)
            .await?;
    let Some((account_key,)) = account_key else {
        return Err(StoreError::NotFound);
    };
    let active: (i64,) = sqlx::query_as(
        "SELECT count(*)::bigint FROM compatibility_credential \
         WHERE account_id = $1 AND protocol = $2 AND revoked_at IS NULL",
    )
    .bind(account_key)
    .bind(protocol)
    .fetch_one(pool)
    .await?;
    if active.0 >= MAX_ACTIVE_PER_PROTOCOL {
        return Err(StoreError::InvalidInput(format!(
            "at most {MAX_ACTIVE_PER_PROTOCOL} active {protocol} credentials are allowed"
        )));
    }
    let secret = generate_secret()?;
    let public_id = PublicId::<kind::Operation>::generate();
    sqlx::query(
        "INSERT INTO compatibility_credential \
         (public_id, account_id, protocol, label, secret_digest, created_at) \
         VALUES ($1, $2, $3, $4, $5, to_timestamp($6::bigint / 1000.0))",
    )
    .bind(public_id.as_uuid())
    .bind(account_key)
    .bind(protocol)
    .bind(label)
    .bind(digest(&secret))
    .bind(millis(now))
    .execute(pool)
    .await?;
    Ok(CreatedCredential {
        public_id,
        secret,
        username: PublicId::<kind::Account>::from_uuid(account).to_hyphenated(),
        protocol: protocol.to_owned(),
        label: label.to_owned(),
        created_at_ms: millis(now),
    })
}

/// List an account's credentials.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list(
    pool: &PgPool,
    account: Uuid,
    protocol: Option<&str>,
) -> Result<Vec<CredentialSummary>, StoreError> {
    type Row = (Uuid, String, String, i64, Option<i64>, bool);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT c.public_id, c.protocol, c.label, \
                (EXTRACT(EPOCH FROM c.created_at) * 1000)::bigint, \
                (EXTRACT(EPOCH FROM c.last_used_at) * 1000)::bigint, \
                c.revoked_at IS NOT NULL \
         FROM compatibility_credential c JOIN account a ON a.id = c.account_id \
         WHERE a.public_id = $1 AND ($2::text IS NULL OR c.protocol = $2) \
         ORDER BY c.id DESC",
    )
    .bind(account)
    .bind(protocol)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(public_id, protocol, label, created, last_used, revoked)| CredentialSummary {
                public_id: PublicId::from_uuid(public_id),
                protocol,
                label,
                created_at_ms: created,
                last_used_ms: last_used,
                revoked,
            },
        )
        .collect())
}

/// Revoke an owned credential immediately.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown/unowned credential.
pub async fn revoke(
    pool: &PgPool,
    account: Uuid,
    credential: PublicId<kind::Operation>,
    now: Timestamp,
) -> Result<(), StoreError> {
    let updated = sqlx::query(
        "UPDATE compatibility_credential c SET revoked_at = to_timestamp($3::bigint / 1000.0) \
         FROM account a WHERE a.id = c.account_id AND a.public_id = $1 \
           AND c.public_id = $2 AND c.revoked_at IS NULL",
    )
    .bind(account)
    .bind(credential.as_uuid())
    .bind(millis(now))
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(StoreError::NotFound);
    }
    Ok(())
}

/// Human-readable label of a compatibility credential.
///
/// The label is the operator's description of the device ("Android phone",
/// "Living-room client") and is safe to show back to that account and to an
/// administrator. The secret digest is never read.
pub async fn credential_label(
    pool: &PgPool,
    credential: PublicId<kind::Operation>,
) -> Result<Option<String>, StoreError> {
    let label: Option<(String,)> =
        sqlx::query_as("SELECT label FROM compatibility_credential WHERE public_id = $1")
            .bind(credential.as_uuid())
            .fetch_optional(pool)
            .await?;
    Ok(label.map(|(label,)| label))
}

/// Authenticated compatibility identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompatIdentity {
    /// Account public id.
    pub account: Uuid,
    /// Credential public id.
    pub credential: PublicId<kind::Operation>,
    /// Protocol.
    pub protocol: String,
}

/// Verify a presented secret for a protocol and record bounded use.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn authenticate(
    pool: &PgPool,
    protocol: &str,
    secret: &str,
    now: Timestamp,
) -> Result<Option<CompatIdentity>, StoreError> {
    if secret.len() != 64 || !secret.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Ok(None);
    }
    let row: Option<(Uuid, Uuid, String, i64)> = sqlx::query_as(
        "UPDATE compatibility_credential c SET last_used_at = to_timestamp($3::bigint / 1000.0) \
         FROM account a \
         WHERE a.id = c.account_id AND a.status = 'active' \
           AND c.protocol = $1 AND c.secret_digest = $2 AND c.revoked_at IS NULL \
           AND (c.last_used_at IS NULL OR c.last_used_at < now() - interval '30 seconds') \
         RETURNING a.public_id, c.public_id, c.protocol, c.id",
    )
    .bind(protocol)
    .bind(digest(secret))
    .bind(millis(now))
    .fetch_optional(pool)
    .await?;
    if let Some((account, credential, protocol, _)) = row {
        return Ok(Some(CompatIdentity {
            account,
            credential: PublicId::from_uuid(credential),
            protocol,
        }));
    }
    // A valid credential used within the last 30 seconds (the conditional update did
    // not fire) still authenticates.
    let row: Option<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT a.public_id, c.public_id, c.protocol \
         FROM compatibility_credential c JOIN account a ON a.id = c.account_id \
         WHERE a.status = 'active' AND c.protocol = $1 AND c.secret_digest = $2 \
           AND c.revoked_at IS NULL",
    )
    .bind(protocol)
    .bind(digest(secret))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(account, credential, protocol)| CompatIdentity {
        account,
        credential: PublicId::from_uuid(credential),
        protocol,
    }))
}
