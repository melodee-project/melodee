//! Listening history and chart aggregates (S4 C5).
//!
//! Only qualified plays are reported. A stream request, cache fill or prefetch is
//! never a play: `listening_event` rows are created only by the explicit play
//! contract, and their qualification is decided centrally. Every query is scoped
//! to one listener namespace/id and bounded by a caller-supplied range.

use melodee_domain::public_id::{PublicId, kind};
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;
use crate::mql::{decode_cursor, encode_cursor};

/// One qualified playback event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEvent {
    /// Event public id.
    pub public_id: PublicId<kind::ListeningEvent>,
    /// Track public id.
    pub track: PublicId<kind::Track>,
    /// Track title.
    pub title: String,
    /// Occurrence instant epoch milliseconds.
    pub occurred_at_ms: i64,
    /// Played milliseconds.
    pub played_ms: i64,
    /// Playback source.
    pub source: String,
    /// Internal event key for the keyset cursor.
    pub event_key: i64,
}

/// A recently played Track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentTrack {
    /// Track public id.
    pub track: PublicId<kind::Track>,
    /// Title.
    pub title: String,
    /// Last qualified play epoch milliseconds.
    pub last_played_ms: i64,
    /// Qualified play count in the returned window.
    pub play_count: i64,
}

/// One album-or-track chart row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartRow {
    /// Public id.
    pub id: PublicId<kind::Track>,
    /// Display name.
    pub name: String,
    /// Qualified plays.
    pub plays: i64,
    /// Played milliseconds.
    pub played_ms: i64,
}

/// An artist chart row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistChartRow {
    /// Artist public id.
    pub id: PublicId<kind::Artist>,
    /// Display name.
    pub name: String,
    /// Qualified plays attributed through `primary_artist` credits.
    pub plays: i64,
    /// Played milliseconds.
    pub played_ms: i64,
}

/// A release chart row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseChartRow {
    /// Release public id.
    pub id: PublicId<kind::Release>,
    /// Title.
    pub title: String,
    /// Qualified plays attributed through release membership.
    pub plays: i64,
    /// Played milliseconds.
    pub played_ms: i64,
}

/// One local-day bucket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayBucket {
    /// Local ISO date.
    pub date: String,
    /// Qualified plays.
    pub plays: i64,
    /// Played milliseconds.
    pub played_ms: i64,
}

/// Listening totals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListeningTotals {
    /// Qualified plays.
    pub plays: i64,
    /// Played milliseconds.
    pub played_ms: i64,
    /// Distinct Tracks.
    pub distinct_tracks: i64,
    /// Distinct credited primary Artists.
    pub distinct_artists: i64,
    /// Distinct containing Releases.
    pub distinct_releases: i64,
}

/// A bounded listening report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListeningReport {
    /// Totals.
    pub totals: ListeningTotals,
    /// Local-day buckets in the requested timezone.
    pub days: Vec<DayBucket>,
    /// Top Tracks.
    pub top_tracks: Vec<ChartRow>,
    /// Top Artists.
    pub top_artists: Vec<ArtistChartRow>,
    /// Top Releases.
    pub top_releases: Vec<ReleaseChartRow>,
}

type RawHistory = (Uuid, Uuid, String, i64, i64, String, i64);

/// Validate that a timezone name is known to PostgreSQL.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for an unknown name.
pub async fn validate_timezone(pool: &PgPool, timezone: &str) -> Result<(), StoreError> {
    if timezone.is_empty() || timezone.len() > 64 {
        return Err(StoreError::InvalidInput(
            "timezone must be 1-64 characters".to_owned(),
        ));
    }
    let known: Option<(i32,)> = sqlx::query_as("SELECT 1 FROM pg_timezone_names WHERE name = $1")
        .bind(timezone)
        .fetch_optional(pool)
        .await?;
    if known.is_none() {
        return Err(StoreError::InvalidInput(format!(
            "unknown IANA timezone {timezone:?}"
        )));
    }
    Ok(())
}

/// Personal qualified history, newest first with an opaque keyset cursor.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn history(
    pool: &PgPool,
    listener_id: &str,
    from_ms: i64,
    to_ms: i64,
    after: Option<(i64, i64)>,
    limit: u32,
) -> Result<Vec<HistoryEvent>, StoreError> {
    let (after_ms, after_id) = after.unzip();
    let rows: Vec<RawHistory> = sqlx::query_as(
        "SELECT e.public_id, t.public_id, t.title, \
                (EXTRACT(EPOCH FROM e.occurred_at) * 1000)::bigint, e.played_ms, \
                e.playback_source, e.id \
         FROM listening_event e JOIN track t ON t.id = e.track_id \
         WHERE e.listener_namespace = 'account' AND e.listener_id = $1 \
           AND e.qualification = 'qualified' \
           AND e.occurred_at >= to_timestamp($2::bigint / 1000.0) \
           AND e.occurred_at < to_timestamp($3::bigint / 1000.0) \
           AND ($4::bigint IS NULL OR (e.occurred_at, e.id) < \
                (to_timestamp($4::bigint / 1000.0), $5::bigint)) \
         ORDER BY e.occurred_at DESC, e.id DESC LIMIT $6",
    )
    .bind(listener_id)
    .bind(from_ms)
    .bind(to_ms)
    .bind(after_ms)
    .bind(after_id)
    .bind(i64::from(limit) + 1)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(public_id, track, title, occurred_at_ms, played_ms, source, event_key)| {
                HistoryEvent {
                    public_id: PublicId::from_uuid(public_id),
                    track: PublicId::from_uuid(track),
                    title,
                    occurred_at_ms,
                    played_ms,
                    source,
                    event_key,
                }
            },
        )
        .collect())
}

/// Cursor for a history event.
#[must_use]
pub fn history_cursor(event: &HistoryEvent) -> String {
    encode_cursor(&event.occurred_at_ms.to_string(), event.event_key)
}

/// Decode a history cursor.
#[must_use]
pub fn decode_history_cursor(value: &str) -> Option<(i64, i64)> {
    let cursor = decode_cursor(value)?;
    let occurred = cursor.title_key.parse::<i64>().ok()?;
    Some((occurred, cursor.id))
}

/// Recently played distinct Tracks.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn recent(
    pool: &PgPool,
    listener_id: &str,
    limit: u32,
) -> Result<Vec<RecentTrack>, StoreError> {
    let rows: Vec<(Uuid, String, i64, i64)> = sqlx::query_as(
        "SELECT t.public_id, t.title, \
                (EXTRACT(EPOCH FROM max(e.occurred_at)) * 1000)::bigint, count(*)::bigint \
         FROM listening_event e JOIN track t ON t.id = e.track_id \
         WHERE e.listener_namespace = 'account' AND e.listener_id = $1 \
           AND e.qualification = 'qualified' \
         GROUP BY t.id, t.public_id, t.title \
         ORDER BY max(e.occurred_at) DESC, t.id DESC LIMIT $2",
    )
    .bind(listener_id)
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(track, title, last_played_ms, play_count)| RecentTrack {
            track: PublicId::from_uuid(track),
            title,
            last_played_ms,
            play_count,
        })
        .collect())
}

/// Bounded listening report for one account and range.
///
/// # Errors
/// Returns [`StoreError`] for database failure or an unknown timezone.
#[allow(clippy::too_many_lines)] // one report = one consistent grain
pub async fn report(
    pool: &PgPool,
    listener_id: &str,
    from_ms: i64,
    to_ms: i64,
    timezone: &str,
    limit: u32,
) -> Result<ListeningReport, StoreError> {
    validate_timezone(pool, timezone).await?;
    let totals: (i64, i64) = sqlx::query_as(
        "SELECT count(*)::bigint, COALESCE(sum(e.played_ms), 0)::bigint \
         FROM listening_event e \
         WHERE e.listener_namespace = 'account' AND e.listener_id = $1 \
           AND e.qualification = 'qualified' \
           AND e.occurred_at >= to_timestamp($2::bigint / 1000.0) \
           AND e.occurred_at < to_timestamp($3::bigint / 1000.0)",
    )
    .bind(listener_id)
    .bind(from_ms)
    .bind(to_ms)
    .fetch_one(pool)
    .await?;
    let distinct: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(DISTINCT e.track_id)::bigint FROM listening_event e \
                  WHERE e.listener_namespace = 'account' AND e.listener_id = $1 \
                    AND e.qualification = 'qualified' \
                    AND e.occurred_at >= to_timestamp($2::bigint / 1000.0) \
                    AND e.occurred_at < to_timestamp($3::bigint / 1000.0)), \
                (SELECT count(DISTINCT c.artist_id)::bigint FROM listening_event e \
                  JOIN track_artist_credit c ON c.track_id = e.track_id \
                  WHERE e.listener_namespace = 'account' AND e.listener_id = $1 \
                    AND e.qualification = 'qualified' \
                    AND c.role = 'primary_artist' \
                    AND e.occurred_at >= to_timestamp($2::bigint / 1000.0) \
                    AND e.occurred_at < to_timestamp($3::bigint / 1000.0))",
    )
    .bind(listener_id)
    .bind(from_ms)
    .bind(to_ms)
    .fetch_one(pool)
    .await?;
    let distinct_releases: (i64,) = sqlx::query_as(
        "SELECT count(DISTINCT m.release_id)::bigint FROM listening_event e \
         JOIN release_membership m ON m.track_id = e.track_id \
         WHERE e.listener_namespace = 'account' AND e.listener_id = $1 \
           AND e.qualification = 'qualified' \
           AND e.occurred_at >= to_timestamp($2::bigint / 1000.0) \
           AND e.occurred_at < to_timestamp($3::bigint / 1000.0)",
    )
    .bind(listener_id)
    .bind(from_ms)
    .bind(to_ms)
    .fetch_one(pool)
    .await?;
    let days: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT to_char((e.occurred_at AT TIME ZONE $4)::date, 'YYYY-MM-DD'), \
                count(*)::bigint, COALESCE(sum(e.played_ms), 0)::bigint \
         FROM listening_event e \
         WHERE e.listener_namespace = 'account' AND e.listener_id = $1 \
           AND e.qualification = 'qualified' \
           AND e.occurred_at >= to_timestamp($2::bigint / 1000.0) \
           AND e.occurred_at < to_timestamp($3::bigint / 1000.0) \
         GROUP BY (e.occurred_at AT TIME ZONE $4)::date \
         ORDER BY (e.occurred_at AT TIME ZONE $4)::date",
    )
    .bind(listener_id)
    .bind(from_ms)
    .bind(to_ms)
    .bind(timezone)
    .fetch_all(pool)
    .await?;
    let top_tracks: Vec<(Uuid, String, i64, i64)> = sqlx::query_as(
        "SELECT t.public_id, t.title, count(*)::bigint, \
                COALESCE(sum(e.played_ms), 0)::bigint \
         FROM listening_event e JOIN track t ON t.id = e.track_id \
         WHERE e.listener_namespace = 'account' AND e.listener_id = $1 \
           AND e.qualification = 'qualified' \
           AND e.occurred_at >= to_timestamp($2::bigint / 1000.0) \
           AND e.occurred_at < to_timestamp($3::bigint / 1000.0) \
         GROUP BY t.id, t.public_id, t.title \
         ORDER BY count(*) DESC, sum(e.played_ms) DESC, t.id \
         LIMIT $4",
    )
    .bind(listener_id)
    .bind(from_ms)
    .bind(to_ms)
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?;
    let top_artists: Vec<(Uuid, String, i64, i64)> = sqlx::query_as(
        "SELECT a.public_id, a.display_name, count(*)::bigint, \
                COALESCE(sum(e.played_ms), 0)::bigint \
         FROM listening_event e \
         JOIN track_artist_credit c ON c.track_id = e.track_id AND c.role = 'primary_artist' \
         JOIN artist a ON a.id = c.artist_id \
         WHERE e.listener_namespace = 'account' AND e.listener_id = $1 \
           AND e.qualification = 'qualified' \
           AND e.occurred_at >= to_timestamp($2::bigint / 1000.0) \
           AND e.occurred_at < to_timestamp($3::bigint / 1000.0) \
         GROUP BY a.id, a.public_id, a.display_name \
         ORDER BY count(*) DESC, sum(e.played_ms) DESC, a.id \
         LIMIT $4",
    )
    .bind(listener_id)
    .bind(from_ms)
    .bind(to_ms)
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?;
    let top_releases: Vec<(Uuid, String, i64, i64)> = sqlx::query_as(
        "SELECT r.public_id, r.title, count(*)::bigint, \
                COALESCE(sum(e.played_ms), 0)::bigint \
         FROM listening_event e \
         JOIN release_membership m ON m.track_id = e.track_id \
         JOIN release r ON r.id = m.release_id \
         WHERE e.listener_namespace = 'account' AND e.listener_id = $1 \
           AND e.qualification = 'qualified' \
           AND e.occurred_at >= to_timestamp($2::bigint / 1000.0) \
           AND e.occurred_at < to_timestamp($3::bigint / 1000.0) \
         GROUP BY r.id, r.public_id, r.title \
         ORDER BY count(*) DESC, sum(e.played_ms) DESC, r.id \
         LIMIT $4",
    )
    .bind(listener_id)
    .bind(from_ms)
    .bind(to_ms)
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?;
    Ok(ListeningReport {
        totals: ListeningTotals {
            plays: totals.0,
            played_ms: totals.1,
            distinct_tracks: distinct.0,
            distinct_artists: distinct.1,
            distinct_releases: distinct_releases.0,
        },
        days: days
            .into_iter()
            .map(|(date, plays, played_ms)| DayBucket {
                date,
                plays,
                played_ms,
            })
            .collect(),
        top_tracks: top_tracks
            .into_iter()
            .map(|(id, name, plays, played_ms)| ChartRow {
                id: PublicId::from_uuid(id),
                name,
                plays,
                played_ms,
            })
            .collect(),
        top_artists: top_artists
            .into_iter()
            .map(|(id, name, plays, played_ms)| ArtistChartRow {
                id: PublicId::from_uuid(id),
                name,
                plays,
                played_ms,
            })
            .collect(),
        top_releases: top_releases
            .into_iter()
            .map(|(id, title, plays, played_ms)| ReleaseChartRow {
                id: PublicId::from_uuid(id),
                title,
                plays,
                played_ms,
            })
            .collect(),
    })
}
