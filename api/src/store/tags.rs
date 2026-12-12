//! Track metadata projections and tag write-back persistence (ADR-0069).
//!
//! This module owns the deterministic ID3-style projection of canonical state
//! and the transaction that registers a written media file as a new asset
//! revision. The filesystem rewrite itself lives in `crate::media::tag_write`.

use melodee_domain::public_id::{PublicId, kind};
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;
use super::ingest::{AssetFacts, LocationInput};
use crate::media::tag_write::TagProjection;

type RawTagTrack = (
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<i16>,
    i64,
);
type RawPreferredAsset = (i64, Uuid, String, String, i64, Option<String>, i64, String);

/// The preferred asset selected for a tag rewrite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreferredTagAsset {
    /// Internal asset key.
    pub key: i64,
    /// Asset public id.
    pub public_id: PublicId<kind::MediaAsset>,
    /// Registered volume key.
    pub volume_id: i64,
    /// Volume-relative object path.
    pub relative_path: String,
    /// Stored media format spelling.
    pub media_format: String,
    /// Stored content digest.
    pub content_digest: String,
    /// Verified byte size.
    pub byte_size: i64,
    /// Measured source lineage, when known.
    pub source_lineage: Option<String>,
}

/// Everything the tag writer needs to project and publish one revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagWriteContext {
    /// Internal Track key.
    pub track_key: i64,
    /// Current Track revision.
    pub revision: i64,
    /// Membership used as the tag context.
    pub membership_id: Option<PublicId<kind::Membership>>,
    /// Preferred asset, when one is available.
    pub preferred_asset: Option<PreferredTagAsset>,
    /// Deterministic tag projection.
    pub tags: TagProjection,
}

/// Result of registering a written tag revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TagAssetRecord {
    /// Registered asset public id.
    pub asset_id: PublicId<kind::MediaAsset>,
    /// Whether the asset identity was newly created.
    pub created: bool,
}

fn join_billing(values: &[String]) -> Option<String> {
    let joined = values
        .iter()
        .map(String::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join(" / ");
    (!joined.is_empty()).then_some(joined)
}

/// Read the current canonical projection for one Track and one membership
/// context. The first membership in stable order is used when none is supplied.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown Track or chosen membership
/// and [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)]
pub async fn tag_write_context(
    pool: &PgPool,
    track: Uuid,
    membership: Option<Uuid>,
) -> Result<TagWriteContext, StoreError> {
    let track_row: Option<RawTagTrack> = sqlx::query_as(
        "SELECT id, title, sort_title, comment, bpm, revision FROM track \
             WHERE public_id = $1 AND retired_at IS NULL",
    )
    .bind(track)
    .fetch_optional(pool)
    .await?;
    let Some((track_key, title, sort_title, comment, bpm, revision)) = track_row else {
        return Err(StoreError::NotFound);
    };

    let membership_row: Option<(Uuid, i64, i16, i16)> = match membership {
        Some(id) => {
            sqlx::query_as(
                "SELECT m.public_id, m.release_id, m.disc_number, m.position \
                 FROM release_membership m JOIN release r ON r.id = m.release_id \
                 JOIN track t ON t.id = m.track_id \
                 WHERE m.public_id = $1 AND t.id = $2 AND r.retired_at IS NULL",
            )
            .bind(id)
            .bind(track_key)
            .fetch_optional(pool)
            .await?
        }
        None => {
            sqlx::query_as(
                "SELECT m.public_id, m.release_id, m.disc_number, m.position \
                 FROM release_membership m JOIN release r ON r.id = m.release_id \
                 WHERE m.track_id = $1 AND r.retired_at IS NULL \
                 ORDER BY m.release_id, m.disc_number, m.position, m.id LIMIT 1",
            )
            .bind(track_key)
            .fetch_optional(pool)
            .await?
        }
    };
    if membership.is_some() && membership_row.is_none() {
        return Err(StoreError::NotFound);
    }

    let release = match membership_row {
        Some((_, release_id, _, _)) => {
            let row: Option<(String, i16, String)> = sqlx::query_as(
                "SELECT r.title, r.original_year, a.display_name FROM release r \
                 JOIN artist a ON a.id = r.main_artist_id \
                 WHERE r.id = $1 AND r.retired_at IS NULL",
            )
            .bind(release_id)
            .fetch_optional(pool)
            .await?;
            row
        }
        None => None,
    };

    let credits: Vec<(String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT c.role, c.position::text, a.display_name, c.billing_text \
         FROM track_artist_credit c JOIN artist a ON a.id = c.artist_id \
         WHERE c.track_id = $1 \
         ORDER BY CASE c.role WHEN 'primary_artist' THEN 0 \
                             WHEN 'featured_artist' THEN 1 ELSE 2 END, \
                  c.position, c.id",
    )
    .bind(track_key)
    .fetch_all(pool)
    .await?;
    let mut performing = Vec::new();
    let mut composers = Vec::new();
    for (role, _position, display_name, billing) in &credits {
        let value = billing
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(display_name)
            .to_owned();
        match role.as_str() {
            "primary_artist" | "featured_artist" => performing.push(value),
            "composer" => composers.push(value),
            _ => {}
        }
    }

    let genres: Vec<(String,)> = sqlx::query_as(
        "SELECT g.name FROM track_genre tg JOIN genre g ON g.id = tg.genre_id \
         WHERE tg.track_id = $1 ORDER BY g.id3_index, g.name",
    )
    .bind(track_key)
    .fetch_all(pool)
    .await?;
    let genre = (!genres.is_empty()).then(|| {
        genres
            .iter()
            .map(|(name,)| name.as_str())
            .collect::<Vec<_>>()
            .join("; ")
    });

    let preferred_row: Option<RawPreferredAsset> = sqlx::query_as(
        "SELECT a.id, a.public_id, a.media_format, a.content_digest, a.byte_size, \
                a.source_lineage, l.volume_id, l.relative_path \
         FROM track t \
         JOIN media_asset a ON a.id = t.preferred_asset_id \
         JOIN asset_location l ON l.asset_id = a.id \
              AND l.state IN ('published', 'verified') \
         WHERE t.id = $1 AND a.lifecycle_state = 'available' \
         ORDER BY l.generation DESC, l.id DESC LIMIT 1",
    )
    .bind(track_key)
    .fetch_optional(pool)
    .await?;
    let preferred_asset = preferred_row.map(
        |(
            key,
            public_id,
            media_format,
            content_digest,
            byte_size,
            source_lineage,
            volume_id,
            relative_path,
        )| PreferredTagAsset {
            key,
            public_id: PublicId::from_uuid(public_id),
            volume_id,
            relative_path,
            media_format,
            content_digest,
            byte_size,
            source_lineage,
        },
    );

    let (release_title, release_year, album_artist) = match release {
        Some((title, year, artist)) => (Some(title), Some(year), Some(artist)),
        None => (None, None, None),
    };
    let (track_number, disc_number) = match membership_row {
        Some((_, _, disc, position)) => (Some(position), Some(disc)),
        None => (None, None),
    };
    let tags = TagProjection {
        title: Some(title),
        sort_title,
        artist: join_billing(&performing),
        album_artist,
        album: release_title,
        year: release_year,
        track_number,
        disc_number,
        genre,
        composer: join_billing(&composers),
        comment,
        bpm,
    };
    Ok(TagWriteContext {
        track_key,
        revision,
        membership_id: membership_row.map(|(id, _, _, _)| PublicId::from_uuid(id)),
        preferred_asset,
        tags,
    })
}

/// Register a written tag revision and make it the Track's preferred asset.
///
/// The Track revision and the source preferred asset are checked under one
/// transaction so a concurrent edit cannot be overwritten. The previous asset
/// stays registered and playable.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown Track,
/// [`StoreError::RevisionConflict`] for a stale Track revision,
/// [`StoreError::InvalidState`] when the source preferred asset changed, and
/// [`StoreError`] for database failure.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub async fn record_tag_asset(
    pool: &PgPool,
    track: PublicId<kind::Track>,
    expected_revision: i64,
    source_asset_key: i64,
    source_digest: &str,
    asset: &AssetFacts<'_>,
    location: &LocationInput<'_>,
    actor: &str,
) -> Result<TagAssetRecord, StoreError> {
    if actor.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "actor must not be blank".to_owned(),
        ));
    }
    let mut transaction = pool.begin().await?;
    let row: Option<(i64, Option<i64>, i64)> = sqlx::query_as(
        "SELECT id, preferred_asset_id, revision FROM track \
         WHERE public_id = $1 AND retired_at IS NULL FOR UPDATE",
    )
    .bind(track.as_uuid())
    .fetch_optional(&mut *transaction)
    .await?;
    let Some((track_key, preferred, revision)) = row else {
        return Err(StoreError::NotFound);
    };
    if revision != expected_revision {
        return Err(StoreError::RevisionConflict {
            scope: "track".to_owned(),
        });
    }
    if preferred != Some(source_asset_key) {
        return Err(StoreError::InvalidState {
            entity: "track",
            state: "preferred_asset_changed".to_owned(),
        });
    }
    let asset_locked: Option<(i64,)> = sqlx::query_as(
        "SELECT id FROM track_asset_lock WHERE track_id = $1 AND released_at IS NULL",
    )
    .bind(track_key)
    .fetch_optional(&mut *transaction)
    .await?;
    if asset_locked.is_some() {
        return Err(StoreError::LockConflict {
            scope: "track.asset".to_owned(),
        });
    }

    let inserted: Option<(i64, Uuid)> = sqlx::query_as(
        "INSERT INTO media_asset \
         (public_id, track_id, digest_algorithm, content_digest, byte_size, media_format, \
          sample_rate_hz, channel_count, duration_ms, bitrate_kbps, source_lineage, \
          published_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, now()) \
         ON CONFLICT (track_id, digest_algorithm, content_digest) DO NOTHING \
         RETURNING id, public_id",
    )
    .bind(PublicId::<kind::MediaAsset>::generate().as_uuid())
    .bind(track_key)
    .bind(asset.digest_algorithm)
    .bind(asset.content_digest)
    .bind(asset.byte_size)
    .bind(asset.media_format)
    .bind(asset.sample_rate_hz)
    .bind(asset.channel_count)
    .bind(asset.duration_ms)
    .bind(asset.bitrate_kbps)
    .bind(asset.source_lineage)
    .fetch_optional(&mut *transaction)
    .await?;
    let (asset_key, asset_public, created) = if let Some((key, public_id)) = inserted {
        (key, PublicId::from_uuid(public_id), true)
    } else {
        let existing: Option<(i64, Uuid, String)> = sqlx::query_as(
            "SELECT id, public_id, lifecycle_state FROM media_asset \
             WHERE track_id = $1 AND digest_algorithm = $2 AND content_digest = $3",
        )
        .bind(track_key)
        .bind(asset.digest_algorithm)
        .bind(asset.content_digest)
        .fetch_optional(&mut *transaction)
        .await?;
        let (key, public_id, lifecycle) =
            existing.ok_or_else(|| StoreError::InvalidInput("asset conflict".to_owned()))?;
        if lifecycle != "available" {
            return Err(StoreError::AssetNotAvailable { state: lifecycle });
        }
        (key, PublicId::from_uuid(public_id), false)
    };

    if source_digest != asset.content_digest {
        sqlx::query(
            "INSERT INTO media_asset_source_digest \
             (media_asset_id, digest_algorithm, source_digest) VALUES ($1, $2, $3) \
             ON CONFLICT (media_asset_id, digest_algorithm, source_digest) DO NOTHING",
        )
        .bind(asset_key)
        .bind(asset.digest_algorithm)
        .bind(source_digest)
        .execute(&mut *transaction)
        .await?;
    }

    let inserted_location = sqlx::query(
        "INSERT INTO asset_location \
         (asset_id, volume_id, relative_path, byte_size, state, generation, owner_epoch) \
         VALUES ($1, $2, $3, $4, 'staged', $5, $6) \
         ON CONFLICT (asset_id, generation) DO NOTHING",
    )
    .bind(asset_key)
    .bind(location.volume_id)
    .bind(location.relative_path)
    .bind(location.byte_size)
    .bind(location.generation)
    .bind(location.owner_epoch)
    .execute(&mut *transaction)
    .await?;
    if inserted_location.rows_affected() > 0 {
        sqlx::query(
            "UPDATE asset_location SET state = 'verified', verified_at = now(), \
             published_at = COALESCE(published_at, now()) \
             WHERE asset_id = $1 AND generation = $2 AND state = 'staged'",
        )
        .bind(asset_key)
        .bind(location.generation)
        .execute(&mut *transaction)
        .await?;
    } else {
        let existing: Option<(String,)> = sqlx::query_as(
            "SELECT relative_path FROM asset_location WHERE asset_id = $1 AND generation = $2",
        )
        .bind(asset_key)
        .bind(location.generation)
        .fetch_optional(&mut *transaction)
        .await?;
        if let Some((path,)) = existing
            && path != location.relative_path
        {
            return Err(StoreError::LocationConflict {
                existing_path: path,
            });
        }
    }

    sqlx::query("UPDATE track SET preferred_asset_id = $1, updated_at = now() WHERE id = $2")
        .bind(asset_key)
        .bind(track_key)
        .execute(&mut *transaction)
        .await?;
    sqlx::query(
        "INSERT INTO operations_audit (actor, action, target, detail) VALUES ($1, $2, $3, $4)",
    )
    .bind(actor)
    .bind("track.tags.write")
    .bind(track.to_hyphenated())
    .bind(format!(
        "asset={} source_digest={source_digest} digest={} format={} bytes={}",
        asset_public.to_hyphenated(),
        asset.content_digest,
        asset.media_format,
        asset.byte_size
    ))
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(TagAssetRecord {
        asset_id: asset_public,
        created,
    })
}
