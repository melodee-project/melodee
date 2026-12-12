//! Persistence helpers for the drop janitor (ADR-0067).
//!
//! The janitor reuses the existing job, schedule, report-snapshot and audit
//! tables; this module owns only the bounded lookups it needs:
//!
//! * catalog digest resolution for the deletion cross-check (ADR-0067 C04);
//! * queued/running ingest sources that reference a drop directory (C05);
//! * the latest bounded dry-run report snapshot for cursor/quiescence continuity;
//! * release resolution so the ADR-0066 harvest can attach artist imagery before
//!   reclaim (C09).
//!
//! It introduces no table, no service and no binary storage.

use std::collections::HashSet;

use sqlx::PgPool;
use sqlx::types::Uuid;

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;

use super::StoreError;
use super::reports;

/// Snapshot kind name of the janitor dry-run report.
pub const JANITOR_REPORT_KIND: &str = "drop_janitor";
/// Report dictionary version embedded in the dry-run snapshot.
pub const JANITOR_REPORT_DICTIONARY_VERSION: u16 = 1;

/// Resolve content digests that are committed catalog assets or artwork.
///
/// A digest resolves when it is a published media asset content digest, a
/// recorded pre-normalization source digest (ADR-0060), or a committed artwork
/// content digest. The query is one bounded round trip for a whole directory.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn resolve_digests(
    pool: &PgPool,
    digests: &[String],
) -> Result<HashSet<String>, StoreError> {
    if digests.is_empty() {
        return Ok(HashSet::new());
    }
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT content_digest FROM media_asset \
           WHERE digest_algorithm = 'sha256' AND content_digest = ANY($1) \
         UNION \
         SELECT source_digest FROM media_asset_source_digest \
           WHERE digest_algorithm = 'sha256' AND source_digest = ANY($1) \
         UNION \
         SELECT content_digest FROM artwork \
           WHERE content_digest = ANY($1)",
    )
    .bind(digests)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(digest,)| digest).collect())
}

/// Inbound-relative source paths referenced by queued/running ingest work.
///
/// The janitor must never delete a directory that a live job is about to read.
/// The argument payload is stored as TEXT JSON, so parsing happens here and a
/// malformed row is simply ignored (it cannot reference a directory).
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn open_ingest_sources(pool: &PgPool) -> Result<Vec<String>, StoreError> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT a.payload_json FROM job_argument a JOIN job j ON j.id = a.job_id \
         WHERE j.state IN ('queued', 'running') \
           AND j.kind IN ('ingest', 'normalize')",
    )
    .fetch_all(pool)
    .await?;
    let mut sources = Vec::new();
    for (payload,) in rows {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&payload) else {
            continue;
        };
        for field in ["sourcePath", "outputPath"] {
            if let Some(path) = value.get(field).and_then(serde_json::Value::as_str)
                && !path.trim().is_empty()
            {
                sources.push(path.to_owned());
            }
        }
    }
    Ok(sources)
}

/// Persist one bounded dry-run report snapshot and return its public id.
///
/// # Errors
/// Returns [`StoreError`] for an oversized payload or database failure.
pub async fn capture_report(
    pool: &PgPool,
    report: &crate::ingest::janitor::JanitorReport,
    now: Timestamp,
) -> Result<String, StoreError> {
    let payload = serde_json::to_value(report)
        .map_err(|error| StoreError::InvalidInput(error.to_string()))?;
    reports::capture_named_snapshot(
        pool,
        JANITOR_REPORT_KIND,
        &payload,
        JANITOR_REPORT_DICTIONARY_VERSION,
        now,
    )
    .await
}

/// The latest janitor dry-run report for one Volume, when one exists.
///
/// Used for the fair-truncation cursor and the inherited quiescence gate (a
/// directory whose signature the previous run recorded is quiescent on this
/// run). Newest first; the payload is bounded by the report writer.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn latest_report(
    pool: &PgPool,
    volume: &str,
) -> Result<Option<crate::ingest::janitor::JanitorReport>, StoreError> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT payload::text FROM report_snapshot \
         WHERE kind = $1 AND payload ->> 'volume' = $2 \
         ORDER BY generated_at DESC, id DESC LIMIT 1",
    )
    .bind(JANITOR_REPORT_KIND)
    .bind(volume)
    .fetch_optional(pool)
    .await?;
    let Some((payload,)) = row else {
        return Ok(None);
    };
    serde_json::from_str(&payload)
        .map(Some)
        .map_err(|error| StoreError::InvalidInput(error.to_string()))
}

/// Resolve the Releases a residue directory's committed Tracks belong to.
///
/// Used to pick the ADR-0066 artist-artwork harvest target. An ambiguous result
/// (more than one Release) is returned as-is so the caller can fail closed
/// instead of guessing an artwork owner.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn releases_for_tracks(
    pool: &PgPool,
    track_public_ids: &[Uuid],
) -> Result<Vec<Uuid>, StoreError> {
    if track_public_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT DISTINCT r.public_id FROM track t \
         JOIN release_membership m ON m.track_id = t.id \
         JOIN release r ON r.id = m.release_id \
         WHERE t.public_id = ANY($1) AND r.retired_at IS NULL",
    )
    .bind(track_public_ids)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

/// Resolve the Releases whose committed media assets match the given digests.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn releases_for_digests(
    pool: &PgPool,
    digests: &[String],
) -> Result<Vec<Uuid>, StoreError> {
    if digests.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT DISTINCT r.public_id FROM media_asset ma \
         JOIN track t ON t.id = ma.track_id \
         JOIN release_membership m ON m.track_id = t.id \
         JOIN release r ON r.id = m.release_id \
         WHERE ma.digest_algorithm = 'sha256' AND ma.content_digest = ANY($1) \
           AND r.retired_at IS NULL \
         UNION \
         SELECT DISTINCT r.public_id FROM media_asset_source_digest sd \
         JOIN media_asset ma ON ma.id = sd.media_asset_id \
         JOIN track t ON t.id = ma.track_id \
         JOIN release_membership m ON m.track_id = t.id \
         JOIN release r ON r.id = m.release_id \
         WHERE sd.digest_algorithm = 'sha256' AND sd.source_digest = ANY($1) \
           AND r.retired_at IS NULL",
    )
    .bind(digests)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

/// The public id of a job's internal key, for audit targeting.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn job_public_id(
    pool: &PgPool,
    job: i64,
) -> Result<Option<PublicId<kind::Job>>, StoreError> {
    let row: Option<(Uuid,)> = sqlx::query_as("SELECT public_id FROM job WHERE id = $1")
        .bind(job)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|(id,)| PublicId::from_uuid(id)))
}
