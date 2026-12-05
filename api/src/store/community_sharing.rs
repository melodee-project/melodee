//! Current-account community rating-sharing consent and the privacy epoch.
//!
//! Consent is explicit, self-service and false by default. A missing row reads as
//! `opted_in=false`, `revision=0`. Every consent or account-status transition
//! increments the singleton privacy epoch in the same transaction so a frozen
//! community evaluation can be invalidated on its next read.

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sqlx::PgPool;

use super::StoreError;

/// Current rating-sharing consent for one account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommunitySharing {
    /// Whether the account contributes its rating existence to community fields.
    pub opted_in: bool,
    /// Consent revision; `0` when no row exists.
    pub revision: i64,
    /// Last update epoch milliseconds; `0` when no row exists.
    pub updated_at_ms: i64,
}

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
}

async fn account_key(pool: &PgPool, account: Uuid) -> Result<i64, StoreError> {
    let row: Option<(i64,)> = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
        .bind(account)
        .fetch_optional(pool)
        .await?;
    row.map(|(id,)| id).ok_or(StoreError::NotFound)
}

use sqlx::types::Uuid;

/// Read the current account's consent.
///
/// # Errors
/// Returns [`StoreError`] for an unknown account or database failure.
pub async fn get(pool: &PgPool, account: Uuid) -> Result<CommunitySharing, StoreError> {
    let key = account_key(pool, account).await?;
    let row: Option<(bool, i64, i64)> = sqlx::query_as(
        "SELECT opted_in, revision, (EXTRACT(EPOCH FROM updated_at) * 1000)::bigint \
         FROM account_playlist_rating_sharing WHERE account_id = $1",
    )
    .bind(key)
    .fetch_optional(pool)
    .await?;
    Ok(match row {
        Some((opted_in, revision, updated_at_ms)) => CommunitySharing {
            opted_in,
            revision,
            updated_at_ms,
        },
        None => CommunitySharing {
            opted_in: false,
            revision: 0,
            updated_at_ms: 0,
        },
    })
}

/// Compare-and-set the current account's consent.
///
/// A repeated equal value with the current revision is a no-op that preserves the
/// revision. A stale expected revision is [`StoreError::RevisionConflict`].
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`], [`StoreError::NotFound`] or a
/// database failure.
pub async fn set(
    pool: &PgPool,
    account: Uuid,
    opted_in: bool,
    expected_revision: i64,
    now: Timestamp,
) -> Result<CommunitySharing, StoreError> {
    if expected_revision < 0 {
        return Err(StoreError::InvalidInput(
            "revision must not be negative".to_owned(),
        ));
    }
    let key = account_key(pool, account).await?;
    let mut tx = pool.begin().await?;
    // Lock order: privacy epoch first, then the consent row.
    sqlx::query("SELECT revision FROM playlist_privacy_epoch WHERE id = 1 FOR UPDATE")
        .execute(&mut *tx)
        .await?;
    let current: Option<(bool, i64, i64)> = sqlx::query_as(
        "SELECT opted_in, revision, (EXTRACT(EPOCH FROM updated_at) * 1000)::bigint \
         FROM account_playlist_rating_sharing WHERE account_id = $1 FOR UPDATE",
    )
    .bind(key)
    .fetch_optional(&mut *tx)
    .await?;
    let (current_opted_in, current_revision, updated_at_ms) = match current {
        Some((opted_in, revision, updated_at_ms)) => (opted_in, revision, updated_at_ms),
        None => (false, 0, 0),
    };
    if current_revision != expected_revision {
        return Err(StoreError::RevisionConflict {
            scope: "community_sharing".to_owned(),
        });
    }
    if current_opted_in == opted_in {
        tx.commit().await?;
        return Ok(CommunitySharing {
            opted_in,
            revision: current_revision,
            updated_at_ms,
        });
    }
    let revision = current_revision + 1;
    sqlx::query(
        "INSERT INTO account_playlist_rating_sharing (account_id, opted_in, revision, updated_at) \
         VALUES ($1, $2, $3, to_timestamp($4::bigint / 1000.0)) \
         ON CONFLICT (account_id) DO UPDATE SET opted_in = EXCLUDED.opted_in, \
             revision = EXCLUDED.revision, updated_at = EXCLUDED.updated_at",
    )
    .bind(key)
    .bind(opted_in)
    .bind(revision)
    .bind(millis(now))
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE playlist_privacy_epoch SET revision = revision + 1, \
                updated_at = to_timestamp($1::bigint / 1000.0) WHERE id = 1",
    )
    .bind(millis(now))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(CommunitySharing {
        opted_in,
        revision,
        updated_at_ms: millis(now),
    })
}

/// Read the current privacy epoch.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn privacy_epoch(pool: &PgPool) -> Result<i64, StoreError> {
    let (revision,): (i64,) =
        sqlx::query_as("SELECT revision FROM playlist_privacy_epoch WHERE id = 1")
            .fetch_one(pool)
            .await?;
    Ok(revision)
}

/// Increment the privacy epoch inside an existing transaction.
///
/// The caller must already hold the epoch row lock (`FOR UPDATE`).
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn bump_epoch(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    now: Timestamp,
) -> Result<i64, StoreError> {
    let row: (i64,) = sqlx::query_as(
        "UPDATE playlist_privacy_epoch SET revision = revision + 1, \
                updated_at = to_timestamp($1::bigint / 1000.0) WHERE id = 1 RETURNING revision",
    )
    .bind(millis(now))
    .fetch_one(&mut **tx)
    .await?;
    Ok(row.0)
}

/// Retained for adapters that resolve a public account id to its key.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown account.
pub async fn resolve_account_key(pool: &PgPool, account: Uuid) -> Result<i64, StoreError> {
    account_key(pool, account).await
}

/// Declared so callers can name the public account type without importing the
/// domain crate directly.
pub type AccountPublicId = PublicId<kind::Account>;
