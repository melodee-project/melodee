//! Account profile aggregation.
//!
//! A profile combines account lifecycle metadata with listener-owned facts:
//! favorites/ratings/dislikes/pins, qualified-play totals, a bounded recent
//! listening window, recent activity, interactive sessions, compatibility
//! credentials and current now-playing presence.
//!
//! The data is deliberately read-only and contains no contact addresses, token
//! digests, protected objects or authentication secrets. Callers decide whether
//! the requester is the account itself or an administrator holding
//! `admin_accounts`; this module only returns the aggregate.

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sqlx::PgPool;

use crate::auth::management::{self, SessionInfo};
use crate::auth::{AccountId, SessionId};
use crate::store::accounts::{self, AccountSummary};
use crate::store::compat::{self, CredentialSummary};
use crate::store::history::{self, HistoryEvent, ListeningReport};
use crate::store::now_playing::{self, PresenceItem};

use super::StoreError;

/// Window used for the profile statistics panel.
pub const STATS_WINDOW_DAYS: i64 = 30;
/// Number of top Tracks/Artists/Releases returned in the statistics panel.
pub const TOP_LIMIT: u32 = 5;
/// Number of recent qualified plays returned.
pub const RECENT_LIMIT: u32 = 20;
/// Number of now-playing sessions returned.
pub const NOW_PLAYING_LIMIT: u32 = 50;
/// Number of compatibility credentials returned to the profile.
pub const CREDENTIAL_LIMIT: usize = 50;

/// All-time listener counts for one account.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProfileCounts {
    /// Favorite Tracks.
    pub favorite_tracks: i64,
    /// Favorite Artists.
    pub favorite_artists: i64,
    /// Favorite Releases.
    pub favorite_releases: i64,
    /// Disliked Tracks.
    pub disliked_tracks: i64,
    /// Disliked Artists.
    pub disliked_artists: i64,
    /// Disliked Releases.
    pub disliked_releases: i64,
    /// Rated Tracks.
    pub rated_tracks: i64,
    /// Rated Artists.
    pub rated_artists: i64,
    /// Rated Releases.
    pub rated_releases: i64,
    /// Pinned Tracks.
    pub pinned_tracks: i64,
    /// Pinned Artists.
    pub pinned_artists: i64,
    /// Pinned Releases.
    pub pinned_releases: i64,
    /// Qualified live plays.
    pub qualified_plays: i64,
    /// Qualified played milliseconds.
    pub played_ms: i64,
    /// Distinct Tracks played.
    pub distinct_tracks: i64,
    /// Distinct primary Artists played.
    pub distinct_artists: i64,
    /// Distinct containing Releases played.
    pub distinct_releases: i64,
}

/// One account profile aggregate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileData {
    /// Account lifecycle summary.
    pub account: AccountSummary,
    /// Response generation epoch milliseconds.
    pub generated_at_ms: i64,
    /// All-time listener counts.
    pub counts: ProfileCounts,
    /// Bounded recent statistics.
    pub stats: ListeningReport,
    /// Statistics window start epoch milliseconds.
    pub stats_from_ms: i64,
    /// Statistics window end epoch milliseconds.
    pub stats_to_ms: i64,
    /// Effective statistics timezone.
    pub stats_timezone: String,
    /// Recent qualified plays, newest first.
    pub recent: Vec<HistoryEvent>,
    /// Active interactive session families.
    pub sessions: Vec<SessionInfo>,
    /// Compatibility credentials, newest first and bounded.
    pub credentials: Vec<CredentialSummary>,
    /// Current likely-playing sessions for this account.
    pub now_playing: Vec<PresenceItem>,
}

#[derive(Debug, sqlx::FromRow)]
struct CountRow {
    favorite_tracks: i64,
    favorite_artists: i64,
    favorite_releases: i64,
    disliked_tracks: i64,
    disliked_artists: i64,
    disliked_releases: i64,
    rated_tracks: i64,
    rated_artists: i64,
    rated_releases: i64,
    pinned_tracks: i64,
    pinned_artists: i64,
    pinned_releases: i64,
    qualified_plays: i64,
    played_ms: i64,
    distinct_tracks: i64,
    distinct_artists: i64,
    distinct_releases: i64,
}

impl From<CountRow> for ProfileCounts {
    fn from(row: CountRow) -> Self {
        Self {
            favorite_tracks: row.favorite_tracks,
            favorite_artists: row.favorite_artists,
            favorite_releases: row.favorite_releases,
            disliked_tracks: row.disliked_tracks,
            disliked_artists: row.disliked_artists,
            disliked_releases: row.disliked_releases,
            rated_tracks: row.rated_tracks,
            rated_artists: row.rated_artists,
            rated_releases: row.rated_releases,
            pinned_tracks: row.pinned_tracks,
            pinned_artists: row.pinned_artists,
            pinned_releases: row.pinned_releases,
            qualified_plays: row.qualified_plays,
            played_ms: row.played_ms,
            distinct_tracks: row.distinct_tracks,
            distinct_artists: row.distinct_artists,
            distinct_releases: row.distinct_releases,
        }
    }
}

async fn counts(
    pool: &PgPool,
    account: PublicId<kind::Account>,
) -> Result<ProfileCounts, StoreError> {
    let row: CountRow = sqlx::query_as(
        "WITH target AS ( \
             SELECT id, public_id::text AS public_id FROM account WHERE public_id = $1 \
         ) \
         SELECT \
           (SELECT count(*) FROM track_favorite f JOIN target t ON t.id = f.account_id) \
             AS favorite_tracks, \
           (SELECT count(*) FROM artist_favorite f JOIN target t ON t.id = f.account_id) \
             AS favorite_artists, \
           (SELECT count(*) FROM release_favorite f JOIN target t ON t.id = f.account_id) \
             AS favorite_releases, \
           (SELECT count(*) FROM track_dislike d JOIN target t ON t.id = d.account_id) \
             AS disliked_tracks, \
           (SELECT count(*) FROM artist_dislike d JOIN target t ON t.id = d.account_id) \
             AS disliked_artists, \
           (SELECT count(*) FROM release_dislike d JOIN target t ON t.id = d.account_id) \
             AS disliked_releases, \
           (SELECT count(*) FROM track_rating r JOIN target t ON t.id = r.account_id) \
             AS rated_tracks, \
           (SELECT count(*) FROM artist_rating r JOIN target t ON t.id = r.account_id) \
             AS rated_artists, \
           (SELECT count(*) FROM release_rating r JOIN target t ON t.id = r.account_id) \
             AS rated_releases, \
           (SELECT count(*) FROM track_pin p JOIN target t ON t.id = p.account_id) \
             AS pinned_tracks, \
           (SELECT count(*) FROM artist_pin p JOIN target t ON t.id = p.account_id) \
             AS pinned_artists, \
           (SELECT count(*) FROM release_pin p JOIN target t ON t.id = p.account_id) \
             AS pinned_releases, \
           (SELECT count(*) FROM listening_event e JOIN target t ON e.listener_id = t.public_id \
              WHERE e.listener_namespace = 'account' AND e.qualification = 'qualified') \
             AS qualified_plays, \
           (SELECT COALESCE(sum(e.played_ms), 0)::bigint FROM listening_event e \
              JOIN target t ON e.listener_id = t.public_id \
              WHERE e.listener_namespace = 'account' AND e.qualification = 'qualified') \
             AS played_ms, \
           (SELECT count(DISTINCT e.track_id) FROM listening_event e \
              JOIN target t ON e.listener_id = t.public_id \
              WHERE e.listener_namespace = 'account' AND e.qualification = 'qualified') \
             AS distinct_tracks, \
           (SELECT count(DISTINCT c.artist_id) FROM listening_event e \
              JOIN target t ON e.listener_id = t.public_id \
              JOIN track_artist_credit c ON c.track_id = e.track_id \
              WHERE e.listener_namespace = 'account' AND e.qualification = 'qualified' \
                AND c.role = 'primary_artist') \
             AS distinct_artists, \
           (SELECT count(DISTINCT m.release_id) FROM listening_event e \
              JOIN target t ON e.listener_id = t.public_id \
              JOIN release_membership m ON m.track_id = e.track_id \
              WHERE e.listener_namespace = 'account' AND e.qualification = 'qualified') \
             AS distinct_releases",
    )
    .bind(account.as_uuid())
    .fetch_one(pool)
    .await?;
    Ok(row.into())
}

/// Load one account profile aggregate.
///
/// Returns `None` when the account does not exist. `current_session` marks the
/// caller's own session in the session inventory; administrators inspecting
/// another account pass `None`.
pub async fn load(
    pool: &PgPool,
    account: PublicId<kind::Account>,
    current_session: Option<SessionId>,
    now: Timestamp,
    timezone: &str,
) -> Result<Option<ProfileData>, StoreError> {
    let Some(summary) = accounts::detail(pool, account).await? else {
        return Ok(None);
    };
    let now_ms = i64::try_from(now.as_millis()).unwrap_or(i64::MAX);
    let listener_id = account.to_hyphenated();
    let counts = counts(pool, account).await?;
    let stats_from = now_ms.saturating_sub(STATS_WINDOW_DAYS * 24 * 60 * 60 * 1_000);
    let stats =
        history::report(pool, &listener_id, stats_from, now_ms, timezone, TOP_LIMIT).await?;
    let recent = history::history(pool, &listener_id, 0, now_ms, None, RECENT_LIMIT).await?;
    let sessions =
        management::list_sessions(pool, AccountId::from_public(account), current_session, now)
            .await?;
    let mut credentials = compat::list(pool, account.as_uuid(), None).await?;
    credentials.truncate(CREDENTIAL_LIMIT);
    let now_playing = now_playing::list(
        pool,
        Some(account.as_uuid()),
        now_ms,
        now_playing::LIKELY_PLAYING_GRACE_MS,
        NOW_PLAYING_LIMIT,
    )
    .await?;
    Ok(Some(ProfileData {
        account: summary,
        generated_at_ms: now_ms,
        counts,
        stats,
        stats_from_ms: stats_from,
        stats_to_ms: now_ms,
        stats_timezone: timezone.to_owned(),
        recent,
        sessions,
        credentials,
        now_playing,
    }))
}
