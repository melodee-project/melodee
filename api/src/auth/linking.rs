//! Verified external identity linking (S3-01).
//!
//! This module assumes the caller has already validated the provider assertion's
//! signature, issuer, audience, nonce and freshness. A subject is unique per
//! issuer while active. Unlinking is serialized per account and refuses to remove
//! the last usable sign-in/recovery path.

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sqlx::types::Uuid;
use sqlx::{PgPool, Postgres, Transaction};

use super::management;
use super::session::AccountId;
use crate::store::StoreError;

/// A linked external identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentityInfo {
    /// Public id.
    pub public_id: PublicId<kind::Account>,
    /// Provider label.
    pub provider: String,
    /// Issuer.
    pub issuer: String,
    /// Subject.
    pub subject: String,
    /// Linked epoch milliseconds.
    pub linked_at_ms: i64,
}

/// Linking failure.
#[derive(Debug)]
pub enum LinkError {
    /// Database failure.
    Store(StoreError),
    /// Subject already linked to another account.
    Conflict,
    /// Removing this identity would leave no usable sign-in path.
    LastUsablePath,
    /// Identity not found for this account.
    NotFound,
}

impl core::fmt::Display for LinkError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Store(error) => write!(formatter, "{error}"),
            Self::Conflict => formatter.write_str("identity is already linked to another account"),
            Self::LastUsablePath => {
                formatter.write_str("unlinking would remove the last usable sign-in path")
            }
            Self::NotFound => formatter.write_str("identity not found"),
        }
    }
}

impl core::error::Error for LinkError {}

impl From<StoreError> for LinkError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<sqlx::Error> for LinkError {
    fn from(error: sqlx::Error) -> Self {
        Self::Store(StoreError::Database(error))
    }
}

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
}

async fn account_key(pool: &PgPool, account: AccountId) -> Result<i64, LinkError> {
    let row: Option<(i64,)> = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
        .bind(account.public_id().as_uuid())
        .fetch_optional(pool)
        .await?;
    row.map(|(id,)| id).ok_or(LinkError::NotFound)
}

/// Link a validated external assertion to an account.
///
/// # Errors
/// Returns [`LinkError::Conflict`] when the active subject belongs to another
/// account and [`LinkError`] for invalid input or database failure.
pub async fn link_verified(
    pool: &PgPool,
    account: AccountId,
    provider: &str,
    issuer: &str,
    subject: &str,
    now: Timestamp,
) -> Result<IdentityInfo, LinkError> {
    for (label, value) in [
        ("provider", provider),
        ("issuer", issuer),
        ("subject", subject),
    ] {
        if value.trim().is_empty() || value.len() > 500 {
            return Err(LinkError::Store(StoreError::InvalidInput(format!(
                "{label} is blank or too long"
            ))));
        }
    }
    let key = account_key(pool, account).await?;
    let mut tx = pool.begin().await?;
    let existing: Option<(Uuid, i64)> = sqlx::query_as(
        "SELECT public_id, account_id FROM auth_external_identity \
         WHERE issuer = $1 AND subject = $2 AND unlinked_at IS NULL",
    )
    .bind(issuer)
    .bind(subject)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((public_id, owner)) = existing {
        if owner != key {
            return Err(LinkError::Conflict);
        }
        sqlx::query(
            "UPDATE auth_external_identity SET last_verified_at = to_timestamp($2::bigint / 1000.0) \
             WHERE public_id = $1",
        )
        .bind(public_id)
        .bind(millis(now))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(IdentityInfo {
            public_id: PublicId::from_uuid(public_id),
            provider: provider.to_owned(),
            issuer: issuer.to_owned(),
            subject: subject.to_owned(),
            linked_at_ms: millis(now),
        });
    }
    let public_id = PublicId::<kind::Account>::generate();
    let (linked_at,): (i64,) = sqlx::query_as(
        "INSERT INTO auth_external_identity \
         (public_id, account_id, provider, issuer, subject, linked_at, last_verified_at) \
         VALUES ($1, $2, $3, $4, $5, to_timestamp($6::bigint / 1000.0), \
                 to_timestamp($6::bigint / 1000.0)) RETURNING \
         (EXTRACT(EPOCH FROM linked_at) * 1000)::bigint",
    )
    .bind(public_id.as_uuid())
    .bind(key)
    .bind(provider)
    .bind(issuer)
    .bind(subject)
    .bind(millis(now))
    .fetch_one(&mut *tx)
    .await
    .map_err(|error| {
        if let sqlx::Error::Database(database_error) = &error
            && database_error.constraint() == Some("auth_external_identity_active_subject")
        {
            return LinkError::Conflict;
        }
        LinkError::Store(StoreError::Database(error))
    })?;
    tx.commit().await?;
    management::record_event(
        pool,
        Some(account),
        &account.public_id().to_hyphenated(),
        "auth.identity.link",
        Some(&public_id.to_hyphenated()),
        "success",
        None,
    )
    .await?;
    Ok(IdentityInfo {
        public_id,
        provider: provider.to_owned(),
        issuer: issuer.to_owned(),
        subject: subject.to_owned(),
        linked_at_ms: linked_at,
    })
}

/// List active identities for the account.
///
/// # Errors
/// Returns [`LinkError`] for database failure.
pub async fn list(pool: &PgPool, account: AccountId) -> Result<Vec<IdentityInfo>, LinkError> {
    let rows: Vec<(Uuid, String, String, String, i64)> = sqlx::query_as(
        "SELECT i.public_id, i.provider, i.issuer, i.subject, \
                (EXTRACT(EPOCH FROM i.linked_at) * 1000)::bigint \
         FROM auth_external_identity i JOIN account a ON a.id = i.account_id \
         WHERE a.public_id = $1 AND i.unlinked_at IS NULL ORDER BY i.linked_at, i.id",
    )
    .bind(account.public_id().as_uuid())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(public_id, provider, issuer, subject, linked_at)| IdentityInfo {
                public_id: PublicId::from_uuid(public_id),
                provider,
                issuer,
                subject,
                linked_at_ms: linked_at,
            },
        )
        .collect())
}

/// Count usable sign-in/recovery paths: verified contacts + active identities.
///
/// # Errors
/// Returns [`LinkError`] for database failure.
pub async fn usable_paths(pool: &PgPool, account: AccountId) -> Result<i64, LinkError> {
    let row: (i64,) = sqlx::query_as(
        "SELECT \
           (SELECT count(*) FROM auth_contact c JOIN account a ON a.id = c.account_id \
            WHERE a.public_id = $1 AND c.verified_at IS NOT NULL AND c.retired_at IS NULL) \
         + (SELECT count(*) FROM auth_external_identity i JOIN account a ON a.id = i.account_id \
            WHERE a.public_id = $1 AND i.unlinked_at IS NULL) \
         + (SELECT count(*) FROM auth_passkey_credential c JOIN account a ON a.id = c.account_id \
            WHERE a.public_id = $1 AND c.revoked_at IS NULL)",
    )
    .bind(account.public_id().as_uuid())
    .fetch_one(pool)
    .await?;
    Ok(row.0)
}

/// Unlink one identity, refusing to remove the last usable path.
///
/// # Errors
/// Returns [`LinkError::NotFound`], [`LinkError::LastUsablePath`] or a database
/// failure.
pub async fn unlink(
    pool: &PgPool,
    account: AccountId,
    identity: PublicId<kind::Account>,
    now: Timestamp,
) -> Result<(), LinkError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(account.public_id().to_hyphenated())
        .execute(&mut *tx)
        .await?;
    let row: Option<(i64,)> = sqlx::query_as(
        "SELECT i.id FROM auth_external_identity i JOIN account a ON a.id = i.account_id \
         WHERE i.public_id = $1 AND a.public_id = $2 AND i.unlinked_at IS NULL",
    )
    .bind(identity.as_uuid())
    .bind(account.public_id().as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((id,)) = row else {
        return Err(LinkError::NotFound);
    };
    let remaining: (i64,) = sqlx::query_as(
        "SELECT \
           (SELECT count(*) FROM auth_contact c JOIN account a ON a.id = c.account_id \
            WHERE a.public_id = $1 AND c.verified_at IS NOT NULL AND c.retired_at IS NULL) \
         + (SELECT count(*) FROM auth_external_identity i JOIN account a ON a.id = i.account_id \
            WHERE a.public_id = $1 AND i.unlinked_at IS NULL AND i.id <> $2) \
         + (SELECT count(*) FROM auth_passkey_credential c JOIN account a ON a.id = c.account_id \
            WHERE a.public_id = $1 AND c.revoked_at IS NULL)",
    )
    .bind(account.public_id().as_uuid())
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if remaining.0 == 0 {
        return Err(LinkError::LastUsablePath);
    }
    sqlx::query(
        "UPDATE auth_external_identity SET unlinked_at = to_timestamp($2::bigint / 1000.0) \
         WHERE id = $1",
    )
    .bind(id)
    .bind(millis(now))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    management::record_event(
        pool,
        Some(account),
        &account.public_id().to_hyphenated(),
        "auth.identity.unlink",
        Some(&identity.to_hyphenated()),
        "success",
        None,
    )
    .await?;
    Ok(())
}

/// Unused transaction helper to keep the import explicit.
#[allow(dead_code)]
fn _tx(_tx: &Transaction<'_, Postgres>) {}

/// Find the account owning an active issuer/subject identity.
///
/// # Errors
/// Returns [`LinkError`] for database failure.
pub async fn find_account(
    pool: &PgPool,
    issuer: &str,
    subject: &str,
) -> Result<Option<AccountId>, LinkError> {
    let row: Option<(Uuid,)> = sqlx::query_as(
        "SELECT a.public_id FROM auth_external_identity i JOIN account a ON a.id = i.account_id \
         WHERE i.issuer = $1 AND i.subject = $2 AND i.unlinked_at IS NULL",
    )
    .bind(issuer)
    .bind(subject)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(account,)| AccountId::from_public(PublicId::from_uuid(account))))
}
