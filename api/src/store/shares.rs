//! Public share storage (S5-03/D3).
//!
//! Ownership is checked at creation. The recipient token is stored only as a
//! SHA-256 digest, and every access re-checks revocation, expiry and the use
//! budget. A share exposes only its explicit scope.

use base64::Engine as _;
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;

/// Maximum active shares per account.
pub const MAX_ACTIVE_SHARES: i64 = 200;
/// Default share lifetime.
pub const DEFAULT_TTL_MS: u64 = 30 * 24 * 60 * 60 * 1_000;
/// Maximum share lifetime.
pub const MAX_TTL_MS: u64 = 365 * 24 * 60 * 60 * 1_000;
/// Bounded playback-authorization window started by a metadata open.
pub const PLAYBACK_AUTHORIZATION_TTL_MS: u64 = 60 * 60 * 1_000;

/// Share target kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareKind {
    /// One playlist's stored entries.
    Playlist,
    /// One Release's memberships.
    Release,
    /// One Track.
    Track,
}

impl ShareKind {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Playlist => "playlist",
            Self::Release => "release",
            Self::Track => "track",
        }
    }

    /// Parse a stored kind.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "playlist" => Some(Self::Playlist),
            "release" => Some(Self::Release),
            "track" => Some(Self::Track),
            _ => None,
        }
    }
}

/// A created share; the token is returned exactly once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedShare {
    /// Public id.
    pub public_id: PublicId<kind::Operation>,
    /// Recipient token (never stored in cleartext).
    pub token: String,
    /// Expiry epoch milliseconds.
    pub expires_at_ms: u64,
    /// Optional use budget.
    pub max_uses: Option<i32>,
}

/// Share inventory row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareSummary {
    /// Public id.
    pub public_id: PublicId<kind::Operation>,
    /// Target kind.
    pub kind: ShareKind,
    /// Target public id.
    pub target: String,
    /// Expiry epoch milliseconds.
    pub expires_at_ms: i64,
    /// Max uses.
    pub max_uses: Option<i32>,
    /// Uses.
    pub use_count: i32,
    /// Revoked.
    pub revoked: bool,
    /// Created epoch milliseconds.
    pub created_at_ms: i64,
    /// Last used epoch milliseconds.
    pub last_used_ms: Option<i64>,
    /// Target display title.
    pub title: Option<String>,
}

/// Resolved recipient share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedShare {
    /// Public id.
    pub public_id: PublicId<kind::Operation>,
    /// Target kind.
    pub kind: ShareKind,
    /// Target public id.
    pub target: Uuid,
}

/// A recipient metadata open and its bounded playback authorization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataOpen {
    /// Resolved share scope.
    pub share: ResolvedShare,
    /// End of the playback window in epoch milliseconds.
    pub playback_expires_at_ms: i64,
}

/// One entry of the shared scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareItem {
    /// Track public id.
    pub track: PublicId<kind::Track>,
    /// Title.
    pub title: String,
    /// Duration milliseconds.
    pub duration_ms: Option<i64>,
    /// Playlist position or Release track position.
    pub position: Option<i32>,
    /// Release disc number (Release shares only).
    pub disc_number: Option<i32>,
    /// Section label (playlist shares).
    pub section: Option<String>,
    /// Note (playlist shares).
    pub note: Option<String>,
    /// Whether the preferred asset is playable now.
    pub playable: bool,
}

/// Stable keyset cursor for one shared-scope page.
///
/// The cursor carries the complete sort tuple, not just the display position:
/// a Release is ordered by `(disc_number, position, membership_id)` and a
/// playlist by `(position, entry_id)`. The encoded form is opaque to clients.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageCursor {
    /// Scope kind the cursor belongs to.
    pub kind: ShareKind,
    /// Disc number for Release pages (1 for playlists).
    pub disc: i32,
    /// Position within the disc or playlist.
    pub position: i32,
    /// Stable row identity used as the tie-breaker.
    pub row_id: i64,
}

impl PageCursor {
    /// Encode the cursor as URL-safe, unpadded base64 of its components.
    #[must_use]
    pub fn encode(&self) -> String {
        let payload = format!(
            "{}\n{}\n{}\n{}",
            self.kind.as_str(),
            self.disc,
            self.position,
            self.row_id
        );
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload.as_bytes())
    }

    /// Decode a cursor without assuming its share kind.
    ///
    /// The caller validates [`PageCursor::kind`] after resolving the share so a
    /// malformed cursor can be rejected before a metadata use is charged.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        if value.is_empty() || value.len() > 200 {
            return None;
        }
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(value)
            .ok()?;
        let text = String::from_utf8(bytes).ok()?;
        let mut parts = text.split('\n');
        let kind = ShareKind::parse(parts.next()?)?;
        let disc = parts.next()?.parse::<i32>().ok()?;
        let position = parts.next()?.parse::<i32>().ok()?;
        let row_id = parts.next()?.parse::<i64>().ok()?;
        if parts.next().is_some() || disc < 0 || position < 0 || row_id <= 0 {
            return None;
        }
        Some(Self {
            kind,
            disc,
            position,
            row_id,
        })
    }

    /// Decode and validate a cursor for the expected share kind.
    #[must_use]
    pub fn decode(value: &str, kind: ShareKind) -> Option<Self> {
        let cursor = Self::parse(value)?;
        (cursor.kind == kind).then_some(cursor)
    }
}

/// One bounded page of shared-scope entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareItemsPage {
    /// Entries in stable order.
    pub items: Vec<ShareItem>,
    /// Cursor for the next page, only when another row exists.
    pub next_cursor: Option<String>,
}

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
}

fn digest(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in hasher.finalize() {
        use core::fmt::Write;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

async fn account_key(pool: &PgPool, account: Uuid) -> Result<i64, StoreError> {
    let row: Option<(i64,)> = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
        .bind(account)
        .fetch_optional(pool)
        .await?;
    row.map(|(id,)| id).ok_or(StoreError::NotFound)
}

/// Create an explicit share of an owned or public-scope target.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for a dynamic playlist, unknown target or
/// exceeded active-share budget, and [`StoreError`] for database failure.
pub async fn create(
    pool: &PgPool,
    account: Uuid,
    kind: ShareKind,
    target: Uuid,
    ttl_ms: Option<u64>,
    max_uses: Option<i32>,
    now: Timestamp,
) -> Result<CreatedShare, StoreError> {
    let ttl = ttl_ms.unwrap_or(DEFAULT_TTL_MS);
    if ttl == 0 || ttl > MAX_TTL_MS {
        return Err(StoreError::InvalidInput(format!(
            "share lifetime must be 1..={MAX_TTL_MS} ms"
        )));
    }
    if max_uses.is_some_and(|uses| uses < 1) {
        return Err(StoreError::InvalidInput(
            "maxUses must be at least 1".to_owned(),
        ));
    }
    let account_key = account_key(pool, account).await?;
    if kind == ShareKind::Playlist {
        let row: Option<(String, i64, String)> = sqlx::query_as(
            "SELECT p.kind, a.id, p.title FROM playlist p JOIN account a ON a.id = p.account_id \
             WHERE p.public_id = $1 AND p.retired_at IS NULL",
        )
        .bind(target)
        .fetch_optional(pool)
        .await?;
        let Some((playlist_kind, owner, title)) = row else {
            return Err(StoreError::NotFound);
        };
        if owner != account_key {
            return Err(StoreError::NotFound);
        }
        if playlist_kind == "dynamic" {
            return Err(StoreError::InvalidInput(
                "a dynamic playlist cannot be shared: its contents depend on private listener state"
                    .to_owned(),
            ));
        }
        let _ = title;
    } else if kind == ShareKind::Release {
        let exists: Option<(i32,)> =
            sqlx::query_as("SELECT 1 FROM release WHERE public_id = $1 AND retired_at IS NULL")
                .bind(target)
                .fetch_optional(pool)
                .await?;
        if exists.is_none() {
            return Err(StoreError::NotFound);
        }
    } else {
        let exists: Option<(i32,)> =
            sqlx::query_as("SELECT 1 FROM track WHERE public_id = $1 AND retired_at IS NULL")
                .bind(target)
                .fetch_optional(pool)
                .await?;
        if exists.is_none() {
            return Err(StoreError::NotFound);
        }
    }
    let active: (i64,) = sqlx::query_as(
        "SELECT count(*)::bigint FROM public_share WHERE account_id = $1 \
         AND revoked_at IS NULL AND expires_at > to_timestamp($2::bigint / 1000.0)",
    )
    .bind(account_key)
    .bind(millis(now))
    .fetch_one(pool)
    .await?;
    if active.0 >= MAX_ACTIVE_SHARES {
        return Err(StoreError::InvalidInput(format!(
            "at most {MAX_ACTIVE_SHARES} active shares are allowed per account"
        )));
    }
    let token = crate::auth::SessionToken::generate()
        .map_err(|error| StoreError::InvalidInput(error.to_string()))?
        .expose()
        .to_owned();
    let public_id = PublicId::<kind::Operation>::generate();
    let expires_at = millis(now) + i64::try_from(ttl).unwrap_or(i64::MAX);
    sqlx::query(
        "INSERT INTO public_share \
         (public_id, account_id, target_kind, target_public_id, token_digest, expires_at, \
          max_uses, created_at) \
         VALUES ($1, $2, $3, $4, $5, to_timestamp($6::bigint / 1000.0), $7, \
                 to_timestamp($8::bigint / 1000.0))",
    )
    .bind(public_id.as_uuid())
    .bind(account_key)
    .bind(kind.as_str())
    .bind(target)
    .bind(digest(&token))
    .bind(expires_at)
    .bind(max_uses)
    .bind(millis(now))
    .execute(pool)
    .await?;
    Ok(CreatedShare {
        public_id,
        token,
        expires_at_ms: u64::try_from(expires_at).unwrap_or(0),
        max_uses,
    })
}

type RawShare = (
    Uuid,
    String,
    Uuid,
    i64,
    Option<i32>,
    i32,
    bool,
    i64,
    Option<i64>,
    Option<String>,
);

fn summary_from(row: RawShare) -> ShareSummary {
    let (
        public_id,
        target_kind,
        target,
        expires_at_ms,
        max_uses,
        use_count,
        revoked,
        created_at_ms,
        last_used_ms,
        title,
    ) = row;
    ShareSummary {
        public_id: PublicId::from_uuid(public_id),
        kind: ShareKind::parse(&target_kind).unwrap_or(ShareKind::Track),
        target: target.to_string(),
        expires_at_ms,
        max_uses,
        use_count,
        revoked,
        created_at_ms,
        last_used_ms,
        title,
    }
}

const SHARE_SELECT: &str = "SELECT s.public_id, s.target_kind, s.target_public_id, \
     (EXTRACT(EPOCH FROM s.expires_at) * 1000)::bigint, s.max_uses, s.use_count, \
     s.revoked_at IS NOT NULL, (EXTRACT(EPOCH FROM s.created_at) * 1000)::bigint, \
     (EXTRACT(EPOCH FROM s.last_used_at) * 1000)::bigint, \
     CASE s.target_kind \
        WHEN 'playlist' THEN (SELECT p.title FROM playlist p WHERE p.public_id = s.target_public_id) \
        WHEN 'release' THEN (SELECT r.title FROM release r WHERE r.public_id = s.target_public_id) \
        ELSE (SELECT t.title FROM track t WHERE t.public_id = s.target_public_id) \
     END \
     FROM public_share s";

/// List an account's shares.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list(
    pool: &PgPool,
    account: Uuid,
    limit: u32,
) -> Result<Vec<ShareSummary>, StoreError> {
    let rows: Vec<RawShare> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SHARE_SELECT} WHERE s.account_id = \
            (SELECT id FROM account WHERE public_id = $1) ORDER BY s.id DESC LIMIT $2"
    )))
    .bind(account)
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(summary_from).collect())
}

/// Revoke an owned share.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unowned/unknown share and
/// [`StoreError`] for database failure.
pub async fn revoke(
    pool: &PgPool,
    account: Uuid,
    share: PublicId<kind::Operation>,
    now: Timestamp,
) -> Result<(), StoreError> {
    let updated = sqlx::query(
        "UPDATE public_share s SET revoked_at = to_timestamp($3::bigint / 1000.0) \
         FROM account a WHERE a.id = s.account_id AND a.public_id = $1 AND s.public_id = $2 \
           AND s.revoked_at IS NULL",
    )
    .bind(account)
    .bind(share.as_uuid())
    .bind(millis(now))
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(StoreError::NotFound);
    }
    Ok(())
}

/// Resolve a recipient token, charge one metadata use and start/renew the
/// bounded playback authorization window.
///
/// The update is one atomic statement: concurrent opens cannot exceed
/// `max_uses`, and the playback window is only started when absent or expired.
/// Streaming then relies on that window rather than the metadata counter, so a
/// one-use link can still play while the authorization remains valid.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn resolve(
    pool: &PgPool,
    token: &str,
    now: Timestamp,
) -> Result<Option<MetadataOpen>, StoreError> {
    if token.len() != 64 {
        return Ok(None);
    }
    let Ok(token) = crate::auth::SessionToken::parse(token) else {
        return Ok(None);
    };
    let ttl = i64::try_from(PLAYBACK_AUTHORIZATION_TTL_MS).unwrap_or(i64::MAX);
    let row: Option<(Uuid, String, Uuid, i64, i64, i64)> = sqlx::query_as(
        "UPDATE public_share SET use_count = use_count + 1, \
                last_used_at = to_timestamp($2::bigint / 1000.0), \
                playback_authorized_at = CASE \
                    WHEN playback_authorized_at IS NULL \
                      OR playback_authorized_at + ($3::bigint * interval '1 millisecond') \
                         <= to_timestamp($2::bigint / 1000.0) \
                    THEN to_timestamp($2::bigint / 1000.0) \
                    ELSE playback_authorized_at END \
         WHERE token_digest = $1 AND revoked_at IS NULL \
           AND expires_at > to_timestamp($2::bigint / 1000.0) \
           AND (max_uses IS NULL OR use_count < max_uses) \
         RETURNING public_id, target_kind, target_public_id, id, \
           (EXTRACT(EPOCH FROM expires_at) * 1000)::bigint, \
           (EXTRACT(EPOCH FROM playback_authorized_at) * 1000)::bigint",
    )
    .bind(digest(token.expose()))
    .bind(millis(now))
    .bind(ttl)
    .fetch_optional(pool)
    .await?;
    let Some((public_id, target_kind, target, share_key, expires_at_ms, authorized_ms)) = row
    else {
        return Ok(None);
    };
    sqlx::query("INSERT INTO public_share_access (share_id, kind) VALUES ($1, 'metadata')")
        .bind(share_key)
        .execute(pool)
        .await?;
    let playback_expires_at_ms = authorized_ms.saturating_add(ttl).min(expires_at_ms);
    Ok(Some(MetadataOpen {
        share: ResolvedShare {
            public_id: PublicId::from_uuid(public_id),
            kind: ShareKind::parse(&target_kind).unwrap_or(ShareKind::Track),
            target,
        },
        playback_expires_at_ms,
    }))
}

/// Resolve a token for streaming without charging a metadata use.
///
/// Playback is authorized by a metadata open's bounded window, checked against
/// the share's expiry and revocation on every request. It deliberately does not
/// consult the metadata-use counter: a one-use link must still play during its
/// window, and an exhausted share must not gain new authorization without a new
/// open.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn resolve_for_stream(
    pool: &PgPool,
    token: &str,
    now: Timestamp,
) -> Result<Option<ResolvedShare>, StoreError> {
    if token.len() != 64 {
        return Ok(None);
    }
    let Ok(token) = crate::auth::SessionToken::parse(token) else {
        return Ok(None);
    };
    let ttl = i64::try_from(PLAYBACK_AUTHORIZATION_TTL_MS).unwrap_or(i64::MAX);
    let row: Option<(Uuid, String, Uuid)> = sqlx::query_as(
        "SELECT public_id, target_kind, target_public_id FROM public_share \
         WHERE token_digest = $1 AND revoked_at IS NULL \
           AND expires_at > to_timestamp($2::bigint / 1000.0) \
           AND playback_authorized_at IS NOT NULL \
           AND playback_authorized_at + ($3::bigint * interval '1 millisecond') \
               > to_timestamp($2::bigint / 1000.0)",
    )
    .bind(digest(token.expose()))
    .bind(millis(now))
    .bind(ttl)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(public_id, target_kind, target)| ResolvedShare {
        public_id: PublicId::from_uuid(public_id),
        kind: ShareKind::parse(&target_kind).unwrap_or(ShareKind::Track),
        target,
    }))
}

/// Follow canonical Track redirects so a merged identity still resolves.
async fn canonical_track(pool: &PgPool, public: Uuid) -> Result<Option<Uuid>, StoreError> {
    let mut current = public;
    for _ in 0..8 {
        let row: Option<(Option<Uuid>,)> = sqlx::query_as(
            "SELECT t.public_id FROM track t WHERE t.public_id = $1 AND t.retired_at IS NULL",
        )
        .bind(current)
        .fetch_optional(pool)
        .await?;
        if let Some((canonical,)) = row {
            return Ok(canonical);
        }
        let redirect: Option<(Option<Uuid>,)> = sqlx::query_as(
            "SELECT to_t.public_id FROM track_redirect tr \
             JOIN track from_t ON from_t.id = tr.from_track_id \
             JOIN track to_t ON to_t.id = tr.to_track_id \
             WHERE from_t.public_id = $1 AND to_t.retired_at IS NULL",
        )
        .bind(current)
        .fetch_optional(pool)
        .await?;
        let Some((next,)) = redirect else {
            return Ok(None);
        };
        let Some(next) = next else {
            return Ok(None);
        };
        current = next;
    }
    Ok(None)
}

/// Whether a Track belongs to the shared scope (following canonical redirects).
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn contains_track(
    pool: &PgPool,
    share: &ResolvedShare,
    track: Uuid,
) -> Result<bool, StoreError> {
    let Some(track) = canonical_track(pool, track).await? else {
        return Ok(false);
    };
    let found: Option<(i32,)> = match share.kind {
        ShareKind::Playlist => {
            sqlx::query_as(
                "SELECT 1 FROM playlist_entry e JOIN playlist p ON p.id = e.playlist_id \
                 JOIN track t ON t.id = e.track_id \
                 WHERE p.public_id = $1 AND t.public_id = $2",
            )
            .bind(share.target)
            .bind(track)
            .fetch_optional(pool)
            .await?
        }
        ShareKind::Release => {
            sqlx::query_as(
                "SELECT 1 FROM release_membership m JOIN release r ON r.id = m.release_id \
                 JOIN track t ON t.id = m.track_id \
                 WHERE r.public_id = $1 AND t.public_id = $2",
            )
            .bind(share.target)
            .bind(track)
            .fetch_optional(pool)
            .await?
        }
        ShareKind::Track => {
            sqlx::query_as("SELECT 1 FROM track WHERE public_id = $1 AND public_id = $2")
                .bind(share.target)
                .bind(track)
                .fetch_optional(pool)
                .await?
        }
    };
    Ok(found.is_some())
}

type RawItem = (
    Uuid,
    String,
    Option<i64>,
    Option<i32>,
    Option<i32>,
    Option<String>,
    Option<String>,
    bool,
    i64,
);

const ITEM_AVAILABILITY: &str = "(t.preferred_asset_id IS NOT NULL \
     AND EXISTS (SELECT 1 FROM asset_location l WHERE l.asset_id = t.preferred_asset_id \
                 AND l.state IN ('published', 'verified')) \
     AND EXISTS (SELECT 1 FROM media_asset m WHERE m.id = t.preferred_asset_id \
                 AND m.lifecycle_state = 'available'))";

/// Bounded entries of the shared scope with a stable composite cursor.
///
/// Retrieves `limit + 1` rows so the caller can distinguish an exact-boundary
/// last page from a page that has a successor without a second query.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] when a cursor does not belong to this
/// share kind or names an unknown scope, and [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)] // three explicit scope queries and one cursor path
pub async fn items(
    pool: &PgPool,
    share: &ResolvedShare,
    after: Option<&PageCursor>,
    limit: u32,
) -> Result<ShareItemsPage, StoreError> {
    if after.is_some_and(|cursor| cursor.kind != share.kind) {
        return Err(StoreError::InvalidInput(
            "share cursor does not match the shared scope".to_owned(),
        ));
    }
    let fetch = i64::from(limit).saturating_add(1);
    let rows: Vec<RawItem> = match share.kind {
        ShareKind::Playlist => {
            let request = sqlx::query_as::<_, RawItem>(sqlx::AssertSqlSafe(format!(
                "SELECT t.public_id, t.title, m.duration_ms, e.position, NULL::integer, \
                        e.section, e.note, {ITEM_AVAILABILITY}, e.id \
                 FROM playlist_entry e \
                 JOIN playlist p ON p.id = e.playlist_id \
                 JOIN track t ON t.id = e.track_id \
                 LEFT JOIN media_asset m ON m.id = t.preferred_asset_id \
                 WHERE p.public_id = $1 AND p.retired_at IS NULL \
                   AND ($2::integer IS NULL OR e.position > $2 \
                        OR (e.position = $2 AND e.id > $3)) \
                 ORDER BY e.position, e.id LIMIT $4"
            )))
            .bind(share.target)
            .bind(after.map(|cursor| cursor.position))
            .bind(after.map_or(0, |cursor| cursor.row_id))
            .bind(fetch);
            request.fetch_all(pool).await?
        }
        ShareKind::Release => {
            let request = sqlx::query_as::<_, RawItem>(sqlx::AssertSqlSafe(format!(
                "SELECT t.public_id, t.title, m.duration_ms, mbr.position::integer, \
                        mbr.disc_number::integer, NULL, NULL, {ITEM_AVAILABILITY}, mbr.id \
                 FROM release_membership mbr \
                 JOIN release r ON r.id = mbr.release_id \
                 JOIN track t ON t.id = mbr.track_id \
                 LEFT JOIN media_asset m ON m.id = t.preferred_asset_id \
                 WHERE r.public_id = $1 AND r.retired_at IS NULL \
                   AND ($2::integer IS NULL OR (mbr.disc_number, mbr.position, mbr.id) \
                        > ($2, $3, $4)) \
                 ORDER BY mbr.disc_number, mbr.position, mbr.id LIMIT $5"
            )))
            .bind(share.target)
            .bind(after.map(|cursor| cursor.disc))
            .bind(after.map(|cursor| cursor.position))
            .bind(after.map_or(0, |cursor| cursor.row_id))
            .bind(fetch);
            request.fetch_all(pool).await?
        }
        ShareKind::Track => {
            sqlx::query_as::<_, RawItem>(sqlx::AssertSqlSafe(format!(
                "SELECT t.public_id, t.title, m.duration_ms, NULL::integer, NULL::integer, \
                        NULL, NULL, {ITEM_AVAILABILITY}, 0::bigint \
                 FROM track t LEFT JOIN media_asset m ON m.id = t.preferred_asset_id \
                 WHERE t.public_id = $1 AND t.retired_at IS NULL LIMIT 1"
            )))
            .bind(share.target)
            .fetch_all(pool)
            .await?
        }
    };
    let mut rows = rows;
    let has_more = rows.len() > usize::try_from(limit).unwrap_or(usize::MAX);
    if has_more {
        rows.truncate(usize::try_from(limit).unwrap_or(0));
    }
    let next_cursor = if has_more {
        rows.last().map(|row| PageCursor {
            kind: share.kind,
            disc: row.4.unwrap_or(1),
            position: row.3.unwrap_or(0),
            row_id: row.8,
        })
    } else {
        None
    };
    let items = rows
        .into_iter()
        .map(
            |(
                track,
                title,
                duration_ms,
                position,
                disc_number,
                section,
                note,
                playable,
                _row_id,
            )| {
                ShareItem {
                    track: PublicId::from_uuid(track),
                    title,
                    duration_ms,
                    position,
                    disc_number,
                    section,
                    note,
                    playable,
                }
            },
        )
        .collect();
    Ok(ShareItemsPage {
        items,
        next_cursor: next_cursor.map(|cursor| cursor.encode()),
    })
}

/// Record one stream access on the bounded ledger.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn record_stream_access(
    pool: &PgPool,
    share: PublicId<kind::Operation>,
    track: Uuid,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO public_share_access (share_id, kind, track_public_id) \
         SELECT id, 'stream', $2 FROM public_share WHERE public_id = $1",
    )
    .bind(share.as_uuid())
    .bind(track)
    .execute(pool)
    .await?;
    Ok(())
}

/// Display title of the shared target.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn target_title(
    pool: &PgPool,
    share: &ResolvedShare,
) -> Result<Option<String>, StoreError> {
    let row: Option<(String,)> = match share.kind {
        ShareKind::Playlist => {
            sqlx::query_as("SELECT title FROM playlist WHERE public_id = $1")
                .bind(share.target)
                .fetch_optional(pool)
                .await?
        }
        ShareKind::Release => {
            sqlx::query_as("SELECT title FROM release WHERE public_id = $1")
                .bind(share.target)
                .fetch_optional(pool)
                .await?
        }
        ShareKind::Track => {
            sqlx::query_as("SELECT title FROM track WHERE public_id = $1")
                .bind(share.target)
                .fetch_optional(pool)
                .await?
        }
    };
    Ok(row.map(|(title,)| title))
}

/// Delete access rows and shares that have been expired or revoked for a while.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn cleanup_share_rows(pool: &PgPool, keep_days: i32) -> Result<u64, StoreError> {
    sqlx::query(
        "DELETE FROM public_share_access a USING public_share s \
         WHERE a.share_id = s.id AND (s.revoked_at IS NOT NULL OR s.expires_at < now()) \
           AND s.created_at < now() - make_interval(days => $1)",
    )
    .bind(keep_days)
    .execute(pool)
    .await?;
    let removed = sqlx::query(
        "DELETE FROM public_share \
         WHERE (revoked_at IS NOT NULL OR expires_at < now()) \
           AND created_at < now() - make_interval(days => $1)",
    )
    .bind(keep_days)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(removed)
}

/// Prune the bounded access ledger (Cleanup job).
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn cleanup(pool: &PgPool) -> Result<u64, StoreError> {
    let removed = sqlx::query(
        "DELETE FROM public_share_access WHERE occurred_at < now() - interval '30 days'",
    )
    .execute(pool)
    .await?
    .rows_affected();
    Ok(removed)
}
