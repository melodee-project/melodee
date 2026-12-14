//! Bounded, explicit repair of trailing featured-artist metadata in a Release.
//!
//! This is an operator-triggered correction, never a deploy-time migration. It
//! changes only a Release's Tracks, skips locked or concurrently edited Tracks,
//! never merges Tracks and records an audit row for every changed Track.

use std::collections::HashSet;

use melodee_domain::artist::ArtistKind;
use melodee_domain::credit::parse_title_features;
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::text::search_key;
use serde::Serialize;
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::{StoreError, catalog, operations};

/// Summary of an explicit featured-artist repair run for one Release.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FeatureRepairReport {
    /// Tracks whose title or credits changed.
    pub tracks_corrected: i64,
    /// Featured artist credits inserted.
    pub credits_added: i64,
    /// Tracks skipped because a field lock is active.
    pub tracks_skipped_locked: i64,
    /// Tracks skipped because an extracted Artist was ambiguous.
    pub artists_skipped_ambiguous: i64,
    /// Tracks skipped because another edit changed them before apply.
    pub tracks_skipped_changed: i64,
    /// Tracks skipped because the base title would collide with another Track.
    pub tracks_skipped_conflict: i64,
}

struct PlannedArtist {
    id: i64,
    name: String,
}

struct PlannedTrack {
    id: i64,
    public_id: Uuid,
    old_title: String,
    old_revision: i64,
    new_title: String,
    artists: Vec<PlannedArtist>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct Candidate {
    id: i64,
    public_id: Uuid,
    title: String,
    revision: i64,
}

/// Repair explicit trailing featured clauses for Tracks on one live Release.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn repair_release_features(
    pool: &PgPool,
    release: PublicId<kind::Release>,
    actor: &str,
) -> Result<FeatureRepairReport, StoreError> {
    let mut report = FeatureRepairReport::default();
    let candidates: Vec<Candidate> = sqlx::query_as(
        "SELECT t.id, t.public_id, t.title, t.revision \
         FROM release_membership m JOIN release r ON r.id = m.release_id \
         JOIN track t ON t.id = m.track_id \
         WHERE r.public_id = $1 AND r.retired_at IS NULL AND t.retired_at IS NULL \
         GROUP BY t.id, t.public_id, t.title, t.revision \
         ORDER BY min(m.disc_number), min(m.position), t.id",
    )
    .bind(release.as_uuid())
    .fetch_all(pool)
    .await?;

    for candidate in candidates {
        let Some(parts) = parse_title_features(&candidate.title) else {
            continue;
        };
        let mut artists = Vec::new();
        let mut ambiguous = false;
        for name in &parts.featured {
            match catalog::resolve_or_create_artist_scoped(
                pool,
                ArtistKind::Person,
                name,
                None,
                Some("feature-repair"),
            )
            .await?
            {
                catalog::ArtistResolution::Created(artist)
                | catalog::ArtistResolution::Reused(artist) => artists.push(PlannedArtist {
                    id: artist.id().raw(),
                    name: name.clone(),
                }),
                catalog::ArtistResolution::Ambiguous { .. } => {
                    ambiguous = true;
                    break;
                }
            }
        }
        if ambiguous {
            report.artists_skipped_ambiguous = report.artists_skipped_ambiguous.saturating_add(1);
            continue;
        }
        let planned = PlannedTrack {
            id: candidate.id,
            public_id: candidate.public_id,
            old_title: candidate.title,
            old_revision: candidate.revision,
            new_title: parts.title,
            artists,
        };
        apply_plan(pool, actor, &planned, &mut report).await?;
    }
    Ok(report)
}

#[allow(clippy::too_many_lines)]
async fn apply_plan(
    pool: &PgPool,
    actor: &str,
    planned: &PlannedTrack,
    report: &mut FeatureRepairReport,
) -> Result<(), StoreError> {
    let mut tx = pool.begin().await?;
    let row: Option<(String, i64)> = sqlx::query_as(
        "SELECT title, revision FROM track \
         WHERE id = $1 AND retired_at IS NULL FOR UPDATE",
    )
    .bind(planned.id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((title, revision)) = row else {
        return Ok(());
    };
    if title != planned.old_title || revision != planned.old_revision {
        report.tracks_skipped_changed = report.tracks_skipped_changed.saturating_add(1);
        tx.rollback().await?;
        return Ok(());
    }
    let locked: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM track_field_lock \
         WHERE track_id = $1 AND released_at IS NULL \
           AND field IN ('title', 'track_artist_credits'))",
    )
    .bind(planned.id)
    .fetch_one(&mut *tx)
    .await?;
    if locked {
        report.tracks_skipped_locked = report.tracks_skipped_locked.saturating_add(1);
        tx.rollback().await?;
        return Ok(());
    }

    let Some(title_key) = search_key(&planned.new_title) else {
        tx.rollback().await?;
        return Ok(());
    };
    let primary_artists: Vec<i64> = sqlx::query_scalar(
        "SELECT artist_id FROM track_artist_credit \
         WHERE track_id = $1 AND role = 'primary_artist' ORDER BY artist_id",
    )
    .bind(planned.id)
    .fetch_all(&mut *tx)
    .await?;
    let conflict: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM track t2 \
         WHERE t2.id <> $1 AND t2.retired_at IS NULL \
           AND t2.canonical_title_key = melodee_canonical_track_key($2) \
           AND ARRAY(SELECT c.artist_id FROM track_artist_credit c \
                     WHERE c.track_id = t2.id AND c.role = 'primary_artist' \
                     ORDER BY c.artist_id) = $3)",
    )
    .bind(planned.id)
    .bind(title_key.as_str())
    .bind(&primary_artists)
    .fetch_one(&mut *tx)
    .await?;
    if conflict {
        report.tracks_skipped_conflict = report.tracks_skipped_conflict.saturating_add(1);
        tx.rollback().await?;
        return Ok(());
    }

    let existing: HashSet<i64> =
        sqlx::query_scalar("SELECT artist_id FROM track_artist_credit WHERE track_id = $1")
            .bind(planned.id)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .collect();
    let mut position: i16 = sqlx::query_scalar(
        "SELECT COALESCE(max(position), 0)::smallint FROM track_artist_credit \
         WHERE track_id = $1 AND role = 'featured_artist'",
    )
    .bind(planned.id)
    .fetch_one(&mut *tx)
    .await?;
    let mut credits_added = 0_i64;
    for artist in &planned.artists {
        if existing.contains(&artist.id) {
            continue;
        }
        let next = position.saturating_add(1);
        if next > 1000 {
            break;
        }
        sqlx::query(
            "INSERT INTO track_artist_credit \
             (track_id, artist_id, role, position, billing_text) \
             VALUES ($1, $2, 'featured_artist', $3, $4)",
        )
        .bind(planned.id)
        .bind(artist.id)
        .bind(next)
        .bind(&artist.name)
        .execute(&mut *tx)
        .await?;
        position = next;
        credits_added += 1;
    }
    if credits_added == 0 && planned.new_title == planned.old_title {
        tx.rollback().await?;
        return Ok(());
    }
    let Some(title_key) = search_key(&planned.new_title) else {
        tx.rollback().await?;
        return Ok(());
    };
    sqlx::query(
        "UPDATE track SET title = $2, title_key = $3, revision = revision + 1, \
         updated_at = now() WHERE id = $1",
    )
    .bind(planned.id)
    .bind(&planned.new_title)
    .bind(title_key.as_str())
    .execute(&mut *tx)
    .await?;
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        "track.feature_repair",
        &PublicId::<kind::Track>::from_uuid(planned.public_id).to_hyphenated(),
        &format!(
            "title={} -> {} featured_credits_added={credits_added}",
            planned.old_title, planned.new_title
        ),
    )
    .await?;
    tx.commit().await?;
    report.tracks_corrected = report.tracks_corrected.saturating_add(1);
    report.credits_added = report.credits_added.saturating_add(credits_added);
    Ok(())
}
