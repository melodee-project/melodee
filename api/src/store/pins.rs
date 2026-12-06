//! Account-scoped pins on canonical Tracks, Artists and Releases.
//!
//! A pin is independent of a favorite and of a rating. The source sort order is
//! preserved for imports; API writes default it to zero. PUT and DELETE are
//! idempotent.

use melodee_domain::ids::{ArtistId, ReleaseId, TrackId};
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
    super::favorites::ensure_account(pool, public_id, display_name).await
}

/// Pin a Track, idempotently.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn set_track_pin(
    pool: &PgPool,
    account: i64,
    track: TrackId,
    sort_order: i32,
    source: &str,
) -> Result<RecordOutcome<()>, StoreError> {
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO track_pin (account_id, track_id, sort_order, source) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (account_id, track_id) DO NOTHING RETURNING track_id",
    )
    .bind(account)
    .bind(track.raw())
    .bind(sort_order)
    .bind(source)
    .fetch_optional(pool)
    .await?;
    Ok(if inserted.is_some() {
        RecordOutcome::Recorded(())
    } else {
        RecordOutcome::AlreadyRecorded(())
    })
}

/// Remove a Track pin; returns whether a row was removed.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn remove_track_pin(
    pool: &PgPool,
    account: i64,
    track: TrackId,
) -> Result<bool, StoreError> {
    let result = sqlx::query("DELETE FROM track_pin WHERE account_id = $1 AND track_id = $2")
        .bind(account)
        .bind(track.raw())
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Whether one Track is pinned for an account.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn is_track_pinned(
    pool: &PgPool,
    account: i64,
    track: TrackId,
) -> Result<bool, StoreError> {
    let row: Option<(i32,)> =
        sqlx::query_as("SELECT 1 FROM track_pin WHERE account_id = $1 AND track_id = $2")
            .bind(account)
            .bind(track.raw())
            .fetch_optional(pool)
            .await?;
    Ok(row.is_some())
}

/// Pin an Artist, idempotently.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn set_artist_pin(
    pool: &PgPool,
    account: i64,
    artist: ArtistId,
    sort_order: i32,
    source: &str,
) -> Result<RecordOutcome<()>, StoreError> {
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO artist_pin (account_id, artist_id, sort_order, source) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (account_id, artist_id) DO NOTHING RETURNING artist_id",
    )
    .bind(account)
    .bind(artist.raw())
    .bind(sort_order)
    .bind(source)
    .fetch_optional(pool)
    .await?;
    Ok(if inserted.is_some() {
        RecordOutcome::Recorded(())
    } else {
        RecordOutcome::AlreadyRecorded(())
    })
}

/// Remove an Artist pin; returns whether a row was removed.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn remove_artist_pin(
    pool: &PgPool,
    account: i64,
    artist: ArtistId,
) -> Result<bool, StoreError> {
    let result = sqlx::query("DELETE FROM artist_pin WHERE account_id = $1 AND artist_id = $2")
        .bind(account)
        .bind(artist.raw())
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Whether one Artist is pinned for an account.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn is_artist_pinned(
    pool: &PgPool,
    account: i64,
    artist: ArtistId,
) -> Result<bool, StoreError> {
    let row: Option<(i32,)> =
        sqlx::query_as("SELECT 1 FROM artist_pin WHERE account_id = $1 AND artist_id = $2")
            .bind(account)
            .bind(artist.raw())
            .fetch_optional(pool)
            .await?;
    Ok(row.is_some())
}

/// Pin a Release, idempotently.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn set_release_pin(
    pool: &PgPool,
    account: i64,
    release: ReleaseId,
    sort_order: i32,
    source: &str,
) -> Result<RecordOutcome<()>, StoreError> {
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO release_pin (account_id, release_id, sort_order, source) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (account_id, release_id) DO NOTHING RETURNING release_id",
    )
    .bind(account)
    .bind(release.raw())
    .bind(sort_order)
    .bind(source)
    .fetch_optional(pool)
    .await?;
    Ok(if inserted.is_some() {
        RecordOutcome::Recorded(())
    } else {
        RecordOutcome::AlreadyRecorded(())
    })
}

/// Remove a Release pin; returns whether a row was removed.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn remove_release_pin(
    pool: &PgPool,
    account: i64,
    release: ReleaseId,
) -> Result<bool, StoreError> {
    let result = sqlx::query("DELETE FROM release_pin WHERE account_id = $1 AND release_id = $2")
        .bind(account)
        .bind(release.raw())
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Whether one Release is pinned for an account.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn is_release_pinned(
    pool: &PgPool,
    account: i64,
    release: ReleaseId,
) -> Result<bool, StoreError> {
    let row: Option<(i32,)> =
        sqlx::query_as("SELECT 1 FROM release_pin WHERE account_id = $1 AND release_id = $2")
            .bind(account)
            .bind(release.raw())
            .fetch_optional(pool)
            .await?;
    Ok(row.is_some())
}
