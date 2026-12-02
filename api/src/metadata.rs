//! Local metadata provider snapshots, bounded cache and request budgets (S2-03).
//!
//! This module implements the provider boundary without external credentials:
//!
//! * a validated, versioned **local snapshot** (synthetic/declarative catalog)
//!   is activated by a checksum-verified transaction; a bad replacement leaves
//!   the previous snapshot active;
//! * lookups return normalized candidate facts only — never a raw provider body
//!   and never a direct canonical write;
//! * a durable cache is keyed by provider, canonical query and snapshot version,
//!   with positive/negative TTLs;
//! * a shared fixed-window request budget bounds provider traffic across workers;
//! * scoped negative/positive match decisions are applied to candidate external
//!   ids before a caller may use them.
//!
//! The real MusicBrainz-derived `DecentDB` file format and external provider terms
//! remain qualification work (V10/V04); this module proves the contracts with a
//! licence-clean synthetic snapshot. It does not claim provider agreement,
//! accuracy, or production credentials.

use std::path::Path;
use std::time::{Duration, Instant};

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use melodee_domain::text::{DisplayText, search_key};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::store::StoreError;
use crate::store::correction;

/// Provider schema version accepted by this build.
pub const SCHEMA_VERSION: &str = "1";
/// Maximum snapshot file size.
pub const MAX_SNAPSHOT_BYTES: u64 = 16 * 1024 * 1024;
/// Maximum candidates in one snapshot.
pub const MAX_CANDIDATES: usize = 100_000;
/// Maximum candidates returned by one lookup.
pub const MAX_LOOKUP_CANDIDATES: usize = 50;
/// Maximum stored normalized cache result.
pub const MAX_CACHE_RESULT_BYTES: usize = 128 * 1024;
/// Maximum external identifier length.
pub const MAX_EXTERNAL_ID_CHARS: usize = 500;

/// Supported provider entity types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderEntity {
    /// Artist candidate.
    Artist,
    /// Release candidate.
    Release,
    /// Track candidate.
    Track,
}

impl ProviderEntity {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Artist => "artist",
            Self::Release => "release",
            Self::Track => "track",
        }
    }
}

/// One bounded provider lookup query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderQuery {
    /// Entity type sought.
    pub entity: ProviderEntity,
    /// Display name/title (required unless an external id is supplied).
    pub name: String,
    /// Artist context, when seeking a Release/Track.
    pub artist: Option<String>,
    /// Year context, when established.
    pub year: Option<u16>,
    /// Trusted external identifier, when already known.
    pub external_id: Option<String>,
}

impl ProviderQuery {
    /// Validate query bounds and text.
    ///
    /// # Errors
    /// Returns [`ProviderError::InvalidQuery`] for blank/oversized/control text.
    pub fn validate(&self) -> Result<(), ProviderError> {
        if self.name.trim().is_empty() && self.external_id.is_none() {
            return Err(ProviderError::InvalidQuery(
                "name is required when no external id is supplied".to_owned(),
            ));
        }
        if !self.name.trim().is_empty() {
            DisplayText::parse(&self.name)
                .map_err(|error| ProviderError::InvalidQuery(error.to_string()))?;
        }
        if let Some(artist) = &self.artist {
            DisplayText::parse(artist)
                .map_err(|error| ProviderError::InvalidQuery(error.to_string()))?;
        }
        if let Some(external_id) = &self.external_id
            && (external_id.trim().is_empty()
                || external_id.chars().count() > MAX_EXTERNAL_ID_CHARS)
        {
            return Err(ProviderError::InvalidQuery(
                "external id is blank or too long".to_owned(),
            ));
        }
        Ok(())
    }

    fn cache_key(&self) -> String {
        let entity = self.entity.as_str();
        let name = search_key(self.name.trim())
            .map_or_else(|| self.name.to_lowercase(), |key| key.as_str().to_owned());
        let artist = self
            .artist
            .as_deref()
            .and_then(search_key)
            .map_or_else(String::new, |key| key.as_str().to_owned());
        let year = self.year.map_or_else(String::new, |year| year.to_string());
        let external = self.external_id.as_deref().unwrap_or_default().trim();
        sha256_hex(format!("{entity}|{name}|{artist}|{year}|{external}").as_bytes())
    }
}

/// One normalized candidate fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderCandidate {
    /// Entity type.
    pub entity: ProviderEntity,
    /// Provider-scoped external identifier.
    pub external_id: String,
    /// Display name or title.
    pub name: String,
    /// Artist context.
    pub artist: Option<String>,
    /// Year context.
    pub year: Option<u16>,
    /// Duration context for a Track.
    pub duration_ms: Option<u64>,
}

impl ProviderCandidate {
    fn validate(&self) -> Result<(), ProviderError> {
        DisplayText::parse(&self.name)
            .map_err(|error| ProviderError::MalformedSnapshot(error.to_string()))?;
        if let Some(artist) = &self.artist {
            DisplayText::parse(artist)
                .map_err(|error| ProviderError::MalformedSnapshot(error.to_string()))?;
        }
        if self.external_id.trim().is_empty()
            || self.external_id.chars().count() > MAX_EXTERNAL_ID_CHARS
        {
            return Err(ProviderError::MalformedSnapshot(
                "candidate external id is blank or too long".to_owned(),
            ));
        }
        if self.year.is_some_and(|year| !(1877..=2200).contains(&year)) {
            return Err(ProviderError::MalformedSnapshot(
                "candidate year is outside the accepted window".to_owned(),
            ));
        }
        if self.duration_ms == Some(0) {
            return Err(ProviderError::MalformedSnapshot(
                "candidate duration must be positive".to_owned(),
            ));
        }
        Ok(())
    }
}

/// A validated local snapshot document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotDocument {
    /// Provider name.
    pub provider: String,
    /// Snapshot version/date label.
    pub snapshot_version: String,
    /// Schema version.
    pub schema_version: String,
    /// Candidate facts.
    pub candidates: Vec<ProviderCandidate>,
}

/// Summary of the active snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveSnapshot {
    /// Public id.
    pub public_id: PublicId<kind::ProviderSnapshot>,
    /// Provider.
    pub provider: String,
    /// Snapshot version.
    pub snapshot_version: String,
    /// Schema version.
    pub schema_version: String,
    /// File checksum.
    pub checksum: String,
}

/// Provider lookup result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookupResult {
    /// Normalized candidates.
    pub candidates: Vec<ProviderCandidate>,
    /// Snapshot version used.
    pub snapshot_version: String,
    /// Whether the result came from the cache.
    pub cache_hit: bool,
    /// Whether this is a cached negative result.
    pub negative: bool,
}

/// Provider policy values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderPolicy {
    /// Positive cache lifetime.
    pub positive_ttl_ms: u64,
    /// Negative cache lifetime.
    pub negative_ttl_ms: u64,
    /// Request budget window.
    pub window_ms: u64,
    /// Maximum requests in one window (zero disables calls).
    pub max_requests: u32,
}

impl ProviderPolicy {
    /// Conservative reference defaults; not a term of any external provider.
    #[must_use]
    pub const fn reference() -> Self {
        Self {
            positive_ttl_ms: 5 * 60 * 1_000,
            negative_ttl_ms: 60 * 1_000,
            window_ms: 60 * 1_000,
            max_requests: 60,
        }
    }
}

/// Provider failure.
#[derive(Debug)]
pub enum ProviderError {
    /// Database failure.
    Store(StoreError),
    /// Filesystem failure.
    Io(String),
    /// Malformed/unsupported snapshot or cache payload.
    MalformedSnapshot(String),
    /// Invalid query.
    InvalidQuery(String),
    /// The shared request budget is exhausted.
    RateLimited {
        /// Provider name.
        provider: String,
    },
    /// The active snapshot is missing or mismatched.
    SnapshotMismatch(String),
}

impl ProviderError {
    /// Stable reason code.
    #[must_use]
    pub fn reason_code(&self) -> &'static str {
        match self {
            Self::Store(error) => error.reason_code(),
            Self::Io(_) => "provider.io",
            Self::MalformedSnapshot(_) => "provider.malformed_snapshot",
            Self::InvalidQuery(_) => "provider.invalid_query",
            Self::RateLimited { .. } => "provider.rate_limited",
            Self::SnapshotMismatch(_) => "provider.snapshot_mismatch",
        }
    }
}

impl core::fmt::Display for ProviderError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Store(error) => write!(formatter, "{error}"),
            Self::Io(detail) => write!(formatter, "provider I/O error: {detail}"),
            Self::MalformedSnapshot(detail) => {
                write!(formatter, "malformed provider snapshot: {detail}")
            }
            Self::InvalidQuery(detail) => write!(formatter, "invalid provider query: {detail}"),
            Self::RateLimited { provider } => {
                write!(formatter, "provider {provider} request budget exhausted")
            }
            Self::SnapshotMismatch(detail) => {
                write!(formatter, "provider snapshot mismatch: {detail}")
            }
        }
    }
}

impl core::error::Error for ProviderError {}

impl From<StoreError> for ProviderError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<std::io::Error> for ProviderError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

impl From<sqlx::Error> for ProviderError {
    fn from(error: sqlx::Error) -> Self {
        Self::Store(StoreError::Database(error))
    }
}

/// Validate and load a local snapshot file.
///
/// # Errors
/// Returns [`ProviderError`] for an oversized/unreadable file or any invalid
/// schema/candidate value.
pub fn load_snapshot(path: &Path) -> Result<(SnapshotDocument, String), ProviderError> {
    let metadata = std::fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(ProviderError::MalformedSnapshot(
            "snapshot path is not a file".to_owned(),
        ));
    }
    if metadata.len() > MAX_SNAPSHOT_BYTES {
        return Err(ProviderError::MalformedSnapshot(format!(
            "snapshot is {} bytes; the limit is {MAX_SNAPSHOT_BYTES}",
            metadata.len()
        )));
    }
    let bytes = std::fs::read(path)?;
    let checksum = sha256_hex(&bytes);
    let document: SnapshotDocument = serde_json::from_slice(&bytes)
        .map_err(|error| ProviderError::MalformedSnapshot(error.to_string()))?;
    validate_document(&document)?;
    Ok((document, checksum))
}

/// Validate a snapshot document.
///
/// # Errors
/// Returns [`ProviderError::MalformedSnapshot`] for any invalid field/candidate.
pub fn validate_document(document: &SnapshotDocument) -> Result<(), ProviderError> {
    if document.provider.trim().is_empty() || document.provider.len() > 100 {
        return Err(ProviderError::MalformedSnapshot(
            "provider name is blank or too long".to_owned(),
        ));
    }
    if document.snapshot_version.trim().is_empty() || document.snapshot_version.len() > 100 {
        return Err(ProviderError::MalformedSnapshot(
            "snapshot version is blank or too long".to_owned(),
        ));
    }
    if document.schema_version != SCHEMA_VERSION {
        return Err(ProviderError::MalformedSnapshot(format!(
            "unsupported schema version {:?}; expected {SCHEMA_VERSION}",
            document.schema_version
        )));
    }
    if document.candidates.len() > MAX_CANDIDATES {
        return Err(ProviderError::MalformedSnapshot(
            "too many candidates".to_owned(),
        ));
    }
    for candidate in &document.candidates {
        candidate.validate()?;
    }
    Ok(())
}

/// Activate a validated snapshot transactionally.
///
/// The replacement file is validated and checksummed before the transaction. If
/// any insert/commit step fails, the previous active snapshot remains active.
///
/// # Errors
/// Returns [`ProviderError`] for invalid/mismatched input or database failure.
pub async fn activate_snapshot(
    pool: &PgPool,
    path: &Path,
    provider: &str,
    snapshot_version: &str,
) -> Result<PublicId<kind::ProviderSnapshot>, ProviderError> {
    let (document, checksum) = load_snapshot(path)?;
    if document.provider != provider {
        return Err(ProviderError::SnapshotMismatch(format!(
            "file names provider {:?}, expected {provider:?}",
            document.provider
        )));
    }
    if document.snapshot_version != snapshot_version {
        return Err(ProviderError::SnapshotMismatch(format!(
            "file names version {:?}, expected {snapshot_version:?}",
            document.snapshot_version
        )));
    }
    let source_ref = path.to_string_lossy().to_string();
    if source_ref.trim().is_empty() || source_ref.len() > 1_000 {
        return Err(ProviderError::MalformedSnapshot(
            "snapshot source reference is blank or too long".to_owned(),
        ));
    }
    let public_id = PublicId::<kind::ProviderSnapshot>::generate();
    let mut tx = pool.begin().await?;
    sqlx::query(
        "UPDATE provider_snapshot SET status = 'retired', retired_at = now() \
         WHERE provider = $1 AND status = 'active'",
    )
    .bind(provider)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO provider_snapshot \
         (public_id, provider, snapshot_version, schema_version, checksum_sha256, \
          source_ref, status, activated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, 'active', now())",
    )
    .bind(public_id.as_uuid())
    .bind(provider)
    .bind(snapshot_version)
    .bind(&document.schema_version)
    .bind(&checksum)
    .bind(&source_ref)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(public_id)
}

/// Read the active snapshot for a provider.
///
/// # Errors
/// Returns [`ProviderError`] for database failure.
pub async fn active_snapshot(
    pool: &PgPool,
    provider: &str,
) -> Result<Option<ActiveSnapshot>, ProviderError> {
    let row: Option<(Uuid, String, String, String, String)> = sqlx::query_as(
        "SELECT public_id, provider, snapshot_version, schema_version, checksum_sha256 \
         FROM provider_snapshot WHERE provider = $1 AND status = 'active'",
    )
    .bind(provider)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(public_id, provider, snapshot_version, schema_version, checksum)| ActiveSnapshot {
            public_id: PublicId::from_uuid(public_id),
            provider,
            snapshot_version,
            schema_version,
            checksum,
        },
    ))
}

/// Look up candidates in a validated snapshot document.
///
/// Matching is exact on the normalized query key and optional artist/year
/// context; the provider never decides canonical identity. Results are bounded
/// and sorted by external id.
#[must_use]
pub fn lookup_snapshot(
    document: &SnapshotDocument,
    query: &ProviderQuery,
) -> Vec<ProviderCandidate> {
    let external = query
        .external_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let name_key = search_key(query.name.trim());
    let artist_key = query.artist.as_deref().and_then(search_key);
    let mut matches: Vec<ProviderCandidate> = document
        .candidates
        .iter()
        .filter(|candidate| candidate.entity == query.entity)
        .filter(|candidate| external.is_none_or(|external| candidate.external_id == external))
        .filter(|candidate| {
            external.is_some()
                || match (&name_key, search_key(&candidate.name)) {
                    (Some(query), Some(candidate)) => query.as_str() == candidate.as_str(),
                    _ => false,
                }
        })
        .filter(|candidate| {
            external.is_some() || artist_key.is_none() || {
                let candidate_key = candidate.artist.as_deref().and_then(search_key);
                candidate_key
                    .as_ref()
                    .zip(artist_key.as_ref())
                    .is_some_and(|(left, right)| left.as_str() == right.as_str())
            }
        })
        .filter(|candidate| {
            external.is_some()
                || query
                    .year
                    .is_none_or(|year| candidate.year.is_none_or(|value| value == year))
        })
        .cloned()
        .collect();
    matches.sort_by(|left, right| left.external_id.cmp(&right.external_id));
    matches.truncate(MAX_LOOKUP_CANDIDATES);
    matches
}

/// Look up through the durable cache, enforcing the shared request budget.
///
/// `call` performs the actual provider work only on a cache miss. Concurrent
/// identical misses may both call the provider; the cache then stores one result
/// and the duplicate caller receives the same normalized candidates.
///
/// # Errors
/// Returns [`ProviderError`] for invalid query, rate limit, provider or database
/// failure.
pub async fn lookup_cached<F, Fut>(
    pool: &PgPool,
    provider: &str,
    query: &ProviderQuery,
    snapshot_version: &str,
    policy: &ProviderPolicy,
    now: Timestamp,
    call: F,
) -> Result<LookupResult, ProviderError>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<Vec<ProviderCandidate>, ProviderError>>,
{
    query.validate()?;
    let key = query.cache_key();
    let now_ms = now.as_millis();
    if let Some((result, negative)) = cached(pool, provider, &key, snapshot_version, now_ms).await?
    {
        let candidates: Vec<ProviderCandidate> = serde_json::from_str(&result)
            .map_err(|error| ProviderError::MalformedSnapshot(error.to_string()))?;
        return Ok(LookupResult {
            candidates,
            snapshot_version: snapshot_version.to_owned(),
            cache_hit: true,
            negative,
        });
    }
    consume_budget(pool, provider, policy, now_ms).await?;
    let mut candidates = call().await?;
    candidates.truncate(MAX_LOOKUP_CANDIDATES);
    for candidate in &candidates {
        candidate.validate()?;
    }
    let serialized = serde_json::to_string(&candidates)
        .map_err(|error| ProviderError::MalformedSnapshot(error.to_string()))?;
    if serialized.len() > MAX_CACHE_RESULT_BYTES {
        return Err(ProviderError::MalformedSnapshot(
            "normalized cache result is too large".to_owned(),
        ));
    }
    let negative = candidates.is_empty();
    let ttl = if negative {
        policy.negative_ttl_ms
    } else {
        policy.positive_ttl_ms
    };
    let expires_at = now_ms.saturating_add(ttl.max(1));
    sqlx::query(
        "INSERT INTO provider_cache \
         (provider, query_key, snapshot_version, result, negative, expires_at, created_at) \
         VALUES ($1, $2, $3, $4, $5, to_timestamp($6::bigint / 1000.0), \
                 to_timestamp($7::bigint / 1000.0)) \
         ON CONFLICT (provider, query_key, snapshot_version) DO UPDATE \
         SET result = EXCLUDED.result, negative = EXCLUDED.negative, \
             expires_at = EXCLUDED.expires_at, created_at = EXCLUDED.created_at",
    )
    .bind(provider)
    .bind(&key)
    .bind(snapshot_version)
    .bind(&serialized)
    .bind(negative)
    .bind(i64::try_from(expires_at).unwrap_or(i64::MAX))
    .bind(i64::try_from(now_ms).unwrap_or(i64::MAX))
    .execute(pool)
    .await?;
    Ok(LookupResult {
        candidates,
        snapshot_version: snapshot_version.to_owned(),
        cache_hit: false,
        negative,
    })
}

async fn cached(
    pool: &PgPool,
    provider: &str,
    key: &str,
    snapshot_version: &str,
    now_ms: u64,
) -> Result<Option<(String, bool)>, ProviderError> {
    let row: Option<(String, bool)> = sqlx::query_as(
        "SELECT result, negative FROM provider_cache \
         WHERE provider = $1 AND query_key = $2 AND snapshot_version = $3 \
           AND expires_at > to_timestamp($4::bigint / 1000.0)",
    )
    .bind(provider)
    .bind(key)
    .bind(snapshot_version)
    .bind(i64::try_from(now_ms).unwrap_or(i64::MAX))
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

async fn consume_budget(
    pool: &PgPool,
    provider: &str,
    policy: &ProviderPolicy,
    now_ms: u64,
) -> Result<(), ProviderError> {
    if policy.max_requests == 0 || policy.window_ms == 0 {
        return Err(ProviderError::RateLimited {
            provider: provider.to_owned(),
        });
    }
    let window_start = (now_ms / policy.window_ms) * policy.window_ms;
    let row: Option<(i32,)> = sqlx::query_as(
        "INSERT INTO provider_budget (provider, window_start, requests) \
         VALUES ($1, to_timestamp($2::bigint / 1000.0), 1) \
         ON CONFLICT (provider, window_start) DO UPDATE \
         SET requests = provider_budget.requests + 1 \
         WHERE provider_budget.requests < $3 \
         RETURNING requests",
    )
    .bind(provider)
    .bind(i64::try_from(window_start).unwrap_or(i64::MAX))
    .bind(i64::from(policy.max_requests))
    .fetch_optional(pool)
    .await?;
    if row.is_none() {
        return Err(ProviderError::RateLimited {
            provider: provider.to_owned(),
        });
    }
    Ok(())
}

/// Remove expired cache rows.
///
/// # Errors
/// Returns [`ProviderError`] for database failure.
pub async fn purge_expired_cache(pool: &PgPool, now: Timestamp) -> Result<u64, ProviderError> {
    let removed = sqlx::query(
        "DELETE FROM provider_cache WHERE expires_at <= to_timestamp($1::bigint / 1000.0)",
    )
    .bind(i64::try_from(now.as_millis()).unwrap_or(i64::MAX))
    .execute(pool)
    .await?
    .rows_affected();
    Ok(removed)
}

/// Apply scoped negative/positive decisions to candidate external ids.
///
/// A rejected candidate is removed. This is the only place provider evidence is
/// filtered by an editor decision; the caller still decides canonical identity.
///
/// # Errors
/// Returns [`ProviderError`] for database failure.
pub async fn filter_rejected(
    pool: &PgPool,
    provider: &str,
    candidates: Vec<ProviderCandidate>,
    subject_kind: &str,
    subject_public_id: Uuid,
) -> Result<Vec<ProviderCandidate>, ProviderError> {
    let mut kept = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        let decision = correction::match_decision(
            pool,
            provider,
            &candidate.external_id,
            subject_kind,
            subject_public_id,
        )
        .await?;
        if decision.is_none_or(|decision| decision.decision != "reject") {
            kept.push(candidate);
        }
    }
    Ok(kept)
}

fn sha256_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push(char::from(HEX[usize::from(byte >> 4)]));
        out.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    out
}

/// A small timing helper for qualification-style provider measurements.
#[derive(Debug)]
pub struct ProviderTimer(Instant);

impl ProviderTimer {
    /// Start measuring.
    #[must_use]
    pub fn start() -> Self {
        Self(Instant::now())
    }

    /// Elapsed duration.
    #[must_use]
    pub fn elapsed(&self) -> Duration {
        self.0.elapsed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document() -> SnapshotDocument {
        SnapshotDocument {
            provider: "synthetic-local".to_owned(),
            snapshot_version: "2026-11-01".to_owned(),
            schema_version: SCHEMA_VERSION.to_owned(),
            candidates: vec![
                ProviderCandidate {
                    entity: ProviderEntity::Artist,
                    external_id: "artist-1".to_owned(),
                    name: "The Artist".to_owned(),
                    artist: None,
                    year: None,
                    duration_ms: None,
                },
                ProviderCandidate {
                    entity: ProviderEntity::Track,
                    external_id: "track-1".to_owned(),
                    name: "A Song".to_owned(),
                    artist: Some("The Artist".to_owned()),
                    year: Some(2001),
                    duration_ms: Some(180_000),
                },
                ProviderCandidate {
                    entity: ProviderEntity::Track,
                    external_id: "track-2".to_owned(),
                    name: "A Song".to_owned(),
                    artist: Some("Other Artist".to_owned()),
                    year: Some(1999),
                    duration_ms: Some(170_000),
                },
            ],
        }
    }

    #[test]
    fn snapshot_validation_accepts_typed_bounded_candidates() {
        validate_document(&document()).expect("valid");
    }

    #[test]
    fn unsupported_schema_and_bad_values_are_rejected() {
        let mut bad = document();
        bad.schema_version = "2".to_owned();
        assert!(matches!(
            validate_document(&bad),
            Err(ProviderError::MalformedSnapshot(_))
        ));
        let mut bad = document();
        bad.candidates[0].name = " \u{0} ".to_owned();
        assert!(validate_document(&bad).is_err());
        let mut bad = document();
        bad.candidates[0].year = Some(3000);
        assert!(validate_document(&bad).is_err());
        let mut bad = document();
        bad.candidates[0].duration_ms = Some(0);
        assert!(validate_document(&bad).is_err());
    }

    #[test]
    fn lookup_uses_normalized_name_artist_and_external_id() {
        let document = document();
        let query = ProviderQuery {
            entity: ProviderEntity::Track,
            name: "a song".to_owned(),
            artist: Some("the artist".to_owned()),
            year: Some(2001),
            external_id: None,
        };
        let matches = lookup_snapshot(&document, &query);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].external_id, "track-1");

        let by_id = ProviderQuery {
            external_id: Some("track-2".to_owned()),
            ..query
        };
        let matches = lookup_snapshot(&document, &by_id);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].external_id, "track-2");
    }

    #[test]
    fn lookup_does_not_match_a_different_artist() {
        let document = document();
        let query = ProviderQuery {
            entity: ProviderEntity::Track,
            name: "A Song".to_owned(),
            artist: Some("Nobody".to_owned()),
            year: None,
            external_id: None,
        };
        assert_eq!(lookup_snapshot(&document, &query).len(), 0);
    }
}

/// Convert a bounded `decentdb export --format=json` result into a validated
/// provider snapshot.
///
/// The adapter contract is a read-only table/view named
/// `melodee_provider_candidates` with the columns `entity`, `external_id`,
/// `name`, optional `artist`, optional `year` and optional `duration_ms`
/// (camelCase aliases are also accepted). Unknown columns are ignored; raw
/// provider bodies are never persisted.
///
/// # Errors
/// Returns [`ProviderError::MalformedSnapshot`] for oversized/unsupported JSON,
/// missing rows or invalid candidate facts.
pub fn from_decentdb_export(
    bytes: &[u8],
    provider: &str,
    snapshot_version: &str,
) -> Result<SnapshotDocument, ProviderError> {
    if bytes.len() as u64 > MAX_SNAPSHOT_BYTES {
        return Err(ProviderError::MalformedSnapshot(
            "decentdb export is too large".to_owned(),
        ));
    }
    let root: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|error| ProviderError::MalformedSnapshot(format!("decentdb JSON: {error}")))?;
    let rows = root
        .as_array()
        .or_else(|| root.get("rows").and_then(serde_json::Value::as_array))
        .or_else(|| {
            root.get("results")
                .and_then(serde_json::Value::as_array)
                .and_then(|results| results.first())
                .and_then(|result| result.get("rows"))
                .and_then(serde_json::Value::as_array)
        })
        .ok_or_else(|| {
            ProviderError::MalformedSnapshot(
                "decentdb export must be an array or contain rows".to_owned(),
            )
        })?;
    if rows.len() > MAX_CANDIDATES {
        return Err(ProviderError::MalformedSnapshot(
            "decentdb export has too many candidates".to_owned(),
        ));
    }
    let text = |row: &serde_json::Value, snake: &str, camel: &str| {
        row.get(snake)
            .or_else(|| row.get(camel))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    };
    let number = |row: &serde_json::Value, snake: &str, camel: &str| {
        row.get(snake)
            .or_else(|| row.get(camel))
            .and_then(serde_json::Value::as_u64)
    };
    let mut candidates = Vec::with_capacity(rows.len());
    for row in rows {
        let entity = match text(row, "entity", "entity").as_deref() {
            Some("artist") => ProviderEntity::Artist,
            Some("release") => ProviderEntity::Release,
            Some("track") => ProviderEntity::Track,
            _ => {
                return Err(ProviderError::MalformedSnapshot(
                    "decentdb row has an unknown entity".to_owned(),
                ));
            }
        };
        let external_id = text(row, "external_id", "externalId").ok_or_else(|| {
            ProviderError::MalformedSnapshot("decentdb row lacks external_id".to_owned())
        })?;
        let name = text(row, "name", "name").ok_or_else(|| {
            ProviderError::MalformedSnapshot("decentdb row lacks name".to_owned())
        })?;
        let year = number(row, "year", "year").and_then(|value| u16::try_from(value).ok());
        candidates.push(ProviderCandidate {
            entity,
            external_id,
            name,
            artist: text(row, "artist", "artist"),
            year,
            duration_ms: number(row, "duration_ms", "durationMs"),
        });
    }
    let document = SnapshotDocument {
        provider: provider.to_owned(),
        snapshot_version: snapshot_version.to_owned(),
        schema_version: SCHEMA_VERSION.to_owned(),
        candidates,
    };
    validate_document(&document)?;
    Ok(document)
}

#[cfg(test)]
mod decentdb_import_tests {
    use super::*;

    #[test]
    fn decentdb_export_rows_become_validated_candidates() {
        let bytes = r#"{
          "rows": [
            {"entity":"artist","external_id":"mbid-1","name":"Sigur Rós","year":1994},
            {"entity":"track","externalId":"mbid-2","name":"Hoppípolla","artist":"Sigur Rós","duration_ms":263000}
          ]
        }"#
        .as_bytes();
        let document = from_decentdb_export(bytes, "musicbrainz", "2026-11-01").expect("import");
        assert_eq!(document.candidates.len(), 2);
        assert_eq!(document.candidates[0].entity, ProviderEntity::Artist);
        assert_eq!(document.candidates[1].entity, ProviderEntity::Track);
        assert_eq!(document.candidates[1].duration_ms, Some(263_000));
        validate_document(&document).expect("valid");
    }

    #[test]
    fn decentdb_export_rejects_unknown_entity_and_missing_fields() {
        let unknown = br#"[{"entity":"album","external_id":"x","name":"X"}]"#;
        assert!(from_decentdb_export(unknown, "musicbrainz", "v1").is_err());
        let missing = br#"[{"entity":"artist","name":"X"}]"#;
        assert!(from_decentdb_export(missing, "musicbrainz", "v1").is_err());
    }
}

/// Read-only `DecentDB` CLI adapter.
///
/// The database must expose the `melodee_provider_candidates` view/table
/// documented in `docs/decentdb-adapter.md`. The adapter invokes `decentdb exec`
/// with bound positional parameters and returns validated candidates; it does not
/// write to the database or cache raw output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecentDbAdapter {
    /// `decentdb` executable.
    pub executable: std::path::PathBuf,
    /// Database file path.
    pub database: std::path::PathBuf,
    /// Hard subprocess bound.
    pub timeout_ms: u64,
}

impl DecentDbAdapter {
    /// Query the candidate view.
    ///
    /// # Errors
    /// Returns [`ProviderError`] for invalid queries, missing tools, timeouts or
    /// malformed rows.
    pub fn lookup(&self, query: &ProviderQuery) -> Result<Vec<ProviderCandidate>, ProviderError> {
        query.validate()?;
        let sql = "SELECT entity, external_id, name, artist, year, duration_ms \
                   FROM melodee_provider_candidates \
                   WHERE entity = ? AND (external_id = ? OR lower(name) = lower(?)) LIMIT 50";
        let mut command = std::process::Command::new(&self.executable);
        command
            .arg("exec")
            .arg(format!("--db={}", self.database.display()))
            .arg("--format=json")
            .arg(format!("--sql={sql}"))
            .arg(format!("--params=text:{}", query.entity.as_str()))
            .arg(format!(
                "--params=text:{}",
                query.external_id.as_deref().unwrap_or_default()
            ))
            .arg(format!("--params=text:{}", query.name))
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let output = crate::subprocess::run(
            command,
            crate::subprocess::OutputLimits {
                stdout: 4 * 1024 * 1024,
                stderr: 64 * 1024,
            },
            std::time::Duration::from_millis(self.timeout_ms.max(1)),
            &|| false,
        )
        .map_err(|error| match error {
            crate::subprocess::BoundedError::Timeout => {
                ProviderError::Io("decentdb query timed out".to_owned())
            }
            other => ProviderError::Io(format!("decentdb bounded execution: {other:?}")),
        })?;
        if output.truncated {
            return Err(ProviderError::Io(
                "decentdb output exceeded the bounded retention limit".to_owned(),
            ));
        }
        if !output.status.success() {
            return Err(ProviderError::Io(format!(
                "decentdb exited {}",
                output.status
            )));
        }
        let document = from_decentdb_export(&output.stdout, "musicbrainz", "decentdb-cli")?;
        Ok(document
            .candidates
            .into_iter()
            .filter(|candidate| {
                let external = query
                    .external_id
                    .as_ref()
                    .is_none_or(|id| &candidate.external_id == id);
                let artist = query
                    .artist
                    .as_ref()
                    .is_none_or(|artist| candidate.artist.as_ref() == Some(artist));
                candidate.entity == query.entity && external && artist
            })
            .take(MAX_LOOKUP_CANDIDATES)
            .collect())
    }
}

#[cfg(test)]
mod decentdb_adapter_tests {
    use super::*;

    #[test]
    fn cli_adapter_invokes_the_export_contract_and_filters_candidates() {
        let dir = std::env::temp_dir().join(format!(
            "melodee-decentdb-{}-{}",
            std::process::id(),
            PublicId::<kind::StorageVolume>::generate()
        ));
        std::fs::create_dir_all(&dir).expect("temp");
        let executable = dir.join("decentdb");
        std::fs::write(
            &executable,
            "#!/bin/sh\ncat <<'JSON'\n{\"rows\":[{\"entity\":\"artist\",\"external_id\":\"mb-1\",\"name\":\"Sigur Rós\"},{\"entity\":\"track\",\"external_id\":\"mb-2\",\"name\":\"Other\"}]}\nJSON\n",
        )
        .expect("script");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut permissions = std::fs::metadata(&executable)
                .expect("metadata")
                .permissions();
            permissions.set_mode(0o755);
            std::fs::set_permissions(&executable, permissions).expect("chmod");
        }
        let adapter = DecentDbAdapter {
            executable,
            database: dir.join("musicbrainz.ddb"),
            timeout_ms: 5_000,
        };
        let query = ProviderQuery {
            entity: ProviderEntity::Artist,
            name: "Sigur Rós".to_owned(),
            artist: None,
            year: None,
            external_id: None,
        };
        let candidates = adapter.lookup(&query).expect("lookup");
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].name, "Sigur Rós");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
