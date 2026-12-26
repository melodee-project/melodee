//! Curation import staging, publication, edition state and score generations.
//!
//! No binary document content is stored here. Published editions are immutable;
//! source evidence and review decisions attach through explicit rows.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use melodee_domain::acclaim::{RankInput, Weight, competition_ranks, contribution_micros};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::text::search_key;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::types::Uuid;
use sqlx::{PgPool, Postgres, Row, Transaction};

use crate::curations::import::{
    Diagnostic, DraftRow, ImportMetadata, MAX_IMPORT_ENTRIES, PortableCuration, PortableEntry,
    PortableTarget,
};
use crate::store::StoreError;
use crate::store::operations;

const PROFILE_VERSION: &str = "curation-acclaim-v1";
const PARSER_VERSION: &str = "curation-import-v1";

/// A new import draft persisted for review.
#[derive(Debug, Clone)]
pub struct NewImport {
    /// Source and Curation metadata.
    pub metadata: ImportMetadata,
    /// Candidate rows (invalid rows remain).
    pub rows: Vec<DraftRow>,
    /// Document and row diagnostics.
    pub diagnostics: Vec<Diagnostic>,
    /// Input category (`url`, `paste`, `manual`, file format).
    pub input_kind: String,
    /// Sanitized requested URL, when applicable.
    pub input_url: Option<String>,
    /// Original file name, when applicable.
    pub input_name: Option<String>,
    /// Content fingerprint, when available.
    pub content_digest: Option<String>,
    /// Requesting actor.
    pub requested_by: String,
}

/// The durable result of creating an import draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedImport {
    /// Public import identity.
    pub public_id: Uuid,
    /// Current draft revision.
    pub revision: i64,
    /// Current status.
    pub status: String,
}

/// Stored import evidence.
#[derive(Debug, Clone)]
pub struct ImportRecord {
    /// Public import identity.
    pub public_id: Uuid,
    /// Current draft revision.
    pub revision: i64,
    /// Current status.
    pub status: String,
    /// Stored metadata.
    pub metadata: ImportMetadata,
    /// Candidate rows.
    pub rows: Vec<DraftRow>,
    /// Diagnostics.
    pub diagnostics: Vec<Diagnostic>,
    /// Current Curation, after publication.
    pub curation_public_id: Option<Uuid>,
    /// Current error code.
    pub error_code: Option<String>,
}

/// The result of applying a reviewed import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishOutcome {
    /// A new immutable edition and active generation were committed.
    Published {
        /// Curation public identity.
        curation_public_id: Uuid,
        /// New edition public identity.
        edition_public_id: Uuid,
        /// New active score generation public identity.
        generation_public_id: Uuid,
    },
    /// The same edition content already exists; no membership or score was added.
    Unchanged {
        /// Curation public identity.
        curation_public_id: Uuid,
        /// Existing edition public identity.
        edition_public_id: Uuid,
    },
}

/// A score generation switch result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerationResult {
    /// Active generation public identity.
    pub public_id: Uuid,
    /// Number of contribution rows written.
    pub contributions: usize,
    /// Number of summary rows written.
    pub summaries: usize,
}

fn hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(output, "{byte:02x}");
    }
    output
}

fn semantic_digest(metadata: &ImportMetadata, rows: &[DraftRow]) -> Result<String, StoreError> {
    let bytes = serde_json::to_vec(&(metadata, rows))
        .map_err(|error| StoreError::InvalidInput(format!("cannot fingerprint import: {error}")))?;
    Ok(hex(&Sha256::digest(bytes)))
}

fn input_json<T: Serialize>(value: &T) -> Result<Value, StoreError> {
    serde_json::to_value(value).map_err(|error| {
        StoreError::InvalidInput(format!("cannot serialize import evidence: {error}"))
    })
}

fn normalize_key(value: &str) -> String {
    search_key(value).map_or_else(
        || value.trim().to_lowercase(),
        |key| key.as_str().to_owned(),
    )
}

fn parse_uuid(value: Option<&str>) -> Option<Uuid> {
    value.and_then(|value| Uuid::parse_str(value).ok())
}

fn weight_from_scaled(value: i32) -> Weight {
    u32::try_from(value)
        .ok()
        .and_then(|value| Weight::from_scaled(value).ok())
        .unwrap_or(Weight::ZERO)
}

fn is_valid_curation_key(value: &str) -> bool {
    let bytes = value.as_bytes();
    (1..=100).contains(&bytes.len())
        && matches!(bytes[0], b'a'..=b'z' | b'0'..=b'9')
        && bytes[1..]
            .iter()
            .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-'))
}

fn validate_import_metadata(metadata: &ImportMetadata) -> Result<(), StoreError> {
    if !is_valid_curation_key(&metadata.source_key) {
        return Err(StoreError::InvalidInput(
            "sourceKey must be 1..=100 lowercase ASCII letters, digits, dots or hyphens, starting with a letter or digit".to_owned(),
        ));
    }
    if !is_valid_curation_key(&metadata.curation_key) {
        return Err(StoreError::InvalidInput(
            "curationKey must be 1..=100 lowercase ASCII letters, digits, dots or hyphens, starting with a letter or digit".to_owned(),
        ));
    }
    if !is_valid_curation_key(&metadata.edition_key) {
        return Err(StoreError::InvalidInput(
            "editionKey must be 1..=100 lowercase ASCII letters, digits, dots or hyphens, starting with a letter or digit".to_owned(),
        ));
    }
    if !(1..=500).contains(&metadata.source_name.trim().chars().count()) {
        return Err(StoreError::InvalidInput(
            "sourceName must be between 1 and 500 characters".to_owned(),
        ));
    }
    if !(1..=500).contains(&metadata.title.trim().chars().count()) {
        return Err(StoreError::InvalidInput(
            "title must be between 1 and 500 characters".to_owned(),
        ));
    }
    if !matches!(
        metadata.classification.as_str(),
        "editorial" | "commercial" | "community" | "award" | "aggregate" | "personal"
    ) {
        return Err(StoreError::InvalidInput(
            "classification must be one of editorial, commercial, community, award, aggregate or personal".to_owned(),
        ));
    }
    if !matches!(
        metadata.ordering.as_str(),
        "ranked" | "chronological" | "alphabetical" | "unranked" | "custom"
    ) {
        return Err(StoreError::InvalidInput(
            "ordering must be one of ranked, chronological, alphabetical, unranked or custom"
                .to_owned(),
        ));
    }
    if let Some(raw_weight) = metadata.weight_suggested.as_deref() {
        let weight = Weight::parse(raw_weight)
            .map_err(|error| StoreError::InvalidInput(error.to_string()))?;
        if weight.scaled() > 100_000 {
            return Err(StoreError::InvalidInput(
                "weightSuggested must not exceed 10.0000".to_owned(),
            ));
        }
    }
    Ok(())
}

fn validate_publish_rows(rows: &[DraftRow]) -> Result<(), StoreError> {
    if rows.is_empty() || rows.len() > MAX_IMPORT_ENTRIES {
        return Err(StoreError::InvalidInput(
            "an edition must contain between 1 and 20000 rows".to_owned(),
        ));
    }
    let mut positions = HashSet::new();
    let mut included = 0_usize;
    for row in rows {
        if let Some(diagnostic) = &row.diagnostic
            && !diagnostic.trim().is_empty()
        {
            return Err(StoreError::InvalidInput(format!(
                "row {} still has a diagnostic: {diagnostic}",
                row.line_number
            )));
        }
        let Some(position) = row.source_position else {
            return Err(StoreError::InvalidInput(format!(
                "row {} has no source position",
                row.line_number
            )));
        };
        if position < 1 {
            return Err(StoreError::InvalidInput(format!(
                "row {} has a non-positive source position",
                row.line_number
            )));
        }
        if !positions.insert(position) {
            return Err(StoreError::InvalidInput(format!(
                "position {position} is used more than once"
            )));
        }
        if let Some(rank) = row.source_rank
            && !(1..=10_000_000).contains(&rank)
        {
            return Err(StoreError::InvalidInput(format!(
                "row {} has an invalid rank",
                row.line_number
            )));
        }
        if row.printed_artist.trim().is_empty() || row.printed_release.trim().is_empty() {
            return Err(StoreError::InvalidInput(format!(
                "row {} is missing Artist or Release text",
                row.line_number
            )));
        }
        if row.raw_excerpt.trim().is_empty() {
            return Err(StoreError::InvalidInput(format!(
                "row {} is missing source evidence",
                row.line_number
            )));
        }
        if row.included {
            included += 1;
        } else if row
            .excluded_reason
            .as_deref()
            .is_none_or(|reason| reason.trim().is_empty())
        {
            return Err(StoreError::InvalidInput(format!(
                "row {} is excluded without a reason",
                row.line_number
            )));
        }
    }
    if included == 0 {
        return Err(StoreError::InvalidInput(
            "an edition must include at least one row".to_owned(),
        ));
    }
    Ok(())
}

/// Create a staged import draft. The caller must already have authorized the
/// request. No Curation, reference or catalog row is created here.
///
/// # Errors
/// Returns [`StoreError`] for invalid structure, serialization or database
/// failure.
pub async fn create_import(pool: &PgPool, input: NewImport) -> Result<CreatedImport, StoreError> {
    if input.rows.is_empty() && input.input_kind != "url" {
        return Err(StoreError::InvalidInput(
            "an import needs at least one row".to_owned(),
        ));
    }
    if input.input_kind != "url" {
        validate_import_metadata(&input.metadata)?;
    }
    let mut tx = pool.begin().await?;
    let public_id = PublicId::<kind::CurationImport>::generate().as_uuid();
    let metadata = input_json(&input.metadata)?;
    let diagnostics = input_json(&input.diagnostics)?;
    let source_id: Option<i64> =
        sqlx::query_scalar("SELECT id FROM curation_source WHERE source_key = $1")
            .bind(&input.metadata.source_key)
            .fetch_optional(&mut *tx)
            .await?;
    let curation_id: Option<i64> = if let Some(source_id) = source_id {
        sqlx::query_scalar("SELECT id FROM curation WHERE source_id = $1 AND curation_key = $2")
            .bind(source_id)
            .bind(&input.metadata.curation_key)
            .fetch_optional(&mut *tx)
            .await?
    } else {
        None
    };
    let row = sqlx::query(
        "INSERT INTO curation_import_run \
         (public_id, source_id, curation_id, input_kind, input_url, input_name, metadata, \
          status, parser_version, content_digest, draft_revision, diagnostics, requested_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'staged', $8, $9, 1, $10, $11) \
         RETURNING id, draft_revision, status",
    )
    .bind(public_id)
    .bind(source_id)
    .bind(curation_id)
    .bind(&input.input_kind)
    .bind(input.input_url.as_deref())
    .bind(input.input_name.as_deref())
    .bind(&metadata)
    .bind(PARSER_VERSION)
    .bind(input.content_digest.as_deref())
    .bind(&diagnostics)
    .bind(&input.requested_by)
    .fetch_one(&mut *tx)
    .await?;
    let import_id: i64 = row.get("id");
    let revision: i64 = row.get("draft_revision");
    let status: String = row.get("status");
    for row in &input.rows {
        let targets = input_json(&row.targets)?;
        sqlx::query(
            "INSERT INTO curation_import_row \
             (import_id, line_number, source_position, source_rank, raw_rank_label, tier, \
              printed_artist, printed_release, printed_year, raw_excerpt, page_locator, \
              mb_release_group_id, mb_release_id, mb_artist_id, diagnostic, excluded_reason, \
              note, targets, included, revision) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, \
                     $17, $18, $19, 1)",
        )
        .bind(import_id)
        .bind(row.line_number)
        .bind(row.source_position)
        .bind(row.source_rank)
        .bind(row.raw_rank_label.as_deref())
        .bind(row.tier.as_deref())
        .bind(&row.printed_artist)
        .bind(&row.printed_release)
        .bind(row.printed_year)
        .bind(&row.raw_excerpt)
        .bind(row.page_locator.as_deref())
        .bind(parse_uuid(row.mb_release_group_id.as_deref()))
        .bind(parse_uuid(row.mb_release_id.as_deref()))
        .bind(parse_uuid(row.mb_artist_id.as_deref()))
        .bind(row.diagnostic.as_deref())
        .bind(row.excluded_reason.as_deref())
        .bind(row.note.as_deref())
        .bind(&targets)
        .bind(row.included)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(CreatedImport {
        public_id,
        revision,
        status,
    })
}

fn row_from_db(row: &sqlx::postgres::PgRow) -> Result<DraftRow, StoreError> {
    let targets: Value = row.try_get("targets")?;
    let targets: Vec<PortableTarget> = serde_json::from_value(targets).map_err(|error| {
        StoreError::InvalidInput(format!("stored import targets are invalid: {error}"))
    })?;
    Ok(DraftRow {
        line_number: row.try_get("line_number")?,
        source_position: row.try_get("source_position")?,
        source_rank: row.try_get("source_rank")?,
        raw_rank_label: row.try_get("raw_rank_label")?,
        tier: row.try_get("tier")?,
        printed_artist: row.try_get("printed_artist")?,
        printed_release: row.try_get("printed_release")?,
        printed_year: row.try_get("printed_year")?,
        raw_excerpt: row.try_get("raw_excerpt")?,
        page_locator: row.try_get("page_locator")?,
        mb_release_group_id: row
            .try_get::<Option<Uuid>, _>("mb_release_group_id")?
            .map(|value| value.to_string()),
        mb_release_id: row
            .try_get::<Option<Uuid>, _>("mb_release_id")?
            .map(|value| value.to_string()),
        mb_artist_id: row
            .try_get::<Option<Uuid>, _>("mb_artist_id")?
            .map(|value| value.to_string()),
        diagnostic: row.try_get("diagnostic")?,
        excluded_reason: row.try_get("excluded_reason")?,
        note: row.try_get("note")?,
        targets,
        included: row.try_get("included")?,
    })
}

async fn load_import_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    public_id: Uuid,
    lock: bool,
) -> Result<
    (
        i64,
        i64,
        String,
        ImportMetadata,
        Vec<DraftRow>,
        Vec<Diagnostic>,
    ),
    StoreError,
> {
    let query = if lock {
        "SELECT id, source_id, curation_id, status, draft_revision, metadata, diagnostics \
         FROM curation_import_run WHERE public_id = $1 FOR UPDATE"
    } else {
        "SELECT id, source_id, curation_id, status, draft_revision, metadata, diagnostics \
         FROM curation_import_run WHERE public_id = $1"
    };
    let row = sqlx::query(query)
        .bind(public_id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or(StoreError::NotFound)?;
    let import_id: i64 = row.get("id");
    let status: String = row.get("status");
    let revision: i64 = row.get("draft_revision");
    let metadata_value: Value = row.get("metadata");
    let metadata: ImportMetadata = serde_json::from_value(metadata_value).map_err(|error| {
        StoreError::InvalidInput(format!("stored import metadata is invalid: {error}"))
    })?;
    let diagnostics_value: Value = row.get("diagnostics");
    let diagnostics: Vec<Diagnostic> =
        serde_json::from_value(diagnostics_value).map_err(|error| {
            StoreError::InvalidInput(format!("stored import diagnostics are invalid: {error}"))
        })?;
    let rows = sqlx::query(
        "SELECT line_number, source_position, source_rank, raw_rank_label, tier, \
                printed_artist, printed_release, printed_year, raw_excerpt, page_locator, \
                mb_release_group_id, mb_release_id, mb_artist_id, diagnostic, excluded_reason, \
                note, targets, included \
         FROM curation_import_row WHERE import_id = $1 ORDER BY line_number, id",
    )
    .bind(import_id)
    .fetch_all(&mut **tx)
    .await?;
    let rows = rows
        .iter()
        .map(row_from_db)
        .collect::<Result<Vec<_>, _>>()?;
    Ok((import_id, revision, status, metadata, rows, diagnostics))
}

/// Read a staged import and its rows.
///
/// # Errors
/// Returns [`StoreError`] when the import does not exist or stored evidence is
/// malformed.
pub async fn get_import(pool: &PgPool, public_id: Uuid) -> Result<ImportRecord, StoreError> {
    let mut tx = pool.begin().await?;
    let (_id, revision, status, metadata, rows, diagnostics) =
        load_import_in_tx(&mut tx, public_id, false).await?;
    let curation_public_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT c.public_id FROM curation c \
         JOIN curation_import_run i ON i.curation_id = c.id \
         WHERE i.public_id = $1",
    )
    .bind(public_id)
    .fetch_optional(&mut *tx)
    .await?;
    let error_code: Option<String> =
        sqlx::query_scalar("SELECT error_code FROM curation_import_run WHERE public_id = $1")
            .bind(public_id)
            .fetch_one(&mut *tx)
            .await?;
    tx.commit().await?;
    Ok(ImportRecord {
        public_id,
        revision,
        status,
        metadata,
        rows,
        diagnostics,
        curation_public_id,
        error_code,
    })
}

async fn ensure_source_tx(
    tx: &mut Transaction<'_, Postgres>,
    metadata: &ImportMetadata,
) -> Result<(i64, i32, bool), StoreError> {
    if let Some(row) = sqlx::query(
        "SELECT id, weight_scaled, archived_at IS NOT NULL AS archived \
         FROM curation_source WHERE source_key = $1 FOR UPDATE",
    )
    .bind(&metadata.source_key)
    .fetch_optional(&mut **tx)
    .await?
    {
        let id: i64 = row.get("id");
        let weight: i32 = row.get("weight_scaled");
        let archived: bool = row.get("archived");
        if archived {
            return Err(StoreError::InvalidInput(
                "the Curation source is archived".to_owned(),
            ));
        }
        return Ok((id, weight, false));
    }
    let public_id = PublicId::<kind::CurationSource>::generate().as_uuid();
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO curation_source \
         (public_id, source_key, display_name, provenance_kind, canonical_origin, \
          weight_scaled, revision) \
         VALUES ($1, $2, $3, $4, $5, 10000, 1) RETURNING id",
    )
    .bind(public_id)
    .bind(&metadata.source_key)
    .bind(&metadata.source_name)
    .bind(&metadata.classification)
    .bind(metadata.source_url.as_deref())
    .fetch_one(&mut **tx)
    .await?;
    Ok((id, 10_000, true))
}

async fn ensure_curation_tx(
    tx: &mut Transaction<'_, Postgres>,
    source_id: i64,
    metadata: &ImportMetadata,
) -> Result<(i64, Uuid, Option<i64>, i32, bool), StoreError> {
    if let Some(row) = sqlx::query(
        "SELECT id, public_id, title, active_edition_id, weight_scaled, scoring_enabled \
         FROM curation WHERE source_id = $1 AND curation_key = $2 FOR UPDATE",
    )
    .bind(source_id)
    .bind(&metadata.curation_key)
    .fetch_optional(&mut **tx)
    .await?
    {
        let existing_id: i64 = row.get("id");
        let existing_title: String = row.get("title");
        if existing_title == "Imported Curation"
            && !metadata.title.trim().is_empty()
            && metadata.title.trim() != "Imported Curation"
        {
            sqlx::query("UPDATE curation SET title = $2, updated_at = now() WHERE id = $1")
                .bind(existing_id)
                .bind(metadata.title.trim())
                .execute(&mut **tx)
                .await?;
        }
        return Ok((
            existing_id,
            row.get("public_id"),
            row.get("active_edition_id"),
            row.get("weight_scaled"),
            row.get("scoring_enabled"),
        ));
    }
    let weight = metadata
        .weight_suggested
        .as_deref()
        .map(Weight::parse)
        .transpose()
        .map_err(|error| StoreError::InvalidInput(error.to_string()))?
        .unwrap_or(Weight::ONE);
    let mut scoring_enabled = metadata.scoring_suggested;
    if metadata.classification == "aggregate" {
        scoring_enabled = false;
    }
    let public_id = PublicId::<kind::Curation>::generate().as_uuid();
    let tags = input_json(&metadata.tags)?;
    let exclusions = input_json(&metadata.exclusions)?;
    sqlx::query(
        "INSERT INTO curation \
         (public_id, source_id, curation_key, title, classification, ordering, ranking_basis, \
          genre, period, market, criteria, description, tags, exclusions, scoring_enabled, \
          weight_scaled, state, revision) \
         VALUES ($1, $2, $3, $4, $5, $6, NULL, $7, $8, $9, $10, $11, $12, $13, $14, $15, \
                 'draft', 1)",
    )
    .bind(public_id)
    .bind(source_id)
    .bind(&metadata.curation_key)
    .bind(&metadata.title)
    .bind(&metadata.classification)
    .bind(&metadata.ordering)
    .bind(metadata.genre.as_deref())
    .bind(metadata.period.as_deref())
    .bind(metadata.market.as_deref())
    .bind(metadata.criteria.as_deref())
    .bind(metadata.description.as_deref())
    .bind(&tags)
    .bind(&exclusions)
    .bind(scoring_enabled)
    .bind(i32::try_from(weight.scaled()).unwrap_or(10_000))
    .execute(&mut **tx)
    .await?;
    let row = sqlx::query(
        "SELECT id, public_id, active_edition_id, weight_scaled, scoring_enabled \
         FROM curation WHERE source_id = $1 AND curation_key = $2",
    )
    .bind(source_id)
    .bind(&metadata.curation_key)
    .fetch_one(&mut **tx)
    .await?;
    Ok((
        row.get("id"),
        row.get("public_id"),
        row.get("active_edition_id"),
        row.get("weight_scaled"),
        row.get("scoring_enabled"),
    ))
}

pub(crate) async fn resolve_reference_tx(
    tx: &mut Transaction<'_, Postgres>,
    artist: &str,
    title: &str,
    year: Option<i16>,
    release_kind: Option<&str>,
    mb_group: Option<Uuid>,
    mb_artist: Option<Uuid>,
) -> Result<i64, StoreError> {
    let artist_key = normalize_key(artist);
    let title_key = normalize_key(title);
    let by_group: Option<i64> = if let Some(group) = mb_group {
        sqlx::query_scalar(
            "SELECT id FROM curation_reference \
             WHERE mb_release_group_id = $1 AND retired_at IS NULL LIMIT 1",
        )
        .bind(group)
        .fetch_optional(&mut **tx)
        .await?
    } else {
        None
    };
    if let Some(id) = by_group {
        return Ok(id);
    }
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM curation_reference \
         WHERE artist_key = $1 AND canonical_title_key = $2 \
           AND original_year IS NOT DISTINCT FROM $3 \
           AND release_kind IS NOT DISTINCT FROM $4 \
           AND retired_at IS NULL LIMIT 1",
    )
    .bind(&artist_key)
    .bind(&title_key)
    .bind(year)
    .bind(release_kind)
    .fetch_optional(&mut **tx)
    .await?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let public_id = PublicId::<kind::CurationReference>::generate().as_uuid();
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO curation_reference \
         (public_id, preferred_artist, artist_key, title, title_key, canonical_title_key, \
          original_year, release_kind, mb_release_group_id, mb_artist_id, revision) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 1) RETURNING id",
    )
    .bind(public_id)
    .bind(artist)
    .bind(&artist_key)
    .bind(title)
    .bind(&title_key)
    .bind(&title_key)
    .bind(year)
    .bind(release_kind)
    .bind(mb_group)
    .bind(mb_artist)
    .fetch_one(&mut **tx)
    .await?;
    Ok(id)
}

async fn create_edition_tx(
    tx: &mut Transaction<'_, Postgres>,
    curation_id: i64,
    metadata: &ImportMetadata,
    edition_key: &str,
    digest: &str,
    actor: &str,
) -> Result<Uuid, StoreError> {
    let public_id = PublicId::<kind::CurationEdition>::generate().as_uuid();
    sqlx::query(
        "INSERT INTO curation_edition \
         (public_id, curation_id, edition_key, curator, source_url, published_date, updated_date, \
          content_digest, parser_version, expected_size, entry_count, target_count, is_partial, \
          published_by) \
         VALUES ($1, $2, $3, $4, $5, $6::text::date, $7::text::date, $8, $9, $10, 0, 0, TRUE, $11)",
    )
    .bind(public_id)
    .bind(curation_id)
    .bind(edition_key)
    .bind(metadata.curator.as_deref())
    .bind(metadata.source_url.as_deref())
    .bind(metadata.published.as_deref())
    .bind(metadata.updated.as_deref())
    .bind(digest)
    .bind(PARSER_VERSION)
    .bind(metadata.expected_size)
    .bind(actor)
    .execute(&mut **tx)
    .await?;
    Ok(public_id)
}

async fn insert_edition_entries_tx(
    tx: &mut Transaction<'_, Postgres>,
    edition_public_id: Uuid,
    rows: &[DraftRow],
) -> Result<(i64, i64), StoreError> {
    let edition_id: i64 =
        sqlx::query_scalar("SELECT id FROM curation_edition WHERE public_id = $1")
            .bind(edition_public_id)
            .fetch_one(&mut **tx)
            .await?;
    let mut entry_count = 0_i64;
    let mut target_count = 0_i64;
    for row in rows {
        let public_id = PublicId::<kind::CurationEntry>::generate().as_uuid();
        let position = row
            .source_position
            .ok_or_else(|| StoreError::InvalidInput("entry has no position".to_owned()))?;
        let entry_id: i64 = sqlx::query_scalar(
            "INSERT INTO curation_entry \
             (public_id, edition_id, position, published_rank, raw_rank_label, tier, \
              printed_artist, printed_release, printed_year, raw_excerpt, page_locator, \
              mb_release_group_id, mb_release_id, mb_artist_id, excluded_reason, note) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16) \
             RETURNING id",
        )
        .bind(public_id)
        .bind(edition_id)
        .bind(position)
        .bind(row.source_rank)
        .bind(row.raw_rank_label.as_deref())
        .bind(row.tier.as_deref())
        .bind(&row.printed_artist)
        .bind(&row.printed_release)
        .bind(row.printed_year)
        .bind(&row.raw_excerpt)
        .bind(row.page_locator.as_deref())
        .bind(parse_uuid(row.mb_release_group_id.as_deref()))
        .bind(parse_uuid(row.mb_release_id.as_deref()))
        .bind(parse_uuid(row.mb_artist_id.as_deref()))
        .bind(row.excluded_reason.as_deref())
        .bind(row.note.as_deref())
        .fetch_one(&mut **tx)
        .await?;
        entry_count += 1;
        if !row.included {
            continue;
        }
        let targets: Vec<PortableTarget> = if row.targets.is_empty() {
            vec![PortableTarget {
                artist: row.printed_artist.clone(),
                release: row.printed_release.clone(),
                year: row.printed_year,
                musicbrainz_release_group_id: row.mb_release_group_id.clone(),
                musicbrainz_release_id: row.mb_release_id.clone(),
                musicbrainz_artist_id: row.mb_artist_id.clone(),
            }]
        } else {
            row.targets.clone()
        };
        for (index, target) in targets.iter().enumerate() {
            let reference_id = resolve_reference_tx(
                tx,
                &target.artist,
                &target.release,
                target.year,
                None,
                parse_uuid(target.musicbrainz_release_group_id.as_deref()),
                parse_uuid(target.musicbrainz_artist_id.as_deref()),
            )
            .await?;
            sqlx::query(
                "INSERT INTO curation_entry_target \
                 (entry_id, subposition, reference_id, review_state, confidence_reason, revision) \
                 VALUES ($1, $2, $3, $4, $5, 1)",
            )
            .bind(entry_id)
            .bind(i16::try_from(index + 1).unwrap_or(i16::MAX))
            .bind(reference_id)
            .bind(if targets.len() > 1 {
                "combined_review"
            } else {
                "confirmed"
            })
            .bind(if targets.len() > 1 {
                "explicit multi-target import requires reviewed subpositions"
            } else {
                "operator reviewed the single source identity"
            })
            .execute(&mut **tx)
            .await?;
            target_count += 1;
        }
    }
    sqlx::query("UPDATE curation_edition SET entry_count = $2, target_count = $3 WHERE id = $1")
        .bind(edition_id)
        .bind(entry_count)
        .bind(target_count)
        .execute(&mut **tx)
        .await?;
    Ok((entry_count, target_count))
}

async fn previous_active_generation(
    tx: &mut Transaction<'_, Postgres>,
) -> Result<Option<(i64, Uuid)>, StoreError> {
    let row = sqlx::query(
        "SELECT id, public_id FROM curation_score_generation \
         WHERE status = 'active' FOR UPDATE",
    )
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(|row| (row.get("id"), row.get("public_id"))))
}

#[derive(Debug, Clone)]
struct ContributionInput {
    curation_id: i64,
    reference_id: i64,
    entry_id: Option<i64>,
    eligible_rank: Option<i32>,
    edition_target_count: i32,
    source_id: i64,
    curation_weight: i32,
    source_weight: i32,
    score_micros: i64,
    inclusion_state: &'static str,
    reason: Option<&'static str>,
}

#[derive(Debug, Clone, Default)]
struct ReferenceAggregate {
    score_micros: i64,
    curation_count: i32,
    scoring_count: i32,
    publishers: BTreeSet<i64>,
    first_places: i32,
    top_ten_count: i32,
    best_rank: Option<i32>,
    public_id: Uuid,
}

/// Rebuild and atomically activate one score generation inside the caller's
/// transaction. The caller must already hold the publication lock and have
/// updated the relevant edition/state pointers.
#[allow(clippy::too_many_lines)]
pub(crate) async fn rebuild_scores_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    actor: &str,
) -> Result<GenerationResult, StoreError> {
    let active = sqlx::query(
        "SELECT c.id, c.public_id, c.source_id, c.weight_scaled, c.scoring_enabled, \
                c.active_edition_id, e.target_count, s.weight_scaled AS source_weight \
         FROM curation c \
         JOIN curation_source s ON s.id = c.source_id \
         JOIN curation_edition e ON e.id = c.active_edition_id \
         WHERE c.state = 'active' AND s.archived_at IS NULL \
         ORDER BY c.id FOR UPDATE OF c",
    )
    .fetch_all(&mut **tx)
    .await?;
    let previous = previous_active_generation(tx).await?;
    if let Some((previous_id, _)) = previous {
        sqlx::query("UPDATE curation_score_generation SET status = 'superseded' WHERE id = $1")
            .bind(previous_id)
            .execute(&mut **tx)
            .await?;
    }
    let generation_public_id = PublicId::<kind::CurationReference>::generate().as_uuid();
    let mut input_material = String::new();
    for row in &active {
        let curation_id: i64 = row.get("id");
        let edition_id: i64 = row.get("active_edition_id");
        let _ = write!(input_material, "{curation_id}:{edition_id};");
    }
    let input_version = hex(&Sha256::digest(input_material.as_bytes()));
    let generation_id: i64 = sqlx::query_scalar(
        "INSERT INTO curation_score_generation \
         (public_id, status, profile_version, input_version, previous_generation_id, requested_by) \
         VALUES ($1, 'building', $2, $3, $4, $5) RETURNING id",
    )
    .bind(generation_public_id)
    .bind(PROFILE_VERSION)
    .bind(&input_version)
    .bind(previous.map(|(id, _)| id))
    .bind(actor)
    .fetch_one(&mut **tx)
    .await?;
    let mut contribution_count = 0_usize;
    let mut aggregates: BTreeMap<i64, ReferenceAggregate> = BTreeMap::new();
    let mut contributions = Vec::new();

    for row in &active {
        let curation_id: i64 = row.get("id");
        let source_id: i64 = row.get("source_id");
        let curation_weight: i32 = row.get("weight_scaled");
        let scoring_enabled: bool = row.get("scoring_enabled");
        let edition_id: i64 = row.get("active_edition_id");
        let target_count: i32 = row.get("target_count");
        let source_weight: i32 = row.get("source_weight");
        let entries = sqlx::query(
            "SELECT e.id AS entry_id, e.published_rank, t.reference_id, \
                    r.public_id AS reference_public_id, t.review_state \
             FROM curation_entry e \
             JOIN curation_entry_target t ON t.entry_id = e.id \
             JOIN curation_reference r ON r.id = t.reference_id \
             WHERE e.edition_id = $1 AND e.excluded_reason IS NULL \
               AND t.review_state IN ('confirmed', 'auto_linked') \
             ORDER BY e.position, t.subposition",
        )
        .bind(edition_id)
        .fetch_all(&mut **tx)
        .await?;
        let mut best: BTreeMap<i64, (Option<i32>, Option<i64>, Uuid)> = BTreeMap::new();
        for entry in &entries {
            let reference_id: i64 = entry.get("reference_id");
            let rank: Option<i32> = entry.get("published_rank");
            let entry_id: Option<i64> = entry.get("entry_id");
            let public_id: Uuid = entry.get("reference_public_id");
            let current = best
                .entry(reference_id)
                .or_insert((None, entry_id, public_id));
            if current.0.is_none() {
                current.0 = rank;
            } else if let Some(rank) = rank {
                current.0 = Some(current.0.map_or(rank, |existing| existing.min(rank)));
            }
            current.1 = current.1.or(entry_id);
            current.2 = public_id;
        }
        for (reference_id, (best_rank, entry_id, public_id)) in best {
            let curation_weight = weight_from_scaled(curation_weight);
            let source_weight = weight_from_scaled(source_weight);
            let scored =
                scoring_enabled && curation_weight.scaled() > 0 && source_weight.scaled() > 0;
            let score_micros = contribution_micros(
                curation_weight,
                source_weight,
                best_rank.and_then(|rank| u32::try_from(rank).ok()),
                scored,
            )
            .map_err(|error| StoreError::InvalidInput(error.to_string()))?;
            let inclusion_state = if scored && score_micros > 0 {
                "scored"
            } else {
                "tracking_only"
            };
            contributions.push(ContributionInput {
                curation_id,
                reference_id,
                entry_id,
                eligible_rank: best_rank,
                edition_target_count: target_count,
                source_id,
                curation_weight: i32::try_from(curation_weight.scaled()).unwrap_or(0),
                source_weight: i32::try_from(source_weight.scaled()).unwrap_or(0),
                score_micros,
                inclusion_state,
                reason: if inclusion_state == "tracking_only" {
                    Some(if scoring_enabled {
                        "no positive scoring evidence or zero weight"
                    } else {
                        "scoring disabled for this Curation/source"
                    })
                } else {
                    None
                },
            });
            let aggregate = aggregates.entry(reference_id).or_default();
            aggregate.public_id = public_id;
            aggregate.score_micros += score_micros;
            aggregate.curation_count += 1;
            aggregate.publishers.insert(source_id);
            if inclusion_state == "scored" {
                aggregate.scoring_count += 1;
                if best_rank == Some(1) {
                    aggregate.first_places += 1;
                }
                if best_rank.is_some_and(|rank| rank <= 10) {
                    aggregate.top_ten_count += 1;
                }
                if let Some(rank) = best_rank {
                    aggregate.best_rank = Some(
                        aggregate
                            .best_rank
                            .map_or(rank, |existing| existing.min(rank)),
                    );
                }
            }
        }
    }

    for contribution in &contributions {
        sqlx::query(
            "INSERT INTO curation_contribution \
             (generation_id, curation_id, reference_id, entry_id, eligible_rank, \
              edition_target_count, source_id, curation_weight_scaled, source_weight_scaled, \
              score_micros, inclusion_state, reason) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(generation_id)
        .bind(contribution.curation_id)
        .bind(contribution.reference_id)
        .bind(contribution.entry_id)
        .bind(contribution.eligible_rank)
        .bind(contribution.edition_target_count)
        .bind(contribution.source_id)
        .bind(contribution.curation_weight)
        .bind(contribution.source_weight)
        .bind(contribution.score_micros)
        .bind(contribution.inclusion_state)
        .bind(contribution.reason)
        .execute(&mut **tx)
        .await?;
        contribution_count += 1;
    }

    let ranked: Vec<RankInput> = aggregates
        .iter()
        .filter(|(_, aggregate)| aggregate.score_micros > 0)
        .map(|(_, aggregate)| RankInput {
            reference_id: aggregate.public_id,
            score_micros: aggregate.score_micros,
            curation_count: u32::try_from(aggregate.scoring_count).unwrap_or(0),
            best_rank: aggregate
                .best_rank
                .and_then(|rank| u32::try_from(rank).ok()),
        })
        .collect();
    let ranks: HashMap<Uuid, u32> = competition_ranks(ranked)
        .into_iter()
        .map(|row| (row.reference_id, row.rank))
        .collect();
    let mut summary_count = 0_usize;
    for (reference_id, aggregate) in &aggregates {
        let rank = ranks.get(&aggregate.public_id).copied();
        sqlx::query(
            "INSERT INTO curation_global_summary \
             (generation_id, reference_id, score_micros, rank, curation_count, scoring_count, \
              publisher_count, first_places, top_ten_count, best_rank) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(generation_id)
        .bind(reference_id)
        .bind(aggregate.score_micros)
        .bind(rank.and_then(|rank| i32::try_from(rank).ok()))
        .bind(aggregate.curation_count)
        .bind(aggregate.scoring_count)
        .bind(i32::try_from(aggregate.publishers.len()).unwrap_or(i32::MAX))
        .bind(aggregate.first_places)
        .bind(aggregate.top_ten_count)
        .bind(aggregate.best_rank)
        .execute(&mut **tx)
        .await?;
        summary_count += 1;
    }
    sqlx::query(
        "UPDATE curation_score_generation \
         SET status = 'active', activated_at = now(), finished_at = now() WHERE id = $1",
    )
    .bind(generation_id)
    .execute(&mut **tx)
    .await?;
    Ok(GenerationResult {
        public_id: generation_public_id,
        contributions: contribution_count,
        summaries: summary_count,
    })
}

/// Publish one reviewed import as an immutable edition and coherent generation.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`] for a stale draft, [`StoreError::NotFound`]
/// for an unknown import and [`StoreError::InvalidInput`] for unbindable evidence.
#[allow(clippy::too_many_lines)]
pub async fn publish_import(
    pool: &PgPool,
    public_id: Uuid,
    expected_revision: i64,
    actor: &str,
) -> Result<PublishOutcome, StoreError> {
    let mut tx = pool.begin().await?;
    let (import_id, revision, status, metadata, rows, diagnostics) =
        load_import_in_tx(&mut tx, public_id, true).await?;
    if revision != expected_revision {
        return Err(StoreError::RevisionConflict {
            scope: format!("curation_import:{public_id}"),
        });
    }
    if matches!(status.as_str(), "cancelled" | "published" | "applying") {
        return Err(StoreError::InvalidState {
            entity: "curation_import",
            state: status,
        });
    }
    if !diagnostics.is_empty() {
        return Err(StoreError::InvalidInput(
            "the reviewed draft still has document diagnostics".to_owned(),
        ));
    }
    validate_publish_rows(&rows)?;
    validate_import_metadata(&metadata)?;
    let digest = semantic_digest(&metadata, &rows)?;
    let (source_id, _source_weight, _new_source) = ensure_source_tx(&mut tx, &metadata).await?;
    let (curation_id, curation_public_id, active_edition_id, _curation_weight, _scoring) =
        ensure_curation_tx(&mut tx, source_id, &metadata).await?;

    if let Some(existing) = sqlx::query(
        "SELECT id, public_id, content_digest FROM curation_edition \
         WHERE curation_id = $1 AND edition_key = $2",
    )
    .bind(curation_id)
    .bind(&metadata.edition_key)
    .fetch_optional(&mut *tx)
    .await?
    {
        let existing_digest: String = existing.get("content_digest");
        if existing_digest == digest {
            sqlx::query(
                "UPDATE curation_import_run \
                 SET status = 'published', completed_at = now(), draft_revision = draft_revision + 1 \
                 WHERE id = $1",
            )
            .bind(import_id)
            .execute(&mut *tx)
            .await?;
            sqlx::query("UPDATE curation_import_run SET curation_id = $2 WHERE id = $1")
                .bind(import_id)
                .bind(curation_id)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            return Ok(PublishOutcome::Unchanged {
                curation_public_id,
                edition_public_id: existing.get("public_id"),
            });
        }
        return Err(StoreError::InvalidState {
            entity: "curation_edition",
            state: format!(
                "edition_key {} already has different content",
                metadata.edition_key
            ),
        });
    }

    let edition_public_id = create_edition_tx(
        &mut tx,
        curation_id,
        &metadata,
        &metadata.edition_key,
        &digest,
        actor,
    )
    .await?;
    let (entry_count, target_count) =
        insert_edition_entries_tx(&mut tx, edition_public_id, &rows).await?;
    let is_partial = metadata
        .expected_size
        .is_some_and(|expected| i64::from(expected) != entry_count);
    sqlx::query(
        "UPDATE curation_edition SET entry_count = $2, target_count = $3, is_partial = $4 \
         WHERE public_id = $1",
    )
    .bind(edition_public_id)
    .bind(entry_count)
    .bind(target_count)
    .bind(is_partial)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE curation \
         SET active_edition_id = (SELECT id FROM curation_edition WHERE public_id = $2), \
             state = 'active', revision = revision + 1, updated_at = now() \
         WHERE id = $1",
    )
    .bind(curation_id)
    .bind(edition_public_id)
    .execute(&mut *tx)
    .await?;
    if active_edition_id.is_some() {
        operations::insert_audit_in_tx(
            &mut tx,
            actor,
            "curation.edition.activate",
            &curation_public_id.to_string(),
            "activated a reviewed immutable edition",
        )
        .await?;
    }
    let generation = crate::store::curation_collection::reconcile_in_tx(&mut tx, actor)
        .await?
        .generation;
    sqlx::query(
        "UPDATE curation_import_run \
         SET status = 'published', curation_id = $2, completed_at = now(), \
             draft_revision = draft_revision + 1 \
         WHERE id = $1",
    )
    .bind(import_id)
    .bind(curation_id)
    .execute(&mut *tx)
    .await?;
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        "curation.import.publish",
        &public_id.to_string(),
        &format!(
            "published edition {edition_public_id}; entries={entry_count}; targets={target_count}; generation={}",
            generation.public_id
        ),
    )
    .await?;
    tx.commit().await?;
    Ok(PublishOutcome::Published {
        curation_public_id,
        edition_public_id,
        generation_public_id: generation.public_id,
    })
}

/// Rebuild a new score generation and activate it atomically.
///
/// # Errors
/// Returns [`StoreError`] for database or arithmetic failure.
pub async fn rebuild_scores(pool: &PgPool, actor: &str) -> Result<GenerationResult, StoreError> {
    let mut tx = pool.begin().await?;
    let result = rebuild_scores_in_tx(&mut tx, actor).await?;
    tx.commit().await?;
    Ok(result)
}

/// Activate an existing edition of a Curation and rebuild scores atomically.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`] for a stale Curation revision and
/// [`StoreError::NotFound`] for unknown resources.
pub async fn activate_edition(
    pool: &PgPool,
    curation_public_id: Uuid,
    edition_public_id: Uuid,
    expected_revision: i64,
    actor: &str,
) -> Result<GenerationResult, StoreError> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query("SELECT id, revision FROM curation WHERE public_id = $1 FOR UPDATE")
        .bind(curation_public_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(StoreError::NotFound)?;
    let curation_id: i64 = row.get("id");
    let revision: i64 = row.get("revision");
    if revision != expected_revision {
        return Err(StoreError::RevisionConflict {
            scope: format!("curation:{curation_public_id}"),
        });
    }
    let edition_id: i64 = sqlx::query_scalar(
        "SELECT id FROM curation_edition WHERE public_id = $1 AND curation_id = $2",
    )
    .bind(edition_public_id)
    .bind(curation_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(StoreError::NotFound)?;
    sqlx::query(
        "UPDATE curation SET active_edition_id = $2, state = 'active', revision = revision + 1, \
                updated_at = now() WHERE id = $1",
    )
    .bind(curation_id)
    .bind(edition_id)
    .execute(&mut *tx)
    .await?;
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        "curation.edition.activate",
        &curation_public_id.to_string(),
        &format!("activated edition {edition_public_id}"),
    )
    .await?;
    let generation = crate::store::curation_collection::reconcile_in_tx(&mut tx, actor)
        .await?
        .generation;
    tx.commit().await?;
    Ok(generation)
}

/// Archive a Curation without deleting its source history, editions or references.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`] for a stale revision or
/// [`StoreError::NotFound`] for an unknown Curation.
pub async fn archive_curation(
    pool: &PgPool,
    curation_public_id: Uuid,
    expected_revision: i64,
    actor: &str,
) -> Result<GenerationResult, StoreError> {
    let mut tx = pool.begin().await?;
    let row =
        sqlx::query("SELECT id, revision, state FROM curation WHERE public_id = $1 FOR UPDATE")
            .bind(curation_public_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(StoreError::NotFound)?;
    let revision: i64 = row.get("revision");
    if revision != expected_revision {
        return Err(StoreError::RevisionConflict {
            scope: format!("curation:{curation_public_id}"),
        });
    }
    let state: String = row.get("state");
    if state == "archived" {
        return Err(StoreError::InvalidState {
            entity: "curation",
            state,
        });
    }
    sqlx::query(
        "UPDATE curation SET state = 'archived', revision = revision + 1, updated_at = now() \
         WHERE id = $1",
    )
    .bind(row.get::<i64, _>("id"))
    .execute(&mut *tx)
    .await?;
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        "curation.archive",
        &curation_public_id.to_string(),
        "archived Curation; edition history retained",
    )
    .await?;
    let generation = crate::store::curation_collection::reconcile_in_tx(&mut tx, actor)
        .await?
        .generation;
    tx.commit().await?;
    Ok(generation)
}

/// Restore an archived Curation and rebuild scores atomically.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`] for a stale revision or
/// [`StoreError::NotFound`] for an unknown Curation.
pub async fn restore_curation(
    pool: &PgPool,
    curation_public_id: Uuid,
    expected_revision: i64,
    actor: &str,
) -> Result<GenerationResult, StoreError> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT id, revision, state, active_edition_id FROM curation \
         WHERE public_id = $1 FOR UPDATE",
    )
    .bind(curation_public_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(StoreError::NotFound)?;
    let revision: i64 = row.get("revision");
    if revision != expected_revision {
        return Err(StoreError::RevisionConflict {
            scope: format!("curation:{curation_public_id}"),
        });
    }
    let state: String = row.get("state");
    if state != "archived" {
        return Err(StoreError::InvalidState {
            entity: "curation",
            state,
        });
    }
    if row.get::<Option<i64>, _>("active_edition_id").is_none() {
        return Err(StoreError::InvalidInput(
            "the archived Curation has no edition to restore".to_owned(),
        ));
    }
    sqlx::query(
        "UPDATE curation SET state = 'active', revision = revision + 1, updated_at = now() \
         WHERE id = $1",
    )
    .bind(row.get::<i64, _>("id"))
    .execute(&mut *tx)
    .await?;
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        "curation.restore",
        &curation_public_id.to_string(),
        "restored Curation active membership",
    )
    .await?;
    let generation = crate::store::curation_collection::reconcile_in_tx(&mut tx, actor)
        .await?
        .generation;
    tx.commit().await?;
    Ok(generation)
}

/// Export the active edition as a portable v1 envelope.
///
/// # Errors
/// Returns [`StoreError::NotFound`] when the Curation or an active edition does
/// not exist.
#[allow(clippy::too_many_lines)]
pub async fn export_portable(
    pool: &PgPool,
    curation_public_id: Uuid,
) -> Result<PortableCuration, StoreError> {
    let row = sqlx::query(
        "SELECT c.id, c.curation_key, c.title, c.classification, c.ordering, \
                c.scoring_enabled, c.weight_scaled, c.genre, c.period, c.market, c.criteria, \
                c.description, c.tags, c.exclusions, c.active_edition_id, \
                s.source_key, s.display_name AS source_name \
         FROM curation c JOIN curation_source s ON s.id = c.source_id \
         WHERE c.public_id = $1",
    )
    .bind(curation_public_id)
    .fetch_optional(pool)
    .await?
    .ok_or(StoreError::NotFound)?;
    let edition_id: Option<i64> = row.get("active_edition_id");
    let edition_id = edition_id.ok_or(StoreError::NotFound)?;
    let edition = sqlx::query(
        "SELECT edition_key, curator, source_url, published_date::text AS published_date, \
                updated_date::text AS updated_date, expected_size \
         FROM curation_edition WHERE id = $1",
    )
    .bind(edition_id)
    .fetch_one(pool)
    .await?;
    let entries = sqlx::query(
        "SELECT e.position, e.published_rank, e.tier, e.printed_artist, e.printed_release, \
                e.printed_year, e.raw_excerpt, e.mb_release_group_id, e.mb_release_id, \
                e.mb_artist_id, e.note, \
                COALESCE((SELECT jsonb_agg(jsonb_build_object( \
                    'artist', r.preferred_artist, 'release', r.title, 'year', r.original_year, \
                    'musicbrainzReleaseGroupId', r.mb_release_group_id, \
                    'musicbrainzReleaseId', NULL, 'musicbrainzArtistId', r.mb_artist_id) \
                    ORDER BY t.subposition) \
                    FROM curation_entry_target t JOIN curation_reference r ON r.id = t.reference_id \
                    WHERE t.entry_id = e.id AND t.review_state IN ('confirmed', 'auto_linked')), '[]'::jsonb) AS targets \
         FROM curation_entry e WHERE e.edition_id = $1 ORDER BY e.position",
    )
    .bind(edition_id)
    .fetch_all(pool)
    .await?;
    let mut portable_entries = Vec::with_capacity(entries.len());
    for entry in entries {
        let targets_value: Value = entry.get("targets");
        let targets: Vec<PortableTarget> =
            serde_json::from_value(targets_value).map_err(|error| {
                StoreError::InvalidInput(format!("export targets are invalid: {error}"))
            })?;
        portable_entries.push(PortableEntry {
            position: entry.get("position"),
            rank: entry.get("published_rank"),
            artist: entry.get("printed_artist"),
            release: entry.get("printed_release"),
            year: entry.get("printed_year"),
            tier: entry.get("tier"),
            raw: entry.get("raw_excerpt"),
            musicbrainz_release_group_id: entry
                .get::<Option<Uuid>, _>("mb_release_group_id")
                .map(|value| value.to_string()),
            musicbrainz_release_id: entry
                .get::<Option<Uuid>, _>("mb_release_id")
                .map(|value| value.to_string()),
            musicbrainz_artist_id: entry
                .get::<Option<Uuid>, _>("mb_artist_id")
                .map(|value| value.to_string()),
            targets: if targets.is_empty() {
                None
            } else {
                Some(targets)
            },
            note: entry.get("note"),
        });
    }
    let weight_scaled: i32 = row.get("weight_scaled");
    let weight_suggested = Weight::from_scaled(u32::try_from(weight_scaled).unwrap_or(0))
        .ok()
        .and_then(|weight| {
            let scaled = weight.scaled();
            serde_json::from_str::<serde_json::Number>(&format!(
                "{}.{:04}",
                scaled / 10_000,
                scaled % 10_000
            ))
            .ok()
        });
    let tags_value: Value = row.get("tags");
    let exclusions_value: Value = row.get("exclusions");
    Ok(PortableCuration {
        format_version: 1,
        source_key: row.get("source_key"),
        source_name: row.get("source_name"),
        curation_key: row.get("curation_key"),
        edition_key: edition.get("edition_key"),
        title: row.get("title"),
        classification: row.get("classification"),
        ordering: row.get("ordering"),
        scoring_suggested: row.get("scoring_enabled"),
        entries: portable_entries,
        curator: edition.get("curator"),
        source_url: edition.get("source_url"),
        period: row.get("period"),
        market: row.get("market"),
        criteria: row.get("criteria"),
        updated: edition.get("updated_date"),
        published: edition.get("published_date"),
        genre: row.get("genre"),
        tags: serde_json::from_value(tags_value).map_err(|error| {
            StoreError::InvalidInput(format!("export tags are invalid: {error}"))
        })?,
        expected_size: edition.get("expected_size"),
        weight_suggested,
        description: row.get("description"),
        exclusions: serde_json::from_value(exclusions_value).map_err(|error| {
            StoreError::InvalidInput(format!("export exclusions are invalid: {error}"))
        })?,
        extensions: None,
    })
}

/// Import staging facts needed by a background fetch/parse job.
#[derive(Debug, Clone)]
pub struct ImportJob {
    /// Import public identity.
    pub public_id: Uuid,
    /// Input category.
    pub input_kind: String,
    /// Requested URL, when applicable.
    pub input_url: Option<String>,
    /// Metadata already supplied by the review form.
    pub metadata: ImportMetadata,
    /// Requesting actor.
    pub requested_by: String,
    /// Source row, when already known.
    pub source_id: Option<i64>,
    /// Curation row, when already known.
    pub curation_id: Option<i64>,
}

/// Read an import for background processing.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown import or an invalid stored
/// metadata object.
pub async fn load_import_job(pool: &PgPool, public_id: Uuid) -> Result<ImportJob, StoreError> {
    let row = sqlx::query(
        "SELECT input_kind, input_url, metadata, requested_by, source_id, curation_id \
         FROM curation_import_run WHERE public_id = $1",
    )
    .bind(public_id)
    .fetch_optional(pool)
    .await?
    .ok_or(StoreError::NotFound)?;
    let metadata_value: Value = row.get("metadata");
    let metadata: ImportMetadata = serde_json::from_value(metadata_value).map_err(|error| {
        StoreError::InvalidInput(format!("stored import metadata is invalid: {error}"))
    })?;
    Ok(ImportJob {
        public_id,
        input_kind: row.get("input_kind"),
        input_url: row.get("input_url"),
        metadata,
        requested_by: row.get("requested_by"),
        source_id: row.get("source_id"),
        curation_id: row.get("curation_id"),
    })
}

/// Replace a staged import's parsed rows and diagnostics after a background
/// fetch, or record its failed terminal attempt. No Curation or catalog row is
/// created.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown import and
/// [`StoreError::InvalidInput`] for malformed evidence.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub async fn replace_import_draft(
    pool: &PgPool,
    public_id: Uuid,
    metadata: &ImportMetadata,
    rows: &[DraftRow],
    diagnostics: &[Diagnostic],
    content_digest: Option<&str>,
    status: &str,
    error_code: Option<&str>,
    input_url: Option<&str>,
) -> Result<i64, StoreError> {
    if !matches!(status, "staged" | "ready" | "failed") {
        return Err(StoreError::InvalidInput(
            "only staged, ready or failed import states can be written by a parse job".to_owned(),
        ));
    }
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "UPDATE curation_import_run \
         SET metadata = $2, diagnostics = $3, content_digest = $4, status = $5, \
             error_code = $6, input_url = COALESCE($7, input_url), \
             draft_revision = draft_revision + 1, updated_at = now(), \
             completed_at = CASE WHEN $5 IN ('failed', 'ready') THEN now() ELSE NULL END \
         WHERE public_id = $1 RETURNING id, draft_revision",
    )
    .bind(public_id)
    .bind(input_json(metadata)?)
    .bind(input_json(&diagnostics.to_vec())?)
    .bind(content_digest)
    .bind(status)
    .bind(error_code)
    .bind(input_url)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(StoreError::NotFound)?;
    let import_id: i64 = row.get("id");
    let revision: i64 = row.get("draft_revision");
    sqlx::query("DELETE FROM curation_import_row WHERE import_id = $1")
        .bind(import_id)
        .execute(&mut *tx)
        .await?;
    for row in rows {
        sqlx::query(
            "INSERT INTO curation_import_row \
             (import_id, line_number, source_position, source_rank, raw_rank_label, tier, \
              printed_artist, printed_release, printed_year, raw_excerpt, page_locator, \
              mb_release_group_id, mb_release_id, mb_artist_id, diagnostic, excluded_reason, \
              note, targets, included, revision) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, \
                     $17, $18, $19, 1)",
        )
        .bind(import_id)
        .bind(row.line_number)
        .bind(row.source_position)
        .bind(row.source_rank)
        .bind(row.raw_rank_label.as_deref())
        .bind(row.tier.as_deref())
        .bind(&row.printed_artist)
        .bind(&row.printed_release)
        .bind(row.printed_year)
        .bind(&row.raw_excerpt)
        .bind(row.page_locator.as_deref())
        .bind(parse_uuid(row.mb_release_group_id.as_deref()))
        .bind(parse_uuid(row.mb_release_id.as_deref()))
        .bind(parse_uuid(row.mb_artist_id.as_deref()))
        .bind(row.diagnostic.as_deref())
        .bind(row.excluded_reason.as_deref())
        .bind(row.note.as_deref())
        .bind(input_json(&row.targets)?)
        .bind(row.included)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(revision)
}
