//! Curation reference matching, preferences, merge and collection reconciliation.

use std::collections::BTreeMap;

use melodee_domain::artist::ArtistAlias;
use melodee_domain::ids::{ArtistId, ReleaseId};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::release::ReleaseAlias;
use serde::{Deserialize, Serialize};
use sqlx::types::Uuid;
use sqlx::{PgPool, Postgres, Row, Transaction};

use crate::store::StoreError;
use crate::store::curations::{GenerationResult, rebuild_scores_in_tx};
use crate::store::operations;

/// Configurable acquisition qualification policy. Missing keys use the safe
/// defaults (allow canonical studio/live/compilation releases, do not require
/// proven Track completeness unless strict mode is selected).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
#[allow(clippy::struct_excessive_bools)]
pub struct QualificationPolicy {
    /// Accept canonical compilation Releases.
    pub allow_compilations: bool,
    /// Accept live Releases.
    pub allow_live: bool,
    /// Accept soundtrack Releases.
    pub allow_soundtracks: bool,
    /// Accept box-set Releases.
    pub allow_box_sets: bool,
    /// Accept the reserved Various Artists identity.
    pub allow_various_artists: bool,
    /// Accept Virtual Releases.
    pub allow_virtual_releases: bool,
    /// Require recorded completeness rather than accepting unverified playable Releases.
    pub strict_completeness: bool,
}

impl Default for QualificationPolicy {
    fn default() -> Self {
        Self {
            allow_compilations: true,
            allow_live: true,
            allow_soundtracks: true,
            allow_box_sets: true,
            allow_various_artists: true,
            allow_virtual_releases: true,
            strict_completeness: false,
        }
    }
}

/// Current/proposed collection state counts for a policy preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PolicyStateCounts {
    /// Available targets.
    pub in_library: i64,
    /// Partially available targets.
    pub partial: i64,
    /// Missing targets.
    pub missing: i64,
    /// Unavailable targets.
    pub unavailable: i64,
    /// Unresolved targets.
    pub unresolved: i64,
    /// Ambiguous targets.
    pub ambiguous: i64,
    /// Total observations.
    pub total: i64,
}

/// Preview of a qualification policy change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PolicyPreview {
    /// Current counts.
    pub current: PolicyStateCounts,
    /// Counts under the proposed policy.
    pub proposed: PolicyStateCounts,
    /// Observations whose effective state changed.
    pub changed: i64,
}

/// Result of one coalesced reconciliation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconcileResult {
    /// References automatically linked to canonical Releases in this run.
    pub linked_references: usize,
    /// Collection observations written.
    pub observations: usize,
    /// Fulfillment/completion events appended.
    pub events: usize,
    /// New active score generation.
    pub generation: GenerationResult,
}

/// Result of merging two reference identities.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeReferenceResult {
    /// Durable merge journal identity.
    pub merge_id: i64,
    /// Surviving reference public identity.
    pub target_public_id: Uuid,
    /// New active score generation.
    pub generation: GenerationResult,
}

/// Set shared Neutral/Wanted/Ignored preference for a reference.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`] for a stale revision and
/// [`StoreError::InvalidInput`] for an unknown preference value.
pub async fn set_preference(
    pool: &PgPool,
    reference_public_id: Uuid,
    preference: &str,
    reason: Option<&str>,
    expected_revision: i64,
    actor: &str,
) -> Result<i64, StoreError> {
    if !matches!(preference, "neutral" | "wanted" | "ignored") {
        return Err(StoreError::InvalidInput(
            "preference must be neutral, wanted or ignored".to_owned(),
        ));
    }
    let mut tx = pool.begin().await?;
    let reference =
        sqlx::query("SELECT id FROM curation_reference WHERE public_id = $1 FOR UPDATE")
            .bind(reference_public_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(StoreError::NotFound)?;
    let reference_id: i64 = reference.get("id");
    let current: Option<(String, i64)> = sqlx::query_as(
        "SELECT preference, revision FROM curation_preference WHERE reference_id = $1 FOR UPDATE",
    )
    .bind(reference_id)
    .fetch_optional(&mut *tx)
    .await?;
    let revision = current.map_or(0_i64, |(_, revision)| revision);
    if revision != expected_revision {
        return Err(StoreError::RevisionConflict {
            scope: format!("curation_reference:{reference_public_id}:preference"),
        });
    }
    let next_revision = revision + 1;
    sqlx::query(
        "INSERT INTO curation_preference \
         (reference_id, preference, reason, actor, fulfilled_at, revision, updated_at) \
         VALUES ($1, $2, $3, $4, NULL, $5, now()) \
         ON CONFLICT (reference_id) DO UPDATE \
         SET preference = EXCLUDED.preference, reason = EXCLUDED.reason, actor = EXCLUDED.actor, \
             fulfilled_at = CASE WHEN EXCLUDED.preference = 'wanted' THEN NULL ELSE curation_preference.fulfilled_at END, \
             revision = EXCLUDED.revision, updated_at = now()",
    )
    .bind(reference_id)
    .bind(preference)
    .bind(reason)
    .bind(actor)
    .bind(next_revision)
    .execute(&mut *tx)
    .await?;
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        "curation.preference",
        &reference_public_id.to_string(),
        &format!("preference={preference} revision={next_revision}"),
    )
    .await?;
    tx.commit().await?;
    Ok(next_revision)
}

/// Link a reference to a canonical Release. The release must exist and be live.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown reference or Release and
/// [`StoreError::RevisionConflict`] for a stale reference revision.
pub async fn link_reference(
    pool: &PgPool,
    reference_public_id: Uuid,
    release_public_id: Uuid,
    expected_revision: i64,
    actor: &str,
) -> Result<ReconcileResult, StoreError> {
    let mut tx = pool.begin().await?;
    let reference = sqlx::query(
        "SELECT id, revision FROM curation_reference \
         WHERE public_id = $1 AND retired_at IS NULL FOR UPDATE",
    )
    .bind(reference_public_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(StoreError::NotFound)?;
    let reference_id: i64 = reference.get("id");
    if reference.get::<i64, _>("revision") != expected_revision {
        return Err(StoreError::RevisionConflict {
            scope: format!("curation_reference:{reference_public_id}"),
        });
    }
    let release = sqlx::query(
        "SELECT id, public_id, main_artist_id FROM release \
         WHERE public_id = $1 AND retired_at IS NULL",
    )
    .bind(release_public_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(StoreError::NotFound)?;
    let release_id: i64 = release.get("id");
    let last_public_id: Uuid = release.get("public_id");
    let main_artist_id: i64 = release.get("main_artist_id");
    sqlx::query(
        "INSERT INTO curation_catalog_link \
         (reference_id, release_id, last_release_public_id, link_origin, compatibility_state, \
          policy_revision, decided_by, updated_at) \
         VALUES ($1, $2, $3, 'operator', 'compatible', 1, $4, now()) \
         ON CONFLICT (reference_id) DO UPDATE \
         SET release_id = EXCLUDED.release_id, last_release_public_id = EXCLUDED.last_release_public_id, \
             link_origin = 'operator', compatibility_state = 'compatible', \
             decided_by = EXCLUDED.decided_by, updated_at = now()",
    )
    .bind(reference_id)
    .bind(release_id)
    .bind(last_public_id)
    .bind(actor)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE curation_reference SET canonical_artist_id = $2, revision = revision + 1, \
                updated_at = now() WHERE id = $1",
    )
    .bind(reference_id)
    .bind(main_artist_id)
    .execute(&mut *tx)
    .await?;
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        "curation.reference.link",
        &reference_public_id.to_string(),
        &format!("linked release {release_public_id}"),
    )
    .await?;
    let result = reconcile_in_tx(&mut tx, actor).await?;
    tx.commit().await?;
    Ok(result)
}

/// Mark a reference unlinked while retaining its last known Release identity.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`] for a stale reference revision.
pub async fn unlink_reference(
    pool: &PgPool,
    reference_public_id: Uuid,
    expected_revision: i64,
    actor: &str,
) -> Result<ReconcileResult, StoreError> {
    let mut tx = pool.begin().await?;
    let reference = sqlx::query(
        "SELECT id, revision FROM curation_reference \
         WHERE public_id = $1 AND retired_at IS NULL FOR UPDATE",
    )
    .bind(reference_public_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(StoreError::NotFound)?;
    if reference.get::<i64, _>("revision") != expected_revision {
        return Err(StoreError::RevisionConflict {
            scope: format!("curation_reference:{reference_public_id}"),
        });
    }
    sqlx::query(
        "UPDATE curation_catalog_link \
         SET release_id = NULL, compatibility_state = 'stale', decided_by = $2, updated_at = now() \
         WHERE reference_id = $1",
    )
    .bind(reference.get::<i64, _>("id"))
    .bind(actor)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE curation_reference SET revision = revision + 1, updated_at = now() WHERE id = $1",
    )
    .bind(reference.get::<i64, _>("id"))
    .execute(&mut *tx)
    .await?;
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        "curation.reference.unlink",
        &reference_public_id.to_string(),
        "unlinked the canonical Release; reference and history retained",
    )
    .await?;
    let result = reconcile_in_tx(&mut tx, actor).await?;
    tx.commit().await?;
    Ok(result)
}

const TYPO_FROM: &str = "\u{2019}\u{2018}`\u{00B4}\u{2013}\u{2014}\u{2212}";
const TYPO_TO: &str = "''''---";

fn typographic_key(value: &str) -> String {
    value
        .chars()
        .map(|ch| match ch {
            '\u{2019}' | '\u{2018}' | '`' | '\u{00B4}' => '\'',
            '\u{2013}' | '\u{2014}' | '\u{2212}' => '-',
            other => other,
        })
        .collect()
}

fn dedup_keys(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut keys = Vec::new();
    for value in values {
        if !value.is_empty() && !keys.iter().any(|existing| existing == &value) {
            keys.push(value);
        }
    }
    keys
}

async fn find_matching_releases_for_artist_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    artist_id: i64,
    title_keys: &[String],
    canonical_title_key: &str,
    canonical_typo_key: &str,
    year: Option<i16>,
    include_release_aliases: bool,
) -> Result<Vec<(i64, Uuid, i64)>, StoreError> {
    let rows = sqlx::query(
        "SELECT r.id, r.public_id, r.main_artist_id FROM release r \
         WHERE r.main_artist_id = $1 \
           AND r.retired_at IS NULL \
           AND ($2::smallint IS NULL OR r.original_year = $2) \
           AND ( \
                r.title_key = ANY($3) \
             OR translate(r.title_key, $4, $5) = ANY($3) \
             OR r.canonical_title_key = melodee_canonical_release_key($6) \
             OR r.canonical_title_key = melodee_canonical_release_key($7) \
             OR ($8::bool AND EXISTS ( \
                 SELECT 1 FROM release_alias ra \
                 WHERE ra.release_id = r.id \
                   AND ( \
                        ra.name_key = ANY($3) \
                     OR translate(ra.name_key, $4, $5) = ANY($3) \
                     OR melodee_canonical_release_key(ra.name_key) = melodee_canonical_release_key($6) \
                     OR melodee_canonical_release_key(ra.name_key) = melodee_canonical_release_key($7) \
                   ) \
             )) \
           ) \
         ORDER BY r.id LIMIT 2",
    )
    .bind(artist_id)
    .bind(year)
    .bind(title_keys)
    .bind(TYPO_FROM)
    .bind(TYPO_TO)
    .bind(canonical_title_key)
    .bind(canonical_typo_key)
    .bind(include_release_aliases)
    .fetch_all(&mut **tx)
    .await?;
    Ok(rows
        .iter()
        .map(|row| {
            (
                row.get("id"),
                row.get("public_id"),
                row.get("main_artist_id"),
            )
        })
        .collect())
}

/// Automatically link only uniquely corroborated references.
///
/// When `mb_release_group_id` is set on the reference, only an exact accepted
/// catalog `musicbrainz_release_group` identifier may auto-link (conflicting or
/// unmatched release-group identifiers remain unlinked). Otherwise (including
/// when `mb_artist_id` is absent from local catalog rows), one uniquely
/// identified Artist (accepted `mb_artist_id`, exact/typographic normalized
/// name, or `artist_alias`) and one uniquely identified live Release must
/// match. Exact-year matching includes `release_alias`; if an exact year is
/// supplied and yields zero matches, a single unambiguous year-agnostic
/// primary-title / edition-folded match still links (while year-mismatched
/// release-alias matches remain discovery candidates).
#[allow(clippy::too_many_lines)]
async fn auto_match_references_in_tx(
    tx: &mut Transaction<'_, Postgres>,
) -> Result<usize, StoreError> {
    let references = sqlx::query(
        "SELECT r.id, r.artist_key, r.title_key, r.canonical_title_key, r.original_year, \
                r.mb_release_group_id, r.mb_artist_id \
         FROM curation_reference r \
         LEFT JOIN curation_catalog_link l ON l.reference_id = r.id \
         WHERE l.id IS NULL AND r.retired_at IS NULL \
         ORDER BY r.id",
    )
    .fetch_all(&mut **tx)
    .await?;
    let mut linked = 0_usize;
    for reference in &references {
        let reference_id: i64 = reference.get("id");
        let group_id: Option<Uuid> = reference.get("mb_release_group_id");
        let artist_key: String = reference.get("artist_key");
        let title_key: String = reference.get("title_key");
        let canonical_title_key: String = reference.get("canonical_title_key");
        let year: Option<i16> = reference.get("original_year");
        let mb_artist: Option<Uuid> = reference.get("mb_artist_id");
        let mut candidate: Option<(i64, Uuid, i64)> = None;
        if let Some(group_id) = group_id {
            let rows = sqlx::query(
                "SELECT r.id, r.public_id, r.main_artist_id \
                 FROM release_external_identifier e JOIN release r ON r.id = e.release_id \
                 WHERE e.namespace = 'musicbrainz_release_group' AND e.value = $1 \
                   AND e.status = 'accepted' AND r.retired_at IS NULL \
                 ORDER BY r.id LIMIT 2",
            )
            .bind(group_id.to_string())
            .fetch_all(&mut **tx)
            .await?;
            if rows.len() == 1 {
                let row = &rows[0];
                candidate = Some((
                    row.get("id"),
                    row.get("public_id"),
                    row.get("main_artist_id"),
                ));
            }
        } else {
            let mut artist_ids: Vec<i64> = if let Some(mb_artist) = mb_artist {
                sqlx::query_scalar(
                    "SELECT e.artist_id FROM artist_external_identifier e \
                     JOIN artist a ON a.id = e.artist_id \
                     WHERE e.namespace = 'musicbrainz_artist' AND e.value = $1 \
                       AND e.status = 'accepted' AND a.retired_at IS NULL \
                     ORDER BY e.artist_id LIMIT 2",
                )
                .bind(mb_artist.to_string())
                .fetch_all(&mut **tx)
                .await?
            } else {
                Vec::new()
            };
            if artist_ids.is_empty() {
                let artist_keys = dedup_keys([artist_key.clone(), typographic_key(&artist_key)]);
                artist_ids = sqlx::query_scalar(
                    "SELECT a.id FROM artist a \
                     WHERE a.retired_at IS NULL \
                       AND (a.name_key = ANY($1) \
                            OR translate(a.name_key, $2, $3) = ANY($1) \
                            OR EXISTS ( \
                                SELECT 1 FROM artist_alias aa \
                                WHERE aa.artist_id = a.id \
                                  AND (aa.name_key = ANY($1) \
                                       OR translate(aa.name_key, $2, $3) = ANY($1)) \
                            )) \
                     ORDER BY a.id LIMIT 2",
                )
                .bind(&artist_keys)
                .bind(TYPO_FROM)
                .bind(TYPO_TO)
                .fetch_all(&mut **tx)
                .await?;
            }
            if artist_ids.len() != 1 {
                continue;
            }
            let artist_id = artist_ids[0];
            let title_keys = dedup_keys([
                canonical_title_key.clone(),
                title_key.clone(),
                typographic_key(&canonical_title_key),
                typographic_key(&title_key),
            ]);
            let canonical_typo_key = typographic_key(&canonical_title_key);
            let rows = if let Some(year) = year {
                let exact_year = find_matching_releases_for_artist_in_tx(
                    tx,
                    artist_id,
                    &title_keys,
                    &canonical_title_key,
                    &canonical_typo_key,
                    Some(year),
                    true,
                )
                .await?;
                if exact_year.is_empty() {
                    find_matching_releases_for_artist_in_tx(
                        tx,
                        artist_id,
                        &title_keys,
                        &canonical_title_key,
                        &canonical_typo_key,
                        None,
                        false,
                    )
                    .await?
                } else {
                    exact_year
                }
            } else {
                find_matching_releases_for_artist_in_tx(
                    tx,
                    artist_id,
                    &title_keys,
                    &canonical_title_key,
                    &canonical_typo_key,
                    None,
                    true,
                )
                .await?
            };
            if rows.len() == 1 {
                candidate = Some(rows[0]);
            }
        }
        let Some((release_id, release_public_id, main_artist_id)) = candidate else {
            continue;
        };
        let rejected: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM curation_rejected_candidate \
             WHERE reference_id = $1 AND candidate_key = $2)",
        )
        .bind(reference_id)
        .bind(release_public_id.to_string())
        .fetch_one(&mut **tx)
        .await?;
        if rejected {
            continue;
        }
        sqlx::query(
            "INSERT INTO curation_catalog_link \
             (reference_id, release_id, last_release_public_id, link_origin, compatibility_state, \
              policy_revision, decided_by, updated_at) \
             VALUES ($1, $2, $3, 'automatic', 'compatible', 1, 'reconcile', now()) \
             ON CONFLICT (reference_id) DO NOTHING",
        )
        .bind(reference_id)
        .bind(release_id)
        .bind(release_public_id)
        .execute(&mut **tx)
        .await?;
        sqlx::query(
            "UPDATE curation_reference SET canonical_artist_id = $2, updated_at = now() WHERE id = $1",
        )
        .bind(reference_id)
        .bind(main_artist_id)
        .execute(&mut **tx)
        .await?;
        linked += 1;
    }
    Ok(linked)
}

/// One discovery-only candidate Release for a missing reference.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferenceCandidate {
    /// Candidate Release public id.
    pub release_id: String,
    /// Candidate title.
    pub title: String,
    /// Candidate main Artist.
    pub artist: String,
    /// Candidate original year.
    pub year: Option<i16>,
    /// Why the candidate was discovered.
    pub reason: String,
}

/// List discovery-only candidate Releases for a reference.
///
/// Candidates come from exact/typographic/folded title and alias matches,
/// Artist aliases or relationships. They never link automatically; an operator
/// must confirm or reject them. Rejected candidates stay hidden and durable.
pub async fn reference_candidates(
    pool: &PgPool,
    reference_public_id: Uuid,
) -> Result<Vec<ReferenceCandidate>, StoreError> {
    let rows = sqlx::query(
        "SELECT rel.public_id::text AS release_id, rel.title, a.display_name AS artist, \
                rel.original_year, \
                CASE \
                  WHEN EXISTS ( \
                      SELECT 1 FROM artist_alias aa \
                      WHERE aa.artist_id = a.id \
                        AND (aa.name_key = r.artist_key \
                             OR translate(aa.name_key, $2, $3) = translate(r.artist_key, $2, $3))) \
                    THEN 'artist_alias' \
                  WHEN EXISTS ( \
                      SELECT 1 FROM release_alias ra \
                      WHERE ra.release_id = rel.id \
                        AND (ra.name_key = r.canonical_title_key \
                             OR ra.name_key = r.title_key \
                             OR translate(ra.name_key, $2, $3) = translate(r.canonical_title_key, $2, $3) \
                             OR translate(ra.name_key, $2, $3) = translate(r.title_key, $2, $3) \
                             OR melodee_canonical_release_key(ra.name_key) = melodee_canonical_release_key(r.canonical_title_key) \
                             OR melodee_canonical_release_key(ra.name_key) = melodee_canonical_release_key(translate(r.canonical_title_key, $2, $3)))) \
                    THEN 'release_alias' \
                  WHEN EXISTS (SELECT 1 FROM artist_relationship ar \
                                WHERE (ar.source_artist_id = a.id OR ar.target_artist_id = a.id) \
                                  AND ar.verification_status = 'verified') \
                    THEN 'artist_relationship' \
                  ELSE 'exact_title_artist' \
                END AS reason \
         FROM curation_reference r \
         JOIN release rel ON rel.retired_at IS NULL \
         JOIN artist a ON a.id = rel.main_artist_id \
         WHERE r.public_id = $1 AND r.retired_at IS NULL \
           AND ( \
                rel.title_key = r.canonical_title_key \
             OR rel.title_key = r.title_key \
             OR translate(rel.title_key, $2, $3) = translate(r.canonical_title_key, $2, $3) \
             OR translate(rel.title_key, $2, $3) = translate(r.title_key, $2, $3) \
             OR rel.canonical_title_key = melodee_canonical_release_key(r.canonical_title_key) \
             OR rel.canonical_title_key = melodee_canonical_release_key(translate(r.canonical_title_key, $2, $3)) \
             OR EXISTS ( \
                 SELECT 1 FROM release_alias ra \
                 WHERE ra.release_id = rel.id \
                   AND (ra.name_key = r.canonical_title_key \
                        OR ra.name_key = r.title_key \
                        OR translate(ra.name_key, $2, $3) = translate(r.canonical_title_key, $2, $3) \
                        OR translate(ra.name_key, $2, $3) = translate(r.title_key, $2, $3) \
                        OR melodee_canonical_release_key(ra.name_key) = melodee_canonical_release_key(r.canonical_title_key) \
                        OR melodee_canonical_release_key(ra.name_key) = melodee_canonical_release_key(translate(r.canonical_title_key, $2, $3))))) \
           AND ( \
                a.name_key = r.artist_key \
             OR translate(a.name_key, $2, $3) = translate(r.artist_key, $2, $3) \
             OR EXISTS ( \
                 SELECT 1 FROM artist_alias aa \
                 WHERE aa.artist_id = a.id \
                   AND (aa.name_key = r.artist_key \
                        OR translate(aa.name_key, $2, $3) = translate(r.artist_key, $2, $3))) \
             OR EXISTS ( \
                 SELECT 1 FROM artist_relationship ar \
                 WHERE (ar.source_artist_id = a.id OR ar.target_artist_id = a.id) \
                   AND ar.verification_status = 'verified')) \
           AND NOT EXISTS (SELECT 1 FROM curation_rejected_candidate rc \
                           WHERE rc.reference_id = r.id AND rc.candidate_key = rel.public_id::text) \
           AND NOT EXISTS (SELECT 1 FROM curation_catalog_link cl \
                           WHERE cl.reference_id = r.id AND cl.release_id = rel.id) \
         ORDER BY rel.title, rel.id LIMIT 50",
    )
    .bind(reference_public_id)
    .bind(TYPO_FROM)
    .bind(TYPO_TO)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|row| ReferenceCandidate {
            release_id: row.get("release_id"),
            title: row.get("title"),
            artist: row.get("artist"),
            year: row.get("original_year"),
            reason: row.get("reason"),
        })
        .collect())
}

/// Reject one discovery-only candidate; the rejection is durable.
pub async fn reject_reference_candidate(
    pool: &PgPool,
    reference_public_id: Uuid,
    candidate_release_public_id: Uuid,
    reason: Option<&str>,
    actor: &str,
) -> Result<(), StoreError> {
    let mut tx = pool.begin().await?;
    let reference_id: i64 = sqlx::query_scalar(
        "SELECT id FROM curation_reference WHERE public_id = $1 AND retired_at IS NULL",
    )
    .bind(reference_public_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(StoreError::NotFound)?;
    let release_public: Uuid = sqlx::query_scalar(
        "SELECT public_id FROM release WHERE public_id = $1 AND retired_at IS NULL",
    )
    .bind(candidate_release_public_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(StoreError::NotFound)?;
    let entry_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM curation_entry_target WHERE reference_id = $1 ORDER BY id LIMIT 1",
    )
    .bind(reference_id)
    .fetch_optional(&mut *tx)
    .await?;
    let entry_id = entry_id.unwrap_or(0);
    if entry_id == 0 {
        return Err(StoreError::InvalidState {
            entity: "curation_rejected_candidate",
            state: "reference has no membership entry".to_owned(),
        });
    }
    sqlx::query(
        "INSERT INTO curation_rejected_candidate \
         (entry_id, reference_id, candidate_key, evidence, decided_by) \
         VALUES ($1, $2, $3, $4::jsonb, $5) \
         ON CONFLICT (entry_id, candidate_key) DO UPDATE \
         SET evidence = EXCLUDED.evidence, decided_by = EXCLUDED.decided_by, created_at = now()",
    )
    .bind(entry_id)
    .bind(reference_id)
    .bind(release_public.to_string())
    .bind(
        serde_json::json!({"reason": reason.unwrap_or("operator rejected candidate")}).to_string(),
    )
    .bind(actor)
    .execute(&mut *tx)
    .await?;
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        "curation.reference.reject_candidate",
        &reference_public_id.to_string(),
        "rejected a discovery-only candidate Release",
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

async fn ensure_curation_aliases_tx(
    tx: &mut Transaction<'_, Postgres>,
    main_artist_id: i64,
    artist_name: &str,
    preferred_artist: &str,
    release_id: i64,
    release_title: &str,
    reference_title: &str,
) -> Result<(), StoreError> {
    if preferred_artist.trim() != artist_name.trim()
        && let Ok(artist_id) = ArtistId::new(main_artist_id)
        && let Ok(alias) = ArtistAlias::new(artist_id, preferred_artist, "curation")
    {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM artist_alias \
             WHERE artist_id = $1 AND (name_key = $2 OR btrim(name) = btrim($3)))",
        )
        .bind(main_artist_id)
        .bind(alias.name_key().as_str())
        .bind(alias.name().as_str())
        .fetch_one(&mut **tx)
        .await?;
        if !exists {
            sqlx::query(
                "INSERT INTO artist_alias (artist_id, name, name_key, scope) \
                 VALUES ($1, $2, $3, $4) \
                 ON CONFLICT (artist_id, name_key, scope) DO NOTHING",
            )
            .bind(main_artist_id)
            .bind(alias.name().as_str())
            .bind(alias.name_key().as_str())
            .bind(alias.scope())
            .execute(&mut **tx)
            .await?;
        }
    }

    if reference_title.trim() != release_title.trim()
        && let Ok(domain_release_id) = ReleaseId::new(release_id)
        && let Ok(alias) = ReleaseAlias::new(domain_release_id, reference_title, "curation")
    {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM release_alias \
             WHERE release_id = $1 AND (name_key = $2 OR btrim(name) = btrim($3)))",
        )
        .bind(release_id)
        .bind(alias.name_key().as_str())
        .bind(alias.name().as_str())
        .fetch_one(&mut **tx)
        .await?;
        if !exists {
            sqlx::query(
                "INSERT INTO release_alias (public_id, release_id, name, name_key, scope) \
                 VALUES ($1, $2, $3, $4, $5) \
                 ON CONFLICT (release_id, name_key, scope) DO NOTHING",
            )
            .bind(Uuid::now_v7())
            .bind(release_id)
            .bind(alias.name().as_str())
            .bind(alias.name_key().as_str())
            .bind(alias.scope())
            .execute(&mut **tx)
            .await?;
        }
    }

    Ok(())
}

/// Confirm one discovery-only candidate or manually chosen catalog Release by linking it.
pub async fn confirm_reference_candidate(
    pool: &PgPool,
    reference_public_id: Uuid,
    candidate_release_public_id: Uuid,
    actor: &str,
) -> Result<ReconcileResult, StoreError> {
    let mut tx = pool.begin().await?;
    let (reference_id, preferred_artist, reference_title): (i64, String, String) = sqlx::query_as(
        "SELECT id, preferred_artist, title FROM curation_reference \
             WHERE public_id = $1 AND retired_at IS NULL",
    )
    .bind(reference_public_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(StoreError::NotFound)?;
    let (release_id, release_public_id, main_artist_id, release_title, artist_name): (
        i64,
        Uuid,
        i64,
        String,
        String,
    ) = sqlx::query_as(
        "SELECT r.id, r.public_id, r.main_artist_id, r.title, a.display_name \
         FROM release r \
         JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.public_id = $1 AND r.retired_at IS NULL",
    )
    .bind(candidate_release_public_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(StoreError::NotFound)?;
    sqlx::query(
        "INSERT INTO curation_catalog_link \
         (reference_id, release_id, last_release_public_id, link_origin, compatibility_state, \
          policy_revision, decided_by, updated_at) \
         VALUES ($1, $2, $3, 'operator', 'compatible', 1, $4, now()) \
         ON CONFLICT (reference_id) DO UPDATE SET \
          release_id = EXCLUDED.release_id, last_release_public_id = EXCLUDED.last_release_public_id, \
          link_origin = 'operator', compatibility_state = 'compatible', decided_by = $4, updated_at = now()",
    )
    .bind(reference_id)
    .bind(release_id)
    .bind(release_public_id)
    .bind(actor)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE curation_reference SET canonical_artist_id = $2, updated_at = now() WHERE id = $1",
    )
    .bind(reference_id)
    .bind(main_artist_id)
    .execute(&mut *tx)
    .await?;
    ensure_curation_aliases_tx(
        &mut tx,
        main_artist_id,
        &artist_name,
        &preferred_artist,
        release_id,
        &release_title,
        &reference_title,
    )
    .await?;
    let result = reconcile_in_tx(&mut tx, actor).await?;
    tx.commit().await?;
    Ok(result)
}

async fn effective_policy_tx(
    tx: &mut Transaction<'_, Postgres>,
    curation_id: i64,
    source_id: i64,
) -> Result<QualificationPolicy, StoreError> {
    let mut merged = serde_json::Map::new();
    for (kind, id) in [
        ("instance", 0_i64),
        ("source", source_id),
        ("curation", curation_id),
    ] {
        let value: Option<serde_json::Value> = sqlx::query_scalar(
            "SELECT policy FROM qualification_policy WHERE scope_kind = $1 AND scope_id = $2",
        )
        .bind(kind)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?;
        if let Some(serde_json::Value::Object(map)) = value {
            merged.extend(map);
        }
    }
    serde_json::from_value(serde_json::Value::Object(merged))
        .map_err(|error| StoreError::InvalidInput(format!("invalid qualification policy: {error}")))
}

async fn state_counts_tx(
    tx: &mut Transaction<'_, Postgres>,
) -> Result<PolicyStateCounts, StoreError> {
    let mut counts = PolicyStateCounts {
        in_library: 0,
        partial: 0,
        missing: 0,
        unavailable: 0,
        unresolved: 0,
        ambiguous: 0,
        total: 0,
    };
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT state, count(*)::bigint FROM curation_collection_observation          GROUP BY state ORDER BY state",
    )
    .fetch_all(&mut **tx)
    .await?;
    for (state, count) in rows {
        counts.total += count;
        match state.as_str() {
            "in_library" => counts.in_library = count,
            "partial" => counts.partial = count,
            "missing" => counts.missing = count,
            "unavailable" => counts.unavailable = count,
            "unresolved" => counts.unresolved = count,
            "ambiguous" => counts.ambiguous = count,
            _ => {}
        }
    }
    Ok(counts)
}

async fn state_map_tx(
    tx: &mut Transaction<'_, Postgres>,
) -> Result<std::collections::HashMap<(i64, i64, i64), String>, StoreError> {
    let rows: Vec<(i64, i64, i64, String)> = sqlx::query_as(
        "SELECT curation_id, edition_id, reference_id, state          FROM curation_collection_observation",
    )
    .fetch_all(&mut **tx)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(curation_id, edition_id, reference_id, state)| {
            ((curation_id, edition_id, reference_id), state)
        })
        .collect())
}

fn severity(state: &str) -> u8 {
    match state {
        "in_library" => 5,
        "partial" => 4,
        "unavailable" => 3,
        "missing" => 2,
        "ambiguous" => 1,
        _ => 0,
    }
}

async fn release_collection_state(
    tx: &mut Transaction<'_, Postgres>,
    release_id: i64,
    policy: &QualificationPolicy,
) -> Result<&'static str, StoreError> {
    let facts = sqlx::query(
        "SELECT r.classification, r.release_kind, a.system_key          FROM release r JOIN artist a ON a.id = r.main_artist_id          WHERE r.id = $1 AND r.retired_at IS NULL",
    )
    .bind(release_id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some(facts) = facts else {
        return Ok("unavailable");
    };
    let classification: String = facts.get("classification");
    let release_kind: String = facts.get("release_kind");
    let system_key: Option<String> = facts.get("system_key");
    if release_kind == "virtual" && !policy.allow_virtual_releases {
        return Ok("unavailable");
    }
    if matches!(classification.as_str(), "compilation") && !policy.allow_compilations {
        return Ok("unavailable");
    }
    if classification == "live" && !policy.allow_live {
        return Ok("unavailable");
    }
    if classification == "soundtrack" && !policy.allow_soundtracks {
        return Ok("unavailable");
    }
    if system_key.as_deref() == Some("various_artists") && !policy.allow_various_artists {
        return Ok("unavailable");
    }
    let members: i64 =
        sqlx::query_scalar("SELECT count(*) FROM release_membership WHERE release_id = $1")
            .bind(release_id)
            .fetch_one(&mut **tx)
            .await?;
    if members == 0 {
        return Ok("unavailable");
    }
    let observed: Option<i32> = sqlx::query_scalar(
        "SELECT observed_track_count FROM source_observation \
         WHERE release_id = $1 ORDER BY observed_at DESC, id DESC LIMIT 1",
    )
    .bind(release_id)
    .fetch_optional(&mut **tx)
    .await?;
    if policy.strict_completeness && observed.is_none() {
        return Ok("partial");
    }
    if observed.is_some_and(|observed| i64::from(observed) > members) {
        return Ok("partial");
    }
    let open_reviews: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ingestion_review rv \
         WHERE rv.state = 'open' AND rv.source_path IN ( \
             SELECT source_path FROM source_observation WHERE release_id = $1 \
         )",
    )
    .bind(release_id)
    .fetch_one(&mut **tx)
    .await?;
    if open_reviews > 0 {
        return Ok("partial");
    }
    Ok("in_library")
}

#[allow(clippy::too_many_lines)]
async fn recompute_collection_in_tx(
    tx: &mut Transaction<'_, Postgres>,
) -> Result<(usize, usize), StoreError> {
    let active = sqlx::query(
        "SELECT c.id, c.active_edition_id, c.source_id FROM curation c \
         WHERE c.state = 'active' AND c.active_edition_id IS NOT NULL \
         ORDER BY c.id FOR UPDATE OF c",
    )
    .fetch_all(&mut **tx)
    .await?;
    let mut observation_count = 0_usize;
    let mut event_count = 0_usize;
    for curation in &active {
        let curation_id: i64 = curation.get("id");
        let edition_id: i64 = curation.get("active_edition_id");
        let source_id: i64 = curation.get("source_id");
        let policy = effective_policy_tx(tx, curation_id, source_id).await?;
        let previous: Vec<(i64, String)> = sqlx::query_as(
            "SELECT reference_id, state FROM curation_collection_observation \
             WHERE curation_id = $1 AND edition_id = $2",
        )
        .bind(curation_id)
        .bind(edition_id)
        .fetch_all(&mut **tx)
        .await?;
        let previous: BTreeMap<i64, String> = previous.into_iter().collect();
        let targets = sqlx::query(
            "SELECT DISTINCT ON (t.reference_id) t.reference_id, t.review_state, \
                    l.release_id \
             FROM curation_entry e \
             JOIN curation_entry_target t ON t.entry_id = e.id \
             JOIN curation_reference r ON r.id = t.reference_id \
             LEFT JOIN curation_catalog_link l ON l.reference_id = r.id \
             WHERE e.edition_id = $1 AND e.excluded_reason IS NULL \
               AND r.retired_at IS NULL \
             ORDER BY t.reference_id, t.subposition, e.position",
        )
        .bind(edition_id)
        .fetch_all(&mut **tx)
        .await?;
        let mut states: BTreeMap<i64, String> = BTreeMap::new();
        for target in &targets {
            let reference_id: i64 = target.get("reference_id");
            let review_state: String = target.get("review_state");
            let release_id: Option<i64> = target.get("release_id");
            let state = match review_state.as_str() {
                "confirmed" | "auto_linked" => match release_id {
                    Some(release_id) => release_collection_state(tx, release_id, &policy)
                        .await?
                        .to_owned(),
                    None => "missing".to_owned(),
                },
                "ambiguous" => "ambiguous".to_owned(),
                "combined_review" | "unresolved" => "unresolved".to_owned(),
                _ => continue,
            };
            states
                .entry(reference_id)
                .and_modify(|current| {
                    if severity(&state) < severity(current) {
                        current.clone_from(&state);
                    }
                })
                .or_insert(state);
        }
        sqlx::query(
            "DELETE FROM curation_collection_observation WHERE curation_id = $1 AND edition_id = $2",
        )
        .bind(curation_id)
        .bind(edition_id)
        .execute(&mut **tx)
        .await?;
        for (reference_id, state) in &states {
            sqlx::query(
                "INSERT INTO curation_collection_observation \
                 (curation_id, edition_id, reference_id, state, observed_at, updated_at) \
                 VALUES ($1, $2, $3, $4, now(), now())",
            )
            .bind(curation_id)
            .bind(edition_id)
            .bind(reference_id)
            .bind(state)
            .execute(&mut **tx)
            .await?;
            observation_count += 1;
            let prior = previous.get(reference_id).map(String::as_str);
            if prior != Some(state.as_str()) {
                if prior != Some("in_library") && state == "in_library" {
                    sqlx::query(
                        "INSERT INTO curation_fulfillment_event \
                         (reference_id, curation_id, edition_id, event_kind, cause, actor) \
                         VALUES ($1, $2, $3, 'acquired', 'reconciliation', 'reconcile')",
                    )
                    .bind(reference_id)
                    .bind(curation_id)
                    .bind(edition_id)
                    .execute(&mut **tx)
                    .await?;
                    event_count += 1;
                } else if prior == Some("in_library") && state != "in_library" {
                    sqlx::query(
                        "INSERT INTO curation_fulfillment_event \
                         (reference_id, curation_id, edition_id, event_kind, cause, actor) \
                         VALUES ($1, $2, $3, 'lost', 'reconciliation', 'reconcile')",
                    )
                    .bind(reference_id)
                    .bind(curation_id)
                    .bind(edition_id)
                    .execute(&mut **tx)
                    .await?;
                    event_count += 1;
                }
            }
        }
        let complete = !states.is_empty() && states.values().all(|state| state == "in_library");
        if complete {
            let inserted = sqlx::query(
                "INSERT INTO curation_fulfillment_event \
                 (reference_id, curation_id, edition_id, event_kind, cause, actor, dedupe_key) \
                 SELECT (SELECT reference_id FROM curation_collection_observation \
                         WHERE curation_id = $1 AND edition_id = $2 ORDER BY reference_id LIMIT 1), \
                        $1, $2, 'completed_curation', 'reconciliation', 'reconcile', $3 \
                 WHERE NOT EXISTS ( \
                     SELECT 1 FROM curation_fulfillment_event \
                     WHERE dedupe_key = $3 \
                 ) \
                 ON CONFLICT (dedupe_key) WHERE dedupe_key IS NOT NULL DO NOTHING",
            )
            .bind(curation_id)
            .bind(edition_id)
            .bind(format!("curation_completed:{curation_id}:{edition_id}"))
            .execute(&mut **tx)
            .await?;
            if inserted.rows_affected() > 0 {
                event_count += 1;
                let notification_public = PublicId::<kind::Operation>::generate().as_uuid();
                sqlx::query(
                    "INSERT INTO notification_event \
                     (public_id, event_kind, severity, summary, dedupe_key) \
                     VALUES ($1, 'curation.completed', 'info', \
                             'A scoped Curation has no remaining collection gaps.', $2) \
                     ON CONFLICT DO NOTHING",
                )
                .bind(notification_public)
                .bind(format!("curation_completed:{curation_id}:{edition_id}"))
                .execute(&mut **tx)
                .await?;
            }
        }
        sqlx::query(
            "INSERT INTO curation_daily_progress \
             (curation_id, edition_id, day, target_count, available_count, partial_count, \
              missing_count, unavailable_count, wanted_count) \
             SELECT $1, $2, CURRENT_DATE, count(*), \
                    count(*) FILTER (WHERE o.state = 'in_library'), \
                    count(*) FILTER (WHERE o.state = 'partial'), \
                    count(*) FILTER (WHERE o.state = 'missing'), \
                    count(*) FILTER (WHERE o.state = 'unavailable'), \
                    count(*) FILTER (WHERE p.preference = 'wanted') \
             FROM curation_collection_observation o \
             LEFT JOIN curation_preference p ON p.reference_id = o.reference_id \
             WHERE o.curation_id = $1 AND o.edition_id = $2 \
             GROUP BY 1, 2 \
             ON CONFLICT (curation_id, edition_id, day) DO UPDATE \
             SET target_count = EXCLUDED.target_count, available_count = EXCLUDED.available_count, \
                 partial_count = EXCLUDED.partial_count, missing_count = EXCLUDED.missing_count, \
                 unavailable_count = EXCLUDED.unavailable_count, wanted_count = EXCLUDED.wanted_count",
        )
        .bind(curation_id)
        .bind(edition_id)
        .execute(&mut **tx)
        .await?;
        sqlx::query(
            "DELETE FROM curation_missing_summary WHERE curation_id = $1 AND edition_id = $2",
        )
        .bind(curation_id)
        .bind(edition_id)
        .execute(&mut **tx)
        .await?;
        sqlx::query(
            "INSERT INTO curation_missing_summary \
             (reference_id, curation_id, edition_id, occurrences, best_rank) \
             SELECT o.reference_id, o.curation_id, o.edition_id, COUNT(*)::bigint, \
                    (SELECT MIN(e.published_rank) FROM curation_entry e \
                     JOIN curation_entry_target t ON t.entry_id = e.id \
                     WHERE e.edition_id = o.edition_id AND t.reference_id = o.reference_id \
                       AND e.excluded_reason IS NULL \
                       AND t.review_state IN ('confirmed', 'auto_linked')) \
             FROM curation_collection_observation o \
             WHERE o.curation_id = $1 AND o.edition_id = $2 AND o.state = 'missing' \
             GROUP BY o.reference_id, o.curation_id, o.edition_id",
        )
        .bind(curation_id)
        .bind(edition_id)
        .execute(&mut **tx)
        .await?;
    }

    // Wanted is fulfilled only when every active requirement for the reference
    // is in the library.
    let wanted = sqlx::query(
        "SELECT p.reference_id, p.revision FROM curation_preference p \
         WHERE p.preference = 'wanted' AND p.fulfilled_at IS NULL \
           AND EXISTS (SELECT 1 FROM curation_collection_observation o \
                       WHERE o.reference_id = p.reference_id AND o.state = 'in_library') \
           AND NOT EXISTS (SELECT 1 FROM curation_collection_observation o \
                           WHERE o.reference_id = p.reference_id AND o.state <> 'in_library') \
         ORDER BY p.reference_id FOR UPDATE OF p",
    )
    .fetch_all(&mut **tx)
    .await?;
    for row in wanted {
        let reference_id: i64 = row.get("reference_id");
        sqlx::query(
            "UPDATE curation_preference \
             SET preference = 'neutral', fulfilled_at = now(), revision = revision + 1, \
                 updated_at = now() WHERE reference_id = $1",
        )
        .bind(reference_id)
        .execute(&mut **tx)
        .await?;
        sqlx::query(
            "INSERT INTO curation_fulfillment_event \
             (reference_id, event_kind, cause, actor) \
             VALUES ($1, 'wanted_fulfilled', 'reconciliation', 'reconcile')",
        )
        .bind(reference_id)
        .execute(&mut **tx)
        .await?;
        event_count += 1;
    }
    Ok((observation_count, event_count))
}

#[allow(clippy::too_many_lines)]
pub(crate) async fn reconcile_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    actor: &str,
) -> Result<ReconcileResult, StoreError> {
    let linked_references = auto_match_references_in_tx(tx).await?;
    let (observations, events) = recompute_collection_in_tx(tx).await?;
    let generation = rebuild_scores_in_tx(tx, actor).await?;
    sqlx::query("UPDATE curation_reconcile_watermark SET processed_at = now() WHERE id = 1")
        .execute(&mut **tx)
        .await?;
    Ok(ReconcileResult {
        linked_references,
        observations,
        events,
        generation,
    })
}

/// Reconcile reference matching, collection status and score generations now.
///
/// # Errors
/// Returns [`StoreError`] for database or arithmetic failure.
pub async fn reconcile(pool: &PgPool, actor: &str) -> Result<ReconcileResult, StoreError> {
    let mut tx = pool.begin().await?;
    let result = reconcile_in_tx(&mut tx, actor).await?;
    tx.commit().await?;
    Ok(result)
}

/// Merge one reference identity into another and rebuild affected facts.
///
/// # Errors
/// Returns [`StoreError::MergeNotEligible`] for conflicts or cycles and
/// [`StoreError::RevisionConflict`] for stale reference revisions.
#[allow(clippy::too_many_lines)]
pub async fn merge_references(
    pool: &PgPool,
    from_public_id: Uuid,
    to_public_id: Uuid,
    from_revision: i64,
    to_revision: i64,
    actor: &str,
    reason: &str,
) -> Result<MergeReferenceResult, StoreError> {
    if from_public_id == to_public_id {
        return Err(StoreError::InvalidInput(
            "a reference cannot be merged into itself".to_owned(),
        ));
    }
    let mut tx = pool.begin().await?;
    let from = sqlx::query(
        "SELECT id, revision, retired_at IS NOT NULL AS retired FROM curation_reference \
         WHERE public_id = $1 FOR UPDATE",
    )
    .bind(from_public_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(StoreError::NotFound)?;
    let to = sqlx::query(
        "SELECT id, revision, retired_at IS NOT NULL AS retired, canonical_artist_id \
         FROM curation_reference WHERE public_id = $1 FOR UPDATE",
    )
    .bind(to_public_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(StoreError::NotFound)?;
    if from.get::<i64, _>("revision") != from_revision
        || to.get::<i64, _>("revision") != to_revision
    {
        return Err(StoreError::RevisionConflict {
            scope: format!("curation_reference:{from_public_id}:{to_public_id}"),
        });
    }
    if from.get::<bool, _>("retired") || to.get::<bool, _>("retired") {
        return Err(StoreError::MergeNotEligible {
            reason: "one of the references is already retired".to_owned(),
        });
    }
    let from_id: i64 = from.get("id");
    let to_id: i64 = to.get("id");
    let cycle: bool = sqlx::query_scalar(
        "WITH RECURSIVE chain(id) AS ( \
             SELECT to_reference_id FROM curation_reference_redirect WHERE from_reference_id = $1 \
             UNION \
             SELECT rr.to_reference_id FROM curation_reference_redirect rr \
             JOIN chain c ON rr.from_reference_id = c.id \
         ) SELECT EXISTS (SELECT 1 FROM chain WHERE id = $2)",
    )
    .bind(to_id)
    .bind(from_id)
    .fetch_one(&mut *tx)
    .await?;
    if cycle {
        return Err(StoreError::RedirectCycle);
    }
    let from_pref: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT preference, reason FROM curation_preference WHERE reference_id = $1",
    )
    .bind(from_id)
    .fetch_optional(&mut *tx)
    .await?;
    let to_pref: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT preference, reason FROM curation_preference WHERE reference_id = $1",
    )
    .bind(to_id)
    .fetch_optional(&mut *tx)
    .await?;
    if let (Some((from_value, _)), Some((to_value, _))) = (&from_pref, &to_pref)
        && from_value != to_value
        && from_value != "neutral"
        && to_value != "neutral"
    {
        return Err(StoreError::MergeNotEligible {
            reason: "the references have conflicting shared preferences".to_owned(),
        });
    }
    let targets: Vec<(i64, i16, String)> = sqlx::query_as(
        "SELECT entry_id, subposition, review_state FROM curation_entry_target \
         WHERE reference_id = $1 ORDER BY entry_id, subposition",
    )
    .bind(from_id)
    .fetch_all(&mut *tx)
    .await?;
    let allocations = serde_json::json!({
        "targets": targets.iter().map(|(entry_id, subposition, state)| {
            serde_json::json!({"entryId": entry_id, "subposition": subposition, "reviewState": state})
        }).collect::<Vec<_>>(),
        "preference": from_pref.as_ref().map(|(preference, _)| preference),
        "targetPreference": to_pref.as_ref().map(|(preference, _)| preference),
        "fromReferenceId": from_id,
        "toReferenceId": to_id,
    });
    sqlx::query(
        "DELETE FROM curation_entry_target t \
         USING curation_entry_target keep \
         WHERE t.reference_id = $1 AND keep.reference_id = $2 AND keep.entry_id = t.entry_id",
    )
    .bind(from_id)
    .bind(to_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE curation_entry_target SET reference_id = $1 WHERE reference_id = $2")
        .bind(to_id)
        .bind(from_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE curation_rejected_candidate SET reference_id = $1 WHERE reference_id = $2")
        .bind(to_id)
        .bind(from_id)
        .execute(&mut *tx)
        .await?;
    let target_has_link: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM curation_catalog_link WHERE reference_id = $1)",
    )
    .bind(to_id)
    .fetch_one(&mut *tx)
    .await?;
    if !target_has_link {
        sqlx::query("UPDATE curation_catalog_link SET reference_id = $1 WHERE reference_id = $2")
            .bind(to_id)
            .bind(from_id)
            .execute(&mut *tx)
            .await?;
    }
    match (from_pref, to_pref) {
        (Some((value, reason)), None) => {
            sqlx::query(
                "INSERT INTO curation_preference \
                 (reference_id, preference, reason, actor, revision, updated_at) \
                 VALUES ($1, $2, $3, $4, 1, now()) \
                 ON CONFLICT (reference_id) DO NOTHING",
            )
            .bind(to_id)
            .bind(&value)
            .bind(reason.as_deref())
            .bind(actor)
            .execute(&mut *tx)
            .await?;
        }
        (Some((value, reason)), Some((to_value, _)))
            if to_value == "neutral" && value != "neutral" =>
        {
            sqlx::query(
                "UPDATE curation_preference \
                 SET preference = $2, reason = $3, actor = $4, revision = revision + 1, \
                     updated_at = now() WHERE reference_id = $1",
            )
            .bind(to_id)
            .bind(&value)
            .bind(reason.as_deref())
            .bind(actor)
            .execute(&mut *tx)
            .await?;
        }
        _ => {}
    }
    sqlx::query("DELETE FROM curation_preference WHERE reference_id = $1")
        .bind(from_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM curation_collection_observation WHERE reference_id = $1")
        .bind(from_id)
        .execute(&mut *tx)
        .await?;
    let merge_id: i64 = sqlx::query_scalar(
        "INSERT INTO curation_reference_merge \
         (from_reference_id, to_reference_id, actor, reason, allocations) \
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(from_id)
    .bind(to_id)
    .bind(actor)
    .bind(reason)
    .bind(&allocations)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE curation_reference SET retired_at = now(), revision = revision + 1, \
                updated_at = now() WHERE id = $1",
    )
    .bind(from_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE curation_reference SET revision = revision + 1, \
                canonical_artist_id = COALESCE(canonical_artist_id, ( \
                    SELECT canonical_artist_id FROM curation_reference WHERE id = $2 \
                )), updated_at = now() WHERE id = $1",
    )
    .bind(to_id)
    .bind(from_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO curation_reference_redirect (from_reference_id, to_reference_id, actor, reason) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(from_id)
    .bind(to_id)
    .bind(actor)
    .bind(reason)
    .execute(&mut *tx)
    .await?;
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        "curation.reference.merge",
        &from_public_id.to_string(),
        &format!("merged into {to_public_id}; reason={reason}"),
    )
    .await?;
    let result = reconcile_in_tx(&mut tx, actor).await?;
    tx.commit().await?;
    Ok(MergeReferenceResult {
        merge_id,
        target_public_id: to_public_id,
        generation: result.generation,
    })
}

/// Request one coalesced reconciliation job and advance the watermark.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn enqueue_reconcile(pool: &PgPool, requested_by: &str) -> Result<Uuid, StoreError> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "UPDATE curation_reconcile_watermark \
         SET watermark = watermark + 1, requested_at = now(), revision = revision + 1 \
         WHERE id = 1",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE job SET dedupe_key = NULL \
         WHERE dedupe_key = 'curation_reconcile' AND state NOT IN ('queued', 'running')",
    )
    .execute(&mut *tx)
    .await?;
    let pending: Option<Uuid> = sqlx::query_scalar(
        "SELECT public_id FROM job \
         WHERE kind = 'curation_reconcile' AND state IN ('queued', 'running') \
         ORDER BY id LIMIT 1",
    )
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(public_id) = pending {
        tx.commit().await?;
        return Ok(public_id);
    }
    let public_id = PublicId::<kind::Job>::generate().as_uuid();
    let inserted: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO job (public_id, kind, priority, run_after, dedupe_key) \
         VALUES ($1, 'curation_reconcile', 0, now(), 'curation_reconcile') \
         ON CONFLICT DO NOTHING RETURNING public_id",
    )
    .bind(public_id)
    .fetch_optional(&mut *tx)
    .await?;
    let job_id: Option<i64> = if inserted.is_some() {
        sqlx::query_scalar("SELECT id FROM job WHERE public_id = $1")
            .bind(public_id)
            .fetch_optional(&mut *tx)
            .await?
    } else {
        sqlx::query_scalar(
            "SELECT id FROM job WHERE kind = 'curation_reconcile' \
             AND state IN ('queued', 'running') ORDER BY id LIMIT 1",
        )
        .fetch_optional(&mut *tx)
        .await?
    };
    if let Some(job_id) = job_id {
        sqlx::query(
            "INSERT INTO job_resource_requirement (job_id, resource) VALUES ($1, 'cpu') \
             ON CONFLICT (job_id, resource) DO NOTHING",
        )
        .bind(job_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO job_resource_requirement (job_id, resource) VALUES ($1, 'io') \
             ON CONFLICT (job_id, resource) DO NOTHING",
        )
        .bind(job_id)
        .execute(&mut *tx)
        .await?;
    }
    operations::insert_audit_in_tx(
        &mut tx,
        requested_by,
        "curation.reconcile.request",
        "curation_reconcile",
        "coalesced curation reconciliation requested",
    )
    .await?;
    tx.commit().await?;
    Ok(inserted.unwrap_or(public_id))
}

/// Split one reviewed combined source entry into distinct reference targets,
/// preserving the entry and its published parent rank.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`] for a stale target revision and
/// [`StoreError::InvalidState`] when the entry does not have exactly one
/// reviewable combined target.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub async fn split_combined_entry(
    pool: &PgPool,
    entry_public_id: Uuid,
    expected_target_revision: i64,
    targets: &[crate::curations::import::PortableTarget],
    actor: &str,
    reason: &str,
) -> Result<ReconcileResult, StoreError> {
    if targets.len() < 2 || targets.len() > 20 {
        return Err(StoreError::InvalidInput(
            "a combined-entry split needs between 2 and 20 targets".to_owned(),
        ));
    }
    for target in targets {
        if target.artist.trim().is_empty() || target.release.trim().is_empty() {
            return Err(StoreError::InvalidInput(
                "every split target needs Artist and Release text".to_owned(),
            ));
        }
    }
    let mut tx = pool.begin().await?;
    let entry = sqlx::query(
        "SELECT e.id, e.edition_id, e.published_rank FROM curation_entry e \
         WHERE e.public_id = $1 FOR UPDATE",
    )
    .bind(entry_public_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(StoreError::NotFound)?;
    let entry_id: i64 = entry.get("id");
    let current = sqlx::query(
        "SELECT id, review_state, revision FROM curation_entry_target \
         WHERE entry_id = $1 ORDER BY subposition",
    )
    .bind(entry_id)
    .fetch_all(&mut *tx)
    .await?;
    if current.len() != 1 {
        return Err(StoreError::InvalidState {
            entity: "curation_entry_target",
            state: format!("{} targets", current.len()),
        });
    }
    let target_row = &current[0];
    let revision: i64 = target_row.get("revision");
    let review_state: String = target_row.get("review_state");
    if revision != expected_target_revision {
        return Err(StoreError::RevisionConflict {
            scope: format!("curation_entry:{entry_public_id}"),
        });
    }
    if !matches!(
        review_state.as_str(),
        "combined_review" | "unresolved" | "ambiguous"
    ) {
        return Err(StoreError::InvalidState {
            entity: "curation_entry_target",
            state: review_state,
        });
    }
    sqlx::query("DELETE FROM curation_entry_target WHERE id = $1")
        .bind(target_row.get::<i64, _>("id"))
        .execute(&mut *tx)
        .await?;
    for (index, target) in targets.iter().enumerate() {
        let reference_id = crate::store::curations::resolve_reference_tx(
            &mut tx,
            &target.artist,
            &target.release,
            target.year,
            None,
            target
                .musicbrainz_release_group_id
                .as_deref()
                .and_then(|value| Uuid::parse_str(value).ok()),
            target
                .musicbrainz_artist_id
                .as_deref()
                .and_then(|value| Uuid::parse_str(value).ok()),
        )
        .await?;
        sqlx::query(
            "INSERT INTO curation_entry_target \
             (entry_id, subposition, reference_id, review_state, confidence_reason, \
              decided_by, decided_at, revision) \
             VALUES ($1, $2, $3, 'confirmed', $4, $5, now(), 1)",
        )
        .bind(entry_id)
        .bind(i16::try_from(index + 1).unwrap_or(i16::MAX))
        .bind(reference_id)
        .bind(format!("operator split: {reason}"))
        .bind(actor)
        .execute(&mut *tx)
        .await?;
    }
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        "curation.entry.split",
        &entry_public_id.to_string(),
        &format!("split into {} targets; reason={reason}", targets.len()),
    )
    .await?;
    let result = reconcile_in_tx(&mut tx, actor).await?;
    tx.commit().await?;
    Ok(result)
}

/// Reverse one mistaken reference merge, restoring the recorded target
/// allocation to the retired source identity.
///
/// # Errors
/// Returns [`StoreError::InvalidState`] when the merge is already split and
/// [`StoreError::NotFound`] for an unknown merge.
#[allow(clippy::too_many_lines)]
pub async fn split_merged_reference(
    pool: &PgPool,
    merge_id: i64,
    actor: &str,
    reason: &str,
) -> Result<ReconcileResult, StoreError> {
    let mut tx = pool.begin().await?;
    let merge = sqlx::query(
        "SELECT from_reference_id, to_reference_id, allocations \
         FROM curation_reference_merge WHERE id = $1 FOR UPDATE",
    )
    .bind(merge_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(StoreError::NotFound)?;
    let from_id: i64 = merge.get("from_reference_id");
    let to_id: i64 = merge.get("to_reference_id");
    let allocations: serde_json::Value = merge.get("allocations");
    let redirect: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM curation_reference_redirect \
         WHERE from_reference_id = $1 AND to_reference_id = $2)",
    )
    .bind(from_id)
    .bind(to_id)
    .fetch_one(&mut *tx)
    .await?;
    if !redirect {
        return Err(StoreError::InvalidState {
            entity: "curation_reference_merge",
            state: "already split".to_owned(),
        });
    }
    let target_rows = allocations
        .get("targets")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut moved = 0_usize;
    for target in target_rows {
        let Some(entry_id) = target.get("entryId").and_then(serde_json::Value::as_i64) else {
            continue;
        };
        let Some(subposition) = target
            .get("subposition")
            .and_then(serde_json::Value::as_i64)
        else {
            continue;
        };
        let state = target
            .get("reviewState")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("confirmed");
        let changed = sqlx::query(
            "UPDATE curation_entry_target \
             SET reference_id = $1, review_state = $2, revision = revision + 1, updated_at = now() \
             WHERE entry_id = $3 AND subposition = $4 AND reference_id = $5",
        )
        .bind(from_id)
        .bind(state)
        .bind(entry_id)
        .bind(i16::try_from(subposition).unwrap_or(i16::MAX))
        .bind(to_id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        moved += usize::try_from(changed).unwrap_or(0);
    }
    let moved_preference = allocations
        .get("preference")
        .and_then(serde_json::Value::as_str)
        .filter(|value| *value != "neutral");
    if let Some(preference) = moved_preference {
        sqlx::query(
            "INSERT INTO curation_preference \
             (reference_id, preference, reason, actor, revision, updated_at) \
             VALUES ($1, $2, $3, $4, 1, now()) \
             ON CONFLICT (reference_id) DO UPDATE \
             SET preference = EXCLUDED.preference, reason = EXCLUDED.reason, \
                 actor = EXCLUDED.actor, revision = curation_preference.revision + 1, \
                 updated_at = now()",
        )
        .bind(from_id)
        .bind(preference)
        .bind(format!("split from merge {merge_id}: {reason}"))
        .bind(actor)
        .execute(&mut *tx)
        .await?;
        let target_preference = allocations
            .get("targetPreference")
            .and_then(serde_json::Value::as_str);
        if target_preference.is_none_or(|value| value == "neutral") {
            sqlx::query(
                "DELETE FROM curation_preference WHERE reference_id = $1 AND preference = $2",
            )
            .bind(to_id)
            .bind(preference)
            .execute(&mut *tx)
            .await?;
        }
    }
    sqlx::query(
        "DELETE FROM curation_reference_redirect \
         WHERE from_reference_id = $1 AND to_reference_id = $2",
    )
    .bind(from_id)
    .bind(to_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE curation_reference SET retired_at = NULL, revision = revision + 1, \
                updated_at = now() WHERE id = $1",
    )
    .bind(from_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE curation_reference SET revision = revision + 1, updated_at = now() WHERE id = $1",
    )
    .bind(to_id)
    .execute(&mut *tx)
    .await?;
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        "curation.reference.split",
        &format!("merge:{merge_id}"),
        &format!("restored {moved} target(s); reason={reason}"),
    )
    .await?;
    let result = reconcile_in_tx(&mut tx, actor).await?;
    tx.commit().await?;
    Ok(result)
}

fn validate_policy_scope(scope_kind: &str, scope_id: i64) -> Result<(), StoreError> {
    match scope_kind {
        "instance" if scope_id == 0 => Ok(()),
        "source" | "curation" if scope_id > 0 => Ok(()),
        "instance" => Err(StoreError::InvalidInput(
            "the instance policy scope id must be zero".to_owned(),
        )),
        "source" | "curation" => Err(StoreError::InvalidInput(
            "a source or Curation policy needs a positive scope id".to_owned(),
        )),
        _ => Err(StoreError::InvalidInput(
            "policy scope must be instance, source or curation".to_owned(),
        )),
    }
}

async fn upsert_policy_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    scope_kind: &str,
    scope_id: i64,
    policy: &QualificationPolicy,
    revision: i64,
    actor: &str,
) -> Result<(), StoreError> {
    let value = serde_json::to_value(policy)
        .map_err(|error| StoreError::InvalidInput(format!("invalid policy: {error}")))?;
    sqlx::query(
        "INSERT INTO qualification_policy \
         (scope_kind, scope_id, policy, revision, updated_by, updated_at) \
         VALUES ($1, $2, $3, $4, $5, now()) \
         ON CONFLICT (scope_kind, scope_id) DO UPDATE \
         SET policy = EXCLUDED.policy, revision = EXCLUDED.revision, \
             updated_by = EXCLUDED.updated_by, updated_at = now()",
    )
    .bind(scope_kind)
    .bind(scope_id)
    .bind(value)
    .bind(revision)
    .bind(actor)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Read the stored policy at a scope and its revision.
///
/// # Errors
/// Returns [`StoreError`] for an invalid scope or database failure.
pub async fn get_qualification_policy(
    pool: &PgPool,
    scope_kind: &str,
    scope_id: i64,
) -> Result<(QualificationPolicy, i64), StoreError> {
    validate_policy_scope(scope_kind, scope_id)?;
    let row: Option<(serde_json::Value, i64)> = sqlx::query_as(
        "SELECT policy, revision FROM qualification_policy \
         WHERE scope_kind = $1 AND scope_id = $2",
    )
    .bind(scope_kind)
    .bind(scope_id)
    .fetch_optional(pool)
    .await?;
    match row {
        Some((value, revision)) => {
            let policy = serde_json::from_value(value).map_err(|error| {
                StoreError::InvalidInput(format!("invalid qualification policy: {error}"))
            })?;
            Ok((policy, revision))
        }
        None => Ok((QualificationPolicy::default(), 0)),
    }
}

/// Save an instance/source/Curation qualification policy and recompute
/// collection outcomes atomically.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`] for a stale scope revision.
pub async fn set_qualification_policy(
    pool: &PgPool,
    scope_kind: &str,
    scope_id: i64,
    policy: &QualificationPolicy,
    expected_revision: i64,
    actor: &str,
) -> Result<i64, StoreError> {
    validate_policy_scope(scope_kind, scope_id)?;
    if scope_kind == "source" {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM curation_source WHERE id = $1)")
                .bind(scope_id)
                .fetch_one(pool)
                .await?;
        if !exists {
            return Err(StoreError::NotFound);
        }
    } else if scope_kind == "curation" {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM curation WHERE id = $1)")
                .bind(scope_id)
                .fetch_one(pool)
                .await?;
        if !exists {
            return Err(StoreError::NotFound);
        }
    }
    let mut tx = pool.begin().await?;
    let current: Option<i64> = sqlx::query_scalar(
        "SELECT revision FROM qualification_policy \
         WHERE scope_kind = $1 AND scope_id = $2 FOR UPDATE",
    )
    .bind(scope_kind)
    .bind(scope_id)
    .fetch_optional(&mut *tx)
    .await?;
    let revision = current.unwrap_or(0);
    if revision != expected_revision {
        return Err(StoreError::RevisionConflict {
            scope: format!("qualification_policy:{scope_kind}:{scope_id}"),
        });
    }
    let next_revision = revision + 1;
    upsert_policy_in_tx(&mut tx, scope_kind, scope_id, policy, next_revision, actor).await?;
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        "curation.policy.set",
        &format!("{scope_kind}:{scope_id}"),
        &format!("revision={next_revision}"),
    )
    .await?;
    let _ = reconcile_in_tx(&mut tx, actor).await?;
    tx.commit().await?;
    Ok(next_revision)
}

/// Preview the collection-state impact of a policy change without saving it.
///
/// # Errors
/// Returns [`StoreError`] for an invalid scope or database failure.
pub async fn preview_qualification_policy(
    pool: &PgPool,
    scope_kind: &str,
    scope_id: i64,
    policy: &QualificationPolicy,
) -> Result<PolicyPreview, StoreError> {
    validate_policy_scope(scope_kind, scope_id)?;
    let mut tx = pool.begin().await?;
    let current = state_counts_tx(&mut tx).await?;
    let before = state_map_tx(&mut tx).await?;
    let revision: Option<i64> = sqlx::query_scalar(
        "SELECT revision FROM qualification_policy \
         WHERE scope_kind = $1 AND scope_id = $2",
    )
    .bind(scope_kind)
    .bind(scope_id)
    .fetch_optional(&mut *tx)
    .await?;
    upsert_policy_in_tx(
        &mut tx,
        scope_kind,
        scope_id,
        policy,
        revision.unwrap_or(0) + 1,
        "preview",
    )
    .await?;
    let _ = recompute_collection_in_tx(&mut tx).await?;
    let proposed = state_counts_tx(&mut tx).await?;
    let after = state_map_tx(&mut tx).await?;
    let mut keys: std::collections::HashSet<(i64, i64, i64)> = before.keys().copied().collect();
    keys.extend(after.keys().copied());
    let changed = keys
        .into_iter()
        .filter(|key| before.get(key) != after.get(key))
        .count();
    tx.rollback().await?;
    Ok(PolicyPreview {
        current,
        proposed,
        changed: i64::try_from(changed).unwrap_or(i64::MAX),
    })
}
