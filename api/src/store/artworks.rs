//! Bounded owner-artwork read models for the administration surface (PROD-06).
//!
//! These reads are metadata-only: they never return an absolute filesystem path.
//! A volume-relative path and the Storage Volume public id are the only location
//! facts, matching the existing asset inventory. Ownership is explicit in every
//! row, so an operator cannot use the inventory to cross into an unrelated
//! owner's artwork; the caller must already hold `admin_catalog`.
//!
//! The authoritative source row is an original; `artwork_variant` rows are the
//! delivery derivatives generated from it. Detail responses distinguish them and
//! report the derivative recipe/size so "original vs derivative" is never guessed.

use melodee_domain::public_id::{PublicId, kind};
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;

/// Owner kinds supported by the artwork store constraint.
pub const OWNER_KINDS: [&str; 3] = ["artist", "release", "track"];

/// One artwork row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerArtworkRow {
    /// Artwork public id.
    pub public_id: PublicId<kind::Artwork>,
    /// Owner kind.
    pub owner_kind: String,
    /// Owner public id.
    pub owner_id: Uuid,
    /// Revision (monotonic per owner).
    pub revision: i32,
    /// Artwork role (`primary` or `additional`, ADR-0054).
    pub role: String,
    /// `upload` (original supplied by an operator) or `provider`.
    pub source_kind: String,
    /// Original content digest.
    pub content_digest: String,
    /// Original width.
    pub width: u32,
    /// Original height.
    pub height: u32,
    /// Original media type.
    pub media_type: String,
    /// Original byte size.
    pub byte_size: i64,
    /// Storage Volume public id.
    pub storage_volume_id: Option<PublicId<kind::StorageVolume>>,
    /// Volume-relative path (never absolute).
    pub relative_path: String,
    /// Creation epoch milliseconds.
    pub created_at_ms: i64,
    /// Retirement epoch milliseconds, when superseded.
    pub retired_at_ms: Option<i64>,
    /// Whether this is the owner's current revision.
    pub current: bool,
    /// Number of delivery derivatives.
    pub variant_count: i64,
}

/// One derivative row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtworkVariantRow {
    /// Derivative recipe identifier.
    pub recipe: String,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
    /// Stored format.
    pub format: String,
    /// Derivative content digest.
    pub content_digest: String,
    /// Derivative byte size.
    pub byte_size: i64,
    /// Storage Volume public id.
    pub storage_volume_id: Option<PublicId<kind::StorageVolume>>,
    /// Volume-relative path (never absolute).
    pub relative_path: String,
    /// Creation epoch milliseconds.
    pub created_at_ms: i64,
}

/// Artwork detail with bounded derivatives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtworkDetailRow {
    /// Original metadata.
    pub artwork: OwnerArtworkRow,
    /// Derivatives, bounded to 200 rows.
    pub variants: Vec<ArtworkVariantRow>,
}

type RawVariant = (
    String,
    i32,
    i32,
    String,
    String,
    i64,
    Option<Uuid>,
    String,
    i64,
);

type RawArtwork = (
    Uuid,
    String,
    Uuid,
    i32,
    String,
    String,
    i32,
    i32,
    String,
    i64,
    Option<Uuid>,
    String,
    i64,
    Option<i64>,
    i64,
    String,
);

fn raw_artwork(row: RawArtwork) -> OwnerArtworkRow {
    let (
        public_id,
        owner_kind,
        owner_id,
        revision,
        source_kind,
        content_digest,
        width,
        height,
        media_type,
        byte_size,
        volume,
        relative_path,
        created_at_ms,
        retired_at_ms,
        variant_count,
        role,
    ) = row;
    OwnerArtworkRow {
        public_id: PublicId::from_uuid(public_id),
        owner_kind,
        owner_id,
        revision,
        source_kind,
        content_digest,
        width: u32::try_from(width).unwrap_or(0),
        height: u32::try_from(height).unwrap_or(0),
        media_type,
        byte_size,
        storage_volume_id: volume.map(PublicId::<kind::StorageVolume>::from_uuid),
        relative_path,
        created_at_ms,
        retired_at_ms,
        current: retired_at_ms.is_none(),
        variant_count,
        role,
    }
}

const ARTWORK_SELECT: &str = "SELECT a.public_id, a.owner_kind, a.owner_public_id, a.revision, \
        a.source_kind, a.content_digest, a.width, a.height, a.media_type, a.byte_size, \
        v.public_id, a.relative_path, \
        (EXTRACT(EPOCH FROM a.created_at) * 1000)::bigint, \
        (EXTRACT(EPOCH FROM a.retired_at) * 1000)::bigint, \
        (SELECT count(*) FROM artwork_variant av WHERE av.artwork_id = a.id)::bigint, \
        a.role \
   FROM artwork a LEFT JOIN storage_volume v ON v.id = a.storage_volume_id";

/// List artwork revisions, optionally scoped to one owner.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for an unsupported owner kind and
/// [`StoreError`] for database failure.
pub async fn list_owner_artworks(
    pool: &PgPool,
    owner_kind: Option<&str>,
    owner_id: Option<Uuid>,
    limit: i64,
    after: Option<PublicId<kind::Artwork>>,
) -> Result<Vec<OwnerArtworkRow>, StoreError> {
    if let Some(kind) = owner_kind
        && !OWNER_KINDS.contains(&kind)
    {
        return Err(StoreError::InvalidInput(format!(
            "ownerKind must be one of {}",
            OWNER_KINDS.join(", ")
        )));
    }
    let sql = format!(
        "{ARTWORK_SELECT} \
         WHERE ($1::text IS NULL OR a.owner_kind = $1) \
           AND ($2::uuid IS NULL OR a.owner_public_id = $2) \
           AND ($3::uuid IS NULL OR a.id < (SELECT id FROM artwork WHERE public_id = $3)) \
         ORDER BY a.id DESC LIMIT $4"
    );
    let rows: Vec<RawArtwork> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(owner_kind)
        .bind(owner_id)
        .bind(after.map(PublicId::as_uuid))
        .bind(limit)
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().map(raw_artwork).collect())
}

/// Read one artwork revision and its derivatives.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn artwork_detail(
    pool: &PgPool,
    artwork: PublicId<kind::Artwork>,
) -> Result<Option<ArtworkDetailRow>, StoreError> {
    let sql = format!("{ARTWORK_SELECT} WHERE a.public_id = $1");
    let row: Option<RawArtwork> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(artwork.as_uuid())
        .fetch_optional(pool)
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let artwork_key: (i64,) = sqlx::query_as("SELECT id FROM artwork WHERE public_id = $1")
        .bind(artwork.as_uuid())
        .fetch_one(pool)
        .await?;
    let variants: Vec<RawVariant> = sqlx::query_as(
        "SELECT av.recipe, av.width, av.height, av.format, av.content_digest, av.byte_size, \
                    v.public_id, av.relative_path, \
                    (EXTRACT(EPOCH FROM av.created_at) * 1000)::bigint \
             FROM artwork_variant av LEFT JOIN storage_volume v ON v.id = av.storage_volume_id \
             WHERE av.artwork_id = $1 ORDER BY av.width, av.recipe LIMIT 200",
    )
    .bind(artwork_key.0)
    .fetch_all(pool)
    .await?;
    Ok(Some(ArtworkDetailRow {
        artwork: raw_artwork(row),
        variants: variants
            .into_iter()
            .map(
                |(recipe, width, height, format, digest, byte_size, volume, path, created)| {
                    ArtworkVariantRow {
                        recipe,
                        width: u32::try_from(width).unwrap_or(0),
                        height: u32::try_from(height).unwrap_or(0),
                        format,
                        content_digest: digest,
                        byte_size,
                        storage_volume_id: volume.map(PublicId::<kind::StorageVolume>::from_uuid),
                        relative_path: path,
                        created_at_ms: created,
                    }
                },
            )
            .collect(),
    }))
}
