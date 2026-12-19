//! User-state portability (S4 C4).
//!
//! The portable document (`melodee-user-state/1`) carries favorites, ratings,
//! dislikes, dated listening events, historical cumulative summaries, playlists
//! and supported preferences. Import is two-phase:
//!
//! 1. **Preview** validates the schema and builds an immutable, digest-bound plan
//!    with a decision per item (apply, skip-newer, conflict, unresolved).
//! 2. **Apply** executes the plan in bounded batches from a persisted cursor, so a
//!    large import is resumable, idempotent and auditable.
//!
//! Conservative rules:
//!
//! * a favorite/dislike is only ever added, never removed by absence;
//! * a rating is only replaced when the imported instant is strictly newer than
//!   the local one; unknown chronology keeps the local value and reports a conflict;
//! * a playlist is never modified; an already-mapped source playlist is a conflict;
//! * preferences only apply when the account has none;
//! * historical summaries are a separate fact from dated events and are never
//!   expanded into synthetic events or added to per-event counts.

use futures_util::TryStreamExt;
use melodee_domain::ids::TrackId;
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use melodee_domain::text::{SearchKey, search_key};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use sqlx::types::Uuid;
use tokio::sync::mpsc;

use super::StoreError;

/// Portable document schema.
pub const SCHEMA: &str = "melodee-user-state/1";
/// Maximum plan items.
pub const MAX_ITEMS: usize = 20_000;
/// Maximum playlists in one document.
pub const MAX_PLAYLISTS: usize = 500;
/// Maximum entries per playlist.
pub const MAX_PLAYLIST_ENTRIES: usize = 9_999;
/// Default apply batch.
pub const DEFAULT_BATCH: u32 = 200;
/// Maximum apply batch.
pub const MAX_BATCH: u32 = 1_000;

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
}

fn digest_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let mut hex = String::with_capacity(64);
    for byte in hasher.finalize() {
        use core::fmt::Write;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Source identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SourceRef {
    /// Source namespace (for example the legacy application name).
    pub namespace: String,
    /// Source instance identity.
    pub instance: String,
    /// Export instant epoch milliseconds.
    pub exported_at_millis: i64,
}

/// A Track reference: a canonical id or a legacy reference with hints.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TrackRefDoc {
    /// Canonical Track public id.
    pub track_id: Option<String>,
    /// Legacy identifier within the source instance.
    pub legacy_ref: Option<String>,
    /// Optional title hint for review.
    pub title: Option<String>,
    /// Optional artist hint for review.
    pub artist: Option<String>,
    /// Optional Release title hint for review and missing statistics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<String>,
    /// Optional duration hint in milliseconds.
    pub duration_ms: Option<u64>,
    /// Canonical release public id of the representative membership.
    pub release_id: Option<String>,
    /// Representative Release canonical original year.
    pub release_year: Option<i16>,
    /// Canonical performing Artist public id.
    pub artist_id: Option<String>,
}

/// Favorite fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FavoriteDoc {
    /// Track.
    pub track: TrackRefDoc,
    /// Favorited instant.
    pub favorited_at_millis: Option<i64>,
}

/// Rating fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RatingDoc {
    /// Track.
    pub track: TrackRefDoc,
    /// Rating 1–5.
    pub rating: i16,
    /// Rated instant.
    pub rated_at_millis: Option<i64>,
}

/// Dislike fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DislikeDoc {
    /// Track.
    pub track: TrackRefDoc,
    /// Disliked instant.
    pub disliked_at_millis: Option<i64>,
}

/// An Artist reference: a canonical id or a legacy reference with a name hint.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ArtistRefDoc {
    /// Canonical Artist public id.
    pub artist_id: Option<String>,
    /// Legacy identifier within the source instance.
    pub legacy_ref: Option<String>,
    /// Optional display-name hint for review and evidence matching.
    pub name: Option<String>,
}

/// A Release reference: a canonical id or a legacy reference with hints.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReleaseRefDoc {
    /// Canonical Release public id.
    pub release_id: Option<String>,
    /// Legacy identifier within the source instance.
    pub legacy_ref: Option<String>,
    /// Optional title hint for review and evidence matching.
    pub title: Option<String>,
    /// Optional main-Artist hint for evidence matching.
    pub artist: Option<String>,
}

/// Artist favorite fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ArtistFavoriteDoc {
    /// Artist.
    pub artist: ArtistRefDoc,
    /// Favorited instant.
    pub favorited_at_millis: Option<i64>,
}

/// Artist rating fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ArtistRatingDoc {
    /// Artist.
    pub artist: ArtistRefDoc,
    /// Rating 1–5.
    pub rating: i16,
    /// Rated instant.
    pub rated_at_millis: Option<i64>,
}

/// Release favorite fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReleaseFavoriteDoc {
    /// Release.
    pub release: ReleaseRefDoc,
    /// Favorited instant.
    pub favorited_at_millis: Option<i64>,
}

/// Release rating fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReleaseRatingDoc {
    /// Release.
    pub release: ReleaseRefDoc,
    /// Rating 1–5.
    pub rating: i16,
    /// Rated instant.
    pub rated_at_millis: Option<i64>,
}

/// Artist dislike fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ArtistDislikeDoc {
    /// Artist.
    pub artist: ArtistRefDoc,
    /// Disliked instant.
    pub disliked_at_millis: Option<i64>,
}

/// Release dislike fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReleaseDislikeDoc {
    /// Release.
    pub release: ReleaseRefDoc,
    /// Disliked instant.
    pub disliked_at_millis: Option<i64>,
}

/// Track pin fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TrackPinDoc {
    /// Track.
    pub track: TrackRefDoc,
    /// Pinned instant.
    pub pinned_at_millis: Option<i64>,
    /// Source sort order.
    pub sort_order: Option<i32>,
}

/// Artist pin fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ArtistPinDoc {
    /// Artist.
    pub artist: ArtistRefDoc,
    /// Pinned instant.
    pub pinned_at_millis: Option<i64>,
    /// Source sort order.
    pub sort_order: Option<i32>,
}

/// Release pin fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReleasePinDoc {
    /// Release.
    pub release: ReleaseRefDoc,
    /// Pinned instant.
    pub pinned_at_millis: Option<i64>,
    /// Source sort order.
    pub sort_order: Option<i32>,
}

/// Dated listening event evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HistoryEventDoc {
    /// Source event identity.
    pub id: String,
    /// Track.
    pub track: TrackRefDoc,
    /// Occurrence instant.
    pub occurred_at_millis: i64,
    /// Played milliseconds.
    pub played_ms: u64,
    /// Original playback source, if known.
    pub source: Option<String>,
    /// Original qualification name, if known.
    pub qualification: Option<String>,
}

/// Historical cumulative play summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HistorySummaryDoc {
    /// Track.
    pub track: TrackRefDoc,
    /// Cumulative play count.
    pub play_count: i64,
    /// Cumulative played milliseconds, if known.
    pub played_ms: Option<i64>,
    /// Last known play instant, if known.
    pub last_played_at_millis: Option<i64>,
}

/// History section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct HistoryDoc {
    /// Dated events.
    #[serde(default)]
    pub events: Vec<HistoryEventDoc>,
    /// Cumulative summaries.
    #[serde(default)]
    pub summaries: Vec<HistorySummaryDoc>,
}

/// Playlist entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PlaylistEntryDoc {
    /// Track.
    pub track: TrackRefDoc,
    /// Section label.
    pub section: Option<String>,
    /// Note.
    pub note: Option<String>,
}

/// Concert metadata document.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ConcertDoc {
    /// Headline Artist public id.
    pub artist_id: Option<String>,
    /// ISO date.
    pub date: Option<String>,
    /// Venue.
    pub venue: Option<String>,
    /// City.
    pub city: Option<String>,
}

/// Playlist document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PlaylistDoc {
    /// Source playlist identity, used for idempotent mapping.
    pub id: Option<String>,
    /// Title.
    pub title: String,
    /// Description.
    pub description: Option<String>,
    /// `static`, `dynamic` or `concert`.
    pub kind: String,
    /// `private` or `public`.
    pub visibility: Option<String>,
    /// Saved MQL for dynamic playlists.
    pub mql_query: Option<String>,
    /// Concert metadata.
    pub concert: Option<ConcertDoc>,
    /// Entries in order.
    #[serde(default)]
    pub entries: Vec<PlaylistEntryDoc>,
}

/// Supported preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PreferencesDoc {
    /// Autoplay.
    pub autoplay_enabled: bool,
    /// Prefer lossless.
    pub prefer_lossless: bool,
    /// Scrobble.
    pub scrobble_enabled: bool,
    /// Excluded canonical genre names.
    #[serde(default)]
    pub excluded_genres: Vec<String>,
}

/// Portable user-state document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct UserStateDocument {
    /// Exact schema.
    pub schema: String,
    /// Source identity.
    pub source: SourceRef,
    /// Favorites.
    #[serde(default)]
    pub favorites: Vec<FavoriteDoc>,
    /// Ratings.
    #[serde(default)]
    pub ratings: Vec<RatingDoc>,
    /// Dislikes.
    #[serde(default)]
    pub dislikes: Vec<DislikeDoc>,
    /// Artist favorites (absent when the source did not carry the section).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_favorites: Option<Vec<ArtistFavoriteDoc>>,
    /// Artist ratings (absent when the source did not carry the section).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_ratings: Option<Vec<ArtistRatingDoc>>,
    /// Release favorites (absent when the source did not carry the section).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_favorites: Option<Vec<ReleaseFavoriteDoc>>,
    /// Release ratings (absent when the source did not carry the section).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_ratings: Option<Vec<ReleaseRatingDoc>>,
    /// Artist dislikes (absent when the source did not carry the section).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_dislikes: Option<Vec<ArtistDislikeDoc>>,
    /// Release dislikes (absent when the source did not carry the section).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_dislikes: Option<Vec<ReleaseDislikeDoc>>,
    /// Track pins (absent when the source did not carry the section).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_pins: Option<Vec<TrackPinDoc>>,
    /// Artist pins (absent when the source did not carry the section).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_pins: Option<Vec<ArtistPinDoc>>,
    /// Release pins (absent when the source did not carry the section).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_pins: Option<Vec<ReleasePinDoc>>,
    /// History.
    #[serde(default)]
    pub history: HistoryDoc,
    /// Playlists.
    #[serde(default)]
    pub playlists: Vec<PlaylistDoc>,
    /// Preferences.
    pub preferences: Option<PreferencesDoc>,
}

/// Explicit legacy-to-canonical mapping supplied by the caller.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct LegacyMapping {
    /// Source legacy reference.
    pub legacy_ref: String,
    /// Canonical Track public id.
    pub track_id: String,
}

/// Preview outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewOutcome {
    /// Plan summary.
    pub plan: PlanSummary,
    /// Whether an identical request was replayed from an existing plan.
    pub replayed: bool,
}

/// Plan summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanSummary {
    /// Public id.
    pub public_id: PublicId<kind::Operation>,
    /// Target account public id.
    pub target_account: PublicId<kind::Account>,
    /// Actor public id string.
    pub created_by: String,
    /// Source namespace.
    pub source_namespace: String,
    /// Source instance.
    pub source_instance: String,
    /// Schema version.
    pub schema_version: String,
    /// Content digest.
    pub content_digest: String,
    /// Status.
    pub status: String,
    /// Items.
    pub item_count: i32,
    /// Applied items.
    pub applied_count: i32,
    /// Conflicts.
    pub conflict_count: i32,
    /// Unresolved items.
    pub unresolved_count: i32,
    /// Cursor.
    pub cursor_ordinal: i32,
    /// Plan revision.
    pub plan_revision: i64,
    /// Created epoch milliseconds.
    pub created_at_ms: i64,
    /// Applied epoch milliseconds.
    pub applied_at_ms: Option<i64>,
}

/// One plan item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanItem {
    /// Ordinal.
    pub ordinal: i32,
    /// Kind.
    pub kind: String,
    /// Decision.
    pub decision: String,
    /// Detail.
    pub detail: Option<String>,
    /// Source reference.
    pub source_ref: Option<String>,
}

/// Aggregate import statistics for one plan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlanStats {
    /// Plan items.
    pub total: i32,
    /// Items applied.
    pub added: i32,
    /// Items already present or protected by a newer local fact.
    pub already_existed: i32,
    /// Found items kept as a local conflict.
    pub conflicts: i32,
    /// Items still awaiting apply.
    pub pending: i32,
    /// Items whose legacy reference is unresolved.
    pub unresolved: i32,
    /// Distinct unresolved legacy Track references.
    pub missing_tracks: i32,
    /// Distinct Artist hints among unresolved references.
    pub missing_artists: i32,
    /// Distinct Release hints among unresolved references.
    pub missing_releases: i32,
    /// Found fraction in basis points (`10_000` = 100%).
    pub found_basis_points: u32,
    /// Imported-or-already-present fraction in basis points.
    pub completed_basis_points: u32,
}

/// Plan detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanDetail {
    /// Summary.
    pub plan: PlanSummary,
    /// Aggregate statistics.
    pub stats: PlanStats,
    /// Items page.
    pub items: Vec<PlanItem>,
    /// Cursor for the next item page.
    pub next_ordinal: Option<i32>,
}

/// Apply outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyOutcome {
    /// Status after the batch.
    pub status: String,
    /// Items applied in this batch.
    pub applied_now: i32,
    /// Remaining items with an `apply` decision.
    pub remaining: i32,
    /// New plan revision.
    pub plan_revision: i64,
    /// Total applied.
    pub applied_total: i32,
}

/// Unresolved reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnresolvedRef {
    /// Public id.
    pub public_id: PublicId<kind::Operation>,
    /// Legacy reference.
    pub legacy_ref: String,
    /// Hints.
    pub hints: Option<String>,
    /// First seen epoch milliseconds.
    pub first_seen_ms: i64,
    /// Resolved Track public id.
    pub resolved_track: Option<PublicId<kind::Track>>,
}

type RawPlanItem = (i32, String, String, Option<String>, Option<String>);
type RawPlaylist = (
    Uuid,
    String,
    Option<String>,
    String,
    String,
    Option<String>,
    Option<String>,
);
type RawUnresolved = (Uuid, String, Option<String>, i64, Option<Uuid>);

type RawPlan = (
    Uuid,
    Uuid,
    String,
    String,
    String,
    String,
    String,
    String,
    i32,
    i32,
    i32,
    i32,
    i32,
    i64,
    i64,
    Option<i64>,
);

fn plan_from(row: RawPlan) -> PlanSummary {
    let (
        public_id,
        target,
        created_by,
        source_namespace,
        source_instance,
        schema_version,
        content_digest,
        status,
        item_count,
        applied_count,
        conflict_count,
        unresolved_count,
        cursor_ordinal,
        plan_revision,
        created_at_ms,
        applied_at_ms,
    ) = row;
    PlanSummary {
        public_id: PublicId::from_uuid(public_id),
        target_account: PublicId::from_uuid(target),
        created_by,
        source_namespace,
        source_instance,
        schema_version,
        content_digest,
        status,
        item_count,
        applied_count,
        conflict_count,
        unresolved_count,
        cursor_ordinal,
        plan_revision,
        created_at_ms,
        applied_at_ms,
    }
}

const PLAN_SELECT: &str = "SELECT p.public_id, a.public_id, p.created_by, p.source_namespace, \
     p.source_instance, p.schema_version, p.content_digest, p.status, p.item_count, \
     p.applied_count, p.conflict_count, p.unresolved_count, p.cursor_ordinal, \
     p.plan_revision, (EXTRACT(EPOCH FROM p.created_at) * 1000)::bigint, \
     (EXTRACT(EPOCH FROM p.applied_at) * 1000)::bigint \
     FROM user_state_import p JOIN account a ON a.id = p.account_id";

async fn account_key(pool: &PgPool, account: Uuid) -> Result<i64, StoreError> {
    let row: Option<(i64,)> = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
        .bind(account)
        .fetch_optional(pool)
        .await?;
    row.map(|(id,)| id).ok_or(StoreError::NotFound)
}

/// Whether an account holds a capability.
async fn has_capability(
    pool: &PgPool,
    account: Uuid,
    capability: &str,
) -> Result<bool, StoreError> {
    let row: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM account_capability c JOIN account a ON a.id = c.account_id \
         WHERE a.public_id = $1 AND c.capability = $2 AND c.revoked_at IS NULL",
    )
    .bind(account)
    .bind(capability)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

/// Resolve a canonical Track public id, following one or more redirects.
async fn canonical_track(pool: &PgPool, public: Uuid) -> Result<Option<TrackId>, StoreError> {
    let mut current = public;
    for _ in 0..8 {
        let row: Option<(i64, bool, Option<Uuid>)> = sqlx::query_as(
            "SELECT t.id, t.retired_at IS NOT NULL, r.public_id \
             FROM track t LEFT JOIN track_redirect tr ON tr.from_track_id = t.id \
             LEFT JOIN track r ON r.id = tr.to_track_id WHERE t.public_id = $1",
        )
        .bind(current)
        .fetch_optional(pool)
        .await?;
        let Some((id, retired, redirect)) = row else {
            return Ok(None);
        };
        if !retired {
            return Ok(Some(
                TrackId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))?,
            ));
        }
        let Some(redirect) = redirect else {
            return Ok(None);
        };
        current = redirect;
    }
    Ok(None)
}

fn parse_uuid(value: &str, what: &str) -> Result<Uuid, StoreError> {
    Uuid::parse_str(value).map_err(|_| StoreError::InvalidInput(format!("{what} is not a UUID")))
}

fn validate_text(value: &str, what: &str, max: usize) -> Result<(), StoreError> {
    if value.trim().is_empty() || value.chars().count() > max {
        return Err(StoreError::InvalidInput(format!(
            "{what} must be 1-{max} characters"
        )));
    }
    Ok(())
}

#[allow(clippy::too_many_lines)] // one explicit per-section validation pass
fn validate_document(document: &UserStateDocument) -> Result<(), StoreError> {
    if document.schema != SCHEMA {
        return Err(StoreError::InvalidInput(format!(
            "unsupported schema {:?}; expected {SCHEMA}",
            document.schema
        )));
    }
    validate_text(&document.source.namespace, "source.namespace", 200)?;
    validate_text(&document.source.instance, "source.instance", 200)?;
    let artist_favorites = document.artist_favorites.as_deref().unwrap_or_default();
    let artist_ratings = document.artist_ratings.as_deref().unwrap_or_default();
    let release_favorites = document.release_favorites.as_deref().unwrap_or_default();
    let release_ratings = document.release_ratings.as_deref().unwrap_or_default();
    let artist_dislikes = document.artist_dislikes.as_deref().unwrap_or_default();
    let release_dislikes = document.release_dislikes.as_deref().unwrap_or_default();
    let track_pins = document.track_pins.as_deref().unwrap_or_default();
    let artist_pins = document.artist_pins.as_deref().unwrap_or_default();
    let release_pins = document.release_pins.as_deref().unwrap_or_default();
    let total = document.favorites.len()
        + document.ratings.len()
        + document.dislikes.len()
        + artist_favorites.len()
        + artist_ratings.len()
        + release_favorites.len()
        + release_ratings.len()
        + artist_dislikes.len()
        + release_dislikes.len()
        + track_pins.len()
        + artist_pins.len()
        + release_pins.len()
        + document.history.events.len()
        + document.history.summaries.len()
        + document.playlists.len()
        + usize::from(document.preferences.is_some());
    if total > MAX_ITEMS {
        return Err(StoreError::InvalidInput(format!(
            "a user-state import may contain at most {MAX_ITEMS} items"
        )));
    }
    if document.playlists.len() > MAX_PLAYLISTS {
        return Err(StoreError::InvalidInput(format!(
            "a user-state import may contain at most {MAX_PLAYLISTS} playlists"
        )));
    }
    for playlist in &document.playlists {
        if playlist.entries.len() > MAX_PLAYLIST_ENTRIES {
            return Err(StoreError::InvalidInput(
                "a playlist may contain at most 9999 entries".to_owned(),
            ));
        }
        validate_text(&playlist.title, "playlist.title", 200)?;
        if !matches!(playlist.kind.as_str(), "static" | "dynamic" | "concert") {
            return Err(StoreError::InvalidInput(
                "playlist.kind must be static, dynamic or concert".to_owned(),
            ));
        }
    }
    for rating in &document.ratings {
        if !(1..=5).contains(&rating.rating) {
            return Err(StoreError::InvalidInput(
                "rating must be between 1 and 5".to_owned(),
            ));
        }
    }
    for rating in artist_ratings {
        if !(1..=5).contains(&rating.rating) {
            return Err(StoreError::InvalidInput(
                "artist rating must be between 1 and 5".to_owned(),
            ));
        }
    }
    for rating in release_ratings {
        if !(1..=5).contains(&rating.rating) {
            return Err(StoreError::InvalidInput(
                "release rating must be between 1 and 5".to_owned(),
            ));
        }
    }
    for favorite in artist_favorites {
        artist_ref_label(&favorite.artist).ok_or_else(|| {
            StoreError::InvalidInput("an artist favorite requires artistId or legacyRef".to_owned())
        })?;
    }
    for rating in artist_ratings {
        artist_ref_label(&rating.artist).ok_or_else(|| {
            StoreError::InvalidInput("an artist rating requires artistId or legacyRef".to_owned())
        })?;
    }
    for favorite in release_favorites {
        release_ref_label(&favorite.release).ok_or_else(|| {
            StoreError::InvalidInput(
                "a release favorite requires releaseId or legacyRef".to_owned(),
            )
        })?;
    }
    for rating in release_ratings {
        release_ref_label(&rating.release).ok_or_else(|| {
            StoreError::InvalidInput("a release rating requires releaseId or legacyRef".to_owned())
        })?;
    }
    for dislike in artist_dislikes {
        artist_ref_label(&dislike.artist).ok_or_else(|| {
            StoreError::InvalidInput("an Artist dislike requires artistId or legacyRef".to_owned())
        })?;
    }
    for dislike in release_dislikes {
        release_ref_label(&dislike.release).ok_or_else(|| {
            StoreError::InvalidInput("a Release dislike requires releaseId or legacyRef".to_owned())
        })?;
    }
    for pin in track_pins {
        track_ref_label(&pin.track).ok_or_else(|| {
            StoreError::InvalidInput("a Track pin requires trackId or legacyRef".to_owned())
        })?;
        if pin
            .sort_order
            .is_some_and(|value| !(-1_000_000..=1_000_000).contains(&value))
        {
            return Err(StoreError::InvalidInput(
                "pin sortOrder must be between -1000000 and 1000000".to_owned(),
            ));
        }
    }
    for pin in artist_pins {
        artist_ref_label(&pin.artist).ok_or_else(|| {
            StoreError::InvalidInput("an Artist pin requires artistId or legacyRef".to_owned())
        })?;
        if pin
            .sort_order
            .is_some_and(|value| !(-1_000_000..=1_000_000).contains(&value))
        {
            return Err(StoreError::InvalidInput(
                "pin sortOrder must be between -1000000 and 1000000".to_owned(),
            ));
        }
    }
    for pin in release_pins {
        release_ref_label(&pin.release).ok_or_else(|| {
            StoreError::InvalidInput("a Release pin requires releaseId or legacyRef".to_owned())
        })?;
        if pin
            .sort_order
            .is_some_and(|value| !(-1_000_000..=1_000_000).contains(&value))
        {
            return Err(StoreError::InvalidInput(
                "pin sortOrder must be between -1000000 and 1000000".to_owned(),
            ));
        }
    }
    for event in &document.history.events {
        if event.id.trim().is_empty() || event.id.chars().count() > 200 {
            return Err(StoreError::InvalidInput(
                "history event id must be 1-200 characters".to_owned(),
            ));
        }
        if event.played_ms > 24 * 60 * 60 * 1_000 {
            return Err(StoreError::InvalidInput(
                "history playedMs must be at most 24 hours".to_owned(),
            ));
        }
    }
    for summary in &document.history.summaries {
        if summary.play_count < 0 || summary.played_ms.is_some_and(|value| value < 0) {
            return Err(StoreError::InvalidInput(
                "historical summary counts must be non-negative".to_owned(),
            ));
        }
    }
    Ok(())
}

fn track_ref_label(reference: &TrackRefDoc) -> Option<String> {
    reference
        .legacy_ref
        .clone()
        .or_else(|| reference.track_id.clone())
}

fn track_ref_hints(reference: &TrackRefDoc) -> Option<String> {
    let hints = serde_json::json!({
        "title": reference.title,
        "artist": reference.artist,
        "release": reference.release,
        "durationMs": reference.duration_ms,
    });
    let text = serde_json::to_string(&hints).unwrap_or_default();
    (text != "{}").then_some(text)
}

fn artist_ref_label(reference: &ArtistRefDoc) -> Option<String> {
    reference
        .legacy_ref
        .clone()
        .or_else(|| reference.artist_id.clone())
}

fn release_ref_label(reference: &ReleaseRefDoc) -> Option<String> {
    reference
        .legacy_ref
        .clone()
        .or_else(|| reference.release_id.clone())
}

fn artist_ref_hints(reference: &ArtistRefDoc) -> Option<String> {
    let hints = serde_json::json!({ "name": reference.name });
    let text = serde_json::to_string(&hints).unwrap_or_default();
    (text != "{}").then_some(text)
}

fn release_ref_hints(reference: &ReleaseRefDoc) -> Option<String> {
    let hints = serde_json::json!({
        "title": reference.title,
        "artist": reference.artist,
    });
    let text = serde_json::to_string(&hints).unwrap_or_default();
    (text != "{}").then_some(text)
}

async fn artist_raw(pool: &PgPool, public: Uuid) -> Result<Option<i64>, StoreError> {
    let row: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM artist WHERE public_id = $1 AND retired_at IS NULL")
            .bind(public)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(id,)| id))
}

async fn release_raw(pool: &PgPool, public: Uuid) -> Result<Option<i64>, StoreError> {
    let row: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM release WHERE public_id = $1 AND retired_at IS NULL")
            .bind(public)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(id,)| id))
}

async fn persist_artist_resolution(
    pool: &PgPool,
    account: Uuid,
    source: &SourceRef,
    legacy_ref: &str,
    reference: &ArtistRefDoc,
    resolved: i64,
) -> Result<(), StoreError> {
    let target = account_key(pool, account).await?;
    sqlx::query(
        "INSERT INTO user_state_unresolved \
         (public_id, account_id, source_namespace, source_instance, entity_kind, legacy_ref, \
          hints, resolved_artist_id, resolved_at) \
         VALUES ($1, $2, $3, $4, 'artist', $5, $6, $7, now()) \
         ON CONFLICT (account_id, source_namespace, source_instance, entity_kind, legacy_ref) \
         DO UPDATE SET resolved_artist_id = EXCLUDED.resolved_artist_id, \
                       resolved_at = EXCLUDED.resolved_at, \
                       hints = COALESCE(EXCLUDED.hints, user_state_unresolved.hints)",
    )
    .bind(PublicId::<kind::Operation>::generate().as_uuid())
    .bind(target)
    .bind(&source.namespace)
    .bind(&source.instance)
    .bind(legacy_ref)
    .bind(artist_ref_hints(reference))
    .bind(resolved)
    .execute(pool)
    .await?;
    Ok(())
}

async fn persist_release_resolution(
    pool: &PgPool,
    account: Uuid,
    source: &SourceRef,
    legacy_ref: &str,
    reference: &ReleaseRefDoc,
    resolved: i64,
) -> Result<(), StoreError> {
    let target = account_key(pool, account).await?;
    sqlx::query(
        "INSERT INTO user_state_unresolved \
         (public_id, account_id, source_namespace, source_instance, entity_kind, legacy_ref, \
          hints, resolved_release_id, resolved_at) \
         VALUES ($1, $2, $3, $4, 'release', $5, $6, $7, now()) \
         ON CONFLICT (account_id, source_namespace, source_instance, entity_kind, legacy_ref) \
         DO UPDATE SET resolved_release_id = EXCLUDED.resolved_release_id, \
                       resolved_at = EXCLUDED.resolved_at, \
                       hints = COALESCE(EXCLUDED.hints, user_state_unresolved.hints)",
    )
    .bind(PublicId::<kind::Operation>::generate().as_uuid())
    .bind(target)
    .bind(&source.namespace)
    .bind(&source.instance)
    .bind(legacy_ref)
    .bind(release_ref_hints(reference))
    .bind(resolved)
    .execute(pool)
    .await?;
    Ok(())
}

async fn resolve_artist(
    pool: &PgPool,
    account: Uuid,
    source: &SourceRef,
    reference: &ArtistRefDoc,
) -> Result<Result<i64, Option<String>>, StoreError> {
    if let Some(artist_id) = &reference.artist_id {
        let public = parse_uuid(artist_id, "artistId")?;
        return Ok(match artist_raw(pool, public).await? {
            Some(id) => Ok(id),
            None => Err(reference.legacy_ref.clone().or(Some(artist_id.clone()))),
        });
    }
    let Some(legacy) = &reference.legacy_ref else {
        return Err(StoreError::InvalidInput(
            "each Artist item requires artistId or legacyRef".to_owned(),
        ));
    };
    let resolved: Option<(i64,)> = sqlx::query_as(
        "SELECT resolved_artist_id FROM user_state_unresolved \
         WHERE account_id = (SELECT id FROM account WHERE public_id = $1) \
           AND source_namespace = $2 AND source_instance = $3 \
           AND entity_kind = 'artist' AND legacy_ref = $4 \
           AND resolved_artist_id IS NOT NULL",
    )
    .bind(account)
    .bind(&source.namespace)
    .bind(&source.instance)
    .bind(legacy)
    .fetch_optional(pool)
    .await?;
    if let Some((id,)) = resolved {
        return Ok(Ok(id));
    }
    if let Some(name) = reference.name.as_deref().and_then(search_key) {
        let rows: Vec<(i64,)> = sqlx::query_as(
            "SELECT id FROM artist WHERE name_key = $1 AND retired_at IS NULL LIMIT 2",
        )
        .bind(name.as_str())
        .fetch_all(pool)
        .await?;
        if let [(id,)] = rows.as_slice() {
            persist_artist_resolution(pool, account, source, legacy, reference, *id).await?;
            return Ok(Ok(*id));
        }
    }
    Ok(Err(Some(legacy.clone())))
}

async fn resolve_release(
    pool: &PgPool,
    account: Uuid,
    source: &SourceRef,
    reference: &ReleaseRefDoc,
) -> Result<Result<i64, Option<String>>, StoreError> {
    if let Some(release_id) = &reference.release_id {
        let public = parse_uuid(release_id, "releaseId")?;
        return Ok(match release_raw(pool, public).await? {
            Some(id) => Ok(id),
            None => Err(reference.legacy_ref.clone().or(Some(release_id.clone()))),
        });
    }
    let Some(legacy) = &reference.legacy_ref else {
        return Err(StoreError::InvalidInput(
            "each Release item requires releaseId or legacyRef".to_owned(),
        ));
    };
    let resolved: Option<(i64,)> = sqlx::query_as(
        "SELECT resolved_release_id FROM user_state_unresolved \
         WHERE account_id = (SELECT id FROM account WHERE public_id = $1) \
           AND source_namespace = $2 AND source_instance = $3 \
           AND entity_kind = 'release' AND legacy_ref = $4 \
           AND resolved_release_id IS NOT NULL",
    )
    .bind(account)
    .bind(&source.namespace)
    .bind(&source.instance)
    .bind(legacy)
    .fetch_optional(pool)
    .await?;
    if let Some((id,)) = resolved {
        return Ok(Ok(id));
    }
    if let Some(title) = reference.title.as_deref().and_then(search_key) {
        let artist = reference.artist.as_deref().and_then(search_key);
        let rows: Vec<(i64,)> = sqlx::query_as(
            "SELECT r.id FROM release r JOIN artist a ON a.id = r.main_artist_id \
             WHERE r.title_key = $1 AND r.retired_at IS NULL \
               AND ($2::text IS NULL OR a.name_key = $2) LIMIT 2",
        )
        .bind(title.as_str())
        .bind(artist.as_ref().map(SearchKey::as_str))
        .fetch_all(pool)
        .await?;
        if let [(id,)] = rows.as_slice() {
            persist_release_resolution(pool, account, source, legacy, reference, *id).await?;
            return Ok(Ok(*id));
        }
    }
    Ok(Err(Some(legacy.clone())))
}

/// Resolve one legacy reference from deterministic catalog evidence.
///
/// A normalized search key is candidate discovery, never identity. A resolution
/// requires exactly one non-retired Track whose normalized title equals the
/// hint, whose credited Artist (the Track primary Artist, else the Release main
/// Artist) has the same normalized name, and whose media duration is equal to or
/// longer than the legacy duration, or shorter by no more than two seconds. A
/// longer native duration is positive remaster/re-release evidence with no upper
/// bound. Incomplete or ambiguous evidence stays unresolved for review, and the
/// match is recorded so a later preview reuses the same decision.
async fn match_legacy_evidence(
    pool: &PgPool,
    account: Uuid,
    source: &SourceRef,
    legacy_ref: &str,
    reference: &TrackRefDoc,
) -> Result<Option<i64>, StoreError> {
    let Some(title) = reference.title.as_deref().and_then(search_key) else {
        return Ok(None);
    };
    let Some(artist) = reference.artist.as_deref().and_then(search_key) else {
        return Ok(None);
    };
    let Some(duration_ms) = reference
        .duration_ms
        .and_then(|value| i64::try_from(value).ok())
    else {
        return Ok(None);
    };
    let candidates: Vec<(i64,)> = sqlx::query_as(
        "SELECT t.id FROM track t \
         WHERE t.title_key = $1 AND t.retired_at IS NULL \
           AND EXISTS (SELECT 1 FROM media_asset ma WHERE ma.track_id = t.id \
                       AND ma.duration_ms IS NOT NULL \
                       AND ma.duration_ms >= $2 - 2000) \
           AND (EXISTS (SELECT 1 FROM track_artist_credit tac \
                        JOIN artist a ON a.id = tac.artist_id \
                        WHERE tac.track_id = t.id AND tac.role = 'primary_artist' \
                          AND a.name_key = $3) \
                OR (NOT EXISTS (SELECT 1 FROM track_artist_credit tac \
                                WHERE tac.track_id = t.id AND tac.role = 'primary_artist') \
                    AND EXISTS (SELECT 1 FROM release_membership rm \
                                JOIN release r ON r.id = rm.release_id \
                                JOIN artist a ON a.id = r.main_artist_id \
                                WHERE rm.track_id = t.id AND a.name_key = $3))) \
         LIMIT 2",
    )
    .bind(title.as_str())
    .bind(duration_ms)
    .bind(artist.as_str())
    .fetch_all(pool)
    .await?;
    let [(track,)] = candidates.as_slice() else {
        return Ok(None);
    };
    // The legacy reference table bounds its own column; a longer reference is
    // still resolvable for this plan, it just cannot be persisted for reuse.
    if legacy_ref.chars().count() <= 300 {
        let target = account_key(pool, account).await?;
        sqlx::query(
            "INSERT INTO user_state_unresolved \
             (public_id, account_id, source_namespace, source_instance, entity_kind, \
              legacy_ref, hints, resolved_track_id, resolved_at) \
             VALUES ($1, $2, $3, $4, 'track', $5, $6, $7, now()) \
             ON CONFLICT (account_id, source_namespace, source_instance, entity_kind, legacy_ref) \
             DO UPDATE SET resolved_track_id = EXCLUDED.resolved_track_id, \
                           resolved_at = EXCLUDED.resolved_at, \
                           hints = COALESCE(EXCLUDED.hints, user_state_unresolved.hints)",
        )
        .bind(PublicId::<kind::Operation>::generate().as_uuid())
        .bind(target)
        .bind(&source.namespace)
        .bind(&source.instance)
        .bind(legacy_ref)
        .bind(track_ref_hints(reference).as_deref())
        .bind(track)
        .execute(pool)
        .await?;
    }
    Ok(Some(*track))
}

fn document_digest(
    document: &UserStateDocument,
    mappings: &[LegacyMapping],
    target: Uuid,
) -> Result<String, StoreError> {
    let mut sorted: Vec<(String, String)> = mappings
        .iter()
        .map(|mapping| (mapping.legacy_ref.clone(), mapping.track_id.clone()))
        .collect();
    sorted.sort();
    let canonical = serde_json::to_vec(&(document, sorted, target.to_string()))
        .map_err(|error| StoreError::InvalidInput(error.to_string()))?;
    Ok(digest_bytes(&canonical))
}

struct PendingItem {
    kind: &'static str,
    source_ref: Option<String>,
    decision: &'static str,
    target_track: Option<i64>,
    detail: Option<String>,
    payload: String,
}

async fn resolve_track(
    pool: &PgPool,
    account: Uuid,
    source: &SourceRef,
    reference: &TrackRefDoc,
    mappings: &std::collections::HashMap<String, Uuid>,
) -> Result<Result<i64, Option<String>>, StoreError> {
    if let Some(track_id) = &reference.track_id {
        let uuid = parse_uuid(track_id, "trackId")?;
        return Ok(match canonical_track(pool, uuid).await? {
            Some(track) => Ok(track.raw()),
            None => Err(reference.legacy_ref.clone().or(Some(track_id.clone()))),
        });
    }
    if let Some(legacy) = &reference.legacy_ref {
        if let Some(track_id) = mappings.get(legacy) {
            return Ok(match canonical_track(pool, *track_id).await? {
                Some(track) => Ok(track.raw()),
                None => Err(Some(legacy.clone())),
            });
        }
        let resolved: Option<(Uuid,)> = sqlx::query_as(
            "SELECT t.public_id FROM user_state_unresolved u \
             JOIN account a ON a.id = u.account_id \
             JOIN track t ON t.id = u.resolved_track_id \
             WHERE a.public_id = $1 AND u.source_namespace = $2 AND u.source_instance = $3 \
               AND u.entity_kind = 'track' AND u.legacy_ref = $4 \
               AND u.resolved_track_id IS NOT NULL",
        )
        .bind(account)
        .bind(&source.namespace)
        .bind(&source.instance)
        .bind(legacy)
        .fetch_optional(pool)
        .await?;
        if let Some((track_id,)) = resolved {
            return Ok(match canonical_track(pool, track_id).await? {
                Some(track) => Ok(track.raw()),
                None => Err(Some(legacy.clone())),
            });
        }
        if let Some(track) = match_legacy_evidence(pool, account, source, legacy, reference).await?
        {
            return Ok(Ok(track));
        }
        return Ok(Err(Some(legacy.clone())));
    }
    Err(StoreError::InvalidInput(
        "each item requires trackId or legacyRef".to_owned(),
    ))
}

/// Build a preview plan.
///
/// # Errors
/// Returns [`StoreError`] for an invalid document, unknown schema, conflicting
/// idempotency key or database failure.
#[allow(clippy::too_many_lines)] // one deterministic planning pass
pub async fn preview(
    pool: &PgPool,
    actor: Uuid,
    target: Uuid,
    document: &UserStateDocument,
    mappings: &[LegacyMapping],
    idempotency_key: Option<&str>,
    _now: Timestamp,
) -> Result<PreviewOutcome, StoreError> {
    validate_document(document)?;
    if target != actor && !has_capability(pool, actor, "admin_accounts").await? {
        return Err(StoreError::InvalidInput(
            "a cross-account import requires the admin_accounts capability".to_owned(),
        ));
    }
    let target_key = account_key(pool, target).await?;
    let actor_key = actor.to_string();
    let content_digest = document_digest(document, mappings, target)?;
    if let Some(key) = idempotency_key {
        validate_text(key, "idempotencyKey", 200)?;
        let existing: Option<(String, Uuid)> = sqlx::query_as(
            "SELECT content_digest, public_id FROM user_state_import \
             WHERE account_id = $1 AND idempotency_key = $2",
        )
        .bind(target_key)
        .bind(key)
        .fetch_optional(pool)
        .await?;
        if let Some((digest, plan_public)) = existing {
            if digest != content_digest {
                return Err(StoreError::InvalidInput(
                    "the idempotency key was used with a different document".to_owned(),
                ));
            }
            let plan = plan_by_public(pool, PublicId::from_uuid(plan_public))
                .await?
                .ok_or(StoreError::NotFound)?;
            return Ok(PreviewOutcome {
                plan,
                replayed: true,
            });
        }
    }
    let mapping_map: std::collections::HashMap<String, Uuid> = mappings
        .iter()
        .map(|mapping| {
            (mapping.legacy_ref.clone(), {
                Uuid::parse_str(&mapping.track_id).unwrap_or_default()
            })
        })
        .collect();
    let mut pending: Vec<PendingItem> = Vec::new();
    let mut unresolved: Vec<(String, Option<String>, &'static str)> = Vec::new();
    let mut conflicts = 0_i32;

    // Favorites.
    for favorite in &document.favorites {
        match resolve_track(
            pool,
            target,
            &document.source,
            &favorite.track,
            &mapping_map,
        )
        .await?
        {
            Err(legacy) => {
                unresolved.push((
                    legacy.unwrap_or_default(),
                    track_ref_hints(&favorite.track),
                    "track",
                ));
                pending.push(PendingItem {
                    kind: "favorite",
                    source_ref: track_ref_label(&favorite.track),
                    decision: "unresolved",
                    target_track: None,
                    detail: Some("legacy reference needs review".to_owned()),
                    payload: "{}".to_owned(),
                });
            }
            Ok(track) => {
                let exists: Option<(i32,)> = sqlx::query_as(
                    "SELECT 1 FROM track_favorite WHERE account_id = $1 AND track_id = $2",
                )
                .bind(target_key)
                .bind(track)
                .fetch_optional(pool)
                .await?;
                let decision = if exists.is_some() { "skipped" } else { "apply" };
                pending.push(PendingItem {
                    kind: "favorite",
                    source_ref: track_ref_label(&favorite.track),
                    decision,
                    target_track: Some(track),
                    detail: exists.map(|_| "already a favorite; the local fact is kept".to_owned()),
                    payload: serde_json::json!({
                        "trackId": track,
                        "favoritedAtMillis": favorite.favorited_at_millis,
                    })
                    .to_string(),
                });
            }
        }
    }
    // Ratings.
    for rating in &document.ratings {
        match resolve_track(pool, target, &document.source, &rating.track, &mapping_map).await? {
            Err(legacy) => {
                unresolved.push((
                    legacy.unwrap_or_default(),
                    track_ref_hints(&rating.track),
                    "track",
                ));
                pending.push(PendingItem {
                    kind: "rating",
                    source_ref: track_ref_label(&rating.track),
                    decision: "unresolved",
                    target_track: None,
                    detail: Some("legacy reference needs review".to_owned()),
                    payload: "{}".to_owned(),
                });
            }
            Ok(track) => {
                let local: Option<(i16, i64)> = sqlx::query_as(
                    "SELECT rating, (EXTRACT(EPOCH FROM rated_at) * 1000)::bigint \
                     FROM track_rating WHERE account_id = $1 AND track_id = $2",
                )
                .bind(target_key)
                .bind(track)
                .fetch_optional(pool)
                .await?;
                let (decision, detail) = match (local, rating.rated_at_millis) {
                    (None, _) => ("apply", None),
                    (Some(_), None) => (
                        "conflict",
                        Some(
                            "local rating exists and the imported chronology is unknown".to_owned(),
                        ),
                    ),
                    (Some((_, local_ms)), Some(imported_ms)) if imported_ms > local_ms => {
                        ("apply", Some("the imported rating is newer".to_owned()))
                    }
                    (Some(_), Some(_)) => (
                        "skip_newer",
                        Some("a newer local rating is kept".to_owned()),
                    ),
                };
                if decision == "conflict" {
                    conflicts = conflicts.saturating_add(1);
                }
                pending.push(PendingItem {
                    kind: "rating",
                    source_ref: track_ref_label(&rating.track),
                    decision,
                    target_track: Some(track),
                    detail,
                    payload: serde_json::json!({
                        "trackId": track,
                        "rating": rating.rating,
                        "ratedAtMillis": rating.rated_at_millis,
                    })
                    .to_string(),
                });
            }
        }
    }
    // Dislikes.
    for dislike in &document.dislikes {
        match resolve_track(pool, target, &document.source, &dislike.track, &mapping_map).await? {
            Err(legacy) => {
                unresolved.push((
                    legacy.unwrap_or_default(),
                    track_ref_hints(&dislike.track),
                    "track",
                ));
                pending.push(PendingItem {
                    kind: "dislike",
                    source_ref: track_ref_label(&dislike.track),
                    decision: "unresolved",
                    target_track: None,
                    detail: Some("legacy reference needs review".to_owned()),
                    payload: "{}".to_owned(),
                });
            }
            Ok(track) => {
                let exists: Option<(i32,)> = sqlx::query_as(
                    "SELECT 1 FROM track_dislike WHERE account_id = $1 AND track_id = $2",
                )
                .bind(target_key)
                .bind(track)
                .fetch_optional(pool)
                .await?;
                let decision = if exists.is_some() { "skipped" } else { "apply" };
                pending.push(PendingItem {
                    kind: "dislike",
                    source_ref: track_ref_label(&dislike.track),
                    decision,
                    target_track: Some(track),
                    detail: exists.map(|_| "already disliked".to_owned()),
                    payload: serde_json::json!({
                        "trackId": track,
                        "dislikedAtMillis": dislike.disliked_at_millis,
                    })
                    .to_string(),
                });
            }
        }
    }
    // Artist favorites.
    for favorite in document.artist_favorites.iter().flatten() {
        match resolve_artist(pool, target, &document.source, &favorite.artist).await? {
            Err(legacy) => {
                unresolved.push((
                    legacy.unwrap_or_default(),
                    artist_ref_hints(&favorite.artist),
                    "artist",
                ));
                pending.push(PendingItem {
                    kind: "artist_favorite",
                    source_ref: artist_ref_label(&favorite.artist),
                    decision: "unresolved",
                    target_track: None,
                    detail: Some("legacy Artist reference needs review".to_owned()),
                    payload: "{}".to_owned(),
                });
            }
            Ok(artist) => {
                let exists: Option<(i32,)> = sqlx::query_as(
                    "SELECT 1 FROM artist_favorite WHERE account_id = $1 AND artist_id = $2",
                )
                .bind(target_key)
                .bind(artist)
                .fetch_optional(pool)
                .await?;
                let decision = if exists.is_some() { "skipped" } else { "apply" };
                pending.push(PendingItem {
                    kind: "artist_favorite",
                    source_ref: artist_ref_label(&favorite.artist),
                    decision,
                    target_track: None,
                    detail: exists
                        .map(|_| "already an Artist favorite; the local fact is kept".to_owned()),
                    payload: serde_json::json!({
                        "artistId": artist,
                        "favoritedAtMillis": favorite.favorited_at_millis,
                    })
                    .to_string(),
                });
            }
        }
    }
    // Artist ratings.
    for rating in document.artist_ratings.iter().flatten() {
        match resolve_artist(pool, target, &document.source, &rating.artist).await? {
            Err(legacy) => {
                unresolved.push((
                    legacy.unwrap_or_default(),
                    artist_ref_hints(&rating.artist),
                    "artist",
                ));
                pending.push(PendingItem {
                    kind: "artist_rating",
                    source_ref: artist_ref_label(&rating.artist),
                    decision: "unresolved",
                    target_track: None,
                    detail: Some("legacy Artist reference needs review".to_owned()),
                    payload: "{}".to_owned(),
                });
            }
            Ok(artist) => {
                let local: Option<(i16, i64)> = sqlx::query_as(
                    "SELECT rating, (EXTRACT(EPOCH FROM rated_at) * 1000)::bigint \
                     FROM artist_rating WHERE account_id = $1 AND artist_id = $2",
                )
                .bind(target_key)
                .bind(artist)
                .fetch_optional(pool)
                .await?;
                let (decision, detail) = match (local, rating.rated_at_millis) {
                    (None, _) => ("apply", None),
                    (Some(_), None) => (
                        "conflict",
                        Some(
                            "local Artist rating exists and the imported chronology is unknown"
                                .to_owned(),
                        ),
                    ),
                    (Some((_, local_ms)), Some(imported_ms)) if imported_ms > local_ms => (
                        "apply",
                        Some("the imported Artist rating is newer".to_owned()),
                    ),
                    (Some(_), Some(_)) => (
                        "skip_newer",
                        Some("a newer local Artist rating is kept".to_owned()),
                    ),
                };
                if decision == "conflict" {
                    conflicts = conflicts.saturating_add(1);
                }
                pending.push(PendingItem {
                    kind: "artist_rating",
                    source_ref: artist_ref_label(&rating.artist),
                    decision,
                    target_track: None,
                    detail,
                    payload: serde_json::json!({
                        "artistId": artist,
                        "rating": rating.rating,
                        "ratedAtMillis": rating.rated_at_millis,
                    })
                    .to_string(),
                });
            }
        }
    }
    // Release favorites.
    for favorite in document.release_favorites.iter().flatten() {
        match resolve_release(pool, target, &document.source, &favorite.release).await? {
            Err(legacy) => {
                unresolved.push((
                    legacy.unwrap_or_default(),
                    release_ref_hints(&favorite.release),
                    "release",
                ));
                pending.push(PendingItem {
                    kind: "release_favorite",
                    source_ref: release_ref_label(&favorite.release),
                    decision: "unresolved",
                    target_track: None,
                    detail: Some("legacy Release reference needs review".to_owned()),
                    payload: "{}".to_owned(),
                });
            }
            Ok(release) => {
                let exists: Option<(i32,)> = sqlx::query_as(
                    "SELECT 1 FROM release_favorite WHERE account_id = $1 AND release_id = $2",
                )
                .bind(target_key)
                .bind(release)
                .fetch_optional(pool)
                .await?;
                let decision = if exists.is_some() { "skipped" } else { "apply" };
                pending.push(PendingItem {
                    kind: "release_favorite",
                    source_ref: release_ref_label(&favorite.release),
                    decision,
                    target_track: None,
                    detail: exists
                        .map(|_| "already a Release favorite; the local fact is kept".to_owned()),
                    payload: serde_json::json!({
                        "releaseId": release,
                        "favoritedAtMillis": favorite.favorited_at_millis,
                    })
                    .to_string(),
                });
            }
        }
    }
    // Release ratings.
    for rating in document.release_ratings.iter().flatten() {
        match resolve_release(pool, target, &document.source, &rating.release).await? {
            Err(legacy) => {
                unresolved.push((
                    legacy.unwrap_or_default(),
                    release_ref_hints(&rating.release),
                    "release",
                ));
                pending.push(PendingItem {
                    kind: "release_rating",
                    source_ref: release_ref_label(&rating.release),
                    decision: "unresolved",
                    target_track: None,
                    detail: Some("legacy Release reference needs review".to_owned()),
                    payload: "{}".to_owned(),
                });
            }
            Ok(release) => {
                let local: Option<(i16, i64)> = sqlx::query_as(
                    "SELECT rating, (EXTRACT(EPOCH FROM rated_at) * 1000)::bigint \
                     FROM release_rating WHERE account_id = $1 AND release_id = $2",
                )
                .bind(target_key)
                .bind(release)
                .fetch_optional(pool)
                .await?;
                let (decision, detail) = match (local, rating.rated_at_millis) {
                    (None, _) => ("apply", None),
                    (Some(_), None) => (
                        "conflict",
                        Some(
                            "local Release rating exists and the imported chronology is unknown"
                                .to_owned(),
                        ),
                    ),
                    (Some((_, local_ms)), Some(imported_ms)) if imported_ms > local_ms => (
                        "apply",
                        Some("the imported Release rating is newer".to_owned()),
                    ),
                    (Some(_), Some(_)) => (
                        "skip_newer",
                        Some("a newer local Release rating is kept".to_owned()),
                    ),
                };
                if decision == "conflict" {
                    conflicts = conflicts.saturating_add(1);
                }
                pending.push(PendingItem {
                    kind: "release_rating",
                    source_ref: release_ref_label(&rating.release),
                    decision,
                    target_track: None,
                    detail,
                    payload: serde_json::json!({
                        "releaseId": release,
                        "rating": rating.rating,
                        "ratedAtMillis": rating.rated_at_millis,
                    })
                    .to_string(),
                });
            }
        }
    }
    // Artist dislikes.
    for dislike in document.artist_dislikes.iter().flatten() {
        match resolve_artist(pool, target, &document.source, &dislike.artist).await? {
            Err(legacy) => {
                unresolved.push((
                    legacy.unwrap_or_default(),
                    artist_ref_hints(&dislike.artist),
                    "artist",
                ));
                pending.push(PendingItem {
                    kind: "artist_dislike",
                    source_ref: artist_ref_label(&dislike.artist),
                    decision: "unresolved",
                    target_track: None,
                    detail: Some("legacy Artist reference needs review".to_owned()),
                    payload: "{}".to_owned(),
                });
            }
            Ok(artist) => {
                let exists: Option<(i32,)> = sqlx::query_as(
                    "SELECT 1 FROM artist_dislike WHERE account_id = $1 AND artist_id = $2",
                )
                .bind(target_key)
                .bind(artist)
                .fetch_optional(pool)
                .await?;
                pending.push(PendingItem {
                    kind: "artist_dislike",
                    source_ref: artist_ref_label(&dislike.artist),
                    decision: if exists.is_some() { "skipped" } else { "apply" },
                    target_track: None,
                    detail: exists
                        .map(|_| "already an Artist dislike; the local fact is kept".to_owned()),
                    payload: serde_json::json!({
                        "artistId": artist,
                        "dislikedAtMillis": dislike.disliked_at_millis,
                    })
                    .to_string(),
                });
            }
        }
    }
    // Release dislikes.
    for dislike in document.release_dislikes.iter().flatten() {
        match resolve_release(pool, target, &document.source, &dislike.release).await? {
            Err(legacy) => {
                unresolved.push((
                    legacy.unwrap_or_default(),
                    release_ref_hints(&dislike.release),
                    "release",
                ));
                pending.push(PendingItem {
                    kind: "release_dislike",
                    source_ref: release_ref_label(&dislike.release),
                    decision: "unresolved",
                    target_track: None,
                    detail: Some("legacy Release reference needs review".to_owned()),
                    payload: "{}".to_owned(),
                });
            }
            Ok(release) => {
                let exists: Option<(i32,)> = sqlx::query_as(
                    "SELECT 1 FROM release_dislike WHERE account_id = $1 AND release_id = $2",
                )
                .bind(target_key)
                .bind(release)
                .fetch_optional(pool)
                .await?;
                pending.push(PendingItem {
                    kind: "release_dislike",
                    source_ref: release_ref_label(&dislike.release),
                    decision: if exists.is_some() { "skipped" } else { "apply" },
                    target_track: None,
                    detail: exists
                        .map(|_| "already a Release dislike; the local fact is kept".to_owned()),
                    payload: serde_json::json!({
                        "releaseId": release,
                        "dislikedAtMillis": dislike.disliked_at_millis,
                    })
                    .to_string(),
                });
            }
        }
    }
    // Track pins.
    for pin in document.track_pins.iter().flatten() {
        match resolve_track(pool, target, &document.source, &pin.track, &mapping_map).await? {
            Err(legacy) => {
                unresolved.push((
                    legacy.unwrap_or_default(),
                    track_ref_hints(&pin.track),
                    "track",
                ));
                pending.push(PendingItem {
                    kind: "track_pin",
                    source_ref: track_ref_label(&pin.track),
                    decision: "unresolved",
                    target_track: None,
                    detail: Some("legacy reference needs review".to_owned()),
                    payload: "{}".to_owned(),
                });
            }
            Ok(track) => {
                let exists: Option<(i32,)> = sqlx::query_as(
                    "SELECT 1 FROM track_pin WHERE account_id = $1 AND track_id = $2",
                )
                .bind(target_key)
                .bind(track)
                .fetch_optional(pool)
                .await?;
                pending.push(PendingItem {
                    kind: "track_pin",
                    source_ref: track_ref_label(&pin.track),
                    decision: if exists.is_some() { "skipped" } else { "apply" },
                    target_track: Some(track),
                    detail: exists.map(|_| "already pinned; the local fact is kept".to_owned()),
                    payload: serde_json::json!({
                        "trackId": track,
                        "pinnedAtMillis": pin.pinned_at_millis,
                        "sortOrder": pin.sort_order.unwrap_or(0),
                    })
                    .to_string(),
                });
            }
        }
    }
    // Artist pins.
    for pin in document.artist_pins.iter().flatten() {
        match resolve_artist(pool, target, &document.source, &pin.artist).await? {
            Err(legacy) => {
                unresolved.push((
                    legacy.unwrap_or_default(),
                    artist_ref_hints(&pin.artist),
                    "artist",
                ));
                pending.push(PendingItem {
                    kind: "artist_pin",
                    source_ref: artist_ref_label(&pin.artist),
                    decision: "unresolved",
                    target_track: None,
                    detail: Some("legacy Artist reference needs review".to_owned()),
                    payload: "{}".to_owned(),
                });
            }
            Ok(artist) => {
                let exists: Option<(i32,)> = sqlx::query_as(
                    "SELECT 1 FROM artist_pin WHERE account_id = $1 AND artist_id = $2",
                )
                .bind(target_key)
                .bind(artist)
                .fetch_optional(pool)
                .await?;
                pending.push(PendingItem {
                    kind: "artist_pin",
                    source_ref: artist_ref_label(&pin.artist),
                    decision: if exists.is_some() { "skipped" } else { "apply" },
                    target_track: None,
                    detail: exists.map(|_| "already pinned; the local fact is kept".to_owned()),
                    payload: serde_json::json!({
                        "artistId": artist,
                        "pinnedAtMillis": pin.pinned_at_millis,
                        "sortOrder": pin.sort_order.unwrap_or(0),
                    })
                    .to_string(),
                });
            }
        }
    }
    // Release pins.
    for pin in document.release_pins.iter().flatten() {
        match resolve_release(pool, target, &document.source, &pin.release).await? {
            Err(legacy) => {
                unresolved.push((
                    legacy.unwrap_or_default(),
                    release_ref_hints(&pin.release),
                    "release",
                ));
                pending.push(PendingItem {
                    kind: "release_pin",
                    source_ref: release_ref_label(&pin.release),
                    decision: "unresolved",
                    target_track: None,
                    detail: Some("legacy Release reference needs review".to_owned()),
                    payload: "{}".to_owned(),
                });
            }
            Ok(release) => {
                let exists: Option<(i32,)> = sqlx::query_as(
                    "SELECT 1 FROM release_pin WHERE account_id = $1 AND release_id = $2",
                )
                .bind(target_key)
                .bind(release)
                .fetch_optional(pool)
                .await?;
                pending.push(PendingItem {
                    kind: "release_pin",
                    source_ref: release_ref_label(&pin.release),
                    decision: if exists.is_some() { "skipped" } else { "apply" },
                    target_track: None,
                    detail: exists.map(|_| "already pinned; the local fact is kept".to_owned()),
                    payload: serde_json::json!({
                        "releaseId": release,
                        "pinnedAtMillis": pin.pinned_at_millis,
                        "sortOrder": pin.sort_order.unwrap_or(0),
                    })
                    .to_string(),
                });
            }
        }
    }
    // Dated history events.
    for event in &document.history.events {
        match resolve_track(pool, target, &document.source, &event.track, &mapping_map).await? {
            Err(legacy) => {
                unresolved.push((
                    legacy.unwrap_or_default(),
                    track_ref_hints(&event.track),
                    "track",
                ));
                pending.push(PendingItem {
                    kind: "history_event",
                    source_ref: track_ref_label(&event.track),
                    decision: "unresolved",
                    target_track: None,
                    detail: Some("legacy reference needs review".to_owned()),
                    payload: "{}".to_owned(),
                });
            }
            Ok(track) => pending.push(PendingItem {
                kind: "history_event",
                source_ref: Some(event.id.clone()),
                decision: "apply",
                target_track: Some(track),
                detail: Some("dated evidence; qualification is not assumed".to_owned()),
                payload: serde_json::json!({
                    "trackId": track,
                    "id": event.id,
                    "occurredAtMillis": event.occurred_at_millis,
                    "playedMs": event.played_ms,
                    "source": event.source,
                    "qualification": event.qualification,
                })
                .to_string(),
            }),
        }
    }
    // Historical summaries.
    for summary in &document.history.summaries {
        match resolve_track(pool, target, &document.source, &summary.track, &mapping_map).await? {
            Err(legacy) => {
                unresolved.push((
                    legacy.unwrap_or_default(),
                    track_ref_hints(&summary.track),
                    "track",
                ));
                pending.push(PendingItem {
                    kind: "history_summary",
                    source_ref: track_ref_label(&summary.track),
                    decision: "unresolved",
                    target_track: None,
                    detail: Some("legacy reference needs review".to_owned()),
                    payload: "{}".to_owned(),
                });
            }
            Ok(track) => {
                let exists: Option<(i64, i64)> = sqlx::query_as(
                    "SELECT play_count, played_ms FROM historical_play_summary \
                     WHERE account_id = $1 AND track_id = $2 AND source_namespace = $3 \
                       AND source_instance = $4",
                )
                .bind(target_key)
                .bind(track)
                .bind(&document.source.namespace)
                .bind(&document.source.instance)
                .fetch_optional(pool)
                .await?;
                let (decision, detail) = match exists {
                    None => ("apply", None),
                    Some(_) => (
                        "conflict",
                        Some("a summary already exists for this source and Track".to_owned()),
                    ),
                };
                if decision == "conflict" {
                    conflicts = conflicts.saturating_add(1);
                }
                pending.push(PendingItem {
                    kind: "history_summary",
                    source_ref: track_ref_label(&summary.track),
                    decision,
                    target_track: Some(track),
                    detail,
                    payload: serde_json::json!({
                        "trackId": track,
                        "playCount": summary.play_count,
                        "playedMs": summary.played_ms,
                        "lastPlayedAtMillis": summary.last_played_at_millis,
                    })
                    .to_string(),
                });
            }
        }
    }
    // Playlists are create-only; an already-mapped source playlist is a conflict.
    for playlist in &document.playlists {
        let mapped: Option<(Uuid,)> = if let Some(source_id) = &playlist.id {
            sqlx::query_as(
                "SELECT playlist_public_id FROM user_state_playlist_map \
                 WHERE account_id = $1 AND source_namespace = $2 AND source_instance = $3 \
                   AND source_playlist_ref = $4",
            )
            .bind(target_key)
            .bind(&document.source.namespace)
            .bind(&document.source.instance)
            .bind(source_id)
            .fetch_optional(pool)
            .await?
        } else {
            None
        };
        let (decision, detail) = match mapped {
            Some(_) => (
                "conflict",
                Some("this source playlist was already imported and is never modified".to_owned()),
            ),
            None => ("apply", None),
        };
        if decision == "conflict" {
            conflicts = conflicts.saturating_add(1);
        }
        pending.push(PendingItem {
            kind: "playlist",
            source_ref: playlist.id.clone(),
            decision,
            target_track: None,
            detail,
            payload: serde_json::to_string(playlist)
                .map_err(|error| StoreError::InvalidInput(error.to_string()))?,
        });
    }
    // Preferences apply only when the account has none.
    if let Some(preferences) = &document.preferences {
        let exists: Option<(i32,)> =
            sqlx::query_as("SELECT 1 FROM account_listener_preference WHERE account_id = $1")
                .bind(target_key)
                .fetch_optional(pool)
                .await?;
        let (decision, detail) = if exists.is_some() {
            (
                "conflict",
                Some("local preferences exist and are never overwritten".to_owned()),
            )
        } else {
            ("apply", None)
        };
        if decision == "conflict" {
            conflicts = conflicts.saturating_add(1);
        }
        pending.push(PendingItem {
            kind: "preference",
            source_ref: None,
            decision,
            target_track: None,
            detail,
            payload: serde_json::to_string(preferences)
                .map_err(|error| StoreError::InvalidInput(error.to_string()))?,
        });
    }
    let unresolved_count = i32::try_from(unresolved.len()).unwrap_or(i32::MAX);
    let item_count = i32::try_from(pending.len()).unwrap_or(i32::MAX);
    let plan_public = PublicId::<kind::Operation>::generate();
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO user_state_import \
         (public_id, account_id, created_by, source_namespace, source_instance, \
          schema_version, content_digest, status, item_count, conflict_count, \
          unresolved_count, idempotency_key) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'preview', $8, $9, $10, $11)",
    )
    .bind(plan_public.as_uuid())
    .bind(target_key)
    .bind(&actor_key)
    .bind(&document.source.namespace)
    .bind(&document.source.instance)
    .bind(SCHEMA)
    .bind(&content_digest)
    .bind(item_count)
    .bind(conflicts)
    .bind(unresolved_count)
    .bind(idempotency_key)
    .execute(&mut *tx)
    .await?;
    let plan_id: (i64,) = sqlx::query_as("SELECT id FROM user_state_import WHERE public_id = $1")
        .bind(plan_public.as_uuid())
        .fetch_one(&mut *tx)
        .await?;
    for (index, item) in pending.iter().enumerate() {
        sqlx::query(
            "INSERT INTO user_state_import_item \
             (plan_id, ordinal, kind, source_ref, decision, target_track_id, \
              target_artist_id, target_release_id, detail, payload) \
             VALUES ($1, $2, $3, $4, $5, $6, \
                     NULLIF(($8::jsonb->>'artistId'), '')::bigint, \
                     NULLIF(($8::jsonb->>'releaseId'), '')::bigint, $7, $8)",
        )
        .bind(plan_id.0)
        .bind(i32::try_from(index).unwrap_or(i32::MAX))
        .bind(item.kind)
        .bind(item.source_ref.as_deref())
        .bind(item.decision)
        .bind(item.target_track)
        .bind(item.detail.as_deref())
        .bind(&item.payload)
        .execute(&mut *tx)
        .await?;
    }
    for (legacy_ref, hints, entity_kind) in unresolved {
        if legacy_ref.trim().is_empty() {
            continue;
        }
        sqlx::query(
            "INSERT INTO user_state_unresolved \
             (public_id, account_id, source_namespace, source_instance, entity_kind, \
              legacy_ref, hints, last_plan_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
             ON CONFLICT (account_id, source_namespace, source_instance, entity_kind, legacy_ref) \
             DO UPDATE SET hints = COALESCE(EXCLUDED.hints, user_state_unresolved.hints), \
                 last_plan_id = EXCLUDED.last_plan_id",
        )
        .bind(PublicId::<kind::Operation>::generate().as_uuid())
        .bind(target_key)
        .bind(&document.source.namespace)
        .bind(&document.source.instance)
        .bind(entity_kind)
        .bind(&legacy_ref)
        .bind(hints.as_deref())
        .bind(plan_id.0)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    let plan = plan_by_public(pool, plan_public)
        .await?
        .ok_or(StoreError::NotFound)?;
    Ok(PreviewOutcome {
        plan,
        replayed: false,
    })
}

/// Fetch a plan summary by public id.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn plan_by_public(
    pool: &PgPool,
    plan: PublicId<kind::Operation>,
) -> Result<Option<PlanSummary>, StoreError> {
    let rows: Vec<RawPlan> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{PLAN_SELECT} WHERE p.public_id = $1"
    )))
    .bind(plan.as_uuid())
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(plan_from).next())
}

/// List plans for the actor's own account (admins see their own too).
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list_plans(
    pool: &PgPool,
    account: Uuid,
    include_all: bool,
    limit: u32,
) -> Result<Vec<PlanSummary>, StoreError> {
    let rows: Vec<RawPlan> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{PLAN_SELECT} WHERE ($2 OR a.public_id = $1) ORDER BY p.id DESC LIMIT $3"
    )))
    .bind(account)
    .bind(include_all)
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(plan_from).collect())
}

fn basis_points(part: i32, total: i32) -> u32 {
    if total <= 0 {
        return 10_000;
    }
    let scaled = (i64::from(part.max(0)) * 10_000) / i64::from(total);
    u32::try_from(scaled.clamp(0, 10_000)).unwrap_or(0)
}

/// Aggregate one plan's decisions plus the distinct unresolved Track, Artist and
/// Release hints. Counts come from the plan items, never from the whole account,
/// so a later plan cannot inflate an earlier report.
async fn plan_stats(pool: &PgPool, plan_id: i64) -> Result<PlanStats, StoreError> {
    let decisions: Vec<(String, i64)> = sqlx::query_as(
        "SELECT decision, count(*) FROM user_state_import_item WHERE plan_id = $1 \
         GROUP BY decision",
    )
    .bind(plan_id)
    .fetch_all(pool)
    .await?;
    let mut stats = PlanStats::default();
    for (decision, count) in decisions {
        let count = i32::try_from(count).unwrap_or(i32::MAX);
        stats.total = stats.total.saturating_add(count);
        match decision.as_str() {
            "applied" => stats.added = stats.added.saturating_add(count),
            "skipped" | "skip_newer" => {
                stats.already_existed = stats.already_existed.saturating_add(count);
            }
            "conflict" => stats.conflicts = stats.conflicts.saturating_add(count),
            "apply" => stats.pending = stats.pending.saturating_add(count),
            "unresolved" => stats.unresolved = stats.unresolved.saturating_add(count),
            _ => {}
        }
    }
    let missing: (i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT \
           count(DISTINCT u.legacy_ref) FILTER (WHERE u.entity_kind = 'track'), \
           count(DISTINCT NULLIF(u.hints::jsonb->>'artist', '')) \
             FILTER (WHERE u.entity_kind = 'track'), \
           count(DISTINCT NULLIF(u.hints::jsonb->>'release', '')) \
             FILTER (WHERE u.entity_kind = 'track'), \
           count(DISTINCT u.legacy_ref) FILTER (WHERE u.entity_kind = 'artist'), \
           count(DISTINCT u.legacy_ref) FILTER (WHERE u.entity_kind = 'release') \
         FROM user_state_import_item i \
         JOIN user_state_import p ON p.id = i.plan_id \
         JOIN user_state_unresolved u ON u.account_id = p.account_id \
           AND u.source_namespace = p.source_namespace \
           AND u.source_instance = p.source_instance \
           AND u.entity_kind = CASE i.kind WHEN 'artist_favorite' THEN 'artist' WHEN 'artist_rating' THEN 'artist' WHEN 'artist_dislike' THEN 'artist' WHEN 'artist_pin' THEN 'artist' WHEN 'release_favorite' THEN 'release' WHEN 'release_rating' THEN 'release' WHEN 'release_dislike' THEN 'release' WHEN 'release_pin' THEN 'release' ELSE 'track' END \
           AND u.legacy_ref = i.source_ref \
         WHERE i.plan_id = $1 AND i.decision = 'unresolved'",
    )
    .bind(plan_id)
    .fetch_one(pool)
    .await?;
    stats.missing_tracks = i32::try_from(missing.0).unwrap_or(i32::MAX);
    stats.missing_artists = i32::try_from(missing.1 + missing.3).unwrap_or(i32::MAX);
    stats.missing_releases = i32::try_from(missing.2 + missing.4).unwrap_or(i32::MAX);
    let found = stats.total.saturating_sub(stats.unresolved);
    let satisfied = stats
        .added
        .saturating_add(stats.already_existed)
        .saturating_add(stats.conflicts);
    stats.found_basis_points = basis_points(found, stats.total);
    stats.completed_basis_points = basis_points(satisfied, stats.total);
    Ok(stats)
}

/// Plan detail with a bounded item page and aggregate statistics.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn plan_detail(
    pool: &PgPool,
    plan: PublicId<kind::Operation>,
    after: Option<i32>,
    limit: u32,
) -> Result<Option<PlanDetail>, StoreError> {
    let Some(summary) = plan_by_public(pool, plan).await? else {
        return Ok(None);
    };
    let plan_id: (i64,) = sqlx::query_as("SELECT id FROM user_state_import WHERE public_id = $1")
        .bind(plan.as_uuid())
        .fetch_one(pool)
        .await?;
    let rows: Vec<RawPlanItem> = sqlx::query_as(
        "SELECT ordinal, kind, decision, detail, source_ref FROM user_state_import_item \
         WHERE plan_id = $1 AND ($2::integer IS NULL OR ordinal > $2) \
         ORDER BY ordinal LIMIT $3",
    )
    .bind(plan_id.0)
    .bind(after)
    .bind(i64::from(limit) + 1)
    .fetch_all(pool)
    .await?;
    let mut items: Vec<PlanItem> = rows
        .into_iter()
        .map(|(ordinal, kind, decision, detail, source_ref)| PlanItem {
            ordinal,
            kind,
            decision,
            detail,
            source_ref,
        })
        .collect();
    let next_ordinal = if u32::try_from(items.len()).unwrap_or(0) > limit {
        items.truncate(limit as usize);
        items.last().map(|item| item.ordinal)
    } else {
        None
    };
    let stats = plan_stats(pool, plan_id.0).await?;
    Ok(Some(PlanDetail {
        plan: summary,
        stats,
        items,
        next_ordinal,
    }))
}

/// Apply one bounded batch of a plan.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`] for a stale revision and
/// [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)] // one transactional batch boundary
pub async fn apply(
    pool: &PgPool,
    plan_public: PublicId<kind::Operation>,
    expected_revision: i64,
    limit: u32,
    now: Timestamp,
    attempt: Option<super::jobs::AttemptFence>,
) -> Result<ApplyOutcome, StoreError> {
    let batch = limit.clamp(1, MAX_BATCH);
    let mut tx = pool.begin().await?;
    let row: Option<(i64, i64, String, i64, i32, i32)> = sqlx::query_as(
        "SELECT p.id, p.plan_revision, p.status, a.id, p.cursor_ordinal, p.applied_count \
         FROM user_state_import p JOIN account a ON a.id = p.account_id \
         WHERE p.public_id = $1 FOR UPDATE OF p",
    )
    .bind(plan_public.as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((plan_id, revision, status, account_key, _cursor, applied_before)) = row else {
        return Err(StoreError::NotFound);
    };
    if revision != expected_revision {
        return Err(StoreError::RevisionConflict {
            scope: "user_state_import".to_owned(),
        });
    }
    if status == "applied" {
        drop(tx);
        return Ok(ApplyOutcome {
            status: "applied".to_owned(),
            applied_now: 0,
            remaining: 0,
            plan_revision: revision,
            applied_total: applied_before,
        });
    }
    let items: Vec<(i64, i32, String, Option<i64>, String)> = sqlx::query_as(
        "SELECT id, ordinal, kind, target_track_id, payload FROM user_state_import_item \
         WHERE plan_id = $1 AND decision = 'apply' ORDER BY ordinal LIMIT $2",
    )
    .bind(plan_id)
    .bind(i64::from(batch))
    .fetch_all(&mut *tx)
    .await?;
    // A batch may only begin while this attempt still owns the job.
    if let Some(fence) = attempt {
        fence.verify_running(&mut tx).await?;
    }
    tx.commit().await?;

    let account_public: (Uuid,) = sqlx::query_as("SELECT public_id FROM account WHERE id = $1")
        .bind(account_key)
        .fetch_one(pool)
        .await?;
    let source: (String, String) = sqlx::query_as(
        "SELECT source_namespace, source_instance FROM user_state_import WHERE id = $1",
    )
    .bind(plan_id)
    .fetch_one(pool)
    .await?;
    let mut applied_now = 0_i32;
    let mut conflicts_now = 0_i32;
    let mut last_ordinal = 0_i32;
    for (item_id, ordinal, kind, target_track, payload) in &items {
        if let Some(fence) = attempt
            && !fence.is_current(pool).await?
        {
            return Err(StoreError::StaleAttempt);
        }
        last_ordinal = *ordinal;
        let value: serde_json::Value = serde_json::from_str(payload)
            .map_err(|error| StoreError::InvalidInput(error.to_string()))?;
        let outcome = apply_item(
            pool,
            account_key,
            account_public.0,
            &source,
            kind,
            *target_track,
            &value,
            now,
        )
        .await;
        let (decision, detail) = match outcome {
            Ok(detail) => ("applied", detail),
            Err(ItemError::Conflict(detail)) => {
                conflicts_now = conflicts_now.saturating_add(1);
                ("conflict", Some(detail))
            }
            Err(ItemError::Skip(detail)) => ("skip_newer", Some(detail)),
            Err(ItemError::Store(error)) => return Err(error),
        };
        sqlx::query("UPDATE user_state_import_item SET decision = $2, detail = $3 WHERE id = $1")
            .bind(item_id)
            .bind(decision)
            .bind(detail)
            .execute(pool)
            .await?;
        if decision == "applied" {
            applied_now = applied_now.saturating_add(1);
        }
    }
    let remaining: (i64,) = sqlx::query_as(
        "SELECT count(*)::bigint FROM user_state_import_item \
         WHERE plan_id = $1 AND decision = 'apply'",
    )
    .bind(plan_id)
    .fetch_one(pool)
    .await?;
    let remaining = i32::try_from(remaining.0).unwrap_or(i32::MAX);
    let new_revision = expected_revision + 1;
    let status = if remaining == 0 { "applied" } else { "preview" };
    let mut finalize = pool.begin().await?;
    sqlx::query(
        "UPDATE user_state_import SET cursor_ordinal = GREATEST(cursor_ordinal, $2), \
                applied_count = applied_count + $3, conflict_count = conflict_count + $4, \
                plan_revision = plan_revision + 1, status = $5, \
                applied_at = CASE WHEN $5 = 'applied' THEN to_timestamp($6::bigint / 1000.0) \
                                  ELSE applied_at END, \
                updated_at = to_timestamp($6::bigint / 1000.0) \
         WHERE id = $1",
    )
    .bind(plan_id)
    .bind(last_ordinal)
    .bind(applied_now)
    .bind(conflicts_now)
    .bind(status)
    .bind(millis(now))
    .execute(&mut *finalize)
    .await?;
    if let Some(fence) = attempt {
        fence.verify_running(&mut finalize).await?;
    }
    finalize.commit().await?;
    Ok(ApplyOutcome {
        status: status.to_owned(),
        applied_now,
        remaining,
        plan_revision: new_revision,
        applied_total: applied_before.saturating_add(applied_now),
    })
}

enum ItemError {
    Conflict(String),
    Skip(String),
    Store(StoreError),
}

impl From<StoreError> for ItemError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<sqlx::Error> for ItemError {
    fn from(error: sqlx::Error) -> Self {
        Self::Store(StoreError::Database(error))
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)] // one explicit per-kind dispatch
async fn apply_item(
    pool: &PgPool,
    account_key: i64,
    account: Uuid,
    source: &(String, String),
    kind: &str,
    target_track: Option<i64>,
    value: &serde_json::Value,
    now: Timestamp,
) -> Result<Option<String>, ItemError> {
    let track = target_track.map_or(Ok::<_, ItemError>(0), Ok)?;
    match kind {
        "favorite" => {
            sqlx::query(
                "INSERT INTO track_favorite (account_id, track_id, favorited_at, source) \
                 VALUES ($1, $2, to_timestamp($3::bigint / 1000.0), 'import') \
                 ON CONFLICT (account_id, track_id) DO NOTHING",
            )
            .bind(account_key)
            .bind(track)
            .bind(value["favoritedAtMillis"].as_i64().unwrap_or(millis(now)))
            .execute(pool)
            .await?;
            Ok(Some("favorite added".to_owned()))
        }
        "rating" => {
            let rating = value["rating"].as_i64().unwrap_or(0);
            let rating = i16::try_from(rating).map_err(|_| {
                ItemError::Store(StoreError::InvalidInput("invalid rating".to_owned()))
            })?;
            let imported_at = value["ratedAtMillis"].as_i64();
            let local: Option<(i64,)> = sqlx::query_as(
                "SELECT (EXTRACT(EPOCH FROM rated_at) * 1000)::bigint FROM track_rating \
                 WHERE account_id = $1 AND track_id = $2",
            )
            .bind(account_key)
            .bind(track)
            .fetch_optional(pool)
            .await?;
            if let Some((local_ms,)) = local {
                match imported_at {
                    None => {
                        return Err(ItemError::Conflict(
                            "local rating exists and the imported chronology is unknown".to_owned(),
                        ));
                    }
                    Some(imported_ms) if imported_ms <= local_ms => {
                        return Err(ItemError::Skip("a newer local rating is kept".to_owned()));
                    }
                    Some(_) => {}
                }
            }
            sqlx::query(
                "INSERT INTO track_rating (account_id, track_id, rating, rated_at, source) \
                 VALUES ($1, $2, $3, to_timestamp($4::bigint / 1000.0), 'import') \
                 ON CONFLICT (account_id, track_id) DO UPDATE SET rating = EXCLUDED.rating, \
                     rated_at = EXCLUDED.rated_at, source = 'import'",
            )
            .bind(account_key)
            .bind(track)
            .bind(rating)
            .bind(imported_at.unwrap_or_else(|| millis(now)))
            .execute(pool)
            .await?;
            Ok(Some("rating applied".to_owned()))
        }
        "dislike" => {
            sqlx::query(
                "INSERT INTO track_dislike (account_id, track_id, disliked_at, source) \
                 VALUES ($1, $2, to_timestamp($3::bigint / 1000.0), 'import') \
                 ON CONFLICT (account_id, track_id) DO NOTHING",
            )
            .bind(account_key)
            .bind(track)
            .bind(value["dislikedAtMillis"].as_i64().unwrap_or(millis(now)))
            .execute(pool)
            .await?;
            Ok(Some("dislike added".to_owned()))
        }
        "artist_favorite" => {
            let artist = value["artistId"].as_i64().unwrap_or(0);
            sqlx::query(
                "INSERT INTO artist_favorite (account_id, artist_id, favorited_at, source) \
                 VALUES ($1, $2, to_timestamp($3::bigint / 1000.0), 'import') \
                 ON CONFLICT (account_id, artist_id) DO NOTHING",
            )
            .bind(account_key)
            .bind(artist)
            .bind(value["favoritedAtMillis"].as_i64().unwrap_or(millis(now)))
            .execute(pool)
            .await?;
            Ok(Some("Artist favorite added".to_owned()))
        }
        "artist_rating" => {
            let artist = value["artistId"].as_i64().unwrap_or(0);
            let rating = value["rating"].as_i64().unwrap_or(0);
            let rating = i16::try_from(rating).map_err(|_| {
                ItemError::Store(StoreError::InvalidInput("invalid rating".to_owned()))
            })?;
            let imported_at = value["ratedAtMillis"].as_i64();
            let local: Option<(i64,)> = sqlx::query_as(
                "SELECT (EXTRACT(EPOCH FROM rated_at) * 1000)::bigint FROM artist_rating \
                 WHERE account_id = $1 AND artist_id = $2",
            )
            .bind(account_key)
            .bind(artist)
            .fetch_optional(pool)
            .await?;
            if let Some((local_ms,)) = local {
                match imported_at {
                    None => {
                        return Err(ItemError::Conflict(
                            "local Artist rating exists and the imported chronology is unknown"
                                .to_owned(),
                        ));
                    }
                    Some(imported_ms) if imported_ms <= local_ms => {
                        return Err(ItemError::Skip(
                            "a newer local Artist rating is kept".to_owned(),
                        ));
                    }
                    Some(_) => {}
                }
            }
            sqlx::query(
                "INSERT INTO artist_rating (account_id, artist_id, rating, rated_at, source) \
                 VALUES ($1, $2, $3, to_timestamp($4::bigint / 1000.0), 'import') \
                 ON CONFLICT (account_id, artist_id) DO UPDATE SET rating = EXCLUDED.rating, \
                     rated_at = EXCLUDED.rated_at, source = 'import'",
            )
            .bind(account_key)
            .bind(artist)
            .bind(rating)
            .bind(imported_at.unwrap_or_else(|| millis(now)))
            .execute(pool)
            .await?;
            Ok(Some("Artist rating applied".to_owned()))
        }
        "release_favorite" => {
            let release = value["releaseId"].as_i64().unwrap_or(0);
            sqlx::query(
                "INSERT INTO release_favorite (account_id, release_id, favorited_at, source) \
                 VALUES ($1, $2, to_timestamp($3::bigint / 1000.0), 'import') \
                 ON CONFLICT (account_id, release_id) DO NOTHING",
            )
            .bind(account_key)
            .bind(release)
            .bind(value["favoritedAtMillis"].as_i64().unwrap_or(millis(now)))
            .execute(pool)
            .await?;
            Ok(Some("Release favorite added".to_owned()))
        }
        "release_rating" => {
            let release = value["releaseId"].as_i64().unwrap_or(0);
            let rating = value["rating"].as_i64().unwrap_or(0);
            let rating = i16::try_from(rating).map_err(|_| {
                ItemError::Store(StoreError::InvalidInput("invalid rating".to_owned()))
            })?;
            let imported_at = value["ratedAtMillis"].as_i64();
            let local: Option<(i64,)> = sqlx::query_as(
                "SELECT (EXTRACT(EPOCH FROM rated_at) * 1000)::bigint FROM release_rating \
                 WHERE account_id = $1 AND release_id = $2",
            )
            .bind(account_key)
            .bind(release)
            .fetch_optional(pool)
            .await?;
            if let Some((local_ms,)) = local {
                match imported_at {
                    None => {
                        return Err(ItemError::Conflict(
                            "local Release rating exists and the imported chronology is unknown"
                                .to_owned(),
                        ));
                    }
                    Some(imported_ms) if imported_ms <= local_ms => {
                        return Err(ItemError::Skip(
                            "a newer local Release rating is kept".to_owned(),
                        ));
                    }
                    Some(_) => {}
                }
            }
            sqlx::query(
                "INSERT INTO release_rating (account_id, release_id, rating, rated_at, source) \
                 VALUES ($1, $2, $3, to_timestamp($4::bigint / 1000.0), 'import') \
                 ON CONFLICT (account_id, release_id) DO UPDATE SET rating = EXCLUDED.rating, \
                     rated_at = EXCLUDED.rated_at, source = 'import'",
            )
            .bind(account_key)
            .bind(release)
            .bind(rating)
            .bind(imported_at.unwrap_or_else(|| millis(now)))
            .execute(pool)
            .await?;
            Ok(Some("Release rating applied".to_owned()))
        }
        "artist_dislike" => {
            let artist = value["artistId"].as_i64().unwrap_or(0);
            sqlx::query(
                "INSERT INTO artist_dislike (account_id, artist_id, disliked_at, source) \
                 VALUES ($1, $2, to_timestamp($3::bigint / 1000.0), 'import') \
                 ON CONFLICT (account_id, artist_id) DO NOTHING",
            )
            .bind(account_key)
            .bind(artist)
            .bind(value["dislikedAtMillis"].as_i64().unwrap_or(millis(now)))
            .execute(pool)
            .await?;
            Ok(Some("Artist dislike added".to_owned()))
        }
        "release_dislike" => {
            let release = value["releaseId"].as_i64().unwrap_or(0);
            sqlx::query(
                "INSERT INTO release_dislike (account_id, release_id, disliked_at, source) \
                 VALUES ($1, $2, to_timestamp($3::bigint / 1000.0), 'import') \
                 ON CONFLICT (account_id, release_id) DO NOTHING",
            )
            .bind(account_key)
            .bind(release)
            .bind(value["dislikedAtMillis"].as_i64().unwrap_or(millis(now)))
            .execute(pool)
            .await?;
            Ok(Some("Release dislike added".to_owned()))
        }
        "track_pin" => {
            let track = value["trackId"].as_i64().unwrap_or(0);
            let sort_order = value["sortOrder"].as_i64().unwrap_or(0);
            let sort_order = i32::try_from(sort_order).unwrap_or(0);
            sqlx::query(
                "INSERT INTO track_pin (account_id, track_id, pinned_at, sort_order, source) \
                 VALUES ($1, $2, to_timestamp($3::bigint / 1000.0), $4, 'import') \
                 ON CONFLICT (account_id, track_id) DO NOTHING",
            )
            .bind(account_key)
            .bind(track)
            .bind(value["pinnedAtMillis"].as_i64().unwrap_or(millis(now)))
            .bind(sort_order)
            .execute(pool)
            .await?;
            Ok(Some("Track pin added".to_owned()))
        }
        "artist_pin" => {
            let artist = value["artistId"].as_i64().unwrap_or(0);
            let sort_order = value["sortOrder"].as_i64().unwrap_or(0);
            let sort_order = i32::try_from(sort_order).unwrap_or(0);
            sqlx::query(
                "INSERT INTO artist_pin (account_id, artist_id, pinned_at, sort_order, source) \
                 VALUES ($1, $2, to_timestamp($3::bigint / 1000.0), $4, 'import') \
                 ON CONFLICT (account_id, artist_id) DO NOTHING",
            )
            .bind(account_key)
            .bind(artist)
            .bind(value["pinnedAtMillis"].as_i64().unwrap_or(millis(now)))
            .bind(sort_order)
            .execute(pool)
            .await?;
            Ok(Some("Artist pin added".to_owned()))
        }
        "release_pin" => {
            let release = value["releaseId"].as_i64().unwrap_or(0);
            let sort_order = value["sortOrder"].as_i64().unwrap_or(0);
            let sort_order = i32::try_from(sort_order).unwrap_or(0);
            sqlx::query(
                "INSERT INTO release_pin (account_id, release_id, pinned_at, sort_order, source) \
                 VALUES ($1, $2, to_timestamp($3::bigint / 1000.0), $4, 'import') \
                 ON CONFLICT (account_id, release_id) DO NOTHING",
            )
            .bind(account_key)
            .bind(release)
            .bind(value["pinnedAtMillis"].as_i64().unwrap_or(millis(now)))
            .bind(sort_order)
            .execute(pool)
            .await?;
            Ok(Some("Release pin added".to_owned()))
        }
        "history_event" => {
            let event_id = value["id"].as_str().unwrap_or_default();
            let occurred = value["occurredAtMillis"].as_i64().unwrap_or(0);
            let played = value["playedMs"].as_i64().unwrap_or(0).max(0);
            let played = u64::try_from(played).unwrap_or(0);
            sqlx::query(
                "INSERT INTO listening_event \
                 (public_id, listener_namespace, listener_id, event_namespace, event_value, \
                  track_id, occurred_at, played_ms, playback_source, completion_status, \
                  qualification, policy_revision) \
                 VALUES (gen_random_uuid(), 'account', $1, $2, $3, $4, \
                         to_timestamp($5::bigint / 1000.0), $6, 'import', 'unknown', \
                         'unknown_coverage', 1) \
                 ON CONFLICT (listener_namespace, listener_id, event_namespace, event_value) \
                 DO NOTHING",
            )
            .bind(account.to_string())
            .bind(format!("import:{}:{}", source.0, source.1))
            .bind(event_id)
            .bind(track)
            .bind(occurred)
            .bind(i64::try_from(played).unwrap_or(i64::MAX))
            .execute(pool)
            .await?;
            Ok(Some(
                "dated event imported as unknown-coverage evidence".to_owned(),
            ))
        }
        "history_summary" => {
            let play_count = value["playCount"].as_i64().unwrap_or(0);
            let played_ms = value["playedMs"].as_i64().unwrap_or(0);
            let last_played = value["lastPlayedAtMillis"].as_i64();
            let existing: Option<(i64, i64)> = sqlx::query_as(
                "SELECT play_count, played_ms FROM historical_play_summary \
                 WHERE account_id = $1 AND track_id = $2 AND source_namespace = $3 \
                   AND source_instance = $4",
            )
            .bind(account_key)
            .bind(track)
            .bind(&source.0)
            .bind(&source.1)
            .fetch_optional(pool)
            .await?;
            if existing.is_some() {
                return Err(ItemError::Conflict(
                    "a summary already exists for this source and Track".to_owned(),
                ));
            }
            sqlx::query(
                "INSERT INTO historical_play_summary \
                 (account_id, track_id, source_namespace, source_instance, play_count, \
                  played_ms, last_played_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, \
                         CASE WHEN $7::bigint IS NULL THEN NULL \
                              ELSE to_timestamp($7::bigint / 1000.0) END)",
            )
            .bind(account_key)
            .bind(track)
            .bind(&source.0)
            .bind(&source.1)
            .bind(play_count)
            .bind(played_ms)
            .bind(last_played)
            .execute(pool)
            .await?;
            Ok(Some("historical summary retained separately".to_owned()))
        }
        "preference" => {
            let existing: Option<(i32,)> =
                sqlx::query_as("SELECT 1 FROM account_listener_preference WHERE account_id = $1")
                    .bind(account_key)
                    .fetch_optional(pool)
                    .await?;
            if existing.is_some() {
                return Err(ItemError::Conflict(
                    "local preferences exist and are never overwritten".to_owned(),
                ));
            }
            sqlx::query(
                "INSERT INTO account_listener_preference \
                 (account_id, autoplay_enabled, prefer_lossless, scrobble_enabled) \
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(account_key)
            .bind(value["autoplayEnabled"].as_bool().unwrap_or(true))
            .bind(value["preferLossless"].as_bool().unwrap_or(false))
            .bind(value["scrobbleEnabled"].as_bool().unwrap_or(true))
            .execute(pool)
            .await?;
            if let Some(genres) = value["excludedGenres"].as_array() {
                for genre in genres {
                    let Some(name) = genre.as_str() else {
                        continue;
                    };
                    let Some(canonical) = crate::genres::canonical_for_tag(name) else {
                        return Err(ItemError::Conflict(format!(
                            "unknown canonical genre {name:?}"
                        )));
                    };
                    sqlx::query(
                        "INSERT INTO account_genre_exclusion (account_id, genre_id) \
                         SELECT $1, id FROM genre WHERE name_key = $2 \
                         ON CONFLICT (account_id, genre_id) DO NOTHING",
                    )
                    .bind(account_key)
                    .bind(crate::genres::normalize_key(canonical))
                    .execute(pool)
                    .await?;
                }
            }
            Ok(Some("preferences applied".to_owned()))
        }
        "playlist" => apply_playlist(pool, account_key, source, value, now).await,
        other => Err(ItemError::Conflict(format!("unknown item kind {other:?}"))),
    }
}

#[allow(clippy::too_many_lines)] // one transactional playlist creation
async fn apply_playlist(
    pool: &PgPool,
    account_key: i64,
    source: &(String, String),
    value: &serde_json::Value,
    now: Timestamp,
) -> Result<Option<String>, ItemError> {
    let document: PlaylistDoc = serde_json::from_value(value.clone())
        .map_err(|error| ItemError::Store(StoreError::InvalidInput(error.to_string())))?;
    let kind = document.kind.as_str();
    let public = PublicId::<kind::Playlist>::generate();
    let mut tx = pool.begin().await?;
    if let Some(source_id) = &document.id {
        let mapped: Option<(Uuid,)> = sqlx::query_as(
            "SELECT playlist_public_id FROM user_state_playlist_map \
             WHERE account_id = $1 AND source_namespace = $2 AND source_instance = $3 \
               AND source_playlist_ref = $4",
        )
        .bind(account_key)
        .bind(&source.0)
        .bind(&source.1)
        .bind(source_id)
        .fetch_optional(&mut *tx)
        .await?;
        if mapped.is_some() {
            return Err(ItemError::Conflict(
                "this source playlist was already imported".to_owned(),
            ));
        }
    }
    if kind == "dynamic" {
        crate::mql::parse(document.mql_query.as_deref().unwrap_or("")).map_err(|errors| {
            ItemError::Store(StoreError::InvalidInput(format!(
                "invalid dynamic MQL: {}",
                errors.first().map_or("empty", |error| error.code)
            )))
        })?;
    }
    sqlx::query(
        "INSERT INTO playlist \
         (public_id, account_id, title, title_key, description, kind, visibility, \
          mql_query, mql_version, concert_artist_id, concert_date, concert_venue, \
          concert_city, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, \
                 (SELECT id FROM artist WHERE public_id = $10::uuid), $11::text::date, $12, $13, \
                 to_timestamp($14::bigint / 1000.0), to_timestamp($14::bigint / 1000.0))",
    )
    .bind(public.as_uuid())
    .bind(account_key)
    .bind(document.title.trim())
    .bind(super::playlists::title_key(&document.title))
    .bind(document.description.as_deref())
    .bind(kind)
    .bind(document.visibility.as_deref().unwrap_or("private"))
    .bind(document.mql_query.as_deref())
    .bind(document.mql_query.as_ref().map(|_| "mql/1"))
    .bind(
        document
            .concert
            .as_ref()
            .and_then(|concert| concert.artist_id.as_deref())
            .map(|id| Uuid::parse_str(id).unwrap_or_default()),
    )
    .bind(
        document
            .concert
            .as_ref()
            .and_then(|concert| concert.date.as_deref()),
    )
    .bind(
        document
            .concert
            .as_ref()
            .and_then(|concert| concert.venue.as_deref()),
    )
    .bind(
        document
            .concert
            .as_ref()
            .and_then(|concert| concert.city.as_deref()),
    )
    .bind(millis(now))
    .execute(&mut *tx)
    .await?;
    let playlist_key: (i64,) = sqlx::query_as("SELECT id FROM playlist WHERE public_id = $1")
        .bind(public.as_uuid())
        .fetch_one(&mut *tx)
        .await?;
    for (index, entry) in document.entries.iter().enumerate() {
        let track_public = entry.track.track_id.as_deref().ok_or_else(|| {
            ItemError::Conflict(
                "playlist entries must use canonical track ids after reconciliation".to_owned(),
            )
        })?;
        let track_public = Uuid::parse_str(track_public)
            .map_err(|_| ItemError::Conflict("invalid track id".to_owned()))?;
        let track = canonical_track(pool, track_public)
            .await
            .map_err(ItemError::Store)?
            .ok_or_else(|| ItemError::Conflict("unknown Track in playlist".to_owned()))?;
        sqlx::query(
            "INSERT INTO playlist_entry \
             (public_id, playlist_id, track_id, position, section, note) \
             VALUES (gen_random_uuid(), $1, $2, $3, $4, $5)",
        )
        .bind(playlist_key.0)
        .bind(track.raw())
        .bind(i32::try_from(index).unwrap_or(0) + 1)
        .bind(entry.section.as_deref())
        .bind(entry.note.as_deref())
        .execute(&mut *tx)
        .await?;
    }
    if let Some(source_id) = &document.id {
        sqlx::query(
            "INSERT INTO user_state_playlist_map \
             (account_id, source_namespace, source_instance, source_playlist_ref, playlist_public_id) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(account_key)
        .bind(&source.0)
        .bind(&source.1)
        .bind(source_id)
        .bind(public.as_uuid())
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(Some(format!("playlist {public} created")))
}

/// Hard cap on rows read for one export.
///
/// Stream one account's complete portable state as a bounded JSON document.
///
/// Rows are fetched and serialized incrementally inside a repeatable-read,
/// read-only transaction, so the exported document is a consistent snapshot and
/// application memory is bounded by one row plus a small send buffer. The wire
/// format is unchanged: `{"document":{...},"digest":"<sha256 of document bytes>"}`.
/// A disconnected client drops the receiver; the producer stops, the transaction
/// rolls back and the database connection is released.
///
/// # Errors
/// Returns a human-readable error when the database fails or the client goes
/// away. The error is delivered through the stream when headers were already
/// sent, so an interrupted export is visibly truncated rather than complete.
#[allow(clippy::too_many_lines)] // one linear streaming document writer
pub async fn stream_export(
    pool: &PgPool,
    account: Uuid,
    instance: &str,
    now: Timestamp,
    tx: mpsc::Sender<Result<Vec<u8>, String>>,
) -> Result<(), String> {
    let account_key = account_key(pool, account)
        .await
        .map_err(|error| error.to_string())?;
    let mut transaction = pool.begin().await.map_err(|error| error.to_string())?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *transaction)
        .await
        .map_err(|error| error.to_string())?;
    let mut writer = ExportWriter::new(tx);
    writer.write_raw(b"{\"document\":").await?;
    writer.write_doc(b"{\"schema\":").await?;
    writer.write_doc_value(&SCHEMA).await?;
    writer.write_doc(b",\"source\":").await?;
    writer
        .write_doc_value(&SourceRef {
            namespace: "melodee-native".to_owned(),
            instance: instance.to_owned(),
            exported_at_millis: millis(now),
        })
        .await?;

    // Favorites.
    writer.write_doc(b",\"favorites\":[").await?;
    let mut rows = sqlx::query_as::<_, (Uuid, i64, Option<Uuid>, Option<Uuid>, Option<i16>)>(
        "SELECT t.public_id, (EXTRACT(EPOCH FROM f.favorited_at) * 1000)::bigint, \
                artist.public_id, release.public_id, release.original_year \
         FROM track_favorite f JOIN track t ON t.id = f.track_id \
         LEFT JOIN LATERAL ( \
             SELECT ar.public_id FROM track_artist_credit c \
             JOIN artist ar ON ar.id = c.artist_id \
             WHERE c.track_id = t.id AND ar.retired_at IS NULL \
             ORDER BY (c.role = 'primary_artist') DESC, c.position, c.id LIMIT 1 \
         ) artist ON TRUE \
         LEFT JOIN LATERAL ( \
             SELECT rr.public_id, rr.original_year FROM release_membership m \
             JOIN release rr ON rr.id = m.release_id \
             WHERE m.track_id = t.id AND rr.retired_at IS NULL \
             ORDER BY m.is_addition, rr.id, m.disc_number, m.position, m.id LIMIT 1 \
         ) release ON TRUE \
         WHERE f.account_id = $1 ORDER BY f.favorited_at, f.track_id",
    )
    .bind(account_key)
    .fetch(&mut *transaction);
    let mut first = true;
    while let Some((track, at, artist_id, release_id, release_year)) =
        rows.try_next().await.map_err(|error| error.to_string())?
    {
        if !first {
            writer.write_doc(b",").await?;
        }
        first = false;
        writer
            .write_doc_value(&FavoriteDoc {
                track: TrackRefDoc {
                    track_id: Some(track.to_string()),
                    release_id: release_id.map(|id| id.to_string()),
                    release_year,
                    artist_id: artist_id.map(|id| id.to_string()),
                    ..TrackRefDoc::default()
                },
                favorited_at_millis: Some(at),
            })
            .await?;
    }
    drop(rows);

    // Ratings.
    writer.write_doc(b"],\"ratings\":[").await?;
    let mut rows = sqlx::query_as::<_, (Uuid, i16, i64, Option<Uuid>, Option<Uuid>, Option<i16>)>(
        "SELECT t.public_id, r.rating, (EXTRACT(EPOCH FROM r.rated_at) * 1000)::bigint, \
                artist.public_id, release.public_id, release.original_year \
         FROM track_rating r JOIN track t ON t.id = r.track_id \
         LEFT JOIN LATERAL ( \
             SELECT ar.public_id FROM track_artist_credit c \
             JOIN artist ar ON ar.id = c.artist_id \
             WHERE c.track_id = t.id AND ar.retired_at IS NULL \
             ORDER BY (c.role = 'primary_artist') DESC, c.position, c.id LIMIT 1 \
         ) artist ON TRUE \
         LEFT JOIN LATERAL ( \
             SELECT rr.public_id, rr.original_year FROM release_membership m \
             JOIN release rr ON rr.id = m.release_id \
             WHERE m.track_id = t.id AND rr.retired_at IS NULL \
             ORDER BY m.is_addition, rr.id, m.disc_number, m.position, m.id LIMIT 1 \
         ) release ON TRUE \
         WHERE r.account_id = $1 ORDER BY r.rated_at, r.track_id",
    )
    .bind(account_key)
    .fetch(&mut *transaction);
    let mut first = true;
    while let Some((track, rating, at, artist_id, release_id, release_year)) =
        rows.try_next().await.map_err(|error| error.to_string())?
    {
        if !first {
            writer.write_doc(b",").await?;
        }
        first = false;
        writer
            .write_doc_value(&RatingDoc {
                track: TrackRefDoc {
                    track_id: Some(track.to_string()),
                    release_id: release_id.map(|id| id.to_string()),
                    release_year,
                    artist_id: artist_id.map(|id| id.to_string()),
                    ..TrackRefDoc::default()
                },
                rating,
                rated_at_millis: Some(at),
            })
            .await?;
    }
    drop(rows);

    // Dislikes.
    writer.write_doc(b"],\"dislikes\":[").await?;
    let mut rows = sqlx::query_as::<_, (Uuid, i64, Option<Uuid>, Option<Uuid>, Option<i16>)>(
        "SELECT t.public_id, (EXTRACT(EPOCH FROM d.disliked_at) * 1000)::bigint, \
                artist.public_id, release.public_id, release.original_year \
         FROM track_dislike d JOIN track t ON t.id = d.track_id \
         LEFT JOIN LATERAL ( \
             SELECT ar.public_id FROM track_artist_credit c \
             JOIN artist ar ON ar.id = c.artist_id \
             WHERE c.track_id = t.id AND ar.retired_at IS NULL \
             ORDER BY (c.role = 'primary_artist') DESC, c.position, c.id LIMIT 1 \
         ) artist ON TRUE \
         LEFT JOIN LATERAL ( \
             SELECT rr.public_id, rr.original_year FROM release_membership m \
             JOIN release rr ON rr.id = m.release_id \
             WHERE m.track_id = t.id AND rr.retired_at IS NULL \
             ORDER BY m.is_addition, rr.id, m.disc_number, m.position, m.id LIMIT 1 \
         ) release ON TRUE \
         WHERE d.account_id = $1 ORDER BY d.disliked_at, d.track_id",
    )
    .bind(account_key)
    .fetch(&mut *transaction);
    let mut first = true;
    while let Some((track, at, artist_id, release_id, release_year)) =
        rows.try_next().await.map_err(|error| error.to_string())?
    {
        if !first {
            writer.write_doc(b",").await?;
        }
        first = false;
        writer
            .write_doc_value(&DislikeDoc {
                track: TrackRefDoc {
                    track_id: Some(track.to_string()),
                    release_id: release_id.map(|id| id.to_string()),
                    release_year,
                    artist_id: artist_id.map(|id| id.to_string()),
                    ..TrackRefDoc::default()
                },
                disliked_at_millis: Some(at),
            })
            .await?;
    }
    drop(rows);

    // Artist favorites.
    writer.write_doc(b"],\"artistFavorites\":[").await?;
    let mut rows = sqlx::query_as::<_, (Uuid, i64)>(
        "SELECT a.public_id, (EXTRACT(EPOCH FROM f.favorited_at) * 1000)::bigint \
         FROM artist_favorite f JOIN artist a ON a.id = f.artist_id \
         WHERE f.account_id = $1 ORDER BY f.favorited_at, f.artist_id",
    )
    .bind(account_key)
    .fetch(&mut *transaction);
    let mut first = true;
    while let Some((artist, at)) = rows.try_next().await.map_err(|error| error.to_string())? {
        if !first {
            writer.write_doc(b",").await?;
        }
        first = false;
        writer
            .write_doc_value(&ArtistFavoriteDoc {
                artist: ArtistRefDoc {
                    artist_id: Some(artist.to_string()),
                    ..ArtistRefDoc::default()
                },
                favorited_at_millis: Some(at),
            })
            .await?;
    }
    drop(rows);

    // Artist ratings.
    writer.write_doc(b"],\"artistRatings\":[").await?;
    let mut rows = sqlx::query_as::<_, (Uuid, i16, i64)>(
        "SELECT a.public_id, r.rating, (EXTRACT(EPOCH FROM r.rated_at) * 1000)::bigint \
         FROM artist_rating r JOIN artist a ON a.id = r.artist_id \
         WHERE r.account_id = $1 ORDER BY r.rated_at, r.artist_id",
    )
    .bind(account_key)
    .fetch(&mut *transaction);
    let mut first = true;
    while let Some((artist, rating, at)) =
        rows.try_next().await.map_err(|error| error.to_string())?
    {
        if !first {
            writer.write_doc(b",").await?;
        }
        first = false;
        writer
            .write_doc_value(&ArtistRatingDoc {
                artist: ArtistRefDoc {
                    artist_id: Some(artist.to_string()),
                    ..ArtistRefDoc::default()
                },
                rating,
                rated_at_millis: Some(at),
            })
            .await?;
    }
    drop(rows);

    // Release favorites.
    writer.write_doc(b"],\"releaseFavorites\":[").await?;
    let mut rows = sqlx::query_as::<_, (Uuid, i64)>(
        "SELECT r.public_id, (EXTRACT(EPOCH FROM f.favorited_at) * 1000)::bigint \
         FROM release_favorite f JOIN release r ON r.id = f.release_id \
         WHERE f.account_id = $1 ORDER BY f.favorited_at, f.release_id",
    )
    .bind(account_key)
    .fetch(&mut *transaction);
    let mut first = true;
    while let Some((release, at)) = rows.try_next().await.map_err(|error| error.to_string())? {
        if !first {
            writer.write_doc(b",").await?;
        }
        first = false;
        writer
            .write_doc_value(&ReleaseFavoriteDoc {
                release: ReleaseRefDoc {
                    release_id: Some(release.to_string()),
                    ..ReleaseRefDoc::default()
                },
                favorited_at_millis: Some(at),
            })
            .await?;
    }
    drop(rows);

    // Release ratings.
    writer.write_doc(b"],\"releaseRatings\":[").await?;
    let mut rows = sqlx::query_as::<_, (Uuid, i16, i64)>(
        "SELECT r.public_id, rr.rating, (EXTRACT(EPOCH FROM rr.rated_at) * 1000)::bigint \
         FROM release_rating rr JOIN release r ON r.id = rr.release_id \
         WHERE rr.account_id = $1 ORDER BY rr.rated_at, rr.release_id",
    )
    .bind(account_key)
    .fetch(&mut *transaction);
    let mut first = true;
    while let Some((release, rating, at)) =
        rows.try_next().await.map_err(|error| error.to_string())?
    {
        if !first {
            writer.write_doc(b",").await?;
        }
        first = false;
        writer
            .write_doc_value(&ReleaseRatingDoc {
                release: ReleaseRefDoc {
                    release_id: Some(release.to_string()),
                    ..ReleaseRefDoc::default()
                },
                rating,
                rated_at_millis: Some(at),
            })
            .await?;
    }
    drop(rows);

    // Artist dislikes.
    writer.write_doc(b"],\"artistDislikes\":[").await?;
    let mut rows = sqlx::query_as::<_, (Uuid, i64)>(
        "SELECT a.public_id, (EXTRACT(EPOCH FROM d.disliked_at) * 1000)::bigint \
         FROM artist_dislike d JOIN artist a ON a.id = d.artist_id \
         WHERE d.account_id = $1 ORDER BY d.disliked_at, d.artist_id",
    )
    .bind(account_key)
    .fetch(&mut *transaction);
    let mut first = true;
    while let Some((artist, at)) = rows.try_next().await.map_err(|error| error.to_string())? {
        if !first {
            writer.write_doc(b",").await?;
        }
        first = false;
        writer
            .write_doc_value(&ArtistDislikeDoc {
                artist: ArtistRefDoc {
                    artist_id: Some(artist.to_string()),
                    ..ArtistRefDoc::default()
                },
                disliked_at_millis: Some(at),
            })
            .await?;
    }
    drop(rows);

    // Release dislikes.
    writer.write_doc(b"],\"releaseDislikes\":[").await?;
    let mut rows = sqlx::query_as::<_, (Uuid, i64)>(
        "SELECT r.public_id, (EXTRACT(EPOCH FROM d.disliked_at) * 1000)::bigint \
         FROM release_dislike d JOIN release r ON r.id = d.release_id \
         WHERE d.account_id = $1 ORDER BY d.disliked_at, d.release_id",
    )
    .bind(account_key)
    .fetch(&mut *transaction);
    let mut first = true;
    while let Some((release, at)) = rows.try_next().await.map_err(|error| error.to_string())? {
        if !first {
            writer.write_doc(b",").await?;
        }
        first = false;
        writer
            .write_doc_value(&ReleaseDislikeDoc {
                release: ReleaseRefDoc {
                    release_id: Some(release.to_string()),
                    ..ReleaseRefDoc::default()
                },
                disliked_at_millis: Some(at),
            })
            .await?;
    }
    drop(rows);

    // Track pins.
    writer.write_doc(b"],\"trackPins\":[").await?;
    let mut rows = sqlx::query_as::<_, (Uuid, i64, i32)>(
        "SELECT t.public_id, (EXTRACT(EPOCH FROM p.pinned_at) * 1000)::bigint, p.sort_order \
         FROM track_pin p JOIN track t ON t.id = p.track_id \
         WHERE p.account_id = $1 ORDER BY p.sort_order, p.pinned_at, p.track_id",
    )
    .bind(account_key)
    .fetch(&mut *transaction);
    let mut first = true;
    while let Some((track, at, sort_order)) =
        rows.try_next().await.map_err(|error| error.to_string())?
    {
        if !first {
            writer.write_doc(b",").await?;
        }
        first = false;
        writer
            .write_doc_value(&TrackPinDoc {
                track: TrackRefDoc {
                    track_id: Some(track.to_string()),
                    ..TrackRefDoc::default()
                },
                pinned_at_millis: Some(at),
                sort_order: Some(sort_order),
            })
            .await?;
    }
    drop(rows);

    // Artist pins.
    writer.write_doc(b"],\"artistPins\":[").await?;
    let mut rows = sqlx::query_as::<_, (Uuid, i64, i32)>(
        "SELECT a.public_id, (EXTRACT(EPOCH FROM p.pinned_at) * 1000)::bigint, p.sort_order \
         FROM artist_pin p JOIN artist a ON a.id = p.artist_id \
         WHERE p.account_id = $1 ORDER BY p.sort_order, p.pinned_at, p.artist_id",
    )
    .bind(account_key)
    .fetch(&mut *transaction);
    let mut first = true;
    while let Some((artist, at, sort_order)) =
        rows.try_next().await.map_err(|error| error.to_string())?
    {
        if !first {
            writer.write_doc(b",").await?;
        }
        first = false;
        writer
            .write_doc_value(&ArtistPinDoc {
                artist: ArtistRefDoc {
                    artist_id: Some(artist.to_string()),
                    ..ArtistRefDoc::default()
                },
                pinned_at_millis: Some(at),
                sort_order: Some(sort_order),
            })
            .await?;
    }
    drop(rows);

    // Release pins.
    writer.write_doc(b"],\"releasePins\":[").await?;
    let mut rows = sqlx::query_as::<_, (Uuid, i64, i32)>(
        "SELECT r.public_id, (EXTRACT(EPOCH FROM p.pinned_at) * 1000)::bigint, p.sort_order \
         FROM release_pin p JOIN release r ON r.id = p.release_id \
         WHERE p.account_id = $1 ORDER BY p.sort_order, p.pinned_at, p.release_id",
    )
    .bind(account_key)
    .fetch(&mut *transaction);
    let mut first = true;
    while let Some((release, at, sort_order)) =
        rows.try_next().await.map_err(|error| error.to_string())?
    {
        if !first {
            writer.write_doc(b",").await?;
        }
        first = false;
        writer
            .write_doc_value(&ReleasePinDoc {
                release: ReleaseRefDoc {
                    release_id: Some(release.to_string()),
                    ..ReleaseRefDoc::default()
                },
                pinned_at_millis: Some(at),
                sort_order: Some(sort_order),
            })
            .await?;
    }
    drop(rows);

    // History events.
    writer.write_doc(b"],\"history\":{\"events\":[").await?;
    let mut rows = sqlx::query_as::<_, (String, String, Uuid, i64, i64, String, String)>(
        "SELECT e.event_namespace, e.event_value, t.public_id, \
                (EXTRACT(EPOCH FROM e.occurred_at) * 1000)::bigint, e.played_ms, \
                e.playback_source, e.qualification \
         FROM listening_event e JOIN track t ON t.id = e.track_id \
         WHERE e.listener_namespace = 'account' AND e.listener_id = $1 \
         ORDER BY e.occurred_at, e.id",
    )
    .bind(account.to_string())
    .fetch(&mut *transaction);
    let mut first = true;
    while let Some((namespace, value, track, occurred, played, source, qualification)) =
        rows.try_next().await.map_err(|error| error.to_string())?
    {
        if !first {
            writer.write_doc(b",").await?;
        }
        first = false;
        writer
            .write_doc_value(&HistoryEventDoc {
                id: format!("{namespace}:{value}"),
                track: TrackRefDoc {
                    track_id: Some(track.to_string()),
                    ..TrackRefDoc::default()
                },
                occurred_at_millis: occurred,
                played_ms: u64::try_from(played).unwrap_or_default(),
                source: Some(source),
                qualification: Some(qualification),
            })
            .await?;
    }
    drop(rows);

    // History summaries.
    writer.write_doc(b"],\"summaries\":[").await?;
    let mut rows = sqlx::query_as::<_, (Uuid, i64, i64, Option<i64>)>(
        "SELECT t.public_id, s.play_count, s.played_ms, \
                (EXTRACT(EPOCH FROM s.last_played_at) * 1000)::bigint \
         FROM historical_play_summary s JOIN track t ON t.id = s.track_id \
         WHERE s.account_id = $1 ORDER BY s.play_count DESC, t.id",
    )
    .bind(account_key)
    .fetch(&mut *transaction);
    let mut first = true;
    while let Some((track, count, played, last)) =
        rows.try_next().await.map_err(|error| error.to_string())?
    {
        if !first {
            writer.write_doc(b",").await?;
        }
        first = false;
        writer
            .write_doc_value(&HistorySummaryDoc {
                track: TrackRefDoc {
                    track_id: Some(track.to_string()),
                    ..TrackRefDoc::default()
                },
                play_count: count,
                played_ms: Some(played),
                last_played_at_millis: last,
            })
            .await?;
    }
    drop(rows);
    writer.write_doc(b"]},\"playlists\":[").await?;

    // Playlists (entry rows are streamed; the playlist list itself is bounded).
    let playlists: Vec<RawPlaylist> = sqlx::query_as(
        "SELECT public_id, title, description, kind, visibility, mql_query, \
                to_char(concert_date, 'YYYY-MM-DD') \
         FROM playlist WHERE account_id = $1 AND retired_at IS NULL ORDER BY id",
    )
    .bind(account_key)
    .fetch_all(&mut *transaction)
    .await
    .map_err(|error| error.to_string())?;
    let mut first_playlist = true;
    for (public, title, description, kind, visibility, mql_query, concert_date) in playlists {
        if !first_playlist {
            writer.write_doc(b",").await?;
        }
        first_playlist = false;
        writer.write_doc(b"{\"id\":").await?;
        writer.write_doc_value(&Some(public.to_string())).await?;
        writer.write_doc(b",\"title\":").await?;
        writer.write_doc_value(&title).await?;
        writer.write_doc(b",\"description\":").await?;
        writer.write_doc_value(&description).await?;
        writer.write_doc(b",\"kind\":").await?;
        writer.write_doc_value(&kind).await?;
        writer.write_doc(b",\"visibility\":").await?;
        writer.write_doc_value(&Some(visibility)).await?;
        writer.write_doc(b",\"mqlQuery\":").await?;
        writer.write_doc_value(&mql_query).await?;
        let concert: Option<(Option<Uuid>, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT a.public_id, p.concert_venue, p.concert_city FROM playlist p \
             LEFT JOIN artist a ON a.id = p.concert_artist_id WHERE p.public_id = $1",
        )
        .bind(public)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(|error| error.to_string())?;
        let concert = concert.map(|(artist, venue, city)| ConcertDoc {
            artist_id: artist.map(|id| id.to_string()),
            date: concert_date,
            venue,
            city,
        });
        writer.write_doc(b",\"concert\":").await?;
        writer.write_doc_value(&concert).await?;
        writer.write_doc(b",\"entries\":[").await?;
        let mut entries = sqlx::query_as::<_, (Uuid, Option<String>, Option<String>)>(
            "SELECT t.public_id, e.section, e.note FROM playlist_entry e \
             JOIN track t ON t.id = e.track_id WHERE e.playlist_id = \
                (SELECT id FROM playlist WHERE public_id = $1) ORDER BY e.position",
        )
        .bind(public)
        .fetch(&mut *transaction);
        let mut first_entry = true;
        while let Some((track, section, note)) = entries
            .try_next()
            .await
            .map_err(|error| error.to_string())?
        {
            if !first_entry {
                writer.write_doc(b",").await?;
            }
            first_entry = false;
            writer
                .write_doc_value(&PlaylistEntryDoc {
                    track: TrackRefDoc {
                        track_id: Some(track.to_string()),
                        ..TrackRefDoc::default()
                    },
                    section,
                    note,
                })
                .await?;
        }
        drop(entries);
        writer.write_doc(b"]}").await?;
    }

    // Preferences.
    writer.write_doc(b"],\"preferences\":").await?;
    let preference: Option<(bool, bool, bool, Vec<String>)> = sqlx::query_as(
        "SELECT p.autoplay_enabled, p.prefer_lossless, p.scrobble_enabled, \
                COALESCE((SELECT array_agg(g.name ORDER BY g.id3_index) \
                          FROM account_genre_exclusion e JOIN genre g ON g.id = e.genre_id \
                          WHERE e.account_id = p.account_id), '{}') \
         FROM account_listener_preference p WHERE p.account_id = $1",
    )
    .bind(account_key)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|error| error.to_string())?;
    let preferences = preference.map(|(autoplay, lossless, scrobble, excluded)| PreferencesDoc {
        autoplay_enabled: autoplay,
        prefer_lossless: lossless,
        scrobble_enabled: scrobble,
        excluded_genres: excluded,
    });
    writer.write_doc_value(&preferences).await?;
    writer.write_doc(b"}").await?;
    writer.finish().await?;
    transaction
        .commit()
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

struct ExportWriter {
    buffer: Vec<u8>,
    hasher: Sha256,
    tx: mpsc::Sender<Result<Vec<u8>, String>>,
}

impl ExportWriter {
    fn new(tx: mpsc::Sender<Result<Vec<u8>, String>>) -> Self {
        Self {
            buffer: Vec::with_capacity(64 * 1024),
            hasher: Sha256::new(),
            tx,
        }
    }

    async fn write_raw(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.buffer.extend_from_slice(bytes);
        self.maybe_flush().await
    }

    async fn write_doc(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.hasher.update(bytes);
        self.buffer.extend_from_slice(bytes);
        self.maybe_flush().await
    }

    async fn write_doc_value<T: Serialize>(&mut self, value: &T) -> Result<(), String> {
        let bytes = serde_json::to_vec(value).map_err(|error| error.to_string())?;
        self.write_doc(&bytes).await
    }

    async fn maybe_flush(&mut self) -> Result<(), String> {
        if self.buffer.len() >= 64 * 1024 {
            self.flush().await?;
        }
        Ok(())
    }

    async fn flush(&mut self) -> Result<(), String> {
        if self.buffer.is_empty() {
            return Ok(());
        }
        let chunk = std::mem::take(&mut self.buffer);
        self.tx
            .send(Ok(chunk))
            .await
            .map_err(|_| "export client disconnected".to_owned())
    }

    async fn finish(mut self) -> Result<(), String> {
        self.flush().await?;
        let digest = self.hasher.finalize();
        let mut hex = String::with_capacity(64);
        for byte in digest {
            use core::fmt::Write;
            let _ = write!(hex, "{byte:02x}");
        }
        let suffix = format!(",\"digest\":\"{hex}\"}}");
        self.tx
            .send(Ok(suffix.into_bytes()))
            .await
            .map_err(|_| "export client disconnected".to_owned())
    }
}

/// List unresolved legacy references for an account.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn unresolved(
    pool: &PgPool,
    account: Uuid,
    include_resolved: bool,
    limit: u32,
) -> Result<Vec<UnresolvedRef>, StoreError> {
    let rows: Vec<RawUnresolved> = sqlx::query_as(
        "SELECT u.public_id, u.legacy_ref, u.hints, \
                (EXTRACT(EPOCH FROM u.first_seen_at) * 1000)::bigint, t.public_id \
         FROM user_state_unresolved u JOIN account a ON a.id = u.account_id \
         LEFT JOIN track t ON t.id = u.resolved_track_id \
         WHERE a.public_id = $1 AND ($2 OR u.resolved_track_id IS NULL) \
         ORDER BY u.first_seen_at DESC, u.id DESC LIMIT $3",
    )
    .bind(account)
    .bind(include_resolved)
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(public_id, legacy_ref, hints, first_seen, resolved)| UnresolvedRef {
                public_id: PublicId::from_uuid(public_id),
                legacy_ref,
                hints,
                first_seen_ms: first_seen,
                resolved_track: resolved.map(PublicId::from_uuid),
            },
        )
        .collect())
}

/// Resolve an unresolved legacy reference to a canonical Track.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown reference and [`StoreError`]
/// for database failure.
pub async fn resolve_unresolved(
    pool: &PgPool,
    account: Uuid,
    unresolved_public: PublicId<kind::Operation>,
    track: PublicId<kind::Track>,
    now: Timestamp,
) -> Result<(), StoreError> {
    let track_key = canonical_track(pool, track.as_uuid())
        .await?
        .ok_or(StoreError::NotFound)?;
    let updated = sqlx::query(
        "UPDATE user_state_unresolved u SET resolved_track_id = $3, \
                resolved_at = to_timestamp($4::bigint / 1000.0) \
         FROM account a WHERE a.id = u.account_id AND a.public_id = $1 AND u.public_id = $2",
    )
    .bind(account)
    .bind(unresolved_public.as_uuid())
    .bind(track_key.raw())
    .bind(millis(now))
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(StoreError::NotFound);
    }
    Ok(())
}

/// Delete old import plans and their items (Cleanup job).
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn cleanup_plans(pool: &PgPool, keep_days: i32) -> Result<u64, StoreError> {
    sqlx::query(
        "DELETE FROM user_state_import_item i USING user_state_import p \
         WHERE i.plan_id = p.id AND p.created_at < now() - make_interval(days => $1)",
    )
    .bind(keep_days)
    .execute(pool)
    .await?;
    let removed = sqlx::query(
        "DELETE FROM user_state_import WHERE created_at < now() - make_interval(days => $1)",
    )
    .bind(keep_days)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(removed)
}

/// Apply a plan to completion in bounded batches, for the durable job handler.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn apply_to_completion(
    pool: &PgPool,
    plan: PublicId<kind::Operation>,
    batch: u32,
    now: Timestamp,
) -> Result<ApplyOutcome, StoreError> {
    loop {
        let Some(summary) = plan_by_public(pool, plan).await? else {
            return Err(StoreError::NotFound);
        };
        if summary.status == "applied" {
            return Ok(ApplyOutcome {
                status: summary.status,
                applied_now: 0,
                remaining: 0,
                plan_revision: summary.plan_revision,
                applied_total: summary.applied_count,
            });
        }
        let outcome = apply(pool, plan, summary.plan_revision, batch, now, None).await?;
        if outcome.status == "applied" {
            return Ok(outcome);
        }
    }
}
