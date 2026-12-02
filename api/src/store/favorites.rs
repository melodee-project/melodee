//! Accounts and canonical Track favorites (S1-01).
//!
//! Favorites follow canonical Track identity: they are stored against `track.id`,
//! so preferred-asset replacement, membership changes and redirects do not move
//! them. `set_favorite` is idempotent; `remove_favorite` reports whether a row was
//! removed, so a retry is safe.

use melodee_domain::ids::TrackId;
use melodee_domain::public_id::{PublicId, kind};
use sqlx::PgPool;

use super::StoreError;
use super::reporting::RecordOutcome;

/// Ensure an account exists, idempotently by public identifier.
///
/// # Errors
/// Returns [`StoreError`] for database failure or rejected values.
pub async fn ensure_account(
    pool: &PgPool,
    public_id: PublicId<kind::Account>,
    display_name: &str,
) -> Result<RecordOutcome<i64>, StoreError> {
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO account (public_id, display_name) VALUES ($1, $2) \
         ON CONFLICT (public_id) DO NOTHING RETURNING id",
    )
    .bind(public_id.as_uuid())
    .bind(display_name)
    .fetch_optional(pool)
    .await?;
    if let Some((id,)) = inserted {
        return Ok(RecordOutcome::Recorded(id));
    }
    let (id,): (i64,) = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
        .bind(public_id.as_uuid())
        .fetch_one(pool)
        .await?;
    Ok(RecordOutcome::AlreadyRecorded(id))
}

/// Mark a Track as a favorite for an account, idempotently.
///
/// # Errors
/// Returns [`StoreError`] for database failure or a missing account/Track.
pub async fn set_favorite(
    pool: &PgPool,
    account: i64,
    track: TrackId,
    source: &str,
) -> Result<RecordOutcome<()>, StoreError> {
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO track_favorite (account_id, track_id, source) VALUES ($1, $2, $3) \
         ON CONFLICT (account_id, track_id) DO NOTHING RETURNING track_id",
    )
    .bind(account)
    .bind(track.raw())
    .bind(source)
    .fetch_optional(pool)
    .await?;
    Ok(if inserted.is_some() {
        RecordOutcome::Recorded(())
    } else {
        RecordOutcome::AlreadyRecorded(())
    })
}

/// Remove a favorite; returns whether a row was removed.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn remove_favorite(
    pool: &PgPool,
    account: i64,
    track: TrackId,
) -> Result<bool, StoreError> {
    let result = sqlx::query("DELETE FROM track_favorite WHERE account_id = $1 AND track_id = $2")
        .bind(account)
        .bind(track.raw())
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Whether one Track is a favorite for an account.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn is_favorite(pool: &PgPool, account: i64, track: TrackId) -> Result<bool, StoreError> {
    let row: Option<(i32,)> =
        sqlx::query_as("SELECT 1 FROM track_favorite WHERE account_id = $1 AND track_id = $2")
            .bind(account)
            .bind(track.raw())
            .fetch_optional(pool)
            .await?;
    Ok(row.is_some())
}

/// Favorite Track ids for an account, oldest first with a stable tie-breaker.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn favorite_tracks(pool: &PgPool, account: i64) -> Result<Vec<TrackId>, StoreError> {
    let rows: Vec<(i64,)> = sqlx::query_as(
        "SELECT track_id FROM track_favorite WHERE account_id = $1 \
         ORDER BY favorited_at, track_id",
    )
    .bind(account)
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|(id,)| TrackId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string())))
        .collect()
}
