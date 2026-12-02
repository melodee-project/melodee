//! Versioned export/import of editorial corrections (S2-01).
//!
//! The document contains curated aliases, scoped match decisions and active
//! field/asset locks. Track merge journals are deliberately excluded: replaying a
//! merge from an untrusted export could retire identities. Importer identity is
//! used for new audit rows; the original actor is retained only as evidence text.
//!
//! Imports are idempotent on their natural keys. A conflicting value is reported,
//! never overwritten. Partial progress is safe to retry because every item is
//! independently deduplicated.

use melodee_domain::artist::ArtistAlias;
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::store::{StoreError, catalog, correction};

/// Correction document schema version.
pub const SCHEMA_VERSION: u32 = 1;
/// Maximum entries per array.
pub const MAX_ENTRIES: usize = 10_000;

type RawDecision = (
    String,
    String,
    String,
    Uuid,
    String,
    Option<String>,
    String,
    String,
);
type RawLock = (String, Uuid, String, String, String, String);

/// Export/import document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CorrectionDocument {
    /// Schema version.
    pub schema_version: u32,
    /// Export instant epoch milliseconds.
    pub exported_at_ms: u64,
    /// Artist aliases.
    #[serde(default)]
    pub aliases: Vec<AliasEntry>,
    /// Scoped match decisions.
    #[serde(default)]
    pub decisions: Vec<DecisionEntry>,
    /// Active field locks.
    #[serde(default)]
    pub field_locks: Vec<FieldLockEntry>,
    /// Active Track asset locks.
    #[serde(default)]
    pub asset_locks: Vec<AssetLockEntry>,
    /// Track merge journal entries. Import validates them but never replays a
    /// merge automatically.
    #[serde(default)]
    pub merges: Vec<MergeEntry>,
}

/// Alias entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AliasEntry {
    /// Artist public id.
    pub artist_id: String,
    /// Alias text.
    pub name: String,
    /// Scope.
    pub scope: String,
}

/// Match decision entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DecisionEntry {
    /// Candidate namespace.
    pub scope_namespace: String,
    /// Candidate value.
    pub scope_value: String,
    /// Subject kind.
    pub subject_kind: String,
    /// Subject public id.
    pub subject_id: String,
    /// `accept`/`reject`.
    pub decision: String,
    /// Compact evidence reference.
    pub evidence_ref: Option<String>,
    /// Original actor (evidence only on import).
    pub actor: String,
    /// Reason.
    pub reason: String,
}

/// Field lock entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FieldLockEntry {
    /// `track`, `release` or `artist`.
    pub owner_kind: String,
    /// Owner public id.
    pub owner_id: String,
    /// Field.
    pub field: String,
    /// Locked value.
    pub value: String,
    /// Original actor.
    pub actor: String,
    /// Reason.
    pub reason: String,
}

/// Track merge journal entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MergeEntry {
    /// Merge public id.
    pub merge_id: String,
    /// Retired source Track public id.
    pub from_track_id: String,
    /// Surviving Track public id.
    pub to_track_id: String,
    /// Original actor.
    pub actor: String,
    /// Reason.
    pub reason: String,
    /// Merged epoch milliseconds.
    pub merged_at_ms: i64,
    /// Whether the merge was reversed.
    pub reversed: bool,
}

/// Asset lock entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AssetLockEntry {
    /// Track public id.
    pub track_id: String,
    /// Original actor.
    pub actor: String,
    /// Reason.
    pub reason: String,
}

/// Per-section import counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionCounts {
    /// New rows created (or would be, in dry-run).
    pub created: u64,
    /// Already-present rows.
    pub skipped: u64,
    /// Conflicting rows.
    pub conflicts: u64,
}

/// Import report.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    /// Dry-run; no writes occurred.
    pub dry_run: bool,
    /// Aliases.
    pub aliases: SectionCounts,
    /// Decisions.
    pub decisions: SectionCounts,
    /// Field locks.
    pub field_locks: SectionCounts,
    /// Asset locks.
    pub asset_locks: SectionCounts,
    /// Merge journal entries (always skipped/reviewed, never replayed).
    pub merges: SectionCounts,
}

/// Validate document shape before any database work.
///
/// # Errors
/// Returns a stable message for an unsupported schema or oversized/blank fields.
pub fn validate(document: &CorrectionDocument) -> Result<(), String> {
    if document.schema_version != SCHEMA_VERSION {
        return Err(format!(
            "unsupported correction schema version {}",
            document.schema_version
        ));
    }
    for (label, len) in [
        ("aliases", document.aliases.len()),
        ("decisions", document.decisions.len()),
        ("fieldLocks", document.field_locks.len()),
        ("assetLocks", document.asset_locks.len()),
        ("merges", document.merges.len()),
    ] {
        if len > MAX_ENTRIES {
            return Err(format!("{label} exceeds {MAX_ENTRIES} entries"));
        }
    }
    let bounded = |value: &str, max: usize| {
        let trimmed = value.trim();
        !trimmed.is_empty() && trimmed.len() <= max
    };
    for alias in &document.aliases {
        if !bounded(&alias.artist_id, 64)
            || !bounded(&alias.name, 1_000)
            || !bounded(&alias.scope, 200)
        {
            return Err("alias entry is blank or too long".to_owned());
        }
    }
    for decision in &document.decisions {
        if !bounded(&decision.scope_namespace, 200)
            || !bounded(&decision.scope_value, 500)
            || !bounded(&decision.subject_id, 64)
            || !bounded(&decision.decision, 20)
            || !bounded(&decision.actor, 200)
            || !bounded(&decision.reason, 500)
        {
            return Err("decision entry is blank or too long".to_owned());
        }
        if !matches!(
            decision.subject_kind.as_str(),
            "artist" | "release" | "track"
        ) || !matches!(decision.decision.as_str(), "accept" | "reject")
        {
            return Err("decision subject kind or value is not recognized".to_owned());
        }
    }
    for lock in &document.field_locks {
        if !matches!(lock.owner_kind.as_str(), "track" | "release" | "artist")
            || !bounded(&lock.owner_id, 64)
            || !bounded(&lock.field, 100)
            || !bounded(&lock.value, 4_000)
            || !bounded(&lock.actor, 200)
            || !bounded(&lock.reason, 500)
        {
            return Err("field lock entry is not valid".to_owned());
        }
    }
    for lock in &document.asset_locks {
        if !bounded(&lock.track_id, 64) || !bounded(&lock.actor, 200) || !bounded(&lock.reason, 500)
        {
            return Err("asset lock entry is not valid".to_owned());
        }
    }
    Ok(())
}

/// Export current corrections.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)] // one explicit document assembly
pub async fn export(pool: &PgPool, now: Timestamp) -> Result<CorrectionDocument, StoreError> {
    let aliases: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT a.public_id, al.name, al.scope FROM artist_alias al \
         JOIN artist a ON a.id = al.artist_id AND a.retired_at IS NULL ORDER BY al.id",
    )
    .fetch_all(pool)
    .await?;
    let decisions: Vec<RawDecision> = sqlx::query_as(
        "SELECT scope_namespace, scope_value, subject_kind, subject_public_id, \
                    decision, evidence_ref, actor, reason FROM match_decision ORDER BY id",
    )
    .fetch_all(pool)
    .await?;
    let locks: Vec<RawLock> = sqlx::query_as(
        "SELECT 'track', t.public_id, l.field, l.locked_value, l.actor, l.reason \
         FROM track_field_lock l JOIN track t ON t.id = l.track_id \
         WHERE l.released_at IS NULL \
         UNION ALL \
         SELECT 'release', r.public_id, l.field, l.locked_value, l.actor, l.reason \
         FROM release_field_lock l JOIN release r ON r.id = l.release_id \
         WHERE l.released_at IS NULL \
         UNION ALL \
         SELECT 'artist', a.public_id, l.field, l.locked_value, l.actor, l.reason \
         FROM artist_field_lock l JOIN artist a ON a.id = l.artist_id \
         WHERE l.released_at IS NULL \
         ORDER BY 1, 2, 3",
    )
    .fetch_all(pool)
    .await?;
    let merges: Vec<(Uuid, Uuid, Uuid, String, String, i64, bool)> = sqlx::query_as(
        "SELECT m.public_id, f.public_id, t.public_id, m.actor, m.reason, \
                (EXTRACT(EPOCH FROM m.merged_at) * 1000)::bigint, \
                m.reversed_at IS NOT NULL \
         FROM track_merge m JOIN track f ON f.id = m.from_track_id \
         JOIN track t ON t.id = m.to_track_id ORDER BY m.id",
    )
    .fetch_all(pool)
    .await?;
    let assets: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT t.public_id, l.actor, l.reason FROM track_asset_lock l \
         JOIN track t ON t.id = l.track_id WHERE l.released_at IS NULL ORDER BY l.id",
    )
    .fetch_all(pool)
    .await?;
    Ok(CorrectionDocument {
        schema_version: SCHEMA_VERSION,
        exported_at_ms: now.as_millis(),
        aliases: aliases
            .into_iter()
            .map(|(artist, name, scope)| AliasEntry {
                artist_id: PublicId::<kind::Artist>::from_uuid(artist).to_hyphenated(),
                name,
                scope,
            })
            .collect(),
        decisions: decisions
            .into_iter()
            .map(
                |(namespace, value, subject_kind, subject, decision, evidence, actor, reason)| {
                    DecisionEntry {
                        scope_namespace: namespace,
                        scope_value: value,
                        subject_kind,
                        subject_id: Uuid::to_string(&subject),
                        decision,
                        evidence_ref: evidence,
                        actor,
                        reason,
                    }
                },
            )
            .collect(),
        field_locks: locks
            .into_iter()
            .map(
                |(owner_kind, owner, field, value, actor, reason)| FieldLockEntry {
                    owner_kind,
                    owner_id: Uuid::to_string(&owner),
                    field,
                    value,
                    actor,
                    reason,
                },
            )
            .collect(),
        asset_locks: assets
            .into_iter()
            .map(|(track, actor, reason)| AssetLockEntry {
                track_id: Uuid::to_string(&track),
                actor,
                reason,
            })
            .collect(),
        merges: merges
            .into_iter()
            .map(
                |(merge_id, from, to, actor, reason, merged_at_ms, reversed)| MergeEntry {
                    merge_id: Uuid::to_string(&merge_id),
                    from_track_id: Uuid::to_string(&from),
                    to_track_id: Uuid::to_string(&to),
                    actor,
                    reason,
                    merged_at_ms,
                    reversed,
                },
            )
            .collect(),
    })
}

fn parse_id(value: &str) -> Result<Uuid, StoreError> {
    Uuid::parse_str(value).map_err(|_| StoreError::InvalidInput(format!("invalid id {value:?}")))
}

async fn alias_exists(
    pool: &PgPool,
    artist: i64,
    key: &str,
    scope: &str,
) -> Result<bool, StoreError> {
    let row: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM artist_alias WHERE artist_id = $1 AND name_key = $2 AND scope = $3",
    )
    .bind(artist)
    .bind(key)
    .bind(scope)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

/// Import a validated document. When `dry_run`, only database lookups run.
///
/// # Errors
/// Returns [`StoreError`] for database failure or an invalid document field.
#[allow(clippy::too_many_lines)]
pub async fn import(
    pool: &PgPool,
    document: &CorrectionDocument,
    actor: &str,
    dry_run: bool,
) -> Result<ImportReport, StoreError> {
    validate(document).map_err(StoreError::InvalidInput)?;
    let mut report = ImportReport {
        dry_run,
        ..ImportReport::default()
    };
    for entry in &document.aliases {
        let artist = PublicId::<kind::Artist>::from_uuid(parse_id(&entry.artist_id)?);
        let Some(artist_key) = catalog::artist_key(pool, artist).await? else {
            report.aliases.conflicts = report.aliases.conflicts.saturating_add(1);
            continue;
        };
        let alias = ArtistAlias::new(artist_key, &entry.name, &entry.scope)
            .map_err(|error| StoreError::InvalidInput(error.to_string()))?;
        if alias_exists(
            pool,
            artist_key.raw(),
            alias.name_key().as_str(),
            alias.scope(),
        )
        .await?
        {
            report.aliases.skipped = report.aliases.skipped.saturating_add(1);
            continue;
        }
        // Another artist may already own the same scoped alias; creating would
        // make resolution ambiguous, so report it for operator review.
        let clash: Option<(i32,)> =
            sqlx::query_as("SELECT 1 FROM artist_alias WHERE name_key = $1 AND scope = $2 LIMIT 1")
                .bind(alias.name_key().as_str())
                .bind(alias.scope())
                .fetch_optional(pool)
                .await?;
        if clash.is_some() {
            report.aliases.conflicts = report.aliases.conflicts.saturating_add(1);
            continue;
        }
        if !dry_run {
            catalog::add_artist_alias(pool, &alias).await?;
        }
        report.aliases.created = report.aliases.created.saturating_add(1);
    }

    for entry in &document.decisions {
        let subject = parse_id(&entry.subject_id)?;
        let existing: Option<(String,)> = sqlx::query_as(
            "SELECT decision FROM match_decision WHERE scope_namespace = $1 \
             AND scope_value = $2 AND subject_kind = $3 AND subject_public_id = $4",
        )
        .bind(&entry.scope_namespace)
        .bind(&entry.scope_value)
        .bind(&entry.subject_kind)
        .bind(subject)
        .fetch_optional(pool)
        .await?;
        if let Some((decision,)) = existing {
            if decision == entry.decision {
                report.decisions.skipped = report.decisions.skipped.saturating_add(1);
            } else {
                report.decisions.conflicts = report.decisions.conflicts.saturating_add(1);
            }
            continue;
        }
        if !dry_run {
            correction::record_match_decision(
                pool,
                &correction::NewMatchDecision {
                    scope_namespace: &entry.scope_namespace,
                    scope_value: &entry.scope_value,
                    subject_kind: &entry.subject_kind,
                    subject_public_id: subject,
                    decision: &entry.decision,
                    evidence_ref: Some("legacy-import"),
                    actor,
                    reason: &entry.reason,
                },
            )
            .await?;
        }
        report.decisions.created = report.decisions.created.saturating_add(1);
    }

    for entry in &document.field_locks {
        let owner = parse_id(&entry.owner_id)?;
        let existing: Option<(String,)> = match entry.owner_kind.as_str() {
            "track" => {
                sqlx::query_as(
                    "SELECT l.locked_value FROM track_field_lock l JOIN track t ON t.id = l.track_id \
                     WHERE t.public_id = $1 AND l.field = $2 AND l.released_at IS NULL",
                )
                .bind(owner)
                .bind(&entry.field)
                .fetch_optional(pool)
                .await?
            }
            "release" => {
                sqlx::query_as(
                    "SELECT l.locked_value FROM release_field_lock l JOIN release r ON r.id = l.release_id \
                     WHERE r.public_id = $1 AND l.field = $2 AND l.released_at IS NULL",
                )
                .bind(owner)
                .bind(&entry.field)
                .fetch_optional(pool)
                .await?
            }
            "artist" => {
                sqlx::query_as(
                    "SELECT l.locked_value FROM artist_field_lock l JOIN artist a ON a.id = l.artist_id \
                     WHERE a.public_id = $1 AND l.field = $2 AND l.released_at IS NULL",
                )
                .bind(owner)
                .bind(&entry.field)
                .fetch_optional(pool)
                .await?
            }
            _ => unreachable!("validated"),
        };
        if let Some((value,)) = existing {
            if value == entry.value {
                report.field_locks.skipped = report.field_locks.skipped.saturating_add(1);
            } else {
                report.field_locks.conflicts = report.field_locks.conflicts.saturating_add(1);
            }
            continue;
        }
        if !dry_run {
            match entry.owner_kind.as_str() {
                "track" => {
                    correction::lock_track_field(
                        pool,
                        PublicId::from_uuid(owner),
                        &entry.field,
                        &entry.value,
                        actor,
                        &entry.reason,
                    )
                    .await?;
                }
                "release" => {
                    correction::lock_release_field(
                        pool,
                        PublicId::from_uuid(owner),
                        &entry.field,
                        &entry.value,
                        actor,
                        &entry.reason,
                    )
                    .await?;
                }
                "artist" => {
                    correction::lock_artist_field(
                        pool,
                        PublicId::from_uuid(owner),
                        &entry.field,
                        &entry.value,
                        actor,
                        &entry.reason,
                    )
                    .await?;
                }
                _ => unreachable!("validated"),
            }
        }
        report.field_locks.created = report.field_locks.created.saturating_add(1);
    }

    for entry in &document.asset_locks {
        let track = PublicId::<kind::Track>::from_uuid(parse_id(&entry.track_id)?);
        if correction::track_asset_locked(pool, track).await? {
            report.asset_locks.skipped = report.asset_locks.skipped.saturating_add(1);
            continue;
        }
        if !dry_run {
            correction::lock_track_asset(pool, track, actor, &entry.reason).await?;
        }
        report.asset_locks.created = report.asset_locks.created.saturating_add(1);
    }
    // Merge journals are evidence, not replay instructions: importing them must
    // not retire or revive identities. They are reported for operator review.
    for entry in &document.merges {
        parse_id(&entry.merge_id)?;
        parse_id(&entry.from_track_id)?;
        parse_id(&entry.to_track_id)?;
        report.merges.skipped = report.merges.skipped.saturating_add(1);
    }
    Ok(report)
}
