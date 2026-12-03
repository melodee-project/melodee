//! Persisted MQS/AQS assessments (V24).
//!
//! Scores are nullable when evidence is insufficient; unknown is never written as
//! zero. Each write retires the previous current assessment for the Track and
//! appends a revision carrying the policy and registry versions, so mixed-version
//! scores are never compared silently.

use melodee_domain::ids::MediaAssetId;
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::quality::{
    AssessmentStatus, AudioAssessment, MetadataAssessment, QualityPolicy,
};
use melodee_domain::reporting::Timestamp;
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;

type RawAssessment = (
    Uuid,
    i32,
    i32,
    Option<i32>,
    Option<i32>,
    Option<i32>,
    String,
    String,
    bool,
    i64,
    i64,
);

/// A persisted assessment read model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredAssessment {
    /// Public id.
    pub public_id: PublicId<kind::Track>,
    /// Assessment revision.
    pub revision: i32,
    /// Policy revision.
    pub policy_revision: i32,
    /// MQS-M score, when evidence sufficed.
    pub metadata_score: Option<i32>,
    /// AQS score, when evidence sufficed.
    pub audio_score: Option<i32>,
    /// Combined display score, when both components were current.
    pub combined_score: Option<i32>,
    /// Metadata status.
    pub metadata_status: String,
    /// Audio status.
    pub audio_status: String,
    /// Audio integrity eligibility.
    pub eligible: bool,
    /// Compact evidence mask.
    pub evidence_mask: i64,
    /// Concerns/flags.
    pub flags: Vec<String>,
    /// Assessed epoch milliseconds.
    pub assessed_at_ms: i64,
}

fn status_text(status: AssessmentStatus) -> &'static str {
    match status {
        AssessmentStatus::Current => "current",
        AssessmentStatus::Stale { .. } => "stale",
        AssessmentStatus::Unknown => "unknown",
    }
}

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
}

/// Record a new current assessment for a committed Track/asset.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown Track/asset and [`StoreError`]
/// for database failure.
#[allow(clippy::too_many_arguments)] // explicit assessment inputs
pub async fn record(
    pool: &PgPool,
    track: PublicId<kind::Track>,
    asset: MediaAssetId,
    metadata: &MetadataAssessment,
    audio: &AudioAssessment,
    combined: Option<u16>,
    policy: &QualityPolicy,
    now: Timestamp,
    attempt: Option<super::jobs::AttemptFence>,
) -> Result<PublicId<kind::Track>, StoreError> {
    let row: Option<(i64, i64)> = sqlx::query_as(
        "SELECT t.id, a.id FROM track t JOIN media_asset a ON a.id = $2 \
         WHERE t.public_id = $1 AND t.retired_at IS NULL",
    )
    .bind(track.as_uuid())
    .bind(asset.raw())
    .fetch_optional(pool)
    .await?;
    let Some((track_id, asset_id)) = row else {
        return Err(StoreError::NotFound);
    };
    let mut tx = pool.begin().await?;
    // Concurrent ingestion/reassessment of the same Track must not both create
    // revision 1. Serialize the retire+insert sequence by Track identity.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('quality_assessment'), hashtext($1::text))")
        .bind(track_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE quality_assessment SET retired_at = to_timestamp($2::bigint / 1000.0) \
         WHERE track_id = $1 AND retired_at IS NULL",
    )
    .bind(track_id)
    .bind(millis(now))
    .execute(&mut *tx)
    .await?;
    let revision: i32 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(revision), 0) + 1 FROM quality_assessment WHERE track_id = $1",
    )
    .bind(track_id)
    .fetch_one(&mut *tx)
    .await?;
    let public_id = PublicId::<kind::Track>::generate();
    let (assessment_id,): (i64,) = sqlx::query_as(
        "INSERT INTO quality_assessment \
         (public_id, track_id, asset_id, revision, policy_revision, registry_version, \
          metadata_score, audio_score, combined_score, metadata_status, audio_status, \
          eligible, evidence_mask, assessed_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, 0, \
                 to_timestamp($13::bigint / 1000.0)) RETURNING id",
    )
    .bind(public_id.as_uuid())
    .bind(track_id)
    .bind(asset_id)
    .bind(revision)
    .bind(i32::from(policy.revision.0))
    .bind(i32::from(policy.registry_version))
    .bind(metadata.score.map(i32::from))
    .bind(audio.score.map(i32::from))
    .bind(combined.map(i32::from))
    .bind(status_text(metadata.status))
    .bind(status_text(audio.status))
    .bind(audio.eligible)
    .bind(millis(now))
    .fetch_one(&mut *tx)
    .await?;
    let mut flags: Vec<&str> = metadata
        .concerns
        .iter()
        .chain(audio.concerns.iter())
        .map(|reason| reason.as_str())
        .collect();
    flags.sort_unstable();
    flags.dedup();
    for flag in flags {
        sqlx::query(
            "INSERT INTO quality_assessment_flag (assessment_id, flag) VALUES ($1, $2) \
             ON CONFLICT DO NOTHING",
        )
        .bind(assessment_id)
        .bind(flag)
        .execute(&mut *tx)
        .await?;
    }
    if let Some(fence) = attempt {
        fence.verify_running(&mut tx).await?;
    }
    tx.commit().await?;
    Ok(public_id)
}

/// Load the current assessment for a Track.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn current(
    pool: &PgPool,
    track: PublicId<kind::Track>,
) -> Result<Option<StoredAssessment>, StoreError> {
    let row: Option<RawAssessment> = sqlx::query_as(
        "SELECT q.public_id, q.revision, q.policy_revision, q.metadata_score, \
                q.audio_score, q.combined_score, q.metadata_status, q.audio_status, \
                q.eligible, q.evidence_mask, \
                (EXTRACT(EPOCH FROM q.assessed_at) * 1000)::bigint \
         FROM quality_assessment q JOIN track t ON t.id = q.track_id \
         WHERE t.public_id = $1 AND q.retired_at IS NULL",
    )
    .bind(track.as_uuid())
    .fetch_optional(pool)
    .await?;
    let Some((
        public_id,
        revision,
        policy_revision,
        metadata_score,
        audio_score,
        combined_score,
        metadata_status,
        audio_status,
        eligible,
        evidence_mask,
        assessed_at,
    )) = row
    else {
        return Ok(None);
    };
    let flags: Vec<(String,)> = sqlx::query_as(
        "SELECT flag FROM quality_assessment_flag WHERE assessment_id = \
         (SELECT id FROM quality_assessment WHERE public_id = $1) ORDER BY flag",
    )
    .bind(public_id)
    .fetch_all(pool)
    .await?;
    Ok(Some(StoredAssessment {
        public_id: PublicId::from_uuid(public_id),
        revision,
        policy_revision,
        metadata_score,
        audio_score,
        combined_score,
        metadata_status,
        audio_status,
        eligible,
        evidence_mask,
        flags: flags.into_iter().map(|(flag,)| flag).collect(),
        assessed_at_ms: assessed_at,
    }))
}

type RawReassess = (
    i64,
    i64,
    String,
    Option<i32>,
    Option<i16>,
    Option<i64>,
    Option<String>,
    Option<i32>,
    Option<String>,
);

/// Reassessment summary.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReassessReport {
    /// Stale assessments scanned.
    pub scanned: u64,
    /// Assessments rewritten.
    pub reassessed: u64,
    /// Tracks skipped/failed.
    pub failed: u64,
}

/// Reassess a bounded number of stale current assessments using stored Catalog
/// metadata and preferred-asset facts.
///
/// Audio lineage is not stored, so reassessment still produces an unknown AQS;
/// it never manufactures one. The previous assessment is retired only after the
/// replacement row is written in the same transaction.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)]
pub async fn reassess_stale(
    pool: &PgPool,
    policy: &QualityPolicy,
    limit: i64,
    now: Timestamp,
    attempt: Option<super::jobs::AttemptFence>,
) -> Result<ReassessReport, StoreError> {
    let limit = limit.clamp(1, 1_000);
    let stale: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT t.public_id FROM quality_assessment q JOIN track t ON t.id = q.track_id \
         WHERE q.retired_at IS NULL AND q.asset_id IS NOT NULL \
           AND (q.policy_revision <> $1 OR q.assessed_at < now() - interval '30 days') \
         ORDER BY q.assessed_at, q.id LIMIT $2",
    )
    .bind(i32::from(policy.revision.0))
    .bind(limit)
    .fetch_all(pool)
    .await?;
    let mut report = ReassessReport {
        scanned: u64::try_from(stale.len()).unwrap_or(u64::MAX),
        ..ReassessReport::default()
    };
    for (public_id,) in stale {
        let track = PublicId::<kind::Track>::from_uuid(public_id);
        match reassess_one(pool, track, policy, now, attempt).await {
            Ok(()) => report.reassessed = report.reassessed.saturating_add(1),
            Err(StoreError::StaleAttempt) => return Err(StoreError::StaleAttempt),
            Err(_) => report.failed = report.failed.saturating_add(1),
        }
    }
    Ok(report)
}

#[allow(clippy::too_many_lines)] // explicit fact reconstruction
async fn reassess_one(
    pool: &PgPool,
    track: PublicId<kind::Track>,
    policy: &QualityPolicy,
    now: Timestamp,
    attempt: Option<super::jobs::AttemptFence>,
) -> Result<(), StoreError> {
    use melodee_domain::quality::{
        AudioFacts, FieldScoreInput, MediaFormat, ScoreGroup, SourceLineage, TrustLevel,
        assess_audio, assess_metadata, combined_display_score,
    };
    let row: Option<RawReassess> = sqlx::query_as(
            "SELECT t.id, a.id, a.media_format, a.sample_rate_hz, a.channel_count, \
                    a.duration_ms, \
                    (SELECT r.title FROM release_membership m JOIN release r ON r.id = m.release_id \
                     WHERE m.track_id = t.id ORDER BY r.id LIMIT 1), \
                    a.bitrate_kbps, a.source_lineage \
             FROM track t JOIN media_asset a ON a.id = t.preferred_asset_id \
             WHERE t.public_id = $1 AND t.retired_at IS NULL",
        )
        .bind(track.as_uuid())
        .fetch_optional(pool)
        .await?;
    let Some((
        track_id,
        asset_id,
        format,
        sample_rate,
        channels,
        duration,
        release_title,
        bitrate,
        lineage,
    )) = row
    else {
        return Err(StoreError::NotFound);
    };
    let mut inputs = Vec::new();
    let present = |group: ScoreGroup| FieldScoreInput {
        group,
        trust: TrustLevel::ConsistentSource,
        source: None,
        conflict: false,
    };
    inputs.push(present(ScoreGroup::TrackTitle));
    let credits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM track_artist_credit c JOIN track t ON t.id = c.track_id \
         WHERE t.public_id = $1",
    )
    .bind(track.as_uuid())
    .fetch_one(pool)
    .await?;
    if credits > 0 {
        inputs.push(present(ScoreGroup::TrackCredits));
    }
    if release_title.is_some() {
        inputs.push(present(ScoreGroup::ReleaseTitle));
        inputs.push(present(ScoreGroup::MainArtist));
        inputs.push(present(ScoreGroup::ReleaseYear));
        inputs.push(present(ScoreGroup::TrackNumber));
    }
    let artwork: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM artwork WHERE owner_kind IN ('track', 'release') \
           AND owner_public_id = (SELECT public_id FROM track WHERE id = $1) \
           AND retired_at IS NULL LIMIT 1",
    )
    .bind(track_id)
    .fetch_optional(pool)
    .await?;
    if artwork.is_some() {
        inputs.push(present(ScoreGroup::Artwork));
    }
    let metadata = assess_metadata(&inputs, policy);
    let media_format = match format.as_str() {
        "flac" => MediaFormat::Flac,
        "m4a" => MediaFormat::M4a,
        "ogg" => MediaFormat::Ogg,
        "opus" => MediaFormat::Opus,
        "wav" => MediaFormat::Wav,
        _ => MediaFormat::Mp3,
    };
    let lineage = match lineage.as_deref() {
        Some("verified_lossless") => SourceLineage::VerifiedLossless,
        Some("verified_encoded") => SourceLineage::VerifiedEncoded,
        Some("known_lossy") => SourceLineage::KnownLossy,
        _ => SourceLineage::Unknown,
    };
    let audio_facts = AudioFacts {
        media_format,
        bitrate_kbps: bitrate.and_then(|value| u16::try_from(value).ok()),
        sample_rate_hz: sample_rate.and_then(|value| u32::try_from(value).ok()),
        channel_count: channels.and_then(|value| u8::try_from(value).ok()),
        lossless: matches!(media_format, MediaFormat::Flac | MediaFormat::Wav),
        lineage,
        decoded_ok: true,
        duration_ms: duration.and_then(|value| u64::try_from(value).ok()),
        output_profile_verified: false,
        clipping_detected: false,
    };
    let audio = assess_audio(&audio_facts, policy);
    let combined = combined_display_score(&metadata, &audio, policy);
    record(
        pool,
        track,
        MediaAssetId::new(asset_id).map_err(|error| StoreError::InvalidInput(error.to_string()))?,
        &metadata,
        &audio,
        combined,
        policy,
        now,
        attempt,
    )
    .await?;
    Ok(())
}
