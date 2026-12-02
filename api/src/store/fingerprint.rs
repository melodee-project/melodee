//! Fingerprint evidence persistence (S1-02 / V04).
//!
//! The database stores the compact evidence record only. The payload lives on a
//! Storage Volume at `payload_relative_path`; this module never reads or writes
//! the bytes. The path is constrained to the fingerprint auxiliary subtree so a
//! caller cannot register an arbitrary file as evidence.

use melodee_domain::ids::{MediaAssetId, MediaFingerprintId, TrackId};
use sqlx::PgPool;

use super::StoreError;
use super::reporting::RecordOutcome;

/// Input for [`record_fingerprint`].
#[derive(Debug, Clone, Copy)]
pub struct NewFingerprint<'a> {
    /// Owning immutable media asset.
    pub media_asset_id: MediaAssetId,
    /// Algorithm identifier (currently `chromaprint`).
    pub algorithm: &'a str,
    /// Measured tool version.
    pub algorithm_version: &'a str,
    /// Analysed duration in milliseconds.
    pub duration_ms: i64,
    /// Lowercase SHA-256 hex of the payload bytes.
    pub payload_digest: &'a str,
    /// Relative object path inside the volume.
    pub payload_relative_path: &'a str,
    /// Payload size in bytes.
    pub payload_byte_size: i64,
}

/// Stored fingerprint evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFingerprint {
    /// Evidence row key.
    pub id: MediaFingerprintId,
    /// Owning asset.
    pub media_asset_id: MediaAssetId,
    /// Algorithm identifier.
    pub algorithm: String,
    /// Measured tool version.
    pub algorithm_version: String,
    /// Analysed duration in milliseconds.
    pub duration_ms: i64,
    /// Payload digest.
    pub payload_digest: String,
    /// Relative payload path on the volume.
    pub payload_relative_path: String,
    /// Payload byte size.
    pub payload_byte_size: i64,
}

/// A fingerprint-similarity candidate for another asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FingerprintCandidate {
    /// Evidence row.
    pub fingerprint: StoredFingerprint,
    /// Canonical Track owning the candidate asset.
    pub track_id: TrackId,
}

type RawFingerprint = (i64, i64, String, String, i64, String, String, i64);
type RawCandidate = (i64, i64, String, String, i64, String, String, i64, i64);

fn to_stored(row: RawFingerprint) -> Result<StoredFingerprint, StoreError> {
    Ok(StoredFingerprint {
        id: MediaFingerprintId::new(row.0)
            .map_err(|error| StoreError::InvalidInput(error.to_string()))?,
        media_asset_id: MediaAssetId::new(row.1)
            .map_err(|error| StoreError::InvalidInput(error.to_string()))?,
        algorithm: row.2,
        algorithm_version: row.3,
        duration_ms: row.4,
        payload_digest: row.5,
        payload_relative_path: row.6,
        payload_byte_size: row.7,
    })
}

/// Record fingerprint evidence for one asset, idempotently.
///
/// A replay with exactly the same payload digest and path returns
/// [`RecordOutcome::AlreadyRecorded`]. Different payload evidence for the same
/// asset/algorithm is [`StoreError::FingerprintConflict`]: evidence is replaced by
/// a reviewed decision, not by an overwrite.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for malformed evidence or a path outside
/// the fingerprint subtree, and [`StoreError::FingerprintConflict`] on changed
/// evidence.
pub async fn record_fingerprint(
    pool: &PgPool,
    input: &NewFingerprint<'_>,
) -> Result<RecordOutcome<MediaFingerprintId>, StoreError> {
    let mut transaction = pool.begin().await?;
    let result = record_fingerprint_tx(&mut transaction, input).await?;
    transaction.commit().await?;
    Ok(result)
}

/// Record fingerprint evidence only while the presenting attempt still owns the
/// job. The insert and the epoch verification share a transaction, so a stale
/// attempt cannot publish evidence after a retry became authoritative.
///
/// # Errors
/// Returns [`StoreError::StaleAttempt`] when the epoch no longer matches.
pub async fn record_fingerprint_fenced(
    pool: &PgPool,
    input: &NewFingerprint<'_>,
    attempt: super::jobs::AttemptFence,
) -> Result<RecordOutcome<MediaFingerprintId>, StoreError> {
    let mut transaction = pool.begin().await?;
    let result = record_fingerprint_tx(&mut transaction, input).await?;
    attempt.verify_running(&mut transaction).await?;
    transaction.commit().await?;
    Ok(result)
}

async fn record_fingerprint_tx(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    input: &NewFingerprint<'_>,
) -> Result<RecordOutcome<MediaFingerprintId>, StoreError> {
    if input.algorithm != "chromaprint" {
        return Err(StoreError::InvalidInput(format!(
            "unsupported fingerprint algorithm {:?}",
            input.algorithm
        )));
    }
    if !is_sha256_hex(input.payload_digest) {
        return Err(StoreError::InvalidInput(
            "payload_digest must be 64 lowercase hexadecimal characters".to_owned(),
        ));
    }
    if !input
        .payload_relative_path
        .starts_with("objects/aux/fingerprint/")
        || input.payload_relative_path.contains('\0')
        || input.payload_relative_path.contains("..")
    {
        return Err(StoreError::InvalidInput(
            "payload_relative_path must be an objects/aux/fingerprint/ path".to_owned(),
        ));
    }
    if input.duration_ms <= 0 || input.payload_byte_size <= 0 {
        return Err(StoreError::InvalidInput(
            "fingerprint duration and payload size must be positive".to_owned(),
        ));
    }

    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO media_fingerprint \
         (media_asset_id, algorithm, algorithm_version, duration_ms, payload_digest, \
          payload_relative_path, payload_byte_size) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (media_asset_id, algorithm) DO NOTHING \
         RETURNING id",
    )
    .bind(input.media_asset_id.raw())
    .bind(input.algorithm)
    .bind(input.algorithm_version)
    .bind(input.duration_ms)
    .bind(input.payload_digest)
    .bind(input.payload_relative_path)
    .bind(input.payload_byte_size)
    .fetch_optional(&mut **transaction)
    .await?;

    if let Some((id,)) = inserted {
        return Ok(RecordOutcome::Recorded(
            MediaFingerprintId::new(id)
                .map_err(|error| StoreError::InvalidInput(error.to_string()))?,
        ));
    }

    let existing: Option<RawFingerprint> = sqlx::query_as(
        "SELECT f.id, f.media_asset_id, f.algorithm, f.algorithm_version, f.duration_ms, \
                f.payload_digest, f.payload_relative_path, f.payload_byte_size \
         FROM media_fingerprint f \
         WHERE f.media_asset_id = $1 AND f.algorithm = $2",
    )
    .bind(input.media_asset_id.raw())
    .bind(input.algorithm)
    .fetch_optional(&mut **transaction)
    .await?;
    let existing = existing.ok_or_else(|| {
        StoreError::InvalidInput("fingerprint conflict without an existing row".to_owned())
    })?;
    let stored = to_stored(existing)?;
    if stored.payload_digest == input.payload_digest
        && stored.payload_relative_path == input.payload_relative_path
        && stored.payload_byte_size == input.payload_byte_size
    {
        Ok(RecordOutcome::AlreadyRecorded(stored.id))
    } else {
        Err(StoreError::FingerprintConflict {
            media_asset_id: input.media_asset_id.raw(),
            algorithm: input.algorithm.to_owned(),
        })
    }
}

/// Read the recorded fingerprint evidence for an asset.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn fingerprint_for_asset(
    pool: &PgPool,
    asset: MediaAssetId,
) -> Result<Option<StoredFingerprint>, StoreError> {
    let row: Option<RawFingerprint> = sqlx::query_as(
        "SELECT f.id, f.media_asset_id, f.algorithm, f.algorithm_version, f.duration_ms, \
                f.payload_digest, f.payload_relative_path, f.payload_byte_size \
         FROM media_fingerprint f \
         WHERE f.media_asset_id = $1 ORDER BY f.id LIMIT 1",
    )
    .bind(asset.raw())
    .fetch_optional(pool)
    .await?;
    row.map(to_stored).transpose()
}

/// Bounded fingerprint-similarity candidates for a payload digest.
///
/// A match is evidence for review, never an automatic merge: callers must combine
/// it with duration, credits and Release context.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for a malformed digest and
/// [`StoreError`] for database failure.
pub async fn candidates_by_payload_digest(
    pool: &PgPool,
    payload_digest: &str,
    limit: u16,
) -> Result<Vec<FingerprintCandidate>, StoreError> {
    if !is_sha256_hex(payload_digest) {
        return Err(StoreError::InvalidInput(
            "payload_digest must be 64 lowercase hexadecimal characters".to_owned(),
        ));
    }
    let rows: Vec<RawCandidate> = sqlx::query_as(
        "SELECT f.id, f.media_asset_id, f.algorithm, f.algorithm_version, f.duration_ms, \
                    f.payload_digest, f.payload_relative_path, f.payload_byte_size, a.track_id \
             FROM media_fingerprint f \
             JOIN media_asset a ON a.id = f.media_asset_id \
             WHERE f.payload_digest = $1 \
             ORDER BY f.id LIMIT $2",
    )
    .bind(payload_digest)
    .bind(i64::from(limit.clamp(1, 200)))
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(
            |(id, asset, algorithm, version, duration, digest, path, size, track)| {
                Ok(FingerprintCandidate {
                    fingerprint: to_stored((
                        id, asset, algorithm, version, duration, digest, path, size,
                    ))?,
                    track_id: TrackId::new(track)
                        .map_err(|error| StoreError::InvalidInput(error.to_string()))?,
                })
            },
        )
        .collect()
}

fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}
