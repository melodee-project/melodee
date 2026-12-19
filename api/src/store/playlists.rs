//! Canonical playlists: static, dynamic and concert (S4 C2).
//!
//! A playlist entry is an *occurrence* identity: the same canonical Track may
//! appear at several positions intentionally. Playlist revisions are the
//! optimistic-concurrency unit for metadata, entries and imports. Dynamic
//! playlists persist validated MQL and are evaluated at read time; they hold no
//! entries.

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;

/// Playlist kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistKind {
    /// Ordered stored entries.
    Static,
    /// Saved MQL evaluated at read time.
    Dynamic,
    /// Ordered entries with concert metadata.
    Concert,
}

impl PlaylistKind {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::Dynamic => "dynamic",
            Self::Concert => "concert",
        }
    }

    /// Parse a stored kind.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "static" => Some(Self::Static),
            "dynamic" => Some(Self::Dynamic),
            "concert" => Some(Self::Concert),
            _ => None,
        }
    }
}

/// Playlist visibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    /// Owner only.
    Private,
    /// Any authenticated account may read.
    Public,
}

impl Visibility {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Private => "private",
            Self::Public => "public",
        }
    }

    /// Parse a stored visibility.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "private" => Some(Self::Private),
            "public" => Some(Self::Public),
            _ => None,
        }
    }
}

/// Immutable management scope of a dynamic playlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagementScope {
    /// Owner-only definition managed through the native personal routes.
    Personal,
    /// Installation template managed through catalog administration.
    Catalog,
}

impl ManagementScope {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Personal => "personal",
            Self::Catalog => "catalog",
        }
    }

    /// Parse a stored scope.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "personal" => Some(Self::Personal),
            "catalog" => Some(Self::Catalog),
            _ => None,
        }
    }
}

/// Fixed result ordering for a bounded dynamic playlist evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultOrder {
    /// Canonical title key ascending.
    TitleAsc,
    /// Canonical title key descending.
    TitleDesc,
    /// Seeded deterministic shuffle.
    Random,
    /// Requesting account's qualified play count descending.
    PlayCountDesc,
    /// Requesting account's last qualified play descending.
    LastPlayedDesc,
    /// Requesting account's rating descending.
    RatingDesc,
}

impl ResultOrder {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TitleAsc => "title_asc",
            Self::TitleDesc => "title_desc",
            Self::Random => "random",
            Self::PlayCountDesc => "play_count_desc",
            Self::LastPlayedDesc => "last_played_desc",
            Self::RatingDesc => "rating_desc",
        }
    }

    /// Parse a stored order.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "title_asc" => Some(Self::TitleAsc),
            "title_desc" => Some(Self::TitleDesc),
            "random" => Some(Self::Random),
            "play_count_desc" => Some(Self::PlayCountDesc),
            "last_played_desc" => Some(Self::LastPlayedDesc),
            "rating_desc" => Some(Self::RatingDesc),
            _ => None,
        }
    }

    /// Every allowed order, in the published vocabulary order.
    pub const ALL: [Self; 6] = [
        Self::TitleAsc,
        Self::TitleDesc,
        Self::Random,
        Self::PlayCountDesc,
        Self::LastPlayedDesc,
        Self::RatingDesc,
    ];
}

/// Explicit result policy: order plus a whole-evaluation Track cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResultPolicy {
    /// Ordering key.
    pub order: ResultOrder,
    /// Maximum number of Tracks in the complete evaluation (1–1,000).
    pub max_tracks: i32,
}

/// Largest allowed result cap.
pub const MAX_RESULT_TRACKS: i32 = 1_000;

impl ResultPolicy {
    /// Validate an order name and cap.
    ///
    /// # Errors
    /// Returns [`StoreError::InvalidInput`] for an unknown order or an
    /// out-of-range cap.
    pub fn parse(order: &str, max_tracks: i64) -> Result<Self, StoreError> {
        let order = ResultOrder::parse(order).ok_or_else(|| {
            StoreError::InvalidInput(
                "result policy order must be one of title_asc, title_desc, random, \
                 play_count_desc, last_played_desc or rating_desc"
                    .to_owned(),
            )
        })?;
        if !(1..=i64::from(MAX_RESULT_TRACKS)).contains(&max_tracks) {
            return Err(StoreError::InvalidInput(
                "result policy maxTracks must be an integer from 1 to 1000".to_owned(),
            ));
        }
        Ok(Self {
            order,
            max_tracks: i32::try_from(max_tracks).unwrap_or(MAX_RESULT_TRACKS),
        })
    }
}

/// Optional concert metadata.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConcertInfo {
    /// Headline/main Artist public id.
    pub artist_id: Option<PublicId<kind::Artist>>,
    /// Concert date in ISO `YYYY-MM-DD` form.
    pub date: Option<String>,
    /// Venue.
    pub venue: Option<String>,
    /// City.
    pub city: Option<String>,
}

/// Playlist creation input.
#[derive(Debug, Clone)]
pub struct NewPlaylist {
    /// Title.
    pub title: String,
    /// Description.
    pub description: Option<String>,
    /// Kind.
    pub kind: PlaylistKind,
    /// Visibility.
    pub visibility: Visibility,
    /// MQL for dynamic playlists (must be pre-validated).
    pub mql_query: Option<String>,
    /// Concert metadata for concert playlists.
    pub concert: ConcertInfo,
    /// Immutable management scope; existing callers use personal.
    pub management_scope: ManagementScope,
    /// Lifecycle state; non-dynamic playlists must stay active.
    pub is_active: bool,
    /// Explicit result policy, when this create operation supplies one.
    pub result_policy: Option<ResultPolicy>,
}

impl NewPlaylist {
    /// A default personal static/dynamic/concert input with legacy lifecycle.
    #[must_use]
    pub fn legacy(
        title: String,
        description: Option<String>,
        kind: PlaylistKind,
        visibility: Visibility,
        mql_query: Option<String>,
        concert: ConcertInfo,
    ) -> Self {
        Self {
            title,
            description,
            kind,
            visibility,
            mql_query,
            concert,
            management_scope: ManagementScope::Personal,
            is_active: true,
            result_policy: None,
        }
    }
}

/// Metadata update input; `None` keeps the current value.
#[derive(Debug, Clone, Default)]
pub struct PlaylistPatch {
    /// New title.
    pub title: Option<String>,
    /// New description (`Some(None)` clears it).
    pub description: Option<Option<String>>,
    /// New visibility.
    pub visibility: Option<Visibility>,
    /// Replacement MQL for dynamic playlists.
    pub mql_query: Option<String>,
    /// Replacement concert metadata for concert playlists.
    pub concert: Option<ConcertInfo>,
    /// Replacement explicit result policy (dynamic only).
    pub result_policy: Option<ResultPolicy>,
}

/// Playlist summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistSummary {
    /// Public id.
    pub public_id: PublicId<kind::Playlist>,
    /// Owner public id.
    pub owner: PublicId<kind::Account>,
    /// Title.
    pub title: String,
    /// Description.
    pub description: Option<String>,
    /// Kind.
    pub kind: PlaylistKind,
    /// Visibility.
    pub visibility: Visibility,
    /// MQL for dynamic playlists.
    pub mql_query: Option<String>,
    /// Immutable management scope.
    pub management_scope: ManagementScope,
    /// Lifecycle state (`true` for every non-dynamic playlist).
    pub is_active: bool,
    /// Explicit bounded result policy; `None` is a legacy definition.
    pub result_policy: Option<ResultPolicy>,
    /// Concert metadata.
    pub concert: ConcertInfo,
    /// Revision.
    pub revision: i64,
    /// Stored entry count.
    pub entry_count: i64,
    /// Last update epoch milliseconds.
    pub updated_at_ms: i64,
    /// Whether the requesting account owns it.
    pub owned: bool,
    /// Current artwork public id, when a cover is assigned.
    pub artwork: Option<(PublicId<kind::Artwork>, i64)>,
}

/// One stored entry occurrence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistEntry {
    /// Entry public id (occurrence identity).
    pub public_id: PublicId<kind::PlaylistEntry>,
    /// Track public id.
    pub track: PublicId<kind::Track>,
    /// Track title.
    pub title: String,
    /// Position (1-based).
    pub position: i32,
    /// Optional section label.
    pub section: Option<String>,
    /// Optional note (encore, guest, …).
    pub note: Option<String>,
    /// Whether a playable preferred asset exists right now.
    pub available: bool,
}

/// A playlist plus its stored entries (dynamic playlists have none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistDetail {
    /// Summary.
    pub summary: PlaylistSummary,
    /// Stored entries in position order.
    pub entries: Vec<PlaylistEntry>,
}

/// Entry input for import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportEntry {
    /// Track public id.
    pub track: PublicId<kind::Track>,
    /// Optional section label.
    pub section: Option<String>,
    /// Optional note.
    pub note: Option<String>,
}

/// Import mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportMode {
    /// Create a new playlist.
    Create,
    /// Append entries to an existing playlist.
    Append,
    /// Replace the entries of an existing playlist.
    Replace,
}

impl ImportMode {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Append => "append",
            Self::Replace => "replace",
        }
    }
}

/// Import request.
#[derive(Debug, Clone)]
pub struct ImportRequest<'a> {
    /// Mode.
    pub mode: ImportMode,
    /// Existing playlist for append/replace.
    pub playlist: Option<PublicId<kind::Playlist>>,
    /// Expected revision for append/replace.
    pub revision: Option<i64>,
    /// New playlist metadata for create.
    pub new_playlist: Option<NewPlaylist>,
    /// Entries to write.
    pub entries: &'a [ImportEntry],
    /// Client idempotency key.
    pub idempotency_key: &'a str,
    /// Digest of the request document.
    pub request_digest: &'a str,
}

/// Import outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportOutcome {
    /// Playlist id.
    pub playlist: PublicId<kind::Playlist>,
    /// Resulting revision.
    pub revision: i64,
    /// Entries written by this call.
    pub entries_written: i64,
    /// Whether the receipt was a replay of an earlier identical request.
    pub replayed: bool,
}

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
}

/// SHA-256 hex of bytes, for import receipts.
#[must_use]
pub fn digest(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let mut hex = String::with_capacity(64);
    for byte in hasher.finalize() {
        use core::fmt::Write;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Require a concert headline Artist to exist.
async fn ensure_artist(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    artist: Option<PublicId<kind::Artist>>,
) -> Result<(), StoreError> {
    let Some(artist) = artist else {
        return Ok(());
    };
    let exists: Option<(i32,)> =
        sqlx::query_as("SELECT 1 FROM artist WHERE public_id = $1 AND retired_at IS NULL")
            .bind(artist.as_uuid())
            .fetch_optional(&mut **tx)
            .await?;
    if exists.is_none() {
        return Err(StoreError::NotFound);
    }
    Ok(())
}

/// A bounded title key for ordering.
#[must_use]
pub fn title_key(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .chars()
        .take(2_000)
        .collect()
}

async fn account_key(pool: &PgPool, account: Uuid) -> Result<i64, StoreError> {
    let row: Option<(i64,)> = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
        .bind(account)
        .fetch_optional(pool)
        .await?;
    row.map(|(id,)| id).ok_or(StoreError::NotFound)
}

#[derive(Debug, sqlx::FromRow)]
struct RawSummaryRow {
    public_id: Uuid,
    owner_public_id: Uuid,
    title: String,
    description: Option<String>,
    kind: String,
    visibility: String,
    mql_query: Option<String>,
    concert_artist_public_id: Option<Uuid>,
    concert_date: Option<String>,
    concert_venue: Option<String>,
    concert_city: Option<String>,
    revision: i64,
    entry_count: i64,
    updated_at_ms: i64,
    artwork_public_id: Option<Uuid>,
    artwork_revision: Option<i64>,
    management_scope: String,
    is_active: bool,
    result_order: Option<String>,
    result_max_tracks: Option<i32>,
}

fn summary_from(row: RawSummaryRow, account: Uuid) -> PlaylistSummary {
    PlaylistSummary {
        public_id: PublicId::from_uuid(row.public_id),
        owner: PublicId::from_uuid(row.owner_public_id),
        title: row.title,
        description: row.description,
        kind: PlaylistKind::parse(&row.kind).unwrap_or(PlaylistKind::Static),
        visibility: Visibility::parse(&row.visibility).unwrap_or(Visibility::Private),
        mql_query: row.mql_query,
        management_scope: ManagementScope::parse(&row.management_scope)
            .unwrap_or(ManagementScope::Personal),
        is_active: row.is_active,
        result_policy: match (row.result_order, row.result_max_tracks) {
            (Some(order), Some(max_tracks)) => {
                ResultOrder::parse(&order).map(|order| ResultPolicy { order, max_tracks })
            }
            _ => None,
        },
        concert: ConcertInfo {
            artist_id: row.concert_artist_public_id.map(PublicId::from_uuid),
            date: row.concert_date,
            venue: row.concert_venue,
            city: row.concert_city,
        },
        revision: row.revision,
        entry_count: row.entry_count,
        updated_at_ms: row.updated_at_ms,
        owned: row.owner_public_id == account,
        artwork: match (row.artwork_public_id, row.artwork_revision) {
            (Some(id), Some(revision)) => Some((PublicId::from_uuid(id), revision)),
            _ => None,
        },
    }
}

const SUMMARY_SELECT: &str = "SELECT p.public_id, a.public_id AS owner_public_id, \
     p.title, p.description, p.kind, p.visibility, p.mql_query, \
     ca.public_id AS concert_artist_public_id, \
     to_char(p.concert_date, 'YYYY-MM-DD') AS concert_date, \
     p.concert_venue, p.concert_city, p.revision, \
     (SELECT count(*) FROM playlist_entry e WHERE e.playlist_id = p.id)::bigint AS entry_count, \
     (EXTRACT(EPOCH FROM p.updated_at) * 1000)::bigint AS updated_at_ms, \
     art.public_id AS artwork_public_id, art.revision::bigint AS artwork_revision, \
     p.management_scope, p.is_active, p.result_order, p.result_max_tracks \
     FROM playlist p \
     JOIN account a ON a.id = p.account_id \
     LEFT JOIN artist ca ON ca.id = p.concert_artist_id \
     LEFT JOIN LATERAL (SELECT aw.public_id, aw.revision FROM artwork aw \
                        WHERE aw.owner_kind = 'playlist' AND aw.owner_public_id = p.public_id \
                          AND aw.retired_at IS NULL LIMIT 1) art ON TRUE";

/// Create a playlist at revision 1.
///
/// # Errors
/// Returns [`StoreError`] for a missing account, invalid metadata or database
/// failure.
pub async fn create(
    pool: &PgPool,
    account: Uuid,
    now: Timestamp,
    input: &NewPlaylist,
) -> Result<PlaylistSummary, StoreError> {
    validate_title(&input.title)?;
    let account_key = account_key(pool, account).await?;
    if input.kind == PlaylistKind::Dynamic
        && input
            .mql_query
            .as_deref()
            .is_none_or(|query| query.trim().is_empty())
    {
        return Err(StoreError::InvalidInput(
            "a dynamic playlist requires an MQL query".to_owned(),
        ));
    }
    validate_definition_fields(input)?;
    let public_id = PublicId::<kind::Playlist>::generate();
    let mut tx = pool.begin().await?;
    ensure_artist(&mut tx, input.concert.artist_id).await?;
    sqlx::query(
        "INSERT INTO playlist \
         (public_id, account_id, title, title_key, description, kind, visibility, \
          mql_query, mql_version, concert_artist_id, concert_date, concert_venue, \
          concert_city, created_at, updated_at, management_scope, is_active, \
          result_order, result_max_tracks) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, \
                 (SELECT id FROM artist WHERE public_id = $10), $11::text::date, $12, $13, \
                 to_timestamp($14::bigint / 1000.0), to_timestamp($14::bigint / 1000.0), \
                 $15, $16, $17, $18)",
    )
    .bind(public_id.as_uuid())
    .bind(account_key)
    .bind(input.title.trim())
    .bind(title_key(&input.title))
    .bind(input.description.as_deref())
    .bind(input.kind.as_str())
    .bind(input.visibility.as_str())
    .bind(input.mql_query.as_deref())
    .bind(input.mql_query.as_ref().map(|_| "mql/1"))
    .bind(input.concert.artist_id.map(PublicId::as_uuid))
    .bind(input.concert.date.as_deref())
    .bind(input.concert.venue.as_deref())
    .bind(input.concert.city.as_deref())
    .bind(millis(now))
    .bind(input.management_scope.as_str())
    .bind(input.is_active)
    .bind(input.result_policy.map(|policy| policy.order.as_str()))
    .bind(input.result_policy.map(|policy| policy.max_tracks))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let summary = fetch_summary(pool, account, public_id)
        .await?
        .ok_or(StoreError::NotFound)?;
    Ok(summary)
}

fn validate_definition_fields(input: &NewPlaylist) -> Result<(), StoreError> {
    if input
        .description
        .as_deref()
        .is_some_and(|description| description.chars().count() > 2_000)
    {
        return Err(StoreError::InvalidInput(
            "description must be at most 2000 characters".to_owned(),
        ));
    }
    if input.kind != PlaylistKind::Dynamic
        && (input.management_scope == ManagementScope::Catalog || !input.is_active)
    {
        return Err(StoreError::InvalidInput(
            "only a dynamic playlist can be a catalog template or inactive".to_owned(),
        ));
    }
    if input.result_policy.is_some() && input.kind != PlaylistKind::Dynamic {
        return Err(StoreError::InvalidInput(
            "a result policy is allowed only on a dynamic playlist".to_owned(),
        ));
    }
    Ok(())
}

fn validate_title(title: &str) -> Result<(), StoreError> {
    let trimmed = title.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 200 {
        return Err(StoreError::InvalidInput(
            "playlist title must be 1-200 characters".to_owned(),
        ));
    }
    Ok(())
}

/// Fetch one summary the account may see.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn fetch_summary(
    pool: &PgPool,
    account: Uuid,
    playlist: PublicId<kind::Playlist>,
) -> Result<Option<PlaylistSummary>, StoreError> {
    let rows: Vec<RawSummaryRow> =
        sqlx::query_as::<_, RawSummaryRow>(sqlx::AssertSqlSafe(format!(
            "{SUMMARY_SELECT} WHERE p.public_id = $1 AND p.retired_at IS NULL \
           AND (p.account_id = (SELECT id FROM account WHERE public_id = $2) \
                OR (p.visibility = 'public' AND p.is_active))"
        )))
        .bind(playlist.as_uuid())
        .bind(account)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(|row| summary_from(row, account))
        .next())
}

/// List playlists visible to the account: its own plus public ones.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list(
    pool: &PgPool,
    account: Uuid,
    after: Option<PublicId<kind::Playlist>>,
    limit: u32,
) -> Result<Vec<PlaylistSummary>, StoreError> {
    let rows: Vec<RawSummaryRow> =
        sqlx::query_as::<_, RawSummaryRow>(sqlx::AssertSqlSafe(format!(
            "{SUMMARY_SELECT} WHERE p.retired_at IS NULL AND p.is_active \
           AND (p.account_id = (SELECT id FROM account WHERE public_id = $1) \
                OR p.visibility = 'public') \
           AND ($2::uuid IS NULL OR p.id > (SELECT id FROM playlist WHERE public_id = $2)) \
         ORDER BY p.id LIMIT $3"
        )))
        .bind(account)
        .bind(after.map(PublicId::as_uuid))
        .bind(i64::from(limit) + 1)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(|row| summary_from(row, account))
        .collect())
}

/// List one account's active public personal playlists.
///
/// Public playlists are shown on an opted-in public profile, which is an
/// anonymous surface. The query is therefore limited to the target account's
/// own published personal playlists and never lists catalog templates or
/// another account's private playlists.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list_public_for_account(
    pool: &PgPool,
    account: Uuid,
    limit: u32,
) -> Result<Vec<PlaylistSummary>, StoreError> {
    let rows: Vec<RawSummaryRow> =
        sqlx::query_as::<_, RawSummaryRow>(sqlx::AssertSqlSafe(format!(
            "{SUMMARY_SELECT} WHERE p.retired_at IS NULL AND p.is_active \
           AND p.visibility = 'public' AND p.management_scope = 'personal' \
           AND p.account_id = (SELECT id FROM account WHERE public_id = $1) \
         ORDER BY p.updated_at DESC, p.id DESC LIMIT $2"
        )))
        .bind(account)
        .bind(i64::from(limit))
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(|row| summary_from(row, account))
        .collect())
}

type RawEntry = (
    Uuid,
    Uuid,
    String,
    i32,
    Option<String>,
    Option<String>,
    bool,
);

const ENTRY_SELECT: &str = "SELECT e.public_id, t.public_id, t.title, e.position, \
     e.section, e.note, \
     (t.preferred_asset_id IS NOT NULL \
      AND EXISTS (SELECT 1 FROM asset_location l \
                  WHERE l.asset_id = t.preferred_asset_id \
                    AND l.state IN ('published', 'verified')) \
      AND EXISTS (SELECT 1 FROM media_asset m \
                  WHERE m.id = t.preferred_asset_id AND m.lifecycle_state = 'available')) \
     FROM playlist_entry e JOIN track t ON t.id = e.track_id \
     WHERE e.playlist_id = $1 ORDER BY e.position, e.id";

/// Playlist detail with stored entries.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn detail(
    pool: &PgPool,
    account: Uuid,
    playlist: PublicId<kind::Playlist>,
) -> Result<Option<PlaylistDetail>, StoreError> {
    let Some(summary) = fetch_summary(pool, account, playlist).await? else {
        return Ok(None);
    };
    let rows: Vec<RawEntry> = sqlx::query_as(ENTRY_SELECT)
        .bind(playlist_id(pool, playlist).await?)
        .fetch_all(pool)
        .await?;
    Ok(Some(PlaylistDetail {
        summary,
        entries: rows.into_iter().map(entry_from).collect(),
    }))
}

fn entry_from(row: RawEntry) -> PlaylistEntry {
    let (public_id, track, title, position, section, note, available) = row;
    PlaylistEntry {
        public_id: PublicId::from_uuid(public_id),
        track: PublicId::from_uuid(track),
        title,
        position,
        section,
        note,
        available,
    }
}

/// Playlist detail with stored entries.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn entries(
    pool: &PgPool,
    playlist: PublicId<kind::Playlist>,
) -> Result<Vec<PlaylistEntry>, StoreError> {
    let rows: Vec<RawEntry> = sqlx::query_as(ENTRY_SELECT)
        .bind(playlist_id(pool, playlist).await?)
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().map(entry_from).collect())
}

async fn playlist_id(pool: &PgPool, playlist: PublicId<kind::Playlist>) -> Result<i64, StoreError> {
    let row: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM playlist WHERE public_id = $1 AND retired_at IS NULL")
            .bind(playlist.as_uuid())
            .fetch_optional(pool)
            .await?;
    row.map(|(id,)| id).ok_or(StoreError::NotFound)
}

/// Owner-only playlist key plus kind, for mutations.
async fn owned_playlist(
    pool: &PgPool,
    account: Uuid,
    playlist: PublicId<kind::Playlist>,
) -> Result<(i64, PlaylistKind, i64, String), StoreError> {
    let row: Option<(i64, String, i64, String)> = sqlx::query_as(
        "SELECT p.id, p.kind, p.revision, p.visibility FROM playlist p \
         JOIN account a ON a.id = p.account_id \
         WHERE p.public_id = $1 AND a.public_id = $2 AND p.retired_at IS NULL \
           AND p.management_scope = 'personal'",
    )
    .bind(playlist.as_uuid())
    .bind(account)
    .fetch_optional(pool)
    .await?;
    let (id, kind, revision, visibility) = row.ok_or(StoreError::NotFound)?;
    Ok((
        id,
        PlaylistKind::parse(&kind).unwrap_or(PlaylistKind::Static),
        revision,
        visibility,
    ))
}

fn revision_conflict(scope: &str) -> StoreError {
    StoreError::RevisionConflict {
        scope: scope.to_owned(),
    }
}

/// Update metadata under a revision check.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`] when the revision is stale,
/// [`StoreError::NotFound`] for an unowned playlist.
pub async fn update(
    pool: &PgPool,
    account: Uuid,
    now: Timestamp,
    playlist: PublicId<kind::Playlist>,
    revision: i64,
    patch: &PlaylistPatch,
) -> Result<PlaylistSummary, StoreError> {
    let (id, kind, current, _) = owned_playlist(pool, account, playlist).await?;
    if current != revision {
        return Err(revision_conflict("playlist"));
    }
    if let Some(title) = &patch.title {
        validate_title(title)?;
    }
    if patch.mql_query.is_some() && kind != PlaylistKind::Dynamic {
        return Err(StoreError::InvalidInput(
            "only a dynamic playlist can store an MQL query".to_owned(),
        ));
    }
    if let Some(query) = &patch.mql_query
        && query.trim().is_empty()
    {
        return Err(StoreError::InvalidInput(
            "a dynamic playlist requires an MQL query".to_owned(),
        ));
    }
    if patch.result_policy.is_some() && kind != PlaylistKind::Dynamic {
        return Err(StoreError::InvalidInput(
            "a result policy is allowed only on a dynamic playlist".to_owned(),
        ));
    }
    let mut tx = pool.begin().await?;
    if let Some(concert) = &patch.concert {
        ensure_artist(&mut tx, concert.artist_id).await?;
    }
    let updated = sqlx::query(
        "UPDATE playlist SET \
            title = COALESCE($3, title), \
            title_key = COALESCE($4, title_key), \
            description = CASE WHEN $5::boolean THEN $6 ELSE description END, \
            visibility = COALESCE($7, visibility), \
            mql_query = CASE WHEN $8::boolean THEN $9 ELSE mql_query END, \
            mql_version = CASE WHEN $8::boolean THEN $10 ELSE mql_version END, \
            concert_artist_id = CASE WHEN $11::boolean \
                THEN (SELECT id FROM artist WHERE public_id = $12::uuid) \
                ELSE concert_artist_id END, \
            concert_date = CASE WHEN $11::boolean THEN $13::text::date ELSE concert_date END, \
            concert_venue = CASE WHEN $11::boolean THEN $14 ELSE concert_venue END, \
            concert_city = CASE WHEN $11::boolean THEN $15 ELSE concert_city END, \
            result_order = COALESCE($17, result_order), \
            result_max_tracks = COALESCE($18, result_max_tracks), \
            revision = revision + 1, updated_at = to_timestamp($16::bigint / 1000.0) \
         WHERE id = $1 AND revision = $2 AND retired_at IS NULL",
    )
    .bind(id)
    .bind(revision)
    .bind(patch.title.as_deref().map(str::trim))
    .bind(patch.title.as_deref().map(title_key))
    .bind(patch.description.is_some())
    .bind(patch.description.clone().flatten())
    .bind(patch.visibility.map(Visibility::as_str))
    .bind(patch.mql_query.is_some())
    .bind(patch.mql_query.as_deref())
    .bind(patch.mql_query.as_ref().map(|_| "mql/1"))
    .bind(patch.concert.is_some())
    .bind(
        patch
            .concert
            .as_ref()
            .and_then(|c| c.artist_id)
            .map(PublicId::as_uuid),
    )
    .bind(patch.concert.as_ref().and_then(|c| c.date.as_deref()))
    .bind(patch.concert.as_ref().and_then(|c| c.venue.as_deref()))
    .bind(patch.concert.as_ref().and_then(|c| c.city.as_deref()))
    .bind(millis(now))
    .bind(patch.result_policy.map(|policy| policy.order.as_str()))
    .bind(patch.result_policy.map(|policy| policy.max_tracks))
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(revision_conflict("playlist"));
    }
    if kind == PlaylistKind::Dynamic && patch.mql_query.is_none() {
        // A dynamic playlist must keep its MQL; the CASE above preserves it.
    }
    tx.commit().await?;
    fetch_summary(pool, account, playlist)
        .await?
        .ok_or(StoreError::NotFound)
}

/// Retire a playlist under a revision check.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`] or [`StoreError::NotFound`].
pub async fn retire(
    pool: &PgPool,
    account: Uuid,
    now: Timestamp,
    playlist: PublicId<kind::Playlist>,
    revision: i64,
) -> Result<(), StoreError> {
    let (id, _, current, _) = owned_playlist(pool, account, playlist).await?;
    if current != revision {
        return Err(revision_conflict("playlist"));
    }
    let result = sqlx::query(
        "UPDATE playlist SET retired_at = to_timestamp($3::bigint / 1000.0), \
                revision = revision + 1, updated_at = to_timestamp($3::bigint / 1000.0) \
         WHERE id = $1 AND revision = $2 AND retired_at IS NULL",
    )
    .bind(id)
    .bind(revision)
    .bind(millis(now))
    .execute(pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(revision_conflict("playlist"));
    }
    Ok(())
}

/// Resolve a Track public id to its internal key.
async fn track_key(pool: &PgPool, track: PublicId<kind::Track>) -> Result<i64, StoreError> {
    let row: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM track WHERE public_id = $1 AND retired_at IS NULL")
            .bind(track.as_uuid())
            .fetch_optional(pool)
            .await?;
    row.map(|(id,)| id).ok_or(StoreError::NotFound)
}

/// Append one entry under a revision check.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`], [`StoreError::InvalidState`] for a
/// dynamic playlist, or [`StoreError::NotFound`].
#[allow(clippy::too_many_arguments)] // explicit opaque identity inputs
pub async fn add_entry(
    pool: &PgPool,
    account: Uuid,
    now: Timestamp,
    playlist: PublicId<kind::Playlist>,
    revision: i64,
    track: PublicId<kind::Track>,
    position: Option<i32>,
    section: Option<&str>,
    note: Option<&str>,
) -> Result<(i64, PublicId<kind::PlaylistEntry>), StoreError> {
    let (id, kind, current, _) = owned_playlist(pool, account, playlist).await?;
    if current != revision {
        return Err(revision_conflict("playlist"));
    }
    if kind == PlaylistKind::Dynamic {
        return Err(StoreError::InvalidState {
            entity: "playlist",
            state: "dynamic".to_owned(),
        });
    }
    validate_section_note(section, note)?;
    let track_id = track_key(pool, track).await?;
    let mut tx = pool.begin().await?;
    let count: (i64,) =
        sqlx::query_as("SELECT count(*)::bigint FROM playlist_entry WHERE playlist_id = $1")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    if count.0 >= 9_999 {
        return Err(StoreError::InvalidInput(
            "a playlist may hold at most 9999 entries".to_owned(),
        ));
    }
    let position = position.unwrap_or(i32::try_from(count.0).unwrap_or(0) + 1);
    if !(1..=10_000).contains(&position) {
        return Err(StoreError::InvalidInput(
            "position must be between 1 and 10000".to_owned(),
        ));
    }
    sqlx::query(
        "UPDATE playlist_entry SET position = position + 1 \
         WHERE playlist_id = $1 AND position >= $2",
    )
    .bind(id)
    .bind(position)
    .execute(&mut *tx)
    .await?;
    let entry_public = PublicId::<kind::PlaylistEntry>::generate();
    sqlx::query(
        "INSERT INTO playlist_entry (public_id, playlist_id, track_id, position, section, note) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(entry_public.as_uuid())
    .bind(id)
    .bind(track_id)
    .bind(position)
    .bind(section)
    .bind(note)
    .execute(&mut *tx)
    .await?;
    let revision = bump_revision(&mut tx, id, revision, now).await?;
    tx.commit().await?;
    Ok((revision, entry_public))
}

fn validate_section_note(section: Option<&str>, note: Option<&str>) -> Result<(), StoreError> {
    if section.is_some_and(|value| value.trim().is_empty() || value.chars().count() > 100) {
        return Err(StoreError::InvalidInput(
            "section must be 1-100 characters".to_owned(),
        ));
    }
    if note.is_some_and(|value| value.trim().is_empty() || value.chars().count() > 200) {
        return Err(StoreError::InvalidInput(
            "note must be 1-200 characters".to_owned(),
        ));
    }
    Ok(())
}

async fn bump_revision(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: i64,
    revision: i64,
    now: Timestamp,
) -> Result<i64, StoreError> {
    let updated = sqlx::query(
        "UPDATE playlist SET revision = revision + 1, \
                updated_at = to_timestamp($3::bigint / 1000.0) \
         WHERE id = $1 AND revision = $2 AND retired_at IS NULL",
    )
    .bind(id)
    .bind(revision)
    .bind(millis(now))
    .execute(&mut **tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(revision_conflict("playlist"));
    }
    Ok(revision + 1)
}

/// Remove one entry occurrence and close the position gap.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`], [`StoreError::NotFound`] or
/// [`StoreError::InvalidState`].
pub async fn remove_entry(
    pool: &PgPool,
    account: Uuid,
    now: Timestamp,
    playlist: PublicId<kind::Playlist>,
    revision: i64,
    entry: PublicId<kind::PlaylistEntry>,
) -> Result<i64, StoreError> {
    let (id, kind, current, _) = owned_playlist(pool, account, playlist).await?;
    if current != revision {
        return Err(revision_conflict("playlist"));
    }
    if kind == PlaylistKind::Dynamic {
        return Err(StoreError::InvalidState {
            entity: "playlist",
            state: "dynamic".to_owned(),
        });
    }
    let mut tx = pool.begin().await?;
    let row: Option<(i32,)> = sqlx::query_as(
        "DELETE FROM playlist_entry WHERE playlist_id = $1 AND public_id = $2 RETURNING position",
    )
    .bind(id)
    .bind(entry.as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((position,)) = row else {
        return Err(StoreError::NotFound);
    };
    sqlx::query(
        "UPDATE playlist_entry SET position = position - 1 \
         WHERE playlist_id = $1 AND position > $2",
    )
    .bind(id)
    .bind(position)
    .execute(&mut *tx)
    .await?;
    let revision = bump_revision(&mut tx, id, revision, now).await?;
    tx.commit().await?;
    Ok(revision)
}

/// Move one entry occurrence to a new position and optionally relabel it.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`], [`StoreError::NotFound`] or
/// [`StoreError::InvalidState`].
#[allow(clippy::too_many_arguments)] // explicit opaque identity inputs
pub async fn move_entry(
    pool: &PgPool,
    account: Uuid,
    now: Timestamp,
    playlist: PublicId<kind::Playlist>,
    revision: i64,
    entry: PublicId<kind::PlaylistEntry>,
    position: i32,
    section: Option<Option<&str>>,
    note: Option<Option<&str>>,
) -> Result<i64, StoreError> {
    let (id, kind, current, _) = owned_playlist(pool, account, playlist).await?;
    if current != revision {
        return Err(revision_conflict("playlist"));
    }
    if kind == PlaylistKind::Dynamic {
        return Err(StoreError::InvalidState {
            entity: "playlist",
            state: "dynamic".to_owned(),
        });
    }
    if !(1..=10_000).contains(&position) {
        return Err(StoreError::InvalidInput(
            "position must be between 1 and 10000".to_owned(),
        ));
    }
    validate_section_note(section.flatten(), note.flatten())?;
    let mut tx = pool.begin().await?;
    let entry_id: Option<(i64, i32)> = sqlx::query_as(
        "SELECT id, position FROM playlist_entry \
         WHERE playlist_id = $1 AND public_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(entry.as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((entry_id, current_position)) = entry_id else {
        return Err(StoreError::NotFound);
    };
    // Detach to a temporary free position, then renumber the destination.
    sqlx::query("UPDATE playlist_entry SET position = 10000 WHERE id = $1")
        .bind(entry_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| {
            StoreError::InvalidInput("playlist positions are full; reorder instead".to_owned())
        })?;
    sqlx::query(
        "UPDATE playlist_entry SET position = position - 1 \
         WHERE playlist_id = $1 AND position > $2 AND position < 10000",
    )
    .bind(id)
    .bind(current_position)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE playlist_entry SET position = position + 1 \
         WHERE playlist_id = $1 AND position >= $2 AND position < 10000",
    )
    .bind(id)
    .bind(position)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE playlist_entry SET position = $3, \
                section = CASE WHEN $4::boolean THEN $5 ELSE section END, \
                note = CASE WHEN $6::boolean THEN $7 ELSE note END \
         WHERE id = $1 AND playlist_id = $2",
    )
    .bind(entry_id)
    .bind(id)
    .bind(position)
    .bind(section.is_some())
    .bind(section.flatten())
    .bind(note.is_some())
    .bind(note.flatten())
    .execute(&mut *tx)
    .await?;
    let revision = bump_revision(&mut tx, id, revision, now).await?;
    tx.commit().await?;
    Ok(revision)
}

/// Reorder every entry occurrence by exact public ids.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for a mismatched set,
/// [`StoreError::RevisionConflict`] or [`StoreError::InvalidState`].
pub async fn reorder(
    pool: &PgPool,
    account: Uuid,
    now: Timestamp,
    playlist: PublicId<kind::Playlist>,
    revision: i64,
    entries: &[PublicId<kind::PlaylistEntry>],
) -> Result<i64, StoreError> {
    let (id, kind, current, _) = owned_playlist(pool, account, playlist).await?;
    if current != revision {
        return Err(revision_conflict("playlist"));
    }
    if kind == PlaylistKind::Dynamic {
        return Err(StoreError::InvalidState {
            entity: "playlist",
            state: "dynamic".to_owned(),
        });
    }
    if entries.len() > 9_999 {
        return Err(StoreError::InvalidInput(
            "a playlist may hold at most 9999 entries".to_owned(),
        ));
    }
    let mut tx = pool.begin().await?;
    let existing: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT public_id FROM playlist_entry WHERE playlist_id = $1 ORDER BY position",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    let existing: std::collections::HashSet<Uuid> = existing.into_iter().map(|(id,)| id).collect();
    let requested: std::collections::HashSet<Uuid> =
        entries.iter().map(|entry| entry.as_uuid()).collect();
    if existing != requested || requested.len() != entries.len() {
        return Err(StoreError::InvalidInput(
            "the reorder list must contain every entry exactly once".to_owned(),
        ));
    }
    for (index, entry) in entries.iter().enumerate() {
        let position = i32::try_from(index).unwrap_or(0) + 1;
        sqlx::query(
            "UPDATE playlist_entry SET position = 5000 + $3 WHERE playlist_id = $1 AND public_id = $2",
        )
        .bind(id)
        .bind(entry.as_uuid())
        .bind(position)
        .execute(&mut *tx)
        .await?;
    }
    for (index, entry) in entries.iter().enumerate() {
        let position = i32::try_from(index).unwrap_or(0) + 1;
        sqlx::query(
            "UPDATE playlist_entry SET position = $3 WHERE playlist_id = $1 AND public_id = $2",
        )
        .bind(id)
        .bind(entry.as_uuid())
        .bind(position)
        .execute(&mut *tx)
        .await?;
    }
    let revision = bump_revision(&mut tx, id, revision, now).await?;
    tx.commit().await?;
    Ok(revision)
}

/// Point-in-time export document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistExport {
    /// Format schema.
    pub schema: &'static str,
    /// Playlist public id.
    pub playlist: PublicId<kind::Playlist>,
    /// Revision captured by this export.
    pub revision: i64,
    /// Title.
    pub title: String,
    /// Description.
    pub description: Option<String>,
    /// Kind.
    pub kind: PlaylistKind,
    /// Visibility.
    pub visibility: Visibility,
    /// MQL for dynamic playlists.
    pub mql_query: Option<String>,
    /// Concert metadata.
    pub concert: ConcertInfo,
    /// Export instant epoch milliseconds.
    pub exported_at_ms: i64,
    /// Entries in order with stable occurrence ids.
    pub entries: Vec<PlaylistEntry>,
}

/// Export a playlist as a snapshot document; `revision` must be current.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`] for a stale revision,
/// [`StoreError::NotFound`] or [`StoreError::InvalidState`].
pub async fn export(
    pool: &PgPool,
    account: Uuid,
    now: Timestamp,
    playlist: PublicId<kind::Playlist>,
    revision: Option<i64>,
) -> Result<PlaylistExport, StoreError> {
    let Some(detail) = detail(pool, account, playlist).await? else {
        return Err(StoreError::NotFound);
    };
    if let Some(expected) = revision
        && expected != detail.summary.revision
    {
        return Err(revision_conflict("playlist"));
    }
    Ok(PlaylistExport {
        schema: "melodee-playlist/1",
        playlist: detail.summary.public_id,
        revision: detail.summary.revision,
        title: detail.summary.title,
        description: detail.summary.description,
        kind: detail.summary.kind,
        visibility: detail.summary.visibility,
        mql_query: detail.summary.mql_query,
        concert: detail.summary.concert,
        exported_at_ms: millis(now),
        entries: detail.entries,
    })
}

/// Look up an import receipt for idempotent replay.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn import_receipt(
    pool: &PgPool,
    account: Uuid,
    idempotency_key: &str,
) -> Result<Option<(String, Uuid, i64, i64)>, StoreError> {
    let row: Option<(String, Uuid, i64, i64)> = sqlx::query_as(
        "SELECT i.request_digest, i.playlist_public_id, i.applied_revision, \
                (SELECT count(*)::bigint FROM playlist_entry e \
                 WHERE e.playlist_id = p.id) \
         FROM playlist_import i \
         JOIN account a ON a.id = i.account_id \
         JOIN playlist p ON p.public_id = i.playlist_public_id \
         WHERE a.public_id = $1 AND i.idempotency_key = $2",
    )
    .bind(account)
    .bind(idempotency_key)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

/// Apply an import atomically with revision and idempotency checks.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`], [`StoreError::NotFound`],
/// [`StoreError::InvalidState`] or [`StoreError::InvalidInput`].
#[allow(clippy::too_many_lines)] // one transaction is the correctness boundary
pub async fn import(
    pool: &PgPool,
    account: Uuid,
    now: Timestamp,
    request: &ImportRequest<'_>,
) -> Result<ImportOutcome, StoreError> {
    if request.idempotency_key.is_empty() || request.idempotency_key.len() > 200 {
        return Err(StoreError::InvalidInput(
            "idempotency key must be 1-200 characters".to_owned(),
        ));
    }
    let account_key = account_key(pool, account).await?;
    if request.mode != ImportMode::Create
        && (request.playlist.is_none() || request.revision.is_none())
    {
        return Err(StoreError::InvalidInput(
            "append and replace require a playlist and its revision".to_owned(),
        ));
    }
    if request.mode == ImportMode::Create && request.new_playlist.is_none() {
        return Err(StoreError::InvalidInput(
            "create requires playlist metadata".to_owned(),
        ));
    }
    let mut track_ids = Vec::with_capacity(request.entries.len());
    for entry in request.entries {
        track_ids.push(track_key(pool, entry.track).await?);
    }
    let mut tx = pool.begin().await?;
    // Replay check inside the transaction so a concurrent duplicate cannot slip in.
    let existing: Option<(String, Uuid, i64)> = sqlx::query_as(
        "SELECT request_digest, playlist_public_id, applied_revision FROM playlist_import \
         WHERE account_id = $1 AND idempotency_key = $2 FOR UPDATE",
    )
    .bind(account_key)
    .bind(request.idempotency_key)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((digest, playlist, revision)) = existing {
        if digest != request.request_digest {
            return Err(StoreError::InvalidInput(
                "idempotency key was used with a different document".to_owned(),
            ));
        }
        let entries_written = i64::try_from(request.entries.len()).unwrap_or(0);
        tx.rollback().await?;
        return Ok(ImportOutcome {
            playlist: PublicId::from_uuid(playlist),
            revision,
            entries_written,
            replayed: true,
        });
    }
    let (playlist_id, playlist_public, revision) = match request.mode {
        ImportMode::Create => {
            let input = request.new_playlist.as_ref().expect("checked");
            validate_title(&input.title)?;
            if input.kind == PlaylistKind::Dynamic {
                return Err(StoreError::InvalidInput(
                    "a dynamic playlist cannot be imported with entries".to_owned(),
                ));
            }
            let public_id = PublicId::<kind::Playlist>::generate();
            ensure_artist(&mut tx, input.concert.artist_id).await?;
            sqlx::query(
                "INSERT INTO playlist \
                 (public_id, account_id, title, title_key, description, kind, visibility, \
                  mql_query, mql_version, concert_artist_id, concert_date, concert_venue, \
                  concert_city, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, NULL, NULL, \
                         (SELECT id FROM artist WHERE public_id = $8::uuid), $9::text::date, $10, $11, \
                         to_timestamp($12::bigint / 1000.0), to_timestamp($12::bigint / 1000.0))",
            )
            .bind(public_id.as_uuid())
            .bind(account_key)
            .bind(input.title.trim())
            .bind(title_key(&input.title))
            .bind(input.description.as_deref())
            .bind(input.kind.as_str())
            .bind(input.visibility.as_str())
            .bind(input.concert.artist_id.map(PublicId::as_uuid))
            .bind(input.concert.date.as_deref())
            .bind(input.concert.venue.as_deref())
            .bind(input.concert.city.as_deref())
            .bind(millis(now))
            .execute(&mut *tx)
            .await?;
            let row: (i64,) = sqlx::query_as("SELECT id FROM playlist WHERE public_id = $1")
                .bind(public_id.as_uuid())
                .fetch_one(&mut *tx)
                .await?;
            (row.0, public_id, 1)
        }
        ImportMode::Append | ImportMode::Replace => {
            let target = request.playlist.expect("checked");
            let expected = request.revision.expect("checked");
            let row: Option<(i64, String, i64)> = sqlx::query_as(
                "SELECT p.id, p.kind, p.revision FROM playlist p \
                 JOIN account a ON a.id = p.account_id \
                 WHERE p.public_id = $1 AND a.public_id = $2 AND p.retired_at IS NULL \
                 FOR UPDATE OF p",
            )
            .bind(target.as_uuid())
            .bind(account)
            .fetch_optional(&mut *tx)
            .await?;
            let Some((id, kind, current)) = row else {
                return Err(StoreError::NotFound);
            };
            if current != expected {
                return Err(revision_conflict("playlist"));
            }
            if kind == "dynamic" {
                return Err(StoreError::InvalidState {
                    entity: "playlist",
                    state: "dynamic".to_owned(),
                });
            }
            if request.mode == ImportMode::Replace {
                sqlx::query("DELETE FROM playlist_entry WHERE playlist_id = $1")
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
            }
            let count: (i64,) = sqlx::query_as(
                "SELECT count(*)::bigint FROM playlist_entry WHERE playlist_id = $1",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
            (id, target, count.0)
        }
    };
    let start_position: i64 = match request.mode {
        ImportMode::Create | ImportMode::Replace => 1,
        ImportMode::Append => revision + 1,
    };
    for (index, entry) in request.entries.iter().enumerate() {
        let position = start_position + i64::try_from(index).unwrap_or(0);
        sqlx::query(
            "INSERT INTO playlist_entry (public_id, playlist_id, track_id, position, section, note) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(PublicId::<kind::PlaylistEntry>::generate().as_uuid())
        .bind(playlist_id)
        .bind(track_ids[index])
        .bind(i32::try_from(position).unwrap_or(0))
        .bind(entry.section.as_deref())
        .bind(entry.note.as_deref())
        .execute(&mut *tx)
        .await?;
    }
    let new_revision = match request.mode {
        ImportMode::Create => 1,
        _ => {
            bump_revision(
                &mut tx,
                playlist_id,
                request.revision.expect("checked"),
                now,
            )
            .await?
        }
    };
    if request.mode == ImportMode::Create {
        // A create import is itself the first revision; record the instant.
        sqlx::query(
            "UPDATE playlist SET updated_at = to_timestamp($2::bigint / 1000.0) WHERE id = $1",
        )
        .bind(playlist_id)
        .bind(millis(now))
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "INSERT INTO playlist_import \
         (public_id, account_id, idempotency_key, request_digest, playlist_public_id, \
          mode, applied_revision) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(PublicId::<kind::Playlist>::generate().as_uuid())
    .bind(account_key)
    .bind(request.idempotency_key)
    .bind(request.request_digest)
    .bind(playlist_public.as_uuid())
    .bind(request.mode.as_str())
    .bind(new_revision)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(ImportOutcome {
        playlist: playlist_public,
        revision: new_revision,
        entries_written: i64::try_from(request.entries.len()).unwrap_or(0),
        replayed: false,
    })
}

/// Which definition audience a management list requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefinitionView {
    /// Personal dynamic definitions owned by the caller.
    Mine,
    /// Other accounts' active public personal dynamic definitions.
    Shared,
    /// Catalog dynamic templates (administrative route only).
    Catalog,
}

/// Server sort for a definition list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefinitionSort {
    /// Canonical title key ascending (default).
    TitleAsc,
    /// Last update descending.
    UpdatedDesc,
}

impl DefinitionSort {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TitleAsc => "title_asc",
            Self::UpdatedDesc => "updated_desc",
        }
    }

    /// Parse a list sort.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "title_asc" => Some(Self::TitleAsc),
            "updated_desc" => Some(Self::UpdatedDesc),
            _ => None,
        }
    }
}

/// Definition list filter and keyset position.
#[derive(Debug, Clone)]
pub struct DefinitionFilter<'a> {
    /// Audience.
    pub view: DefinitionView,
    /// Literal title/description substring.
    pub q: Option<&'a str>,
    /// Active-state filter.
    pub active: Option<bool>,
    /// Visibility filter.
    pub visibility: Option<Visibility>,
    /// Saved result-order filter.
    pub result_order: Option<ResultOrder>,
    /// Server sort.
    pub sort: DefinitionSort,
    /// Inclusive cursor position, title sort.
    pub after_title_key: Option<&'a str>,
    /// Inclusive cursor position, updated sort.
    pub after_updated_ms: Option<i64>,
    /// Cursor tie-breaker.
    pub after_public_id: Option<Uuid>,
    /// Page size (already bounded by the caller).
    pub limit: u32,
}

/// One management definition page.
#[derive(Debug, Clone)]
pub struct DefinitionPage {
    /// Rows in sort order (at most `limit`).
    pub items: Vec<PlaylistSummary>,
    /// Whether another row exists.
    pub has_more: bool,
}

fn escaped_like(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' | '%' | '_' => {
                escaped.push('\\');
                escaped.push(character);
            }
            other => escaped.push(other),
        }
    }
    escaped
}

/// List dynamic definitions for one audience without evaluating any query.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::format_push_string)]
pub async fn list_definitions(
    pool: &PgPool,
    account: Uuid,
    filter: &DefinitionFilter<'_>,
) -> Result<DefinitionPage, StoreError> {
    let mut sql = format!("{SUMMARY_SELECT} WHERE p.retired_at IS NULL AND p.kind = 'dynamic'");
    let mut binds: Vec<DefinitionBind> = Vec::new();
    match filter.view {
        DefinitionView::Mine => {
            sql.push_str(" AND p.account_id = (SELECT id FROM account WHERE public_id = $1)");
            binds.push(DefinitionBind::Uuid(account));
        }
        DefinitionView::Shared => {
            sql.push_str(
                " AND p.management_scope = 'personal' \
                  AND p.account_id <> (SELECT id FROM account WHERE public_id = $1) \
                  AND p.visibility = 'public' AND p.is_active",
            );
            binds.push(DefinitionBind::Uuid(account));
        }
        DefinitionView::Catalog => {
            sql.push_str(" AND p.management_scope = 'catalog'");
        }
    }
    if let Some(active) = filter.active {
        binds.push(DefinitionBind::Bool(active));
        sql.push_str(&format!(" AND p.is_active = ${}", binds.len()));
    }
    if let Some(visibility) = filter.visibility {
        binds.push(DefinitionBind::Text(visibility.as_str().to_owned()));
        sql.push_str(&format!(" AND p.visibility = ${}", binds.len()));
    }
    if let Some(order) = filter.result_order {
        binds.push(DefinitionBind::Text(order.as_str().to_owned()));
        sql.push_str(&format!(" AND p.result_order = ${}", binds.len()));
    }
    if let Some(q) = filter.q.filter(|value| !value.trim().is_empty()) {
        binds.push(DefinitionBind::Text(format!(
            "%{}%",
            escaped_like(q.trim())
        )));
        let placeholder = binds.len();
        sql.push_str(&format!(
            " AND (p.title ILIKE ${placeholder} ESCAPE '\\' \
               OR p.description ILIKE ${placeholder} ESCAPE '\\')"
        ));
    }
    match filter.sort {
        DefinitionSort::TitleAsc => {
            if let (Some(title_key), Some(public_id)) =
                (filter.after_title_key, filter.after_public_id)
            {
                binds.push(DefinitionBind::Text(title_key.to_owned()));
                let title_placeholder = binds.len();
                binds.push(DefinitionBind::Uuid(public_id));
                let id_placeholder = binds.len();
                sql.push_str(&format!(
                    " AND (p.title_key, p.public_id) > (${title_placeholder}, ${id_placeholder})"
                ));
            }
            sql.push_str(" ORDER BY p.title_key ASC, p.public_id ASC");
        }
        DefinitionSort::UpdatedDesc => {
            if let (Some(updated_ms), Some(public_id)) =
                (filter.after_updated_ms, filter.after_public_id)
            {
                binds.push(DefinitionBind::Int(updated_ms));
                let updated_placeholder = binds.len();
                binds.push(DefinitionBind::Uuid(public_id));
                let id_placeholder = binds.len();
                sql.push_str(&format!(
                    " AND (((EXTRACT(EPOCH FROM p.updated_at) * 1000)::bigint, p.public_id) \
                       < (${updated_placeholder}, ${id_placeholder}))"
                ));
            }
            sql.push_str(
                " ORDER BY (EXTRACT(EPOCH FROM p.updated_at) * 1000)::bigint DESC, \
                  p.public_id DESC",
            );
        }
    }
    binds.push(DefinitionBind::Int(i64::from(filter.limit) + 1));
    sql.push_str(&format!(" LIMIT ${}", binds.len()));
    let mut query = sqlx::query_as::<_, RawSummaryRow>(sqlx::AssertSqlSafe(sql));
    for bind in binds {
        query = match bind {
            DefinitionBind::Uuid(value) => query.bind(value),
            DefinitionBind::Text(value) => query.bind(value),
            DefinitionBind::Bool(value) => query.bind(value),
            DefinitionBind::Int(value) => query.bind(value),
        };
    }
    let rows = query.fetch_all(pool).await?;
    let has_more = rows.len() > filter.limit as usize;
    let items = rows
        .into_iter()
        .take(filter.limit as usize)
        .map(|row| summary_from(row, account))
        .collect();
    Ok(DefinitionPage { items, has_more })
}

enum DefinitionBind {
    Uuid(Uuid),
    Text(String),
    Bool(bool),
    Int(i64),
}

/// Fetch definition metadata regardless of lifecycle state.
///
/// Visibility and management authority are decided by the caller.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn fetch_definition(
    pool: &PgPool,
    account: Uuid,
    playlist: PublicId<kind::Playlist>,
) -> Result<Option<PlaylistSummary>, StoreError> {
    let rows: Vec<RawSummaryRow> = sqlx::query_as::<_, RawSummaryRow>(sqlx::AssertSqlSafe(
        format!("{SUMMARY_SELECT} WHERE p.public_id = $1 AND p.retired_at IS NULL"),
    ))
    .bind(playlist.as_uuid())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| summary_from(row, account))
        .next())
}

/// Invalidate every live saved evaluation of a definition.
///
/// Runs in the caller's transaction so the definition write and the invalidation
/// commit together.
pub async fn invalidate_definition_evaluations(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    playlist_id: i64,
    reason: &str,
) -> Result<u64, StoreError> {
    let result = sqlx::query(
        "UPDATE playlist_evaluation SET invalidated_reason = $2 \
         WHERE playlist_id = $1 AND invalidated_reason IS NULL \
           AND state IN ('building', 'ready')",
    )
    .bind(playlist_id)
    .bind(reason)
    .execute(&mut **tx)
    .await?;
    Ok(result.rows_affected())
}

async fn definition_row(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    playlist: PublicId<kind::Playlist>,
) -> Result<Option<(i64, Uuid, String, String, i64, bool, String, Option<String>)>, StoreError> {
    sqlx::query_as(
        "SELECT p.id, a.public_id, p.kind, p.management_scope, p.revision, p.is_active, \
                p.visibility, p.result_order \
         FROM playlist p JOIN account a ON a.id = p.account_id \
         WHERE p.public_id = $1 AND p.retired_at IS NULL FOR UPDATE OF p",
    )
    .bind(playlist.as_uuid())
    .fetch_optional(&mut **tx)
    .await
    .map_err(StoreError::from)
}

/// Set the explicit active state of a dynamic definition.
///
/// `catalog_allowed` is the caller's live catalog capability; the store still
/// requires ownership for a personal definition.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`], [`StoreError::NotFound`] for a
/// resource the actor may not mutate, or [`StoreError::InvalidInput`].
pub async fn set_active(
    pool: &PgPool,
    account: Uuid,
    now: Timestamp,
    playlist: PublicId<kind::Playlist>,
    revision: i64,
    is_active: bool,
    catalog_allowed: bool,
) -> Result<i64, StoreError> {
    let mut tx = pool.begin().await?;
    let Some((id, owner, kind, scope, current, current_active, _, _)) =
        definition_row(&mut tx, playlist).await?
    else {
        return Err(StoreError::NotFound);
    };
    if kind != "dynamic" {
        return Err(StoreError::InvalidInput(
            "only a dynamic playlist has an active state".to_owned(),
        ));
    }
    if owner != account && !(scope == "catalog" && catalog_allowed) {
        return Err(StoreError::NotFound);
    }
    if current != revision {
        return Err(revision_conflict("playlist"));
    }
    if current_active == is_active {
        tx.rollback().await?;
        return Ok(current);
    }
    sqlx::query(
        "UPDATE playlist SET is_active = $2, revision = revision + 1, \
                updated_at = to_timestamp($3::bigint / 1000.0) \
         WHERE id = $1 AND revision = $4 AND retired_at IS NULL",
    )
    .bind(id)
    .bind(is_active)
    .bind(millis(now))
    .bind(revision)
    .execute(&mut *tx)
    .await?;
    invalidate_definition_evaluations(&mut tx, id, "evaluation_definition_changed").await?;
    if scope == "catalog" {
        audit_definition_mutation(
            &mut tx,
            account,
            "dynamic_playlist.set_active",
            playlist,
            revision,
            revision + 1,
            &["isActive"],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(revision + 1)
}

/// Retire a dynamic definition under a revision guard.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`], [`StoreError::NotFound`] or
/// [`StoreError::InvalidInput`].
pub async fn retire_definition(
    pool: &PgPool,
    account: Uuid,
    now: Timestamp,
    playlist: PublicId<kind::Playlist>,
    revision: i64,
    catalog_allowed: bool,
) -> Result<(), StoreError> {
    let mut tx = pool.begin().await?;
    let Some((id, owner, kind, scope, current, _, _, _)) =
        definition_row(&mut tx, playlist).await?
    else {
        return Err(StoreError::NotFound);
    };
    if kind != "dynamic" {
        return Err(StoreError::InvalidInput(
            "the definition retirement route requires a dynamic playlist".to_owned(),
        ));
    }
    if owner != account && !(scope == "catalog" && catalog_allowed) {
        return Err(StoreError::NotFound);
    }
    if current != revision {
        return Err(revision_conflict("playlist"));
    }
    sqlx::query(
        "UPDATE playlist SET retired_at = to_timestamp($2::bigint / 1000.0), \
                revision = revision + 1, updated_at = to_timestamp($2::bigint / 1000.0) \
         WHERE id = $1 AND revision = $3 AND retired_at IS NULL",
    )
    .bind(id)
    .bind(millis(now))
    .bind(revision)
    .execute(&mut *tx)
    .await?;
    invalidate_definition_evaluations(&mut tx, id, "evaluation_definition_changed").await?;
    if scope == "catalog" {
        audit_definition_mutation(
            &mut tx,
            account,
            "dynamic_playlist.retire",
            playlist,
            revision,
            revision + 1,
            &["retired"],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Full replacement of a catalog definition's editable fields.
///
/// `is_active` is changed through [`set_active`]; this operation keeps it.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`], [`StoreError::NotFound`] or
/// [`StoreError::InvalidInput`].
#[allow(clippy::too_many_arguments)] // explicit editable definition contract
pub async fn update_catalog_definition(
    pool: &PgPool,
    account: Uuid,
    now: Timestamp,
    playlist: PublicId<kind::Playlist>,
    revision: i64,
    title: &str,
    description: Option<&str>,
    visibility: Visibility,
    mql_query: &str,
    result_policy: ResultPolicy,
) -> Result<PlaylistSummary, StoreError> {
    validate_title(title)?;
    if description.is_some_and(|value| value.chars().count() > 2_000) {
        return Err(StoreError::InvalidInput(
            "description must be at most 2000 characters".to_owned(),
        ));
    }
    if mql_query.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "a dynamic playlist requires an MQL query".to_owned(),
        ));
    }
    let mut tx = pool.begin().await?;
    let Some((id, _, kind, scope, current, _, _, _)) = definition_row(&mut tx, playlist).await?
    else {
        return Err(StoreError::NotFound);
    };
    if kind != "dynamic" || scope != "catalog" {
        return Err(StoreError::NotFound);
    }
    if current != revision {
        return Err(revision_conflict("playlist"));
    }
    sqlx::query(
        "UPDATE playlist SET title = $2, title_key = $3, description = $4, \
                visibility = $5, mql_query = $6, mql_version = 'mql/1', \
                result_order = $7, result_max_tracks = $8, revision = revision + 1, \
                updated_at = to_timestamp($9::bigint / 1000.0) \
         WHERE id = $1 AND revision = $10 AND retired_at IS NULL",
    )
    .bind(id)
    .bind(title.trim())
    .bind(title_key(title))
    .bind(description)
    .bind(visibility.as_str())
    .bind(mql_query)
    .bind(result_policy.order.as_str())
    .bind(result_policy.max_tracks)
    .bind(millis(now))
    .bind(revision)
    .execute(&mut *tx)
    .await?;
    invalidate_definition_evaluations(&mut tx, id, "evaluation_definition_changed").await?;
    audit_definition_mutation(
        &mut tx,
        account,
        "dynamic_playlist.update",
        playlist,
        revision,
        revision + 1,
        &[
            "title",
            "description",
            "visibility",
            "mqlQuery",
            "resultPolicy",
        ],
    )
    .await?;
    tx.commit().await?;
    fetch_definition(pool, account, playlist)
        .await?
        .ok_or(StoreError::NotFound)
}

/// Append one operations-audit row inside the caller's transaction.
///
/// The detail is a bounded set of changed field names; it never contains query
/// text, imported documents, ratings or result Track ids.
pub async fn audit_definition_mutation(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    account: Uuid,
    action: &str,
    playlist: PublicId<kind::Playlist>,
    before_revision: i64,
    after_revision: i64,
    changed_fields: &[&str],
) -> Result<(), StoreError> {
    let detail = format!(
        "beforeRevision={before_revision} afterRevision={after_revision} changed={}",
        changed_fields.join(",")
    );
    sqlx::query(
        "INSERT INTO operations_audit (actor, action, target, detail) \
         VALUES ((SELECT public_id::text FROM account WHERE public_id = $1::uuid), $2, $3, $4)",
    )
    .bind(account)
    .bind(action)
    .bind(playlist.to_hyphenated())
    .bind(detail)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Audit a successful catalog definition creation.
///
/// # Errors
/// Returns [`StoreError`] when the audit row cannot be written.
pub async fn audit_definition_create(
    pool: &PgPool,
    account: Uuid,
    playlist: PublicId<kind::Playlist>,
    revision: i64,
    changed_fields: &[&str],
) -> Result<(), StoreError> {
    let detail = format!(
        "beforeRevision=0 afterRevision={revision} changed={}",
        changed_fields.join(",")
    );
    sqlx::query(
        "INSERT INTO operations_audit (actor, action, target, detail) \
         VALUES ((SELECT public_id::text FROM account WHERE public_id = $1::uuid), \
                 'dynamic_playlist.create', $2, $3)",
    )
    .bind(account)
    .bind(playlist.to_hyphenated())
    .bind(detail)
    .execute(pool)
    .await?;
    Ok(())
}

/// Resolve a playlist public id to its internal key, including retired rows.
///
/// # Errors
/// Returns [`StoreError::Database`] for database failure.
pub async fn internal_id(
    pool: &sqlx::PgPool,
    playlist: PublicId<kind::Playlist>,
) -> Result<Option<i64>, StoreError> {
    let row: Option<(i64,)> = sqlx::query_as("SELECT id FROM playlist WHERE public_id = $1")
        .bind(playlist.as_uuid())
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|(id,)| id))
}

/// Fetch a definition summary by internal playlist key.
///
/// # Errors
/// Returns [`StoreError::Database`] for database failure.
pub async fn fetch_definition_by_key(
    pool: &PgPool,
    account: Uuid,
    playlist_id: i64,
) -> Result<Option<PlaylistSummary>, StoreError> {
    let rows: Vec<RawSummaryRow> = sqlx::query_as::<_, RawSummaryRow>(sqlx::AssertSqlSafe(
        format!("{SUMMARY_SELECT} WHERE p.id = $1"),
    ))
    .bind(playlist_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| summary_from(row, account))
        .next())
}
