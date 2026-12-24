//! PostgreSQL persistence for Artist-to-Artist relationships (ADR-0063).
//!
//! Stores factual associations between independently retained canonical Artists,
//! preserves multi-source provenance in `artist_relationship_evidence`, enforces
//! verification-state conflict rules during merges, and writes `operations_audit`
//! entries for every administrative mutation.

use melodee_domain::artist_relationship::{
    EvidenceSourceKind, PartialDate, RelationshipType, VerificationStatus,
};
use melodee_domain::public_id::{PublicId, kind};
use sqlx::types::Uuid;
use sqlx::{PgPool, Postgres, Row, Transaction};

use super::{StoreError, is_constraint, operations};

/// One provenance evidence row attached to a relationship.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationshipEvidenceRow {
    /// Internal row ID.
    pub id: i64,
    /// Evidence source kind (`admin`, `phase1_candidate_import`, `musicbrainz`, `discogs`, `other`).
    pub source_kind: String,
    /// Optional external/import reference.
    pub source_ref: Option<String>,
    /// Human-readable evidence summary.
    pub evidence_summary: String,
    /// Optional confidence marker.
    pub confidence: Option<String>,
    /// Optional actor who recorded the evidence.
    pub recorded_by: Option<String>,
    /// Creation timestamp (epoch milliseconds).
    pub created_at_millis: i64,
}

/// One relationship viewed from a specific Artist's perspective.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistRelationshipView {
    /// Stable public UUID of the relationship.
    pub public_id: PublicId<kind::ArtistRelationship>,
    /// `"outgoing"`, `"incoming"`, or `"symmetric"`.
    pub direction: String,
    /// Canonical relationship type token.
    pub relationship_type: String,
    /// Human-readable directional label (e.g. `"Member of"`, `"Has member"`, `"Former member of"`).
    pub label: String,
    /// Source Artist public UUID.
    pub source_artist_id: PublicId<kind::Artist>,
    /// Target Artist public UUID.
    pub target_artist_id: PublicId<kind::Artist>,
    /// The other Artist's public UUID (from the queried Artist's perspective).
    pub related_artist_id: PublicId<kind::Artist>,
    /// The other Artist's display name.
    pub related_artist_name: String,
    /// Whether the related Artist is currently retired.
    pub related_artist_retired: bool,
    /// Optional start date.
    pub start: PartialDate,
    /// Optional end date.
    pub end: PartialDate,
    /// Whether the relationship has ended (may be `true` even when `end.year` is `None`).
    pub ended: bool,
    /// Verification status (`unverified`, `verified`, `rejected`).
    pub verification_status: String,
    /// Actor who last verified/rejected the relationship.
    pub verified_by: Option<String>,
    /// Timestamp of verification/rejection (epoch milliseconds).
    pub verified_at_millis: Option<i64>,
    /// Optional administrative notes.
    pub notes: Option<String>,
    /// Creation timestamp (epoch milliseconds).
    pub created_at_millis: i64,
    /// Last update timestamp (epoch milliseconds).
    pub updated_at_millis: i64,
    /// Attached provenance evidence rows (populated on admin reads).
    pub evidence: Vec<RelationshipEvidenceRow>,
}

/// Input for creating an Artist Relationship.
#[derive(Debug, Clone)]
pub struct CreateRelationshipInput {
    /// Source Artist public UUID.
    pub source_artist_id: PublicId<kind::Artist>,
    /// Target Artist public UUID.
    pub target_artist_id: PublicId<kind::Artist>,
    /// Relationship type.
    pub relationship_type: RelationshipType,
    /// Optional start date.
    pub start: PartialDate,
    /// Optional end date.
    pub end: PartialDate,
    /// Whether the relationship has ended.
    pub ended: bool,
    /// Initial verification status (defaults to `Unverified`; admin may pass `Verified`).
    pub verification_status: VerificationStatus,
    /// Optional administrative notes.
    pub notes: Option<String>,
    /// Initial evidence source kind.
    pub evidence_source_kind: EvidenceSourceKind,
    /// Optional evidence source reference.
    pub evidence_source_ref: Option<String>,
    /// Required evidence summary.
    pub evidence_summary: String,
    /// Optional evidence confidence.
    pub evidence_confidence: Option<String>,
}

/// Patch input for updating an existing Artist Relationship.
#[derive(Debug, Clone, Default)]
pub struct UpdateRelationshipInput {
    /// Optional replacement start date (`Some(date)` updates; `None` leaves unchanged).
    pub start: Option<PartialDate>,
    /// Optional replacement end date.
    pub end: Option<PartialDate>,
    /// Optional ended flag update.
    pub ended: Option<bool>,
    /// Optional verification status transition.
    pub verification_status: Option<VerificationStatus>,
    /// Optional notes update (`Some(None)` clears notes; `Some(Some(s))` sets notes).
    pub notes: Option<Option<String>>,
    /// Optional additional evidence summary to append.
    pub append_evidence_summary: Option<String>,
    /// Evidence source kind when appending evidence.
    pub append_evidence_source_kind: Option<EvidenceSourceKind>,
    /// Evidence source ref when appending evidence.
    pub append_evidence_source_ref: Option<String>,
    /// When `true`, automated callers cannot overwrite `verified` or `rejected` status.
    pub automated_enrichment: bool,
}

async fn resolve_live_artist(
    tx: &mut Transaction<'_, Postgres>,
    public_id: PublicId<kind::Artist>,
) -> Result<(i64, Uuid, Option<String>), StoreError> {
    let row: Option<(i64, Uuid, Option<String>, bool)> = sqlx::query_as(
        "SELECT id, public_id, system_key, retired_at IS NOT NULL \
         FROM artist WHERE public_id = $1",
    )
    .bind(public_id.as_uuid())
    .fetch_optional(&mut **tx)
    .await?;
    let Some((id, pub_id, system_key, retired)) = row else {
        return Err(StoreError::NotFound);
    };
    if retired {
        return Err(StoreError::InvalidInput(
            "retired Artist cannot participate in a new relationship".to_owned(),
        ));
    }
    if system_key.is_some() {
        return Err(StoreError::ReservedArtistProtected);
    }
    Ok((id, pub_id, system_key))
}

async fn load_evidence_for_ids(
    pool: &PgPool,
    rel_ids: &[i64],
) -> Result<std::collections::HashMap<i64, Vec<RelationshipEvidenceRow>>, StoreError> {
    let mut map: std::collections::HashMap<i64, Vec<RelationshipEvidenceRow>> =
        std::collections::HashMap::new();
    if rel_ids.is_empty() {
        return Ok(map);
    }
    let rows = sqlx::query(
        "SELECT id, relationship_id, source_kind, source_ref, evidence_summary, confidence, \
                recorded_by, (EXTRACT(EPOCH FROM created_at) * 1000)::bigint AS created_ms \
         FROM artist_relationship_evidence \
         WHERE relationship_id = ANY($1) \
         ORDER BY created_at ASC, id ASC",
    )
    .bind(rel_ids)
    .fetch_all(pool)
    .await?;
    for row in rows {
        let rel_id: i64 = row.get("relationship_id");
        map.entry(rel_id)
            .or_default()
            .push(RelationshipEvidenceRow {
                id: row.get("id"),
                source_kind: row.get("source_kind"),
                source_ref: row.get("source_ref"),
                evidence_summary: row.get("evidence_summary"),
                confidence: row.get("confidence"),
                recorded_by: row.get("recorded_by"),
                created_at_millis: row.get("created_ms"),
            });
    }
    Ok(map)
}

/// List relationships for one Artist (both outgoing and incoming directions).
///
/// When `verified_only` is `true` (listener reads), only `verification_status = 'verified'`
/// rows referencing non-retired related Artists are returned, without admin evidence details.
///
/// # Errors
/// Returns [`StoreError::NotFound`] if the Artist does not exist or [`StoreError::Database`].
pub async fn list_for_artist(
    pool: &PgPool,
    artist_public_id: PublicId<kind::Artist>,
    verified_only: bool,
    include_evidence: bool,
) -> Result<Vec<ArtistRelationshipView>, StoreError> {
    let artist_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM artist WHERE public_id = $1 AND ($2::bool = FALSE OR retired_at IS NULL)",
    )
    .bind(artist_public_id.as_uuid())
    .bind(verified_only)
    .fetch_optional(pool)
    .await?;
    let Some(artist_id) = artist_id else {
        return Err(StoreError::NotFound);
    };

    let rows = sqlx::query(
        "SELECT r.id, r.public_id, r.relationship_type, \
                r.start_year, r.start_month, r.start_day, \
                r.end_year, r.end_month, r.end_day, r.ended, \
                r.verification_status, r.verified_by, \
                (EXTRACT(EPOCH FROM r.verified_at) * 1000)::bigint AS verified_ms, \
                r.notes, \
                (EXTRACT(EPOCH FROM r.created_at) * 1000)::bigint AS created_ms, \
                (EXTRACT(EPOCH FROM r.updated_at) * 1000)::bigint AS updated_ms, \
                src.public_id AS src_pub, tgt.public_id AS tgt_pub, \
                CASE WHEN r.source_artist_id = $1 THEN tgt.public_id ELSE src.public_id END AS rel_pub, \
                CASE WHEN r.source_artist_id = $1 THEN tgt.display_name ELSE src.display_name END AS rel_name, \
                CASE WHEN r.source_artist_id = $1 THEN (tgt.retired_at IS NOT NULL) ELSE (src.retired_at IS NOT NULL) END AS rel_retired, \
                (r.source_artist_id = $1) AS is_outgoing \
         FROM artist_relationship r \
         JOIN artist src ON src.id = r.source_artist_id \
         JOIN artist tgt ON tgt.id = r.target_artist_id \
         WHERE (r.source_artist_id = $1 OR r.target_artist_id = $1) \
           AND ($2::bool = FALSE OR (r.verification_status = 'verified' \
                AND src.retired_at IS NULL AND tgt.retired_at IS NULL)) \
         ORDER BY r.relationship_type, \
                  (CASE WHEN r.source_artist_id = $1 THEN tgt.display_name ELSE src.display_name END) COLLATE \"C\", \
                  r.public_id",
    )
    .bind(artist_id)
    .bind(verified_only)
    .fetch_all(pool)
    .await?;

    let rel_ids: Vec<i64> = rows.iter().map(|r| r.get::<i64, _>("id")).collect();
    let mut evidence_map = if include_evidence {
        load_evidence_for_ids(pool, &rel_ids).await?
    } else {
        std::collections::HashMap::new()
    };

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let id: i64 = row.get("id");
        let rel_type_str: String = row.get("relationship_type");
        let rel_type = RelationshipType::parse(&rel_type_str).map_err(StoreError::InvalidInput)?;
        let ended: bool = row.get("ended");
        let is_outgoing: bool = row.get("is_outgoing");
        let (direction, label) = if rel_type.is_symmetric() {
            (
                "symmetric".to_owned(),
                rel_type.forward_label(ended).to_owned(),
            )
        } else if is_outgoing {
            (
                "outgoing".to_owned(),
                rel_type.forward_label(ended).to_owned(),
            )
        } else {
            (
                "incoming".to_owned(),
                rel_type.inverse_label(ended).to_owned(),
            )
        };
        out.push(ArtistRelationshipView {
            public_id: PublicId::from_uuid(row.get("public_id")),
            direction,
            relationship_type: rel_type_str,
            label,
            source_artist_id: PublicId::from_uuid(row.get("src_pub")),
            target_artist_id: PublicId::from_uuid(row.get("tgt_pub")),
            related_artist_id: PublicId::from_uuid(row.get("rel_pub")),
            related_artist_name: row.get("rel_name"),
            related_artist_retired: row.get("rel_retired"),
            start: PartialDate {
                year: row.get("start_year"),
                month: row.get("start_month"),
                day: row.get("start_day"),
            },
            end: PartialDate {
                year: row.get("end_year"),
                month: row.get("end_month"),
                day: row.get("end_day"),
            },
            ended,
            verification_status: row.get("verification_status"),
            verified_by: row.get("verified_by"),
            verified_at_millis: row.get("verified_ms"),
            notes: row.get("notes"),
            created_at_millis: row.get("created_ms"),
            updated_at_millis: row.get("updated_ms"),
            evidence: evidence_map.remove(&id).unwrap_or_default(),
        });
    }
    Ok(out)
}

/// Create a factual Artist-to-Artist relationship with initial provenance evidence.
///
/// Canonicalizes `(source_artist_id, target_artist_id)` order when `relationship_type`
/// is symmetric (`collaborates_with`), validates calendar dates and range, and writes
/// an `operations_audit` entry (`artist_relationship.created`).
///
/// # Errors
/// Returns [`StoreError`] on validation failure, duplicate period, or database error.
#[allow(clippy::too_many_lines)]
pub async fn create_relationship(
    pool: &PgPool,
    input: &CreateRelationshipInput,
    actor: &str,
) -> Result<ArtistRelationshipView, StoreError> {
    if actor.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "actor must not be blank".to_owned(),
        ));
    }
    if input.evidence_summary.chars().count() > 2000 {
        return Err(StoreError::InvalidInput(
            "evidence_summary must be at most 2000 characters".to_owned(),
        ));
    }
    PartialDate::validate_range(input.start, input.end).map_err(StoreError::InvalidInput)?;
    let ended = input.ended || input.end.year.is_some();

    let mut tx = pool.begin().await?;
    let (mut src_id, mut src_pub, _) = resolve_live_artist(&mut tx, input.source_artist_id).await?;
    let (mut tgt_id, mut tgt_pub, _) = resolve_live_artist(&mut tx, input.target_artist_id).await?;
    if src_id == tgt_id {
        return Err(StoreError::InvalidInput(
            "an Artist cannot have a relationship with itself".to_owned(),
        ));
    }
    if input.relationship_type.is_symmetric() && src_id > tgt_id {
        core::mem::swap(&mut src_id, &mut tgt_id);
        core::mem::swap(&mut src_pub, &mut tgt_pub);
    }

    let rel_public = PublicId::<kind::ArtistRelationship>::generate();
    let verified_by = if input.verification_status == VerificationStatus::Unverified {
        None
    } else {
        Some(actor.trim())
    };
    let set_verified_at = input.verification_status != VerificationStatus::Unverified;

    let inserted = sqlx::query_scalar::<_, i64>(
        "INSERT INTO artist_relationship ( \
            public_id, source_artist_id, target_artist_id, relationship_type, \
            start_year, start_month, start_day, end_year, end_month, end_day, ended, \
            verification_status, verified_by, verified_at, notes \
         ) VALUES ( \
            $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, \
            CASE WHEN $14::bool THEN now() ELSE NULL END, $15 \
         ) RETURNING id",
    )
    .bind(rel_public.as_uuid())
    .bind(src_id)
    .bind(tgt_id)
    .bind(input.relationship_type.as_str())
    .bind(input.start.year)
    .bind(input.start.month)
    .bind(input.start.day)
    .bind(input.end.year)
    .bind(input.end.month)
    .bind(input.end.day)
    .bind(ended)
    .bind(input.verification_status.as_str())
    .bind(verified_by)
    .bind(set_verified_at)
    .bind(input.notes.as_deref())
    .fetch_one(&mut *tx)
    .await
    .map_err(|error| {
        if is_constraint(&error, &["artist_relationship_period_unique"]) {
            StoreError::InvalidInput(
                "an equivalent Artist relationship for this period already exists".to_owned(),
            )
        } else {
            StoreError::Database(error)
        }
    })?;

    let trimmed_summary = input.evidence_summary.trim();
    if !trimmed_summary.is_empty() {
        sqlx::query(
            "INSERT INTO artist_relationship_evidence \
             (relationship_id, source_kind, source_ref, evidence_summary, confidence, recorded_by) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(inserted)
        .bind(input.evidence_source_kind.as_str())
        .bind(input.evidence_source_ref.as_deref())
        .bind(trimmed_summary)
        .bind(input.evidence_confidence.as_deref())
        .bind(actor.trim())
        .execute(&mut *tx)
        .await?;
    }

    let detail = format!(
        "type={} source={} target={} status={} source_kind={}",
        input.relationship_type.as_str(),
        src_pub,
        tgt_pub,
        input.verification_status.as_str(),
        input.evidence_source_kind.as_str()
    );
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        "artist_relationship.created",
        &format!("artist_relationship:{}", rel_public.as_uuid()),
        &detail,
    )
    .await?;

    tx.commit().await?;

    let items = list_for_artist(pool, input.source_artist_id, false, true).await?;
    items
        .into_iter()
        .find(|item| item.public_id == rel_public)
        .ok_or(StoreError::NotFound)
}

/// Update an existing Artist Relationship (dates, ended flag, notes, verification status).
///
/// Automated enrichment (`automated_enrichment = true`) is prohibited from overwriting
/// `verified` or `rejected` administrative decisions (ADR-0063-C08).
///
/// # Errors
/// Returns [`StoreError`] when not found, invalid dates, duplicate period, or database error.
#[allow(clippy::too_many_lines)]
pub async fn update_relationship(
    pool: &PgPool,
    relationship_public_id: PublicId<kind::ArtistRelationship>,
    patch: &UpdateRelationshipInput,
    actor: &str,
) -> Result<ArtistRelationshipView, StoreError> {
    if actor.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "actor must not be blank".to_owned(),
        ));
    }
    let mut tx = pool.begin().await?;
    let current = sqlx::query(
        "SELECT r.id, r.source_artist_id, src.public_id AS src_pub, \
                r.start_year, r.start_month, r.start_day, \
                r.end_year, r.end_month, r.end_day, r.ended, \
                r.verification_status, r.notes \
         FROM artist_relationship r \
         JOIN artist src ON src.id = r.source_artist_id \
         WHERE r.public_id = $1 FOR UPDATE OF r",
    )
    .bind(relationship_public_id.as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = current else {
        return Err(StoreError::NotFound);
    };
    let rel_id: i64 = row.get("id");
    let src_pub: Uuid = row.get("src_pub");
    let cur_start = PartialDate {
        year: row.get("start_year"),
        month: row.get("start_month"),
        day: row.get("start_day"),
    };
    let cur_end = PartialDate {
        year: row.get("end_year"),
        month: row.get("end_month"),
        day: row.get("end_day"),
    };
    let cur_ended: bool = row.get("ended");
    let cur_status_str: String = row.get("verification_status");
    let cur_status =
        VerificationStatus::parse(&cur_status_str).map_err(StoreError::InvalidInput)?;
    let cur_notes: Option<String> = row.get("notes");

    let new_start = patch.start.unwrap_or(cur_start);
    let new_end = patch.end.unwrap_or(cur_end);
    PartialDate::validate_range(new_start, new_end).map_err(StoreError::InvalidInput)?;
    let new_ended = patch.ended.unwrap_or(cur_ended) || new_end.year.is_some();

    let new_status = if let Some(requested) = patch.verification_status {
        if patch.automated_enrichment
            && matches!(
                cur_status,
                VerificationStatus::Verified | VerificationStatus::Rejected
            )
            && requested != cur_status
        {
            return Err(StoreError::InvalidInput(
                "automated enrichment cannot overwrite an administrative verification decision"
                    .to_owned(),
            ));
        }
        requested
    } else {
        cur_status
    };
    let new_notes = match &patch.notes {
        Some(v) => v.clone(),
        None => cur_notes,
    };

    let status_changed = new_status != cur_status;
    sqlx::query(
        "UPDATE artist_relationship \
         SET start_year = $2, start_month = $3, start_day = $4, \
             end_year = $5, end_month = $6, end_day = $7, ended = $8, \
             verification_status = $9, \
             verified_by = CASE WHEN $10::bool THEN (CASE WHEN $9 = 'unverified' THEN NULL ELSE $11 END) ELSE verified_by END, \
             verified_at = CASE WHEN $10::bool THEN (CASE WHEN $9 = 'unverified' THEN NULL ELSE now() END) ELSE verified_at END, \
             notes = $12, updated_at = now() \
         WHERE id = $1",
    )
    .bind(rel_id)
    .bind(new_start.year)
    .bind(new_start.month)
    .bind(new_start.day)
    .bind(new_end.year)
    .bind(new_end.month)
    .bind(new_end.day)
    .bind(new_ended)
    .bind(new_status.as_str())
    .bind(status_changed)
    .bind(actor.trim())
    .bind(new_notes.as_deref())
    .execute(&mut *tx)
    .await
    .map_err(|error| {
        if is_constraint(&error, &["artist_relationship_period_unique"]) {
            StoreError::InvalidInput(
                "updating dates would collide with an existing relationship period".to_owned(),
            )
        } else {
            StoreError::Database(error)
        }
    })?;

    if let Some(summary) = &patch.append_evidence_summary
        && !summary.trim().is_empty()
    {
        sqlx::query(
            "INSERT INTO artist_relationship_evidence \
             (relationship_id, source_kind, source_ref, evidence_summary, recorded_by) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(rel_id)
        .bind(
            patch
                .append_evidence_source_kind
                .unwrap_or(EvidenceSourceKind::Admin)
                .as_str(),
        )
        .bind(patch.append_evidence_source_ref.as_deref())
        .bind(summary.trim())
        .bind(actor.trim())
        .execute(&mut *tx)
        .await?;
    }

    let action = match (status_changed, new_status) {
        (true, VerificationStatus::Verified) => "artist_relationship.verified",
        (true, VerificationStatus::Rejected) => "artist_relationship.rejected",
        _ => "artist_relationship.updated",
    };
    let detail = format!("status={} ended={}", new_status.as_str(), new_ended);
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        action,
        &format!("artist_relationship:{}", relationship_public_id.as_uuid()),
        &detail,
    )
    .await?;

    tx.commit().await?;

    let items = list_for_artist(pool, PublicId::from_uuid(src_pub), false, true).await?;
    items
        .into_iter()
        .find(|item| item.public_id == relationship_public_id)
        .ok_or(StoreError::NotFound)
}

/// Delete an Artist Relationship without modifying either Artist's releases, artwork,
/// metadata, or listener state (ADR-0063-C07).
///
/// # Errors
/// Returns [`StoreError::NotFound`] or [`StoreError::Database`].
pub async fn delete_relationship(
    pool: &PgPool,
    relationship_public_id: PublicId<kind::ArtistRelationship>,
    actor: &str,
) -> Result<(), StoreError> {
    if actor.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "actor must not be blank".to_owned(),
        ));
    }
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "DELETE FROM artist_relationship WHERE public_id = $1 \
         RETURNING relationship_type, verification_status",
    )
    .bind(relationship_public_id.as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        return Err(StoreError::NotFound);
    };
    let rel_type: String = row.get("relationship_type");
    let status: String = row.get("verification_status");
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        "artist_relationship.deleted",
        &format!("artist_relationship:{}", relationship_public_id.as_uuid()),
        &format!("type={rel_type} status={status}"),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Returns `true` when a `verified` relationship connects `artist_a` and `artist_b`,
/// blocking any merge between them (ADR-0063-C05).
///
/// # Errors
/// Returns [`StoreError::Database`].
pub async fn has_verified_relationship(
    tx: &mut Transaction<'_, Postgres>,
    artist_a: i64,
    artist_b: i64,
) -> Result<bool, StoreError> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS ( \
            SELECT 1 FROM artist_relationship \
            WHERE verification_status = 'verified' \
              AND ((source_artist_id = $1 AND target_artist_id = $2) \
                   OR (source_artist_id = $2 AND target_artist_id = $1)) \
        )",
    )
    .bind(artist_a)
    .bind(artist_b)
    .fetch_one(&mut **tx)
    .await?;
    Ok(exists)
}

/// Transfer and deduplicate relationships from a retiring duplicate Artist (`loser_id`)
/// onto the surviving canonical Artist (`winner_id`) inside an active transaction.
///
/// Enforces ADR-0063-C05:
/// - Rejects merges if a `verified` relationship directly links `loser_id` and `winner_id`.
/// - Re-canonicalizes `collaborates_with` ordering (`source_artist_id < target_artist_id`).
/// - Deduplicates equivalent periods by merging `artist_relationship_evidence` and
///   applying `VerificationStatus::reconcile_merge` (rejecting `verified` vs `rejected`).
/// - Rejects any transfer that would create a self-referencing relationship.
///
/// # Errors
/// Returns [`StoreError::MergeNotEligible`] or [`StoreError::Database`].
#[allow(clippy::too_many_lines)]
pub async fn transfer_relationships_on_merge(
    tx: &mut Transaction<'_, Postgres>,
    loser_id: i64,
    winner_id: i64,
) -> Result<u64, StoreError> {
    if has_verified_relationship(tx, loser_id, winner_id).await? {
        return Err(StoreError::MergeNotEligible {
            reason: "verified Artist Relationship protects these two Artists from merging"
                .to_owned(),
        });
    }

    let rows = sqlx::query(
        "SELECT id, source_artist_id, target_artist_id, relationship_type, \
                start_year, start_month, start_day, end_year, end_month, end_day, \
                ended, verification_status, verified_by, verified_at \
         FROM artist_relationship \
         WHERE source_artist_id = $1 OR target_artist_id = $1 \
         ORDER BY id",
    )
    .bind(loser_id)
    .fetch_all(&mut **tx)
    .await?;

    let mut moved: u64 = 0;
    for row in rows {
        let rel_id: i64 = row.get("id");
        let orig_src: i64 = row.get("source_artist_id");
        let orig_tgt: i64 = row.get("target_artist_id");
        let rel_type_str: String = row.get("relationship_type");
        let rel_type = RelationshipType::parse(&rel_type_str).map_err(StoreError::InvalidInput)?;
        let start_year: Option<i16> = row.get("start_year");
        let start_month: Option<i16> = row.get("start_month");
        let start_day: Option<i16> = row.get("start_day");
        let end_year: Option<i16> = row.get("end_year");
        let end_month: Option<i16> = row.get("end_month");
        let end_day: Option<i16> = row.get("end_day");
        let ended: bool = row.get("ended");
        let loser_status = VerificationStatus::parse(&row.get::<String, _>("verification_status"))
            .map_err(StoreError::InvalidInput)?;

        let mut new_src = if orig_src == loser_id {
            winner_id
        } else {
            orig_src
        };
        let mut new_tgt = if orig_tgt == loser_id {
            winner_id
        } else {
            orig_tgt
        };
        if new_src == new_tgt {
            return Err(StoreError::MergeNotEligible {
                reason: "merging these Artists would turn an existing relationship into a self-reference"
                    .to_owned(),
            });
        }
        if rel_type.is_symmetric() && new_src > new_tgt {
            core::mem::swap(&mut new_src, &mut new_tgt);
        }

        // Check if winner already has an equivalent period relationship.
        let existing: Option<(i64, String, bool)> = sqlx::query_as(
            "SELECT id, verification_status, ended \
             FROM artist_relationship \
             WHERE id <> $1 \
               AND source_artist_id = $2 \
               AND target_artist_id = $3 \
               AND relationship_type = $4 \
               AND start_year IS NOT DISTINCT FROM $5 \
               AND start_month IS NOT DISTINCT FROM $6 \
               AND start_day IS NOT DISTINCT FROM $7 \
               AND end_year IS NOT DISTINCT FROM $8 \
               AND end_month IS NOT DISTINCT FROM $9 \
               AND end_day IS NOT DISTINCT FROM $10",
        )
        .bind(rel_id)
        .bind(new_src)
        .bind(new_tgt)
        .bind(rel_type_str.as_str())
        .bind(start_year)
        .bind(start_month)
        .bind(start_day)
        .bind(end_year)
        .bind(end_month)
        .bind(end_day)
        .fetch_optional(&mut **tx)
        .await?;

        if let Some((existing_id, existing_status_str, existing_ended)) = existing {
            let existing_status = VerificationStatus::parse(&existing_status_str)
                .map_err(StoreError::InvalidInput)?;
            let reconciled = existing_status
                .reconcile_merge(loser_status)
                .map_err(|msg| StoreError::MergeNotEligible {
                    reason: msg.to_owned(),
                })?;
            // Combine evidence onto the surviving relationship row and remove the duplicate.
            sqlx::query(
                "UPDATE artist_relationship_evidence SET relationship_id = $1 \
                 WHERE relationship_id = $2",
            )
            .bind(existing_id)
            .bind(rel_id)
            .execute(&mut **tx)
            .await?;
            sqlx::query(
                "UPDATE artist_relationship \
                 SET verification_status = $2, ended = ($3 OR $4), updated_at = now() \
                 WHERE id = $1",
            )
            .bind(existing_id)
            .bind(reconciled.as_str())
            .bind(existing_ended)
            .bind(ended)
            .execute(&mut **tx)
            .await?;
            sqlx::query("DELETE FROM artist_relationship WHERE id = $1")
                .bind(rel_id)
                .execute(&mut **tx)
                .await?;
        } else {
            sqlx::query(
                "UPDATE artist_relationship \
                 SET source_artist_id = $2, target_artist_id = $3, updated_at = now() \
                 WHERE id = $1",
            )
            .bind(rel_id)
            .bind(new_src)
            .bind(new_tgt)
            .execute(&mut **tx)
            .await?;
        }
        moved = moved.saturating_add(1);
    }
    Ok(moved)
}
