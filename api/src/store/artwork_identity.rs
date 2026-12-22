//! Proposed, expiring identity evidence used only for bounded provider
//! resolution. Accepted canonical identifiers live in the distinct
//! artist/release external-identifier tables and are never written here.

use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::store::StoreError;

/// One proposed resolution row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposedIdentity {
    /// Stable evidence status: `proposed`, `ambiguous` or `no_match`.
    pub status: String,
    /// Proposed `MusicBrainz` Artist id.
    pub artist_mbid: Option<String>,
    /// Proposed `MusicBrainz` Release id.
    pub release_mbid: Option<String>,
    /// Proposed `MusicBrainz` Release Group id.
    pub release_group_mbid: Option<String>,
    /// Proposed Wikidata entity id.
    pub wikidata_qid: Option<String>,
    /// Safe resolution evidence.
    pub evidence: String,
    /// Expiry epoch milliseconds.
    pub expires_at_ms: i64,
}

/// Load unexpired evidence for the owner and current metadata fingerprint.
#[derive(sqlx::FromRow)]
struct ResolutionRow {
    provider: String,
    metadata_fingerprint: String,
    status: String,
    artist_mbid: Option<String>,
    release_mbid: Option<String>,
    release_group_mbid: Option<String>,
    wikidata_qid: Option<String>,
    evidence: String,
    expires_at_ms: i64,
}

/// Load unexpired evidence for the owner and current metadata fingerprint.
pub async fn load(
    pool: &PgPool,
    owner_kind: &str,
    owner_public_id: Uuid,
    metadata_fingerprint: &str,
    now_ms: i64,
) -> Result<Option<ProposedIdentity>, StoreError> {
    let row: Option<ResolutionRow> = sqlx::query_as(
        "SELECT provider, metadata_fingerprint, status, artist_mbid, release_mbid, \
                release_group_mbid, wikidata_qid, evidence, \
                (EXTRACT(EPOCH FROM expires_at) * 1000)::bigint AS expires_at_ms \
         FROM artwork_identity_resolution \
         WHERE owner_kind = $1 AND owner_public_id = $2 AND metadata_fingerprint = $3 \
           AND expires_at > to_timestamp($4::bigint / 1000.0)",
    )
    .bind(owner_kind)
    .bind(owner_public_id)
    .bind(metadata_fingerprint)
    .bind(now_ms)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| ProposedIdentity {
        status: row.status,
        artist_mbid: row.artist_mbid,
        release_mbid: row.release_mbid,
        release_group_mbid: row.release_group_mbid,
        wikidata_qid: row.wikidata_qid,
        evidence: row.evidence,
        expires_at_ms: row.expires_at_ms,
    }))
}

/// Latest proposed evidence for one owner, including expired evidence for
/// visibility and audit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentIdentityResolution {
    /// Resolver id.
    pub provider: String,
    /// Metadata fingerprint the evidence was computed from.
    pub metadata_fingerprint: String,
    /// Evidence status.
    pub status: String,
    /// Proposed `MusicBrainz` Artist id.
    pub artist_mbid: Option<String>,
    /// Proposed `MusicBrainz` Release id.
    pub release_mbid: Option<String>,
    /// Proposed `MusicBrainz` Release Group id.
    pub release_group_mbid: Option<String>,
    /// Proposed Wikidata entity id.
    pub wikidata_qid: Option<String>,
    /// Safe evidence text.
    pub evidence: String,
    /// Expiry epoch milliseconds.
    pub expires_at_ms: i64,
}

/// Load the owner's latest evidence, even when expired.
pub async fn current(
    pool: &PgPool,
    owner_kind: &str,
    owner_public_id: Uuid,
) -> Result<Option<CurrentIdentityResolution>, StoreError> {
    let row: Option<ResolutionRow> = sqlx::query_as(
        "SELECT provider, metadata_fingerprint, status, artist_mbid, release_mbid, \
                release_group_mbid, wikidata_qid, evidence, \
                (EXTRACT(EPOCH FROM expires_at) * 1000)::bigint AS expires_at_ms \
         FROM artwork_identity_resolution \
         WHERE owner_kind = $1 AND owner_public_id = $2",
    )
    .bind(owner_kind)
    .bind(owner_public_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| CurrentIdentityResolution {
        provider: row.provider,
        metadata_fingerprint: row.metadata_fingerprint,
        status: row.status,
        artist_mbid: row.artist_mbid,
        release_mbid: row.release_mbid,
        release_group_mbid: row.release_group_mbid,
        wikidata_qid: row.wikidata_qid,
        evidence: row.evidence,
        expires_at_ms: row.expires_at_ms,
    }))
}

/// Replace the owner's proposed evidence row. This does not write accepted
/// external identifiers or alter canonical catalog metadata.
pub async fn save(
    pool: &PgPool,
    owner_kind: &str,
    owner_public_id: Uuid,
    metadata_fingerprint: &str,
    status: &str,
    identity: &ProposedIdentity,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO artwork_identity_resolution \
            (owner_kind, owner_public_id, metadata_fingerprint, provider, status, \
             artist_mbid, release_mbid, release_group_mbid, wikidata_qid, evidence, \
             expires_at, updated_at) \
         VALUES ($1, $2, $3, 'musicbrainz', $4, $5, $6, $7, $8, $9, \
                 to_timestamp($10::bigint / 1000.0), now()) \
         ON CONFLICT (owner_kind, owner_public_id) DO UPDATE SET \
            metadata_fingerprint = EXCLUDED.metadata_fingerprint, \
            provider = EXCLUDED.provider, \
            status = EXCLUDED.status, \
            artist_mbid = EXCLUDED.artist_mbid, \
            release_mbid = EXCLUDED.release_mbid, \
            release_group_mbid = EXCLUDED.release_group_mbid, \
            wikidata_qid = EXCLUDED.wikidata_qid, \
            evidence = EXCLUDED.evidence, \
            expires_at = EXCLUDED.expires_at, \
            updated_at = now()",
    )
    .bind(owner_kind)
    .bind(owner_public_id)
    .bind(metadata_fingerprint)
    .bind(status)
    .bind(identity.artist_mbid.as_deref())
    .bind(identity.release_mbid.as_deref())
    .bind(identity.release_group_mbid.as_deref())
    .bind(identity.wikidata_qid.as_deref())
    .bind(&identity.evidence)
    .bind(identity.expires_at_ms)
    .execute(pool)
    .await?;
    Ok(())
}
