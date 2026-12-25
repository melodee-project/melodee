//! Canonical Catalog access paths.
//!
//! These functions are the proven read/write paths for S0-02. They are
//! deliberately small: S1 builds ingestion on top of them, and S2 adds correction
//! workflows. Every write is parameterized, every conflict is mapped to a typed
//! reason code, and no function stores binary content.

use melodee_domain::artist::{Artist, ArtistAlias, ArtistKind};
use melodee_domain::credit::TrackCredit;
use melodee_domain::identity::{MAX_REDIRECT_HOPS, resolve_redirect};
use melodee_domain::ids::{ArtistId, CreditId, MediaAssetId, MembershipId, ReleaseId, TrackId};
use melodee_domain::membership::{DiscNumber, ReleaseMembership, TrackNumber};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::release::{
    MainArtistId, Release, ReleaseClassification, ReleaseKind, ReleaseYear,
};
use melodee_domain::text::{DisplayText, search_key};
use melodee_domain::track::Track;
use sqlx::PgPool;
use sqlx::types::Uuid;
use std::collections::HashMap;

use super::{StoreError, constraints, is_constraint};

/// Advisory-lock class for Artist name-scope resolution.
///
/// The second key is `hashtext(name_key)`: colliding keys only serialize unrelated
/// Artists briefly, which is harmless, while the same normalized name is
/// serialized across processes. A process-local mutex would not be sufficient.
pub const ARTIST_RESOLUTION_LOCK_CLASS: i32 = 1_000_001;

/// Maximum candidate identifiers returned in an ambiguity result.
const MAX_CANDIDATE_DETAIL: usize = 10;

/// Outcome of evidence-aware Artist resolution.
#[derive(Debug)]
pub enum ArtistResolution {
    /// A new canonical Artist was created.
    Created(Artist),
    /// An existing canonical Artist was reused.
    Reused(Artist),
    /// More than one evidenced Artist shares the candidate key. No identity was
    /// created: this becomes a review item, not a guess.
    Ambiguous {
        /// The normalized candidate key.
        name_key: String,
        /// Bounded public identifiers of the candidates.
        candidates: Vec<PublicId<kind::Artist>>,
    },
}

impl ArtistResolution {
    /// The resolved Artist, when resolution was decisive.
    #[must_use]
    pub fn artist(&self) -> Option<&Artist> {
        match self {
            Self::Created(artist) | Self::Reused(artist) => Some(artist),
            Self::Ambiguous { .. } => None,
        }
    }
}

type RawArtist = (i64, Uuid, String, String);

fn raw_artist(row: RawArtist) -> Result<Artist, StoreError> {
    let (id, public_id, kind, display_name) = row;
    let id = ArtistId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))?;
    let kind = ArtistKind::parse(&kind).map_err(StoreError::InvalidInput)?;
    Artist::from_stored(id, PublicId::from_uuid(public_id), kind, &display_name)
        .map_err(|error| StoreError::InvalidInput(error.to_string()))
}

/// Resolve an Artist by accepted external identity first, then by normalized name
/// within a database-coordinated resolution scope.
///
/// The candidate scope is locked so competing workers cannot both create an
/// identity for the same evidence. Equal normalized names remain *candidates*:
/// two existing candidates produce [`ArtistResolution::Ambiguous`] rather than a
/// third Artist or a merge.
///
/// # Errors
/// Returns [`StoreError`] for invalid input or database failure.
/// Resolve a curated alias within one scope, reporting ambiguity without creation.
async fn scoped_alias_resolution(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    name_key: &str,
    scope: &str,
) -> Result<Option<ArtistResolution>, StoreError> {
    let rows = sqlx::query_as::<_, RawArtist>(
        "SELECT a.id, a.public_id, a.kind, a.display_name \
         FROM artist_alias al JOIN artist a ON a.id = al.artist_id \
         WHERE al.name_key = $1 AND al.scope = $2 AND a.retired_at IS NULL \
         ORDER BY a.id LIMIT $3",
    )
    .bind(name_key)
    .bind(scope)
    .bind(i64::try_from(MAX_CANDIDATE_DETAIL + 1).unwrap_or(11))
    .fetch_all(&mut **transaction)
    .await?;
    match rows.len() {
        0 => Ok(None),
        1 => Ok(Some(ArtistResolution::Reused(raw_artist(
            rows.into_iter().next().expect("one row"),
        )?))),
        _ => {
            let mut candidates = Vec::with_capacity(rows.len());
            for row in rows {
                candidates.push(raw_artist(row)?.public_id());
            }
            Ok(Some(ArtistResolution::Ambiguous {
                name_key: name_key.to_owned(),
                candidates,
            }))
        }
    }
}

/// Resolve an Artist by external identity or normalized-name candidates.
///
/// This is the unscoped entry point; ingestion uses
/// [`resolve_or_create_artist_scoped`] so curated aliases apply.
///
/// # Errors
/// Returns [`StoreError`] for invalid input or database failure.
pub async fn resolve_or_create_artist(
    pool: &PgPool,
    kind: ArtistKind,
    display_name: &str,
    external_identity: Option<(&str, &str)>,
) -> Result<ArtistResolution, StoreError> {
    resolve_or_create_artist_scoped(pool, kind, display_name, external_identity, None).await
}

/// Resolve an Artist with an optional curated-alias scope.
///
/// Precedence is explicit external identity, then a unique scoped alias, then
/// exact normalized-name candidates, then creation. More than one Artist sharing
/// the scoped alias is ambiguous and creates nothing.
///
/// # Errors
/// Returns [`StoreError`] for invalid input or database failure.
pub async fn resolve_or_create_artist_scoped(
    pool: &PgPool,
    kind: ArtistKind,
    display_name: &str,
    external_identity: Option<(&str, &str)>,
    alias_scope: Option<&str>,
) -> Result<ArtistResolution, StoreError> {
    let scopes: Vec<&str> = alias_scope.into_iter().collect();
    resolve_or_create_artist_scopes(pool, kind, display_name, external_identity, &scopes).await
}

/// Resolve an Artist with ordered curated-alias scopes.
///
/// The first scope with one alias wins; two aliases in that scope are ambiguous.
/// Later scopes are not consulted. Empty scopes fall through to exact-name
/// resolution/creation.
///
/// # Errors
/// Returns [`StoreError`] for invalid input or database failure.
pub async fn resolve_or_create_artist_scopes(
    pool: &PgPool,
    kind: ArtistKind,
    display_name: &str,
    external_identity: Option<(&str, &str)>,
    alias_scopes: &[&str],
) -> Result<ArtistResolution, StoreError> {
    if !kind.is_resolvable() {
        return Err(StoreError::InvalidInput(
            "ArtistKind::System is seeded, never resolved".to_owned(),
        ));
    }
    let display = DisplayText::parse(display_name)
        .map_err(|error| StoreError::InvalidInput(format!("display_name: {error}")))?;
    let key = search_key(display.as_str()).ok_or_else(|| {
        StoreError::InvalidInput("display_name has no usable search key".to_owned())
    })?;

    let mut transaction = pool.begin().await?;

    if let Some((namespace, value)) = external_identity
        && let Some(row) = sqlx::query_as::<_, RawArtist>(
            "SELECT a.id, a.public_id, a.kind, a.display_name \
             FROM artist_external_identifier e \
             JOIN artist a ON a.id = e.artist_id \
             WHERE e.namespace = $1 AND e.value = $2 AND e.status = 'accepted' \
               AND a.retired_at IS NULL",
        )
        .bind(namespace)
        .bind(value)
        .fetch_optional(&mut *transaction)
        .await?
    {
        let artist = raw_artist(row)?;
        transaction.commit().await?;
        return Ok(ArtistResolution::Reused(artist));
    }

    for scope in alias_scopes {
        if let Some(resolution) =
            scoped_alias_resolution(&mut transaction, key.as_str(), scope).await?
        {
            transaction.commit().await?;
            return Ok(resolution);
        }
    }

    // Scope lock: serialize candidate resolution for this normalized key.
    sqlx::query("SELECT pg_advisory_xact_lock($1::int, hashtext($2)::int)")
        .bind(ARTIST_RESOLUTION_LOCK_CLASS)
        .bind(key.as_str())
        .execute(&mut *transaction)
        .await?;

    let rows = sqlx::query_as::<_, RawArtist>(
        "SELECT id, public_id, kind, display_name FROM artist \
         WHERE name_key = $1 AND retired_at IS NULL ORDER BY id LIMIT $2",
    )
    .bind(key.as_str())
    .bind(i64::try_from(MAX_CANDIDATE_DETAIL + 1).unwrap_or(11))
    .fetch_all(&mut *transaction)
    .await?;

    match rows.len() {
        0 => {
            let public_id = PublicId::<kind::Artist>::generate();
            let (id,): (i64,) = sqlx::query_as(
                "INSERT INTO artist (public_id, kind, display_name, name_key) \
                 VALUES ($1, $2, $3, $4) RETURNING id",
            )
            .bind(public_id.as_uuid())
            .bind(kind.as_str())
            .bind(display.as_str())
            .bind(key.as_str())
            .fetch_one(&mut *transaction)
            .await?;
            let id =
                ArtistId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))?;
            let artist = Artist::new(id, public_id, kind, display.as_str())
                .map_err(|error| StoreError::InvalidInput(error.to_string()))?;
            transaction.commit().await?;
            Ok(ArtistResolution::Created(artist))
        }
        1 => {
            let artist = raw_artist(rows.into_iter().next().expect("one row"))?;
            transaction.commit().await?;
            Ok(ArtistResolution::Reused(artist))
        }
        _multiple => {
            let candidates = rows
                .into_iter()
                .map(|(_, public_id, _, _)| PublicId::from_uuid(public_id))
                .collect();
            transaction.rollback().await?;
            Ok(ArtistResolution::Ambiguous {
                name_key: key.as_str().to_owned(),
                candidates,
            })
        }
    }
}

/// Add a scoped alias to an Artist.
///
/// # Errors
/// Returns [`StoreError::AliasAlreadyExists`] for a duplicate scoped alias.
pub async fn add_artist_alias(pool: &PgPool, alias: &ArtistAlias) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO artist_alias (artist_id, name, name_key, scope) VALUES ($1, $2, $3, $4)",
    )
    .bind(alias.artist_id().raw())
    .bind(alias.name().as_str())
    .bind(alias.name_key().as_str())
    .bind(alias.scope())
    .execute(pool)
    .await
    .map_err(|error| {
        if is_constraint(&error, &[constraints::ARTIST_ALIAS_SCOPED_UNIQUE]) {
            StoreError::AliasAlreadyExists
        } else {
            StoreError::Database(error)
        }
    })?;
    Ok(())
}

/// Record a typed, namespaced external identity for an Artist.
///
/// # Errors
/// Returns [`StoreError::ExternalIdentifierConflict`] when another Artist already
/// owns this accepted external identity.
pub async fn record_artist_external_identifier(
    pool: &PgPool,
    artist_id: ArtistId,
    namespace: &str,
    value: &str,
    status: &str,
    evidence_ref: Option<&str>,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO artist_external_identifier \
         (artist_id, namespace, value, status, evidence_ref) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(artist_id.raw())
    .bind(namespace)
    .bind(value)
    .bind(status)
    .bind(evidence_ref)
    .execute(pool)
    .await
    .map_err(|error| {
        if is_constraint(&error, &[constraints::ARTIST_EXTERNAL_ACCEPTED_UNIQUE]) {
            StoreError::ExternalIdentifierConflict {
                namespace: namespace.to_owned(),
                value: value.to_owned(),
            }
        } else {
            StoreError::Database(error)
        }
    })?;
    Ok(())
}

/// Create a canonical Track.
///
/// # Errors
/// Returns [`StoreError`] for invalid titles or database failure.
pub async fn create_track(pool: &PgPool, title: &str) -> Result<Track, StoreError> {
    let display = DisplayText::parse(title)
        .map_err(|error| StoreError::InvalidInput(format!("track title: {error}")))?;
    let key = search_key(display.as_str()).ok_or_else(|| {
        StoreError::InvalidInput("track title has no usable search key".to_owned())
    })?;
    let public_id = PublicId::<kind::Track>::generate();
    let (id,): (i64,) = sqlx::query_as(
        "INSERT INTO track (public_id, title, title_key) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(public_id.as_uuid())
    .bind(display.as_str())
    .bind(key.as_str())
    .fetch_one(pool)
    .await?;
    let id = TrackId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))?;
    Track::new(id, public_id, display.as_str())
        .map_err(|error| StoreError::InvalidInput(error.to_string()))
}

/// Input for [`create_release`].
#[derive(Debug, Clone)]
pub struct NewRelease<'a> {
    /// Display title.
    pub title: &'a str,
    /// Real or virtual collection.
    pub kind: ReleaseKind,
    /// Independent classification.
    pub classification: ReleaseClassification,
    /// The single main Artist (the reserved Artist for confirmed collections).
    pub main_artist_id: ArtistId,
    /// Validated original year and precision.
    pub year: ReleaseYear,
}

/// Create a canonical Release with exactly one main Artist.
///
/// # Errors
/// Returns [`StoreError::NotFound`] when the main Artist does not exist or is
/// retired, and [`StoreError::InvalidInput`] for invalid titles.
pub async fn create_release(pool: &PgPool, input: &NewRelease<'_>) -> Result<Release, StoreError> {
    let main = MainArtistId::new(input.main_artist_id);
    let display = DisplayText::parse(input.title)
        .map_err(|error| StoreError::InvalidInput(format!("release title: {error}")))?;
    let key = search_key(display.as_str()).ok_or_else(|| {
        StoreError::InvalidInput("release title has no usable search key".to_owned())
    })?;

    let mut transaction = pool.begin().await?;
    let (live,): (bool,) = sqlx::query_as("SELECT retired_at IS NULL FROM artist WHERE id = $1")
        .bind(input.main_artist_id.raw())
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or(StoreError::NotFound)?;
    if !live {
        return Err(StoreError::InvalidInput(
            "the main Artist of a Release must not be retired".to_owned(),
        ));
    }

    let public_id = PublicId::<kind::Release>::generate();
    let (id,): (i64,) =
        sqlx::query_as(
            "INSERT INTO release \
         (public_id, title, title_key, release_kind, classification, main_artist_id, \
          original_year, year_precision, original_month, original_day) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING id",
        )
        .bind(public_id.as_uuid())
        .bind(display.as_str())
        .bind(key.as_str())
        .bind(input.kind.as_str())
        .bind(input.classification.as_str())
        .bind(input.main_artist_id.raw())
        .bind(i16::try_from(input.year.year()).map_err(|_| {
            StoreError::InvalidInput("release year out of storage range".to_owned())
        })?)
        .bind(input.year.precision().as_str())
        .bind(input.year.month().map(i16::from))
        .bind(input.year.day().map(i16::from))
        .fetch_one(&mut *transaction)
        .await?;
    transaction.commit().await?;

    let id = ReleaseId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))?;
    Release::new(
        id,
        public_id,
        display.as_str(),
        input.kind,
        input.classification,
        main,
        input.year,
    )
    .map_err(|error| StoreError::InvalidInput(error.to_string()))
}

/// Input for [`add_release_membership`].
#[derive(Debug, Clone)]
pub struct NewMembership {
    /// Containing Release.
    pub release_id: ReleaseId,
    /// Referenced canonical Track.
    pub track_id: TrackId,
    /// Disc context.
    pub disc: DiscNumber,
    /// Position within the disc.
    pub position: TrackNumber,
    /// Whether this item is an accepted addition beyond the original sequence.
    pub is_addition: bool,
    /// Justified contextual title override.
    pub display_title: Option<DisplayText>,
    /// Compact source-edition provenance, when known.
    pub source_edition: Option<String>,
}

/// Add one ordered membership of a Track on a Release.
///
/// # Errors
/// Returns [`StoreError::MembershipPositionTaken`] when the position is occupied.
/// Repeating the same Track at another position is allowed by design.
pub async fn add_release_membership(
    pool: &PgPool,
    input: &NewMembership,
) -> Result<ReleaseMembership, StoreError> {
    let disc = i16::try_from(input.disc.get())
        .map_err(|_| StoreError::InvalidInput("disc number out of storage range".to_owned()))?;
    let position = i16::try_from(input.position.get())
        .map_err(|_| StoreError::InvalidInput("position out of storage range".to_owned()))?;
    let public_id = PublicId::<kind::Membership>::generate();
    let (id,): (i64,) = sqlx::query_as(
        "INSERT INTO release_membership \
         (public_id, release_id, track_id, disc_number, position, is_addition, \
          display_title, source_edition) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
    )
    .bind(public_id.as_uuid())
    .bind(input.release_id.raw())
    .bind(input.track_id.raw())
    .bind(disc)
    .bind(position)
    .bind(input.is_addition)
    .bind(input.display_title.as_ref().map(DisplayText::as_str))
    .bind(input.source_edition.as_deref())
    .fetch_one(pool)
    .await
    .map_err(|error| {
        if is_constraint(&error, &[constraints::MEMBERSHIP_POSITION_UNIQUE]) {
            StoreError::MembershipPositionTaken {
                release_id: input.release_id.raw(),
                disc_number: disc,
                position,
            }
        } else {
            StoreError::Database(error)
        }
    })?;
    let id = MembershipId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))?;
    Ok(ReleaseMembership::new(
        melodee_domain::membership::MembershipIdentity { id, public_id },
        melodee_domain::membership::MembershipPlacement {
            release_id: input.release_id,
            track_id: input.track_id,
            disc: input.disc,
            position: input.position,
            is_addition: input.is_addition,
            display_title: input.display_title.clone(),
        },
    ))
}

/// Add one structured Artist credit to a Track.
///
/// # Errors
/// Returns [`StoreError::CreditConflict`] for an occupied slot or duplicate
/// Artist/role pair.
pub async fn add_track_credit(
    pool: &PgPool,
    track_id: TrackId,
    credit: &TrackCredit,
) -> Result<CreditId, StoreError> {
    let position = i16::try_from(credit.position().get())
        .map_err(|_| StoreError::InvalidInput("credit position out of range".to_owned()))?;
    let (id,): (i64,) = sqlx::query_as(
        "INSERT INTO track_artist_credit \
         (track_id, artist_id, role, position, billing_text) \
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(track_id.raw())
    .bind(credit.artist_id().raw())
    .bind(credit.role().as_str())
    .bind(position)
    .bind(credit.billing().map(DisplayText::as_str))
    .fetch_one(pool)
    .await
    .map_err(|error| {
        if is_constraint(
            &error,
            &[
                constraints::TRACK_CREDIT_SLOT_UNIQUE,
                constraints::TRACK_CREDIT_ARTIST_ROLE_UNIQUE,
            ],
        ) {
            StoreError::CreditConflict
        } else {
            StoreError::Database(error)
        }
    })?;
    CreditId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))
}

/// Input for [`create_media_asset`].
#[derive(Debug, Clone)]
pub struct NewMediaAsset<'a> {
    /// Owning canonical Track.
    pub track_id: TrackId,
    /// Digest algorithm identifier, e.g. `sha256`.
    pub digest_algorithm: &'a str,
    /// Lowercase hex digest of the asset bytes.
    pub content_digest: &'a str,
    /// Size in bytes.
    pub byte_size: i64,
    /// Container format identifier.
    pub media_format: &'a str,
    /// Verified sample rate, when measured.
    pub sample_rate_hz: Option<i32>,
    /// Verified channel count, when measured.
    pub channel_count: Option<i16>,
    /// Verified duration, when measured.
    pub duration_ms: Option<i64>,
}

/// Register an immutable media asset identity (metadata only; no bytes).
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for rejected metadata and
/// [`StoreError::DuplicateAsset`] when the same bytes are already registered.
pub async fn create_media_asset(
    pool: &PgPool,
    input: &NewMediaAsset<'_>,
) -> Result<MediaAssetId, StoreError> {
    let public_id = PublicId::<kind::MediaAsset>::generate();
    let (id,): (i64,) = sqlx::query_as(
        "INSERT INTO media_asset \
         (public_id, track_id, digest_algorithm, content_digest, byte_size, media_format, \
          sample_rate_hz, channel_count, duration_ms) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id",
    )
    .bind(public_id.as_uuid())
    .bind(input.track_id.raw())
    .bind(input.digest_algorithm)
    .bind(input.content_digest)
    .bind(input.byte_size)
    .bind(input.media_format)
    .bind(input.sample_rate_hz)
    .bind(input.channel_count)
    .bind(input.duration_ms)
    .fetch_one(pool)
    .await
    .map_err(|error| {
        if is_constraint(&error, &["media_asset_track_digest_unique"]) {
            StoreError::DuplicateAsset {
                digest_algorithm: input.digest_algorithm.to_owned(),
                content_digest: input.content_digest.to_owned(),
            }
        } else {
            StoreError::Database(error)
        }
    })?;
    MediaAssetId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))
}

/// Point a Track at a preferred Media Asset.
///
/// # Errors
/// Returns [`StoreError::AssetNotOwnedByTrack`] when the asset belongs to another
/// Track or does not exist.
pub async fn set_preferred_asset(
    pool: &PgPool,
    track_id: TrackId,
    asset_id: MediaAssetId,
) -> Result<(), StoreError> {
    let mut transaction = pool.begin().await?;
    let asset_row: Option<(i64, String)> =
        sqlx::query_as("SELECT track_id, lifecycle_state FROM media_asset WHERE id = $1")
            .bind(asset_id.raw())
            .fetch_optional(&mut *transaction)
            .await?;
    let Some((owning_track, lifecycle)) = asset_row else {
        return Err(StoreError::NotFound);
    };
    if owning_track != track_id.raw() {
        return Err(StoreError::AssetNotOwnedByTrack);
    }
    if lifecycle != "available" {
        return Err(StoreError::AssetNotAvailable { state: lifecycle });
    }
    let updated =
        sqlx::query("UPDATE track SET preferred_asset_id = $1, updated_at = now() WHERE id = $2")
            .bind(asset_id.raw())
            .bind(track_id.raw())
            .execute(&mut *transaction)
            .await?;
    if updated.rows_affected() == 0 {
        return Err(StoreError::NotFound);
    }
    transaction.commit().await.map_err(|error| {
        if is_constraint(&error, &[constraints::PREFERRED_ASSET_SAME_TRACK]) {
            StoreError::AssetNotOwnedByTrack
        } else {
            StoreError::Database(error)
        }
    })?;
    Ok(())
}

/// Create a durable merge redirect after checking the retained guards.
///
/// The reserved system Artist may not participate, and a redirect that would form
/// a chain loop is refused. Both checks run inside the same transaction as the
/// insert.
///
/// # Errors
/// Returns [`StoreError::ReservedArtistProtected`], [`StoreError::RedirectCycle`],
/// or [`StoreError::NotFound`].
pub async fn create_artist_redirect(
    pool: &PgPool,
    from: ArtistId,
    to: ArtistId,
    reason: &str,
) -> Result<(), StoreError> {
    let mut transaction = pool.begin().await?;
    for artist_id in [from, to] {
        let system_key: Option<Option<String>> =
            sqlx::query_scalar("SELECT system_key FROM artist WHERE id = $1")
                .bind(artist_id.raw())
                .fetch_optional(&mut *transaction)
                .await?;
        let system_key = system_key.ok_or(StoreError::NotFound)?;
        if system_key.is_some() {
            return Err(StoreError::ReservedArtistProtected);
        }
    }

    let mut cursor = to.raw();
    let mut visited = vec![from.raw(), to.raw()];
    for _ in 0..=MAX_REDIRECT_HOPS {
        let next: Option<i64> = sqlx::query_scalar(
            "SELECT to_artist_id FROM artist_redirect WHERE from_artist_id = $1",
        )
        .bind(cursor)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(next) = next else { break };
        if next == from.raw() {
            return Err(StoreError::RedirectCycle);
        }
        if visited.contains(&next) {
            return Err(StoreError::RedirectCycle);
        }
        visited.push(next);
        cursor = next;
    }

    sqlx::query(
        "INSERT INTO artist_redirect (from_artist_id, to_artist_id, reason) VALUES ($1, $2, $3)",
    )
    .bind(from.raw())
    .bind(to.raw())
    .bind(reason.trim())
    .execute(&mut *transaction)
    .await
    .map_err(|error| match error {
        sqlx::Error::Database(ref database_error)
            if database_error.constraint() == Some("artist_redirect_pkey") =>
        {
            StoreError::InvalidInput("this Artist already has a redirect".to_owned())
        }
        other => StoreError::Database(other),
    })?;
    transaction.commit().await?;
    Ok(())
}

/// Resolve a public Artist identifier through durable redirects.
///
/// The returned identifier is always the surviving live identity, or `None` when
/// no Artist with that public identifier exists.
///
/// # Errors
/// Returns [`StoreError::RedirectCycle`] if the stored chain loops or exceeds the
/// hop bound, and [`StoreError::Database`] for connection failures.
pub async fn resolve_artist_public_id(
    pool: &PgPool,
    start: PublicId<kind::Artist>,
) -> Result<Option<PublicId<kind::Artist>>, StoreError> {
    let exists: Option<(Uuid,)> =
        sqlx::query_as("SELECT public_id FROM artist WHERE public_id = $1")
            .bind(start.as_uuid())
            .fetch_optional(pool)
            .await?;
    if exists.is_none() {
        return Ok(None);
    }

    let mut links: HashMap<PublicId<kind::Artist>, PublicId<kind::Artist>> = HashMap::new();
    let mut cursor = start;
    for _ in 0..=MAX_REDIRECT_HOPS {
        let next: Option<(Uuid,)> = sqlx::query_as(
            "SELECT target.public_id FROM artist_redirect r \
             JOIN artist source ON source.id = r.from_artist_id \
             JOIN artist target ON target.id = r.to_artist_id \
             WHERE source.public_id = $1",
        )
        .bind(cursor.as_uuid())
        .fetch_optional(pool)
        .await?;
        let Some((next,)) = next else { break };
        let next = PublicId::from_uuid(next);
        links.insert(cursor, next);
        cursor = next;
    }

    let resolved = resolve_redirect(start, |id| links.get(&id).copied())
        .map_err(|_| StoreError::RedirectCycle)?;
    Ok(Some(resolved))
}

/// Advisory-lock class for Release title/Artist/kind resolution.
///
/// Distinct from the Artist name scope so a Release resolution cannot deadlock
/// with an Artist resolution in a different order.
pub const RELEASE_RESOLUTION_LOCK_CLASS: i32 = 1_000_002;
/// Maximum candidates returned in an ambiguous Track resolution.
const MAX_TRACK_CANDIDATES: usize = 10;

/// A resolved canonical Release reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseRef {
    /// Internal key.
    pub id: ReleaseId,
    /// Public identifier.
    pub public_id: PublicId<kind::Release>,
    /// Canonical display title.
    pub title: String,
    /// Canonical original year (a reissue input never replaces it).
    pub original_year: i16,
    /// Whether this call created the Release.
    pub created: bool,
}

/// Result of Release resolution.
#[derive(Debug)]
pub enum ReleaseResolution {
    /// One decisive canonical Release.
    Resolved(ReleaseRef),
    /// Multiple Releases share title, main Artist and kind: review, not a third row.
    Ambiguous {
        /// Bounded public identifiers of the candidates.
        candidates: Vec<PublicId<kind::Release>>,
    },
}

/// Resolve or create a canonical Release under a scoped transaction lock.
///
/// A later reissue with the same title, main Artist and kind resolves to the
/// canonical Release; its original year is **not** replaced by the reissue year.
/// Equal title text alone is never enough: the main Artist and kind are part of
/// the identity scope.
///
/// ADR-0058: when no exact `title_key` match exists, an **edition fold**
/// candidate may claim the input: the same main Artist, kind and original
/// year with an equal canonical (edition-stripped) title key. The input then
/// resolves to that canonical Release instead of creating a duplicate; the
/// fold is audited in the same transaction. Performance markers are never
/// folded (the canonical-key vocabulary excludes them).
///
/// # Errors
/// Returns [`StoreError`] for invalid titles, a missing/retired main Artist, or
/// database failure.
#[allow(clippy::too_many_lines)] // transaction/lock/resolve/replace sequence
pub async fn resolve_or_create_release(
    pool: &PgPool,
    input: &NewRelease<'_>,
) -> Result<ReleaseResolution, StoreError> {
    let display = DisplayText::parse(input.title)
        .map_err(|error| StoreError::InvalidInput(format!("release title: {error}")))?;
    let key = search_key(display.as_str()).ok_or_else(|| {
        StoreError::InvalidInput("release title has no usable search key".to_owned())
    })?;
    let mut transaction = pool.begin().await?;
    // ADR-0058: serialize on the canonical identity namespace so an exact and
    // an edition-variant contender for the same canonical group cannot race
    // past each other.
    sqlx::query(
        "SELECT pg_advisory_xact_lock($1::int, hashtext(melodee_canonical_release_key($2) \
           || ':' || $3::text || ':' || $4)::int)",
    )
    .bind(RELEASE_RESOLUTION_LOCK_CLASS)
    .bind(key.as_str())
    .bind(input.main_artist_id.raw())
    .bind(input.kind.as_str())
    .execute(&mut *transaction)
    .await?;

    let rows: Vec<(i64, Uuid, String, i16)> = sqlx::query_as(
        "SELECT id, public_id, title, original_year FROM release \
         WHERE title_key = $1 AND main_artist_id = $2 AND release_kind = $3 \
           AND retired_at IS NULL \
         ORDER BY id LIMIT 2",
    )
    .bind(key.as_str())
    .bind(input.main_artist_id.raw())
    .bind(input.kind.as_str())
    .fetch_all(&mut *transaction)
    .await?;

    match rows.len() {
        0 => {
            let incoming_year = i16::try_from(input.year.year()).map_err(|_| {
                StoreError::InvalidInput("release year out of storage range".to_owned())
            })?;
            // ADR-0058/ADR-0062: edition fold. No exact title match; look for
            // a canonical release with the same identity scope and
            // edition-stripped title key. Same-year editions always fold. A
            // decorated arrival with a later reissue year folds onto the older
            // original (D2b); an undecorated arrival never folds across years.
            let fold_rows: Vec<(i64, Uuid, String, i16)> = sqlx::query_as(
                "SELECT id, public_id, title, original_year FROM release \
                 WHERE canonical_title_key = melodee_canonical_release_key($1) \
                   AND main_artist_id = $2 AND release_kind = $3 \
                   AND retired_at IS NULL \
                   AND (original_year = $4 \
                        OR ($4 > original_year \
                            AND melodee_canonical_release_key($1) <> $1)) \
                 ORDER BY id LIMIT 2",
            )
            .bind(key.as_str())
            .bind(input.main_artist_id.raw())
            .bind(input.kind.as_str())
            .bind(incoming_year)
            .fetch_all(&mut *transaction)
            .await?;
            match fold_rows.len() {
                1 => {
                    let (id, public_id, title, original_year) =
                        fold_rows.into_iter().next().expect("one row");
                    // ADR-0058-C03: the fold is audited in the same
                    // transaction that resolves it.
                    sqlx::query(
                        "INSERT INTO operations_audit (actor, action, target, detail) \
                         VALUES ('system', 'release.edition_folded', $1, $2)",
                    )
                    .bind(public_id.to_string())
                    .bind(format!(
                        "edition variant {:?} (year {}) resolved into canonical release {}; \
                         no duplicate release created",
                        display.as_str(),
                        incoming_year,
                        public_id
                    ))
                    .execute(&mut *transaction)
                    .await?;
                    transaction.commit().await?;
                    return Ok(ReleaseResolution::Resolved(ReleaseRef {
                        id: ReleaseId::new(id)
                            .map_err(|error| StoreError::InvalidInput(error.to_string()))?,
                        public_id: PublicId::from_uuid(public_id),
                        title,
                        original_year,
                        created: false,
                    }));
                }
                2 => {
                    let candidates = fold_rows
                        .into_iter()
                        .map(|(_, public_id, _, _)| PublicId::from_uuid(public_id))
                        .collect();
                    transaction.rollback().await?;
                    return Ok(ReleaseResolution::Ambiguous { candidates });
                }
                _ => {}
            }
            let (live,): (bool,) =
                sqlx::query_as("SELECT retired_at IS NULL FROM artist WHERE id = $1")
                    .bind(input.main_artist_id.raw())
                    .fetch_optional(&mut *transaction)
                    .await?
                    .ok_or(StoreError::NotFound)?;
            if !live {
                return Err(StoreError::InvalidInput(
                    "the main Artist of a Release must not be retired".to_owned(),
                ));
            }
            // ADR-0062-D3: a brand-new Release whose observed title carries a
            // strippable edition suffix is stored under the clean studio title
            // immediately, so the surviving title does not depend on ingest
            // order. The raw observed title is preserved in the audit row.
            let canonical_display: String =
                sqlx::query_scalar("SELECT melodee_canonical_release_key($1)")
                    .bind(display.as_str())
                    .fetch_one(&mut *transaction)
                    .await?;
            let (stored_title, stored_key) =
                if !canonical_display.is_empty() && canonical_display != display.as_str() {
                    let clean_key = search_key(&canonical_display).ok_or_else(|| {
                        StoreError::InvalidInput(
                            "canonical release title has no usable search key".to_owned(),
                        )
                    })?;
                    (canonical_display, clean_key)
                } else {
                    (display.as_str().to_owned(), key.clone())
                };
            let public_id = PublicId::<kind::Release>::generate();
            let (id,): (i64,) = sqlx::query_as(
                "INSERT INTO release \
                 (public_id, title, title_key, release_kind, classification, main_artist_id, \
                  original_year, year_precision, original_month, original_day) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING id",
            )
            .bind(public_id.as_uuid())
            .bind(stored_title.as_str())
            .bind(stored_key.as_str())
            .bind(input.kind.as_str())
            .bind(input.classification.as_str())
            .bind(input.main_artist_id.raw())
            .bind(incoming_year)
            .bind(input.year.precision().as_str())
            .bind(input.year.month().map(i16::from))
            .bind(input.year.day().map(i16::from))
            .fetch_one(&mut *transaction)
            .await?;
            if stored_title != display.as_str() {
                sqlx::query(
                    "INSERT INTO operations_audit (actor, action, target, detail) \
                     VALUES ('system', 'release.title_normalized', $1, $2)",
                )
                .bind(public_id.to_string())
                .bind(format!(
                    "creation normalized observed title {:?} to studio title {:?}",
                    display.as_str(),
                    stored_title
                ))
                .execute(&mut *transaction)
                .await?;
            }
            transaction.commit().await?;
            Ok(ReleaseResolution::Resolved(ReleaseRef {
                id: ReleaseId::new(id)
                    .map_err(|error| StoreError::InvalidInput(error.to_string()))?,
                public_id,
                title: stored_title,
                original_year: incoming_year,
                created: true,
            }))
        }
        1 => {
            let (id, public_id, title, mut original_year) =
                rows.into_iter().next().expect("one row");
            // Ingestion order must not change the canonical original year: an
            // earlier observed original year supersedes a later reissue year.
            let incoming_year = i16::try_from(input.year.year()).map_err(|_| {
                StoreError::InvalidInput("release year out of storage range".to_owned())
            })?;
            if incoming_year < original_year {
                // An editorial `original_year` lock outranks later ingestion
                // evidence: the canonical year stays what the editor protected
                // until the lock is released. This is the re-ingest half of the
                // PROD-02 lock contract.
                let updated = sqlx::query(
                    "UPDATE release SET original_year = $2, year_precision = $3, \
                            original_month = $4, original_day = $5, updated_at = now() \
                     WHERE id = $1 AND NOT EXISTS ( \
                       SELECT 1 FROM release_field_lock l \
                        WHERE l.release_id = release.id AND l.field = 'original_year' \
                          AND l.released_at IS NULL)",
                )
                .bind(id)
                .bind(incoming_year)
                .bind(input.year.precision().as_str())
                .bind(input.year.month().map(i16::from))
                .bind(input.year.day().map(i16::from))
                .execute(&mut *transaction)
                .await?;
                if updated.rows_affected() > 0 {
                    original_year = incoming_year;
                }
            }
            transaction.commit().await?;
            Ok(ReleaseResolution::Resolved(ReleaseRef {
                id: ReleaseId::new(id)
                    .map_err(|error| StoreError::InvalidInput(error.to_string()))?,
                public_id: PublicId::from_uuid(public_id),
                title,
                original_year,
                created: false,
            }))
        }
        _ => {
            let candidates = rows
                .into_iter()
                .map(|(_, public_id, _, _)| PublicId::from_uuid(public_id))
                .collect();
            transaction.rollback().await?;
            Ok(ReleaseResolution::Ambiguous { candidates })
        }
    }
}

/// A resolved canonical Track reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackRef {
    /// Internal key.
    pub id: TrackId,
    /// Public identifier.
    pub public_id: PublicId<kind::Track>,
    /// Canonical display title.
    pub title: String,
}

/// Candidates for a title + **primary** Artist scope, bounded for review.
///
/// Canonical identity requires the primary Artist set to agree exactly. A shared
/// *featured* credit is not semantic identity evidence: two different primary
/// Artists with the same title and a common guest must remain distinct Tracks
/// (architecture 01 §3.1). An input with no primary credit never reuses an
/// existing identity; it resolves as a new candidate and admission decides
/// whether the credit can be published.
///
/// # Errors
/// Returns [`StoreError`] for an unusable title or database failure.
pub async fn track_candidates(
    pool: &PgPool,
    title: &str,
    primary_artist_ids: &[ArtistId],
) -> Result<Vec<TrackRef>, StoreError> {
    if primary_artist_ids.is_empty() {
        return Ok(Vec::new());
    }
    let display = DisplayText::parse(title)
        .map_err(|error| StoreError::InvalidInput(format!("track title: {error}")))?;
    let key = search_key(display.as_str()).ok_or_else(|| {
        StoreError::InvalidInput("track title has no usable search key".to_owned())
    })?;
    let mut artist_ids: Vec<i64> = primary_artist_ids
        .iter()
        .map(|artist| artist.raw())
        .collect();
    artist_ids.sort_unstable();
    artist_ids.dedup();
    // ADR-0061: match the raw key or the conservative edition-folded key. An
    // exact raw-key match is preferred when it is unambiguous, so a canonical
    // Track created before the fold vocabulary existed never loses to a
    // decorated duplicate.
    let rows: Vec<(i64, Uuid, String, bool)> = sqlx::query_as(
        "SELECT t.id, t.public_id, t.title, (t.title_key = $1) AS exact            FROM track t \
          WHERE (t.title_key = $1 \
                 OR t.canonical_title_key = melodee_canonical_track_key($1)) \
            AND t.retired_at IS NULL \
            AND ( \
              SELECT COALESCE(array_agg(DISTINCT c.artist_id ORDER BY c.artist_id), \
                              ARRAY[]::bigint[]) \
              FROM track_artist_credit c \
              WHERE c.track_id = t.id AND c.role = 'primary_artist' \
            ) = $2::bigint[] \
          ORDER BY (t.title_key = $1) DESC, t.id \
          LIMIT $3",
    )
    .bind(key.as_str())
    .bind(&artist_ids)
    .bind(i64::try_from(MAX_TRACK_CANDIDATES + 1).unwrap_or(11))
    .fetch_all(pool)
    .await?;
    let mut exact = Vec::new();
    let mut folded = Vec::new();
    for (id, public_id, title, is_exact) in rows {
        let reference = TrackRef {
            id: TrackId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))?,
            public_id: PublicId::from_uuid(public_id),
            title,
        };
        if is_exact {
            exact.push(reference);
        } else {
            folded.push(reference);
        }
    }
    if exact.is_empty() {
        Ok(folded)
    } else {
        Ok(exact)
    }
}

/// One Track-scoped asset registered for these exact bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DigestOwner {
    /// Asset association owned by the Track.
    pub asset: MediaAssetId,
    /// Canonical Track that owns the association.
    pub track: TrackId,
    /// Normalized title key of the owning Track.
    pub title_key: String,
    /// ADR-0061: edition-folded canonical title key of the owning Track.
    pub canonical_title_key: String,
    /// Exact primary-Artist set of the owning Track.
    pub primary_artist_ids: Vec<i64>,
}

/// Every Track-scoped asset registered for these exact bytes.
///
/// A digest proves physical byte identity, not semantic identity. More than one
/// reviewed distinct Track may therefore legitimately reference the same
/// verified bytes. Callers must compare canonical identity before reusing an
/// association; they must not treat the first row as the owner.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn digest_owners(
    pool: &PgPool,
    digest_algorithm: &str,
    content_digest: &str,
) -> Result<Vec<DigestOwner>, StoreError> {
    let rows: Vec<(i64, i64, String, String, Vec<i64>)> = sqlx::query_as(
        "WITH matched_assets AS ( \
           SELECT a.id, a.track_id \
             FROM media_asset a \
            WHERE a.digest_algorithm = $1 \
              AND a.content_digest = $2 \
           UNION \
           SELECT a.id, a.track_id \
             FROM media_asset_source_digest d \
             JOIN media_asset a ON a.id = d.media_asset_id \
            WHERE d.digest_algorithm = $1 \
              AND d.source_digest = $2 \
              AND a.digest_algorithm = $1 \
         ) \
         SELECT m.id, m.track_id, t.title_key, t.canonical_title_key, \
                COALESCE(( \
                  SELECT array_agg(DISTINCT c.artist_id ORDER BY c.artist_id) \
                  FROM track_artist_credit c \
                  WHERE c.track_id = t.id AND c.role = 'primary_artist' \
                ), ARRAY[]::bigint[]) \
           FROM matched_assets m \
           JOIN track t ON t.id = m.track_id \
          WHERE t.retired_at IS NULL \
          ORDER BY m.id",
    )
    .bind(digest_algorithm)
    .bind(content_digest)
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(
            |(asset, track, title_key, canonical_title_key, primary_artist_ids)| {
                Ok(DigestOwner {
                    asset: MediaAssetId::new(asset)
                        .map_err(|error| StoreError::InvalidInput(error.to_string()))?,
                    track: TrackId::new(track)
                        .map_err(|error| StoreError::InvalidInput(error.to_string()))?,
                    title_key,
                    canonical_title_key,
                    primary_artist_ids,
                })
            },
        )
        .collect()
}

/// Resolve a seeded system Artist by its stable system key.
///
/// # Errors
/// Returns [`StoreError::NotFound`] when the system identity is missing (a broken
/// seed) and [`StoreError`] for database failure.
pub async fn system_artist(pool: &PgPool, system_key: &str) -> Result<Artist, StoreError> {
    let row: Option<RawArtist> = sqlx::query_as(
        "SELECT id, public_id, kind, display_name FROM artist \
         WHERE system_key = $1 AND retired_at IS NULL",
    )
    .bind(system_key)
    .fetch_optional(pool)
    .await?;
    row.map(raw_artist).transpose()?.ok_or(StoreError::NotFound)
}

/// Resolve an Artist public id to its internal key.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn artist_key(
    pool: &PgPool,
    public_id: PublicId<kind::Artist>,
) -> Result<Option<ArtistId>, StoreError> {
    let row: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM artist WHERE public_id = $1 AND retired_at IS NULL")
            .bind(public_id.as_uuid())
            .fetch_optional(pool)
            .await?;
    row.map(|(id,)| ArtistId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string())))
        .transpose()
}

/// Verification-relevant facts of an already-registered asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredAssetFacts {
    /// Stored object byte size.
    pub byte_size: i64,
    /// Stored media format.
    pub media_format: String,
    /// Verified sample rate.
    pub sample_rate_hz: Option<i32>,
    /// Verified channel count.
    pub channel_count: Option<i16>,
    /// Verified duration.
    pub duration_ms: Option<i64>,
    /// Verified bitrate.
    pub bitrate_kbps: Option<i16>,
    /// Source lineage evidence.
    pub source_lineage: Option<String>,
    /// Whether the lookup matched a recorded pre-normalization source digest
    /// rather than the published `content_digest` (ADR-0060). A source-digest
    /// match means these exact inbound bytes were already verified, so the
    /// pipeline may trust probe-only facts without a second full decode.
    pub source_digest_match: bool,
}

impl StoredAssetFacts {
    /// Whether prior ingestion proved the bytes decode and produced complete
    /// scalar facts, so a repeat probe may skip decode verification.
    #[must_use]
    pub fn is_trustworthy(&self) -> bool {
        self.source_lineage
            .as_deref()
            .is_some_and(|lineage| lineage.starts_with("verified_"))
            && self.duration_ms.is_some_and(|value| value > 0)
            && self.sample_rate_hz.is_some()
            && self.channel_count.is_some()
            && self.byte_size > 0
    }

    /// Compare probe-only facts with the stored asset before trusting them.
    #[must_use]
    pub fn matches(&self, facts: &crate::media::MediaFacts) -> bool {
        self.byte_size == i64::try_from(facts.byte_size).unwrap_or(i64::MAX)
            && self.duration_ms == Some(i64::try_from(facts.duration_ms).unwrap_or(i64::MAX))
            && self.sample_rate_hz == facts.sample_rate_hz.and_then(|v| i32::try_from(v).ok())
            && self.channel_count == facts.channel_count.map(i16::from)
    }
}

/// Verification facts for the asset registered for these exact bytes.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::type_complexity)] // one row of nullable asset columns
pub async fn asset_facts_by_digest(
    pool: &PgPool,
    digest_algorithm: &str,
    content_digest: &str,
) -> Result<Option<StoredAssetFacts>, StoreError> {
    let row: Option<(
        i64,
        String,
        Option<i32>,
        Option<i16>,
        Option<i64>,
        Option<i16>,
        Option<String>,
        bool,
    )> = sqlx::query_as(
        "WITH matched_assets AS ( \
           SELECT a.id, TRUE AS exact_match \
             FROM media_asset a \
            WHERE a.digest_algorithm = $1 \
              AND a.content_digest = $2 \
           UNION ALL \
           SELECT a.id, FALSE AS exact_match \
             FROM media_asset_source_digest d \
             JOIN media_asset a ON a.id = d.media_asset_id \
            WHERE d.digest_algorithm = $1 \
              AND d.source_digest = $2 \
              AND a.digest_algorithm = $1 \
         ) \
         SELECT a.byte_size, a.media_format, a.sample_rate_hz, a.channel_count, a.duration_ms, \
                a.bitrate_kbps::smallint, a.source_lineage, \
                EXISTS ( \
                  SELECT 1 FROM media_asset_source_digest d \
                  WHERE d.media_asset_id = a.id AND d.digest_algorithm = $1 \
                    AND d.source_digest = $2) \
           FROM matched_assets m \
           JOIN media_asset a ON a.id = m.id \
          ORDER BY m.exact_match DESC, a.id \
          LIMIT 1",
    )
    .bind(digest_algorithm)
    .bind(content_digest)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(
            byte_size,
            media_format,
            sample_rate_hz,
            channel_count,
            duration_ms,
            bitrate_kbps,
            source_lineage,
            source_digest_match,
        )| {
            StoredAssetFacts {
                byte_size,
                media_format,
                sample_rate_hz,
                channel_count,
                duration_ms,
                bitrate_kbps,
                source_lineage,
                source_digest_match,
            }
        },
    ))
}

#[cfg(test)]
mod stored_facts_tests {
    use super::StoredAssetFacts;

    fn facts() -> StoredAssetFacts {
        StoredAssetFacts {
            byte_size: 1024,
            media_format: "mp3".to_owned(),
            sample_rate_hz: Some(44_100),
            channel_count: Some(2),
            duration_ms: Some(1_000),
            bitrate_kbps: Some(320),
            source_lineage: Some("verified_encoded".to_owned()),
            source_digest_match: false,
        }
    }

    #[test]
    fn only_complete_verified_facts_are_trusted() {
        assert!(facts().is_trustworthy());
        let mut unverified = facts();
        unverified.source_lineage = Some("unverified".to_owned());
        assert!(!unverified.is_trustworthy());
        let mut incomplete = facts();
        incomplete.duration_ms = None;
        assert!(!incomplete.is_trustworthy());
    }

    #[test]
    fn probe_facts_must_match_the_stored_asset() {
        let probe = crate::media::MediaFacts {
            container: "mp3".to_owned(),
            codec: "mp3".to_owned(),
            duration_ms: 1_000,
            bitrate_kbps: Some(320),
            sample_rate_hz: Some(44_100),
            channel_count: Some(2),
            byte_size: 1024,
            decode_verified: true,
            genre: None,
        };
        assert!(facts().matches(&probe));
        let mut longer = probe.clone();
        longer.duration_ms = 2_000;
        assert!(!facts().matches(&longer));
    }
}
