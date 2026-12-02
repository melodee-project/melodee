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

type RawSummary = (
    Uuid,
    Uuid,
    String,
    Option<String>,
    String,
    String,
    Option<String>,
    Option<Uuid>,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
    i64,
    i64,
    Option<Uuid>,
    Option<i64>,
);

fn summary_from(row: RawSummary, account: Uuid) -> PlaylistSummary {
    let (
        public_id,
        owner,
        title,
        description,
        kind,
        visibility,
        mql_query,
        concert_artist,
        concert_date,
        venue,
        city,
        revision,
        entry_count,
        updated_at_ms,
        artwork_id,
        artwork_revision,
    ) = row;
    PlaylistSummary {
        public_id: PublicId::from_uuid(public_id),
        owner: PublicId::from_uuid(owner),
        title,
        description,
        kind: PlaylistKind::parse(&kind).unwrap_or(PlaylistKind::Static),
        visibility: Visibility::parse(&visibility).unwrap_or(Visibility::Private),
        mql_query,
        concert: ConcertInfo {
            artist_id: concert_artist.map(PublicId::from_uuid),
            date: concert_date,
            venue,
            city,
        },
        revision,
        entry_count,
        updated_at_ms,
        owned: owner == account,
        artwork: match (artwork_id, artwork_revision) {
            (Some(id), Some(revision)) => Some((PublicId::from_uuid(id), revision)),
            _ => None,
        },
    }
}

const SUMMARY_SELECT: &str = "SELECT p.public_id, a.public_id, p.title, p.description, \
     p.kind, p.visibility, p.mql_query, ca.public_id, \
     to_char(p.concert_date, 'YYYY-MM-DD'), p.concert_venue, p.concert_city, \
     p.revision, (SELECT count(*) FROM playlist_entry e WHERE e.playlist_id = p.id)::bigint, \
     (EXTRACT(EPOCH FROM p.updated_at) * 1000)::bigint, art.public_id, art.revision::bigint \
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
    let public_id = PublicId::<kind::Playlist>::generate();
    let mut tx = pool.begin().await?;
    ensure_artist(&mut tx, input.concert.artist_id).await?;
    sqlx::query(
        "INSERT INTO playlist \
         (public_id, account_id, title, title_key, description, kind, visibility, \
          mql_query, mql_version, concert_artist_id, concert_date, concert_venue, \
          concert_city, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, \
                 (SELECT id FROM artist WHERE public_id = $10), $11::text::date, $12, $13, \
                 to_timestamp($14::bigint / 1000.0), to_timestamp($14::bigint / 1000.0))",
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
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let summary = fetch_summary(pool, account, public_id)
        .await?
        .ok_or(StoreError::NotFound)?;
    Ok(summary)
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
    let rows: Vec<RawSummary> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SUMMARY_SELECT} WHERE p.public_id = $1 AND p.retired_at IS NULL \
           AND (p.account_id = (SELECT id FROM account WHERE public_id = $2) \
                OR p.visibility = 'public')"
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
    let rows: Vec<RawSummary> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SUMMARY_SELECT} WHERE p.retired_at IS NULL \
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
         WHERE p.public_id = $1 AND a.public_id = $2 AND p.retired_at IS NULL",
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
