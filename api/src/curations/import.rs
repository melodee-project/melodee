//! Bounded Curation import parsing.
//!
//! Every parser produces candidate facts and diagnostics. It never publishes,
//! resolves a catalog identity, executes document content or contacts a source.

use std::collections::HashSet;
use std::fmt;

use calamine::{Data, Reader, open_workbook_auto_from_rs};
use melodee_domain::acclaim::Weight;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};
use serde_json::{Number, Value};

/// Maximum entries accepted from one import.
pub const MAX_IMPORT_ENTRIES: usize = 20_000;
/// Maximum decoded document size accepted by a parser.
pub const MAX_DOCUMENT_BYTES: usize = 30 * 1024 * 1024;

/// A row-level or document-level import diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    /// Stable machine code.
    pub code: String,
    /// One-based source line or entry index, when known.
    pub line: Option<i32>,
    /// Field name, when known.
    pub field: Option<String>,
    /// Human-readable repair hint. Never contains fetched page bodies or secrets.
    pub message: String,
}

impl Diagnostic {
    fn new(code: &str, line: Option<i32>, field: Option<&str>, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            line,
            field: field.map(str::to_owned),
            message: message.into(),
        }
    }
}

/// A source image that needs review and identity rather than catalog rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PortableTarget {
    /// Printed Artist credit for this target.
    pub artist: String,
    /// Printed Release title for this target.
    pub release: String,
    /// Original year, or null when unknown.
    pub year: Option<i16>,
    /// Verified `MusicBrainz` Release Group identifier, when supplied.
    #[serde(rename = "musicbrainzReleaseGroupId")]
    pub musicbrainz_release_group_id: Option<String>,
    /// Verified `MusicBrainz` Release identifier, when supplied.
    #[serde(rename = "musicbrainzReleaseId")]
    pub musicbrainz_release_id: Option<String>,
    /// Verified `MusicBrainz` Artist identifier, when supplied.
    #[serde(rename = "musicbrainzArtistId")]
    pub musicbrainz_artist_id: Option<String>,
}

/// One source entry in the portable v1 envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PortableEntry {
    /// Positive source position.
    pub position: i32,
    /// Exact published rank, or null for an unranked/tiered inclusion.
    pub rank: Option<i32>,
    /// Printed Artist credit.
    pub artist: String,
    /// Printed Release title.
    pub release: String,
    /// Printed original year, or null when unknown.
    pub year: Option<i16>,
    /// Named tier, or null.
    pub tier: Option<String>,
    /// Minimal source evidence for this row.
    pub raw: String,
    /// Verified `MusicBrainz` Release Group identifier, when supplied.
    #[serde(rename = "musicbrainzReleaseGroupId")]
    pub musicbrainz_release_group_id: Option<String>,
    /// Verified `MusicBrainz` Release identifier, when supplied.
    #[serde(rename = "musicbrainzReleaseId")]
    pub musicbrainz_release_id: Option<String>,
    /// Verified `MusicBrainz` Artist identifier, when supplied.
    #[serde(rename = "musicbrainzArtistId")]
    pub musicbrainz_artist_id: Option<String>,
    /// Optional reviewed split targets (CUR-15).
    #[serde(default)]
    pub targets: Option<Vec<PortableTarget>>,
    /// Optional operator note.
    #[serde(default)]
    pub note: Option<String>,
}

/// The portable v1 Curation envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PortableCuration {
    /// Envelope version; only 1 is supported.
    pub format_version: u32,
    /// Stable portable source key.
    pub source_key: String,
    /// Publisher display name.
    pub source_name: String,
    /// Stable portable Curation key.
    pub curation_key: String,
    /// Stable edition key.
    pub edition_key: String,
    /// Curation title.
    pub title: String,
    /// Provenance classification.
    pub classification: String,
    /// Ordering semantics.
    pub ordering: String,
    /// Whether scoring is suggested; never authority by itself.
    pub scoring_suggested: bool,
    /// Source entries.
    pub entries: Vec<PortableEntry>,
    /// Curator attribution, when known.
    #[serde(default)]
    pub curator: Option<String>,
    /// Declared source URL; metadata only until separately authorized.
    #[serde(default)]
    pub source_url: Option<String>,
    /// Coverage period.
    #[serde(default)]
    pub period: Option<String>,
    /// Market.
    #[serde(default)]
    pub market: Option<String>,
    /// Selection criteria.
    #[serde(default)]
    pub criteria: Option<String>,
    /// Last updated date.
    #[serde(default)]
    pub updated: Option<String>,
    /// Publication date.
    #[serde(default)]
    pub published: Option<String>,
    /// Genre.
    #[serde(default)]
    pub genre: Option<String>,
    /// Tags.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Expected source size.
    #[serde(default)]
    pub expected_size: Option<i32>,
    /// Suggested weight, retained exactly as a JSON decimal lexeme.
    #[serde(default)]
    pub weight_suggested: Option<Number>,
    /// Description.
    #[serde(default)]
    pub description: Option<String>,
    /// Explicit exclusions.
    #[serde(default)]
    pub exclusions: Vec<String>,
    /// Forward-compatible extension data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extensions: Option<Value>,
}

/// Imported Curation metadata, before review and publication.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportMetadata {
    /// Stable source key.
    pub source_key: String,
    /// Publisher name.
    pub source_name: String,
    /// Stable Curation key.
    pub curation_key: String,
    /// Edition key.
    pub edition_key: String,
    /// Title.
    pub title: String,
    /// Provenance classification.
    pub classification: String,
    /// Ordering mode.
    pub ordering: String,
    /// Whether scoring is suggested.
    pub scoring_suggested: bool,
    /// Curator attribution.
    pub curator: Option<String>,
    /// Declared source URL.
    pub source_url: Option<String>,
    /// Coverage period.
    pub period: Option<String>,
    /// Market.
    pub market: Option<String>,
    /// Criteria.
    pub criteria: Option<String>,
    /// Last updated date.
    pub updated: Option<String>,
    /// Published date.
    pub published: Option<String>,
    /// Genre.
    pub genre: Option<String>,
    /// Tags.
    pub tags: Vec<String>,
    /// Expected source size.
    pub expected_size: Option<i32>,
    /// Suggested weight as a validated exact decimal string.
    pub weight_suggested: Option<String>,
    /// Description.
    pub description: Option<String>,
    /// Exclusions.
    pub exclusions: Vec<String>,
    /// Extension data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extensions: Option<Value>,
}

/// One staged source row. Invalid rows remain present with diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftRow {
    /// One-based source line/entry number.
    pub line_number: i32,
    /// Parsed source position, when it could be read.
    pub source_position: Option<i32>,
    /// Parsed source rank; may be invalid until review.
    pub source_rank: Option<i32>,
    /// Original printed rank label.
    pub raw_rank_label: Option<String>,
    /// Named tier.
    pub tier: Option<String>,
    /// Printed Artist credit (may be empty for repair).
    pub printed_artist: String,
    /// Printed Release title (may be empty for repair).
    pub printed_release: String,
    /// Printed year, when valid.
    pub printed_year: Option<i16>,
    /// Minimal source evidence.
    pub raw_excerpt: String,
    /// Page/section locator.
    pub page_locator: Option<String>,
    /// Verified `MusicBrainz` Release Group identifier string.
    pub mb_release_group_id: Option<String>,
    /// Verified `MusicBrainz` Release identifier string.
    pub mb_release_id: Option<String>,
    /// Verified `MusicBrainz` Artist identifier string.
    pub mb_artist_id: Option<String>,
    /// Row diagnostic text, if any.
    pub diagnostic: Option<String>,
    /// Explicit exclusion reason.
    pub excluded_reason: Option<String>,
    /// Optional operator note.
    pub note: Option<String>,
    /// Reviewed split targets.
    pub targets: Vec<PortableTarget>,
    /// Whether the row is currently included.
    pub included: bool,
}

/// Parsed import evidence.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedEnvelope {
    /// Metadata from a portable envelope, when the format supplied it.
    pub metadata: Option<ImportMetadata>,
    /// Candidate rows.
    pub rows: Vec<DraftRow>,
    /// Document and row diagnostics.
    pub diagnostics: Vec<Diagnostic>,
}

/// Credit ordering declared by a source template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreditOrder {
    /// `Artist — Release (Year)`.
    ArtistFirst,
    /// `Release — Artist (Year)`.
    TitleFirst,
}

/// Import failure categories. Row-level repairs are diagnostics, not errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    /// Input was empty.
    Empty,
    /// Input exceeded the configured parse bound.
    TooLarge,
    /// Input was not valid UTF-8.
    InvalidUtf8,
    /// A format or optional worksheet was not supported.
    Unsupported(String),
    /// JSON or the portable envelope was structurally invalid.
    InvalidPortable(String),
    /// The workbook could not be read.
    InvalidWorkbook(String),
    /// A delimited import could not be parsed.
    InvalidDelimited(String),
}

impl fmt::Display for ImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => formatter.write_str("import input is empty"),
            Self::TooLarge => {
                formatter.write_str("import input or entry count exceeds the configured limit")
            }
            Self::InvalidUtf8 => formatter.write_str("import input is not valid UTF-8 text"),
            Self::Unsupported(detail) => write!(formatter, "unsupported import: {detail}"),
            Self::InvalidPortable(detail) => {
                write!(formatter, "invalid portable Curation: {detail}")
            }
            Self::InvalidWorkbook(detail) => write!(formatter, "invalid workbook: {detail}"),
            Self::InvalidDelimited(detail) => {
                write!(formatter, "invalid delimited input: {detail}")
            }
        }
    }
}

impl std::error::Error for ImportError {}

fn check_size(bytes: &[u8]) -> Result<(), ImportError> {
    if bytes.is_empty() {
        return Err(ImportError::Empty);
    }
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(ImportError::TooLarge);
    }
    Ok(())
}

fn strip_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)
}

fn valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) || key.len() > 100 {
        return false;
    }
    key.chars().all(|character| {
        character.is_ascii_lowercase()
            || character.is_ascii_digit()
            || matches!(character, '.' | '-')
    })
}

fn valid_date(value: &str) -> bool {
    let mut parts = value.split('-');
    let (Some(year), Some(month), Some(day), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    if year.len() != 4 || month.len() != 2 || day.len() != 2 {
        return false;
    }
    let (Ok(year), Ok(month), Ok(day)) = (
        year.parse::<u32>(),
        month.parse::<u32>(),
        day.parse::<u32>(),
    ) else {
        return false;
    };
    if year == 0 || !(1..=12).contains(&month) || day == 0 {
        return false;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    day <= days
}

fn valid_uuid(value: &str) -> bool {
    let groups: Vec<&str> = value.split('-').collect();
    groups.len() == 5
        && groups.iter().map(|part| part.len()).eq([8, 4, 4, 4, 12])
        && groups
            .iter()
            .all(|part| part.chars().all(|character| character.is_ascii_hexdigit()))
}

fn parse_uuid_field(
    value: Option<&str>,
    line: i32,
    field: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<String> {
    let value = value?.trim();
    if value.is_empty() {
        return None;
    }
    if valid_uuid(value) {
        Some(value.to_ascii_lowercase())
    } else {
        diagnostics.push(Diagnostic::new(
            "invalid_uuid",
            Some(line),
            Some(field),
            format!("{field} is not a UUID"),
        ));
        None
    }
}

#[allow(clippy::too_many_lines)]
fn metadata_from_portable(
    envelope: PortableCuration,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<ImportMetadata, ImportError> {
    if envelope.format_version != 1 {
        return Err(ImportError::InvalidPortable(format!(
            "formatVersion {} is not supported; expected 1",
            envelope.format_version
        )));
    }
    if !valid_key(&envelope.source_key) {
        return Err(ImportError::InvalidPortable(
            "sourceKey is invalid".to_owned(),
        ));
    }
    if !valid_key(&envelope.curation_key) {
        return Err(ImportError::InvalidPortable(
            "curationKey is invalid".to_owned(),
        ));
    }
    if !valid_key(&envelope.edition_key) {
        return Err(ImportError::InvalidPortable(
            "editionKey is invalid".to_owned(),
        ));
    }
    if envelope.source_name.trim().is_empty() || envelope.source_name.chars().count() > 500 {
        return Err(ImportError::InvalidPortable(
            "sourceName must be 1-500 characters".to_owned(),
        ));
    }
    if envelope.title.trim().is_empty() || envelope.title.chars().count() > 500 {
        return Err(ImportError::InvalidPortable(
            "title must be 1-500 characters".to_owned(),
        ));
    }
    if !matches!(
        envelope.classification.as_str(),
        "editorial" | "commercial" | "community" | "award" | "aggregate" | "personal"
    ) {
        return Err(ImportError::InvalidPortable(
            "classification is not known".to_owned(),
        ));
    }
    if !matches!(
        envelope.ordering.as_str(),
        "ranked" | "chronological" | "alphabetical" | "unranked" | "custom"
    ) {
        return Err(ImportError::InvalidPortable(
            "ordering is not known".to_owned(),
        ));
    }
    if envelope.entries.is_empty() || envelope.entries.len() > MAX_IMPORT_ENTRIES {
        return Err(ImportError::InvalidPortable(format!(
            "entries must contain 1-{MAX_IMPORT_ENTRIES} rows"
        )));
    }
    if let Some(expected) = envelope.expected_size
        && !(1..=i32::try_from(MAX_IMPORT_ENTRIES).unwrap_or(i32::MAX)).contains(&expected)
    {
        return Err(ImportError::InvalidPortable(
            "expectedSize is out of range".to_owned(),
        ));
    }
    if envelope.tags.len() > 100
        || envelope
            .tags
            .iter()
            .any(|tag| tag.trim().is_empty() || tag.chars().count() > 500)
        || envelope.exclusions.len() > 1000
        || envelope
            .exclusions
            .iter()
            .any(|item| item.trim().is_empty() || item.chars().count() > 500)
    {
        return Err(ImportError::InvalidPortable(
            "tags or exclusions are out of bounds".to_owned(),
        ));
    }
    for (field, value) in [
        ("curator", envelope.curator.as_deref()),
        ("period", envelope.period.as_deref()),
        ("market", envelope.market.as_deref()),
        ("criteria", envelope.criteria.as_deref()),
        ("genre", envelope.genre.as_deref()),
    ] {
        if let Some(value) = value
            && (value.trim().is_empty() || value.chars().count() > 500)
        {
            diagnostics.push(Diagnostic::new(
                "invalid_metadata",
                None,
                Some(field),
                format!("{field} must be 1-500 characters when present"),
            ));
        }
    }
    if let Some(description) = &envelope.description
        && description.chars().count() > 5000
    {
        diagnostics.push(Diagnostic::new(
            "invalid_metadata",
            None,
            Some("description"),
            "description must be at most 5000 characters",
        ));
    }
    for (field, value) in [
        ("updated", envelope.updated.as_deref()),
        ("published", envelope.published.as_deref()),
    ] {
        if let Some(value) = value
            && !valid_date(value)
        {
            diagnostics.push(Diagnostic::new(
                "invalid_date",
                None,
                Some(field),
                format!("{field} must be an ISO date"),
            ));
        }
    }
    if let Some(url) = &envelope.source_url
        && (url.chars().count() > 2048 || url.chars().any(char::is_control))
    {
        diagnostics.push(Diagnostic::new(
            "invalid_source_url",
            None,
            Some("sourceUrl"),
            "sourceUrl is too long or contains control characters",
        ));
    }
    let weight_suggested = match envelope.weight_suggested {
        Some(number) => {
            let text = number.to_string();
            if let Err(error) = Weight::parse(&text) {
                diagnostics.push(Diagnostic::new(
                    "invalid_weight",
                    None,
                    Some("weightSuggested"),
                    error.to_string(),
                ));
            }
            Some(text)
        }
        None => None,
    };
    Ok(ImportMetadata {
        source_key: envelope.source_key,
        source_name: envelope.source_name,
        curation_key: envelope.curation_key,
        edition_key: envelope.edition_key,
        title: envelope.title,
        classification: envelope.classification,
        ordering: envelope.ordering,
        scoring_suggested: envelope.scoring_suggested,
        curator: envelope.curator,
        source_url: envelope.source_url,
        period: envelope.period,
        market: envelope.market,
        criteria: envelope.criteria,
        updated: envelope.updated,
        published: envelope.published,
        genre: envelope.genre,
        tags: envelope.tags,
        expected_size: envelope.expected_size,
        weight_suggested,
        description: envelope.description,
        exclusions: envelope.exclusions,
        extensions: envelope.extensions,
    })
}

fn validate_rank_and_position(
    row: &mut DraftRow,
    ordering: Option<&str>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if let Some(position) = row.source_position
        && position < 1
    {
        diagnostics.push(Diagnostic::new(
            "invalid_position",
            Some(row.line_number),
            Some("position"),
            "position must be positive",
        ));
    }
    if let Some(rank) = row.source_rank {
        if !(1..=10_000_000).contains(&rank) {
            diagnostics.push(Diagnostic::new(
                "invalid_rank",
                Some(row.line_number),
                Some("rank"),
                "rank must be between 1 and 10000000",
            ));
        }
        if matches!(
            ordering,
            Some("chronological" | "alphabetical" | "unranked")
        ) {
            diagnostics.push(Diagnostic::new(
                "rank_not_allowed",
                Some(row.line_number),
                Some("rank"),
                "this ordering must not carry a numeric rank",
            ));
        }
    }
    if row.printed_artist.trim().is_empty() {
        diagnostics.push(Diagnostic::new(
            "missing_artist",
            Some(row.line_number),
            Some("artist"),
            "Artist credit is required",
        ));
    }
    if row.printed_release.trim().is_empty() {
        diagnostics.push(Diagnostic::new(
            "missing_release",
            Some(row.line_number),
            Some("release"),
            "Release title is required",
        ));
    }
    if row.printed_artist.chars().count() > 1000 || row.printed_release.chars().count() > 1000 {
        diagnostics.push(Diagnostic::new(
            "text_too_long",
            Some(row.line_number),
            Some("artist"),
            "Artist and Release text must be at most 1000 characters",
        ));
    }
    if row.raw_excerpt.trim().is_empty() {
        diagnostics.push(Diagnostic::new(
            "missing_evidence",
            Some(row.line_number),
            Some("raw"),
            "source evidence text is required",
        ));
    } else if row.raw_excerpt.chars().count() > 5000 {
        diagnostics.push(Diagnostic::new(
            "evidence_too_long",
            Some(row.line_number),
            Some("raw"),
            "source evidence must be at most 5000 characters",
        ));
    }
    if let Some(year) = row.printed_year
        && !(1..=9999).contains(&year)
    {
        diagnostics.push(Diagnostic::new(
            "invalid_year",
            Some(row.line_number),
            Some("year"),
            "year must be between 1 and 9999",
        ));
    }
    if row.targets.len() > 20 {
        diagnostics.push(Diagnostic::new(
            "too_many_targets",
            Some(row.line_number),
            Some("targets"),
            "one entry may have at most 20 split targets",
        ));
    }
}

fn row_from_portable(
    entry: PortableEntry,
    line: i32,
    diagnostics: &mut Vec<Diagnostic>,
) -> DraftRow {
    let targets = entry.targets.unwrap_or_default();
    DraftRow {
        line_number: line,
        source_position: Some(entry.position),
        source_rank: entry.rank,
        raw_rank_label: None,
        tier: entry.tier,
        printed_artist: entry.artist,
        printed_release: entry.release,
        printed_year: entry.year,
        raw_excerpt: entry.raw,
        page_locator: None,
        mb_release_group_id: parse_uuid_field(
            entry.musicbrainz_release_group_id.as_deref(),
            line,
            "musicbrainzReleaseGroupId",
            diagnostics,
        ),
        mb_release_id: parse_uuid_field(
            entry.musicbrainz_release_id.as_deref(),
            line,
            "musicbrainzReleaseId",
            diagnostics,
        ),
        mb_artist_id: parse_uuid_field(
            entry.musicbrainz_artist_id.as_deref(),
            line,
            "musicbrainzArtistId",
            diagnostics,
        ),
        diagnostic: None,
        excluded_reason: None,
        note: entry.note,
        targets,
        included: true,
    }
}

fn validate_envelope(value: &Value) -> Result<(), ImportError> {
    let Some(object) = value.as_object() else {
        return Err(ImportError::InvalidPortable(
            "the envelope must be a JSON object".to_owned(),
        ));
    };
    if object.get("formatVersion").and_then(Value::as_u64) != Some(1) {
        return Err(ImportError::InvalidPortable(
            "formatVersion must be 1".to_owned(),
        ));
    }
    let Some(entries) = object.get("entries").and_then(Value::as_array) else {
        return Err(ImportError::InvalidPortable(
            "entries must be an array".to_owned(),
        ));
    };
    if entries.is_empty() || entries.len() > MAX_IMPORT_ENTRIES {
        return Err(ImportError::InvalidPortable(format!(
            "entries must contain 1-{MAX_IMPORT_ENTRIES} rows"
        )));
    }
    for (index, entry) in entries.iter().enumerate() {
        let Some(entry) = entry.as_object() else {
            return Err(ImportError::InvalidPortable(format!(
                "entry {} is not an object",
                index + 1
            )));
        };
        for field in [
            "position", "rank", "artist", "release", "year", "tier", "raw",
        ] {
            if !entry.contains_key(field) {
                return Err(ImportError::InvalidPortable(format!(
                    "entry {} is missing required field {field}",
                    index + 1
                )));
            }
        }
    }
    Ok(())
}

fn duplicate_position_diagnostics(rows: &mut [DraftRow], diagnostics: &mut Vec<Diagnostic>) {
    let mut seen = HashSet::new();
    for row in rows {
        let Some(position) = row.source_position else {
            continue;
        };
        if !seen.insert(position) {
            let message = format!("position {position} is used by more than one row");
            diagnostics.push(Diagnostic::new(
                "duplicate_position",
                Some(row.line_number),
                Some("position"),
                message,
            ));
        }
    }
}

fn apply_row_diagnostics_to_rows(rows: &mut [DraftRow], diagnostics: &[Diagnostic]) {
    for row in rows {
        let messages: Vec<_> = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.line == Some(row.line_number))
            .map(|diagnostic| diagnostic.message.clone())
            .collect();
        if !messages.is_empty() {
            let prefix = row.diagnostic.take().unwrap_or_default();
            let suffix = messages.join("; ");
            row.diagnostic = Some(if prefix.is_empty() {
                suffix
            } else {
                format!("{prefix}; {suffix}")
            });
        }
    }
}

/// Parse a portable JSON Curation envelope.
///
/// # Errors
/// Returns a structural error when the document or its metadata cannot be
/// interpreted. Invalid rows remain in the result with diagnostics where they
/// can be represented.
pub fn parse_portable_json(bytes: &[u8]) -> Result<ParsedEnvelope, ImportError> {
    check_size(bytes)?;
    let text = std::str::from_utf8(strip_bom(bytes)).map_err(|_| ImportError::InvalidUtf8)?;
    let value: Value = serde_json::from_str(text)
        .map_err(|error| ImportError::InvalidPortable(error.to_string()))?;
    validate_envelope(&value)?;
    let envelope: PortableCuration = serde_json::from_value(value)
        .map_err(|error| ImportError::InvalidPortable(error.to_string()))?;
    let ordering = envelope.ordering.clone();
    let mut diagnostics = Vec::new();
    let metadata = metadata_from_portable(envelope.clone(), &mut diagnostics)?;
    let mut rows = Vec::with_capacity(envelope.entries.len());
    for (index, entry) in envelope.entries.into_iter().enumerate() {
        rows.push(row_from_portable(
            entry,
            i32::try_from(index + 1).unwrap_or(i32::MAX),
            &mut diagnostics,
        ));
    }
    if ordering == "ranked" && !rows.iter().any(|row| row.source_rank.is_some()) {
        diagnostics.push(Diagnostic::new(
            "ranked_without_rank",
            None,
            Some("entries"),
            "a ranked Curation requires at least one exact published rank",
        ));
    }
    for row in &mut rows {
        validate_rank_and_position(row, Some(&ordering), &mut diagnostics);
    }
    duplicate_position_diagnostics(&mut rows, &mut diagnostics);
    apply_row_diagnostics_to_rows(&mut rows, &diagnostics);
    Ok(ParsedEnvelope {
        metadata: Some(metadata),
        rows,
        diagnostics,
    })
}

const ARTIST_HEADERS: &[&str] = &["artist", "artist credit", "band", "performer"];
const RELEASE_HEADERS: &[&str] = &[
    "release",
    "title",
    "release title",
    "album",
    "album title",
    "record",
];
const YEAR_HEADERS: &[&str] = &["year", "original year", "released", "release year"];
const RANK_HEADERS: &[&str] = &["rank", "published rank", "#"];
const POSITION_HEADERS: &[&str] = &["position", "pos", "source position"];

fn header_key(value: &str) -> String {
    value
        .trim()
        .trim_start_matches('\u{feff}')
        .chars()
        .filter(|character| !matches!(character, ' ' | '_' | '-' | '\t'))
        .flat_map(char::to_lowercase)
        .collect()
}

fn column_index(headers: &[String], names: &[&str]) -> Option<usize> {
    headers.iter().position(|header| {
        names
            .iter()
            .any(|name| header_key(header) == header_key(name))
    })
}

fn has_recognized_headers(headers: &[String]) -> bool {
    column_index(headers, ARTIST_HEADERS).is_some()
        || column_index(headers, RELEASE_HEADERS).is_some()
}

fn recognized_header_count(headers: &[String]) -> usize {
    [
        ARTIST_HEADERS,
        RELEASE_HEADERS,
        YEAR_HEADERS,
        RANK_HEADERS,
        POSITION_HEADERS,
    ]
    .into_iter()
    .filter(|group| column_index(headers, group).is_some())
    .count()
}

fn parse_header_line(line: &str, delimiter: u8) -> Option<Vec<String>> {
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .from_reader(line.as_bytes());
    let record = reader.records().next()?.ok()?;
    Some(record.iter().map(|cell| cell.trim().to_owned()).collect())
}

fn detect_delimiter(first_line: &str, preferred: u8) -> u8 {
    if let Some(headers) = parse_header_line(first_line, preferred)
        && headers.len() >= 2
        && has_recognized_headers(&headers)
    {
        return preferred;
    }
    let mut best: Option<(usize, usize, u8)> = None;
    for candidate in *b",\t|;" {
        if let Some(headers) = parse_header_line(first_line, candidate)
            && headers.len() >= 2
            && has_recognized_headers(&headers)
        {
            let score = recognized_header_count(&headers);
            let cols = headers.len();
            if best.is_none_or(|(best_score, best_cols, _)| (score, cols) > (best_score, best_cols))
            {
                best = Some((score, cols, candidate));
            }
        }
    }
    best.map_or(preferred, |(_, _, delimiter)| delimiter)
}

fn strip_leading_blank_lines(text: &str) -> &str {
    let mut rest = text;
    while let Some(newline) = rest.find('\n') {
        if rest[..newline].trim().is_empty() {
            rest = &rest[newline + 1..];
        } else {
            break;
        }
    }
    rest
}

fn truncate_preview(value: &str, max_chars: usize) -> String {
    let mut chars = value.chars();
    let preview: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{preview}…")
    } else {
        preview
    }
}

fn parse_optional_i32(value: &str) -> Result<Option<i32>, std::num::ParseIntError> {
    let value = value.trim();
    if value.is_empty() {
        Ok(None)
    } else {
        value.parse::<i32>().map(Some)
    }
}

fn parse_optional_i16(value: &str) -> Result<Option<i16>, std::num::ParseIntError> {
    let value = value.trim();
    if value.is_empty() {
        Ok(None)
    } else {
        value.parse::<i16>().map(Some)
    }
}

#[allow(clippy::too_many_lines)]
fn values_to_row(
    values: &[String],
    line: i32,
    headers: &[String],
    diagnostics: &mut Vec<Diagnostic>,
) -> DraftRow {
    let get = |names: &[&str]| {
        column_index(headers, names)
            .and_then(|index| values.get(index))
            .map_or("", String::as_str)
            .trim()
            .to_owned()
    };
    let raw_position = get(POSITION_HEADERS);
    let source_position = if let Ok(position) = parse_optional_i32(&raw_position) {
        position
    } else {
        diagnostics.push(Diagnostic::new(
            "invalid_position",
            Some(line),
            Some("position"),
            format!(
                "position '{}' is not an integer",
                truncate_preview(&raw_position, 40)
            ),
        ));
        None
    };
    let raw_rank = get(RANK_HEADERS);
    let source_rank = if let Ok(rank) = parse_optional_i32(&raw_rank) {
        rank
    } else {
        diagnostics.push(Diagnostic::new(
            "invalid_rank",
            Some(line),
            Some("rank"),
            format!(
                "rank '{}' is not an integer",
                truncate_preview(&raw_rank, 40)
            ),
        ));
        None
    };
    let raw_year = get(YEAR_HEADERS);
    let printed_year = if let Ok(year) = parse_optional_i16(&raw_year) {
        year
    } else {
        diagnostics.push(Diagnostic::new(
            "invalid_year",
            Some(line),
            Some("year"),
            format!(
                "year '{}' is not a valid integer",
                truncate_preview(&raw_year, 40)
            ),
        ));
        None
    };
    let printed_artist = get(ARTIST_HEADERS);
    let printed_release = get(RELEASE_HEADERS);
    let raw = get(&["raw", "excerpt", "evidence"]);
    let raw_excerpt = if raw.is_empty() {
        values
            .iter()
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .collect::<Vec<_>>()
            .join(" | ")
    } else {
        raw
    };
    let note = get(&["note", "comment"]);
    let raw_rank_label = get(&["rank label", "raw rank", "ranklabel"]);
    DraftRow {
        line_number: line,
        source_position,
        source_rank,
        raw_rank_label: (!raw_rank_label.is_empty()).then_some(raw_rank_label),
        tier: {
            let tier = get(&["tier", "tier label"]);
            (!tier.is_empty()).then_some(tier)
        },
        printed_artist,
        printed_release,
        printed_year,
        raw_excerpt,
        page_locator: {
            let locator = get(&["page", "locator", "page locator"]);
            (!locator.is_empty()).then_some(locator)
        },
        mb_release_group_id: parse_uuid_field(
            Some(&get(&["musicbrainzreleasegroupid", "release group id"])),
            line,
            "musicbrainzReleaseGroupId",
            diagnostics,
        ),
        mb_release_id: parse_uuid_field(
            Some(&get(&["musicbrainzreleaseid", "release id"])),
            line,
            "musicbrainzReleaseId",
            diagnostics,
        ),
        mb_artist_id: parse_uuid_field(
            Some(&get(&["musicbrainzartistid", "artist id"])),
            line,
            "musicbrainzArtistId",
            diagnostics,
        ),
        diagnostic: None,
        excluded_reason: {
            let reason = get(&["excluded reason", "exclusion"]);
            (!reason.is_empty()).then_some(reason)
        },
        note: (!note.is_empty()).then_some(note),
        targets: Vec::new(),
        included: true,
    }
}

fn rows_from_table(
    header: &[String],
    data_rows: &[Vec<String>],
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<DraftRow> {
    let has_position_column = column_index(header, POSITION_HEADERS).is_some();
    let mut rows = Vec::new();
    for (index, values) in data_rows.iter().enumerate() {
        if values.iter().all(|value| value.trim().is_empty()) {
            continue;
        }
        let line = i32::try_from(index + 2).unwrap_or(i32::MAX);
        let mut row = values_to_row(values, line, header, diagnostics);
        if !has_position_column && row.source_position.is_none() {
            row.source_position = Some(i32::try_from(index + 1).unwrap_or(i32::MAX));
        }
        validate_rank_and_position(&mut row, None, diagnostics);
        rows.push(row);
    }
    if rows.len() > MAX_IMPORT_ENTRIES {
        diagnostics.push(Diagnostic::new(
            "too_many_entries",
            None,
            None,
            format!("only the first {MAX_IMPORT_ENTRIES} rows are loaded"),
        ));
        rows.truncate(MAX_IMPORT_ENTRIES);
    }
    rows
}

/// Parse delimited text (CSV, TSV, pipe- or semicolon-delimited). The first
/// non-blank record supplies column names; unknown columns are retained as
/// evidence but ignored for typed fields.
///
/// # Errors
/// Returns an error for invalid UTF-8, empty input, missing or unrecognized
/// headers, missing data rows, malformed records, or an over-limit input.
pub fn parse_delimited(bytes: &[u8], delimiter: u8) -> Result<ParsedEnvelope, ImportError> {
    check_size(bytes)?;
    let bytes = strip_bom(bytes);
    let text = std::str::from_utf8(bytes).map_err(|_| ImportError::InvalidUtf8)?;
    if text.trim().is_empty() {
        return Err(ImportError::Empty);
    }
    let trimmed = strip_leading_blank_lines(text);
    let first_line = trimmed.lines().next().unwrap_or("");
    let effective_delimiter = detect_delimiter(first_line, delimiter);
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(effective_delimiter)
        .has_headers(true)
        .flexible(true)
        .from_reader(trimmed.as_bytes());
    let headers = reader
        .headers()
        .map_err(|error| ImportError::InvalidDelimited(error.to_string()))?
        .iter()
        .map(String::from)
        .collect::<Vec<_>>();
    if headers.is_empty() {
        return Err(ImportError::InvalidDelimited(
            "the header row is empty".to_owned(),
        ));
    }
    if !has_recognized_headers(&headers) {
        let found = headers
            .iter()
            .map(|header| header.trim())
            .filter(|header| !header.is_empty())
            .map(|header| truncate_preview(header, 40))
            .collect::<Vec<_>>();
        let found_list = if found.is_empty() {
            "(empty)".to_owned()
        } else {
            found.join(", ")
        };
        return Err(ImportError::InvalidDelimited(format!(
            "no recognized Curation columns in header ({found_list}); expected columns such as Artist and Release (or Album), optionally Rank, Position, Year, separated by ',', '\\t', '|', or ';'"
        )));
    }
    let mut diagnostics = Vec::new();
    let mut data_rows = Vec::new();
    for (index, record) in reader.records().enumerate() {
        let record = record.map_err(|error| ImportError::InvalidDelimited(error.to_string()))?;
        if index >= MAX_IMPORT_ENTRIES {
            diagnostics.push(Diagnostic::new(
                "too_many_entries",
                None,
                None,
                format!("only the first {MAX_IMPORT_ENTRIES} rows are loaded"),
            ));
            break;
        }
        data_rows.push(record.iter().map(str::to_owned).collect::<Vec<_>>());
    }
    let mut rows = rows_from_table(&headers, &data_rows, &mut diagnostics);
    if rows.is_empty() {
        return Err(ImportError::InvalidDelimited(
            "the delimited input has a header row but no data rows".to_owned(),
        ));
    }
    duplicate_position_diagnostics(&mut rows, &mut diagnostics);
    apply_row_diagnostics_to_rows(&mut rows, &diagnostics);
    Ok(ParsedEnvelope {
        metadata: None,
        rows,
        diagnostics,
    })
}

/// Parse pasted Curation text. Accepts Markdown tables, Markdown lists, or
/// delimited tables (`|`, `\t`, `,`, `;`) with recognized header columns even
/// when no Markdown separator line is present.
///
/// # Errors
/// Returns an error for invalid UTF-8, empty input, over-limit input, or text
/// that contains neither a recognized delimited table nor a Markdown table/list.
pub fn parse_paste(bytes: &[u8]) -> Result<ParsedEnvelope, ImportError> {
    check_size(bytes)?;
    let text = std::str::from_utf8(strip_bom(bytes)).map_err(|_| ImportError::InvalidUtf8)?;
    if text.trim().is_empty() {
        return Err(ImportError::Empty);
    }
    let trimmed = strip_leading_blank_lines(text);
    let mut lines = trimmed.lines();
    let first_line = lines.next().unwrap_or("");
    let second_line = lines.next();
    if first_line.contains('|') && second_line.is_some_and(is_table_separator) {
        return parse_markdown(bytes);
    }
    let mut best: Option<(usize, usize, u8)> = None;
    for candidate in *b"|\t,;" {
        if let Some(headers) = parse_header_line(first_line, candidate)
            && headers.len() >= 2
            && has_recognized_headers(&headers)
        {
            let score = recognized_header_count(&headers);
            let cols = headers.len();
            if best.is_none_or(|(best_score, best_cols, _)| (score, cols) > (best_score, best_cols))
            {
                best = Some((score, cols, candidate));
            }
        }
    }
    if let Some((_, _, delimiter)) = best {
        return parse_delimited(trimmed.as_bytes(), delimiter);
    }
    parse_markdown(bytes)
}

fn split_table_row(line: &str) -> Vec<String> {
    let trimmed = line.trim().trim_start_matches('|').trim_end_matches('|');
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut escaped = false;
    for character in trimmed.chars() {
        if escaped {
            current.push(character);
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == '|' {
            cells.push(current.trim().to_owned());
            current.clear();
        } else {
            current.push(character);
        }
    }
    cells.push(current.trim().to_owned());
    cells
}

fn is_table_separator(line: &str) -> bool {
    let trimmed = line.trim().trim_matches('|');
    !trimmed.is_empty()
        && trimmed.split('|').all(|cell| {
            let cell = cell.trim();
            !cell.is_empty()
                && cell
                    .chars()
                    .all(|character| matches!(character, '-' | ':' | ' '))
                && cell.contains('-')
        })
}

pub(crate) fn parse_credit_line(
    text: &str,
    position: i32,
    line: i32,
    order: CreditOrder,
    diagnostics: &mut Vec<Diagnostic>,
) -> DraftRow {
    let text = text.trim();
    let mut year = None;
    let without_year = if let Some(open) = text.rfind('(')
        && text.ends_with(')')
    {
        let candidate = &text[open + 1..text.len() - 1];
        if let Ok(value) = candidate.parse::<i16>() {
            year = Some(value);
            text[..open].trim_end()
        } else {
            text
        }
    } else {
        text
    };
    let (first, second) = if let Some((left, right)) = without_year.split_once(" — ") {
        (left.trim(), right.trim())
    } else if let Some((left, right)) = without_year.split_once(" - ") {
        (left.trim(), right.trim())
    } else {
        ("", without_year.trim())
    };
    let (artist, release) = match order {
        CreditOrder::ArtistFirst => (first, second),
        CreditOrder::TitleFirst => (second, first),
    };
    let mut row = DraftRow {
        line_number: line,
        source_position: Some(position),
        source_rank: None,
        raw_rank_label: None,
        tier: None,
        printed_artist: artist.to_owned(),
        printed_release: release.to_owned(),
        printed_year: year,
        raw_excerpt: text.to_owned(),
        page_locator: None,
        mb_release_group_id: None,
        mb_release_id: None,
        mb_artist_id: None,
        diagnostic: None,
        excluded_reason: None,
        note: None,
        targets: Vec::new(),
        included: true,
    };
    validate_rank_and_position(&mut row, None, diagnostics);
    row
}

/// Parse a Markdown table or list into draft rows.
///
/// Tables are preferred to prose. If no table is present, list items are read
/// as `Artist — Release (Year)` or preserved as raw evidence for repair.
///
/// # Errors
/// Returns an error for invalid UTF-8, empty input or an over-limit document.
pub fn parse_markdown(bytes: &[u8]) -> Result<ParsedEnvelope, ImportError> {
    check_size(bytes)?;
    let text = std::str::from_utf8(strip_bom(bytes)).map_err(|_| ImportError::InvalidUtf8)?;
    if text.trim().is_empty() {
        return Err(ImportError::Empty);
    }
    let mut diagnostics = Vec::new();
    let mut headers: Option<Vec<String>> = None;
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut list_items: Vec<String> = Vec::new();

    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if trimmed.contains('|') && lines.peek().is_some_and(|next| is_table_separator(next)) {
            let header = split_table_row(trimmed);
            lines.next();
            table_rows.clear();
            for body_line in lines.by_ref() {
                if !body_line.trim().contains('|') {
                    break;
                }
                table_rows.push(split_table_row(body_line));
            }
            headers = Some(header);
            break;
        }
    }
    if headers.is_none() {
        let parser = Parser::new_ext(text, Options::ENABLE_TABLES);
        let mut in_item = false;
        let mut item = String::new();
        for event in parser {
            match event {
                Event::Start(Tag::Item) => {
                    in_item = true;
                    item.clear();
                }
                Event::End(TagEnd::Item) if in_item => {
                    let item = item.trim();
                    if !item.is_empty() {
                        list_items.push(item.to_owned());
                    }
                    in_item = false;
                }
                Event::Text(value) | Event::Code(value) if in_item => {
                    if !item.is_empty() {
                        item.push(' ');
                    }
                    item.push_str(&value);
                }
                Event::SoftBreak | Event::HardBreak if in_item => item.push(' '),
                _ => {}
            }
        }
    }
    let mut rows = if let Some(header) = headers {
        rows_from_table(&header, &table_rows, &mut diagnostics)
    } else {
        list_items
            .into_iter()
            .enumerate()
            .map(|(index, item)| {
                let position = i32::try_from(index + 1).unwrap_or(i32::MAX);
                let line = position;
                parse_credit_line(
                    &item,
                    position,
                    line,
                    CreditOrder::ArtistFirst,
                    &mut diagnostics,
                )
            })
            .collect()
    };
    if rows.is_empty() {
        return Err(ImportError::Unsupported(
            "no Curation table or list rows were found; provide a delimited table with headers (such as 'Rank | Artist | Release | Year', CSV, or TSV), a Markdown table, or a bulleted list ('- Artist — Release (Year)')".to_owned(),
        ));
    }
    duplicate_position_diagnostics(&mut rows, &mut diagnostics);
    apply_row_diagnostics_to_rows(&mut rows, &diagnostics);
    Ok(ParsedEnvelope {
        metadata: None,
        rows,
        diagnostics,
    })
}

fn cell_value(cell: &Data, line: i32, diagnostics: &mut Vec<Diagnostic>) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(value) | Data::DateTimeIso(value) | Data::DurationIso(value) => value.clone(),
        Data::Float(value) => value.to_string(),
        Data::Int(value) => value.to_string(),
        Data::Bool(value) => value.to_string(),
        Data::DateTime(value) => value.to_string(),
        Data::Error(error) => {
            diagnostics.push(Diagnostic::new(
                "spreadsheet_error",
                Some(line),
                None,
                format!("worksheet cell contains an error value: {error:?}"),
            ));
            String::new()
        }
    }
}

/// Parse one worksheet of an XLSX workbook. Formula values are never evaluated;
/// cells are diagnosed and only their literal cached values are exposed for
/// review. Macros and external links are never followed.
///
/// # Errors
/// Returns an error when the workbook cannot be read or the selected worksheet
/// does not exist.
pub fn parse_workbook(
    bytes: &[u8],
    worksheet: Option<&str>,
) -> Result<ParsedEnvelope, ImportError> {
    check_size(bytes)?;
    let cursor = std::io::Cursor::new(bytes);
    let mut workbook = open_workbook_auto_from_rs(cursor)
        .map_err(|error| ImportError::InvalidWorkbook(error.to_string()))?;
    let names = workbook.sheet_names().clone();
    let Some(selected) = worksheet
        .map(str::to_owned)
        .or_else(|| names.first().cloned())
    else {
        return Err(ImportError::InvalidWorkbook(
            "the workbook has no worksheets".to_owned(),
        ));
    };
    if !names.iter().any(|name| name == &selected) {
        return Err(ImportError::Unsupported(format!(
            "worksheet {selected:?} does not exist"
        )));
    }
    let range = workbook
        .worksheet_range(&selected)
        .map_err(|error| ImportError::InvalidWorkbook(error.to_string()))?;
    let formula_rows =
        workbook
            .worksheet_formula(&selected)
            .ok()
            .map_or_else(HashSet::new, |formulas| {
                formulas
                    .rows()
                    .enumerate()
                    .filter(|(_, row)| row.iter().any(|formula| !formula.trim().is_empty()))
                    .map(|(index, _)| i32::try_from(index + 2).unwrap_or(i32::MAX))
                    .collect::<HashSet<i32>>()
            });
    let mut diagnostics = Vec::new();
    let mut raw_rows = Vec::new();
    for (row_index, row) in range.rows().enumerate() {
        let line = i32::try_from(row_index + 1).unwrap_or(i32::MAX);
        raw_rows.push(
            row.iter()
                .map(|cell| cell_value(cell, line, &mut diagnostics))
                .collect::<Vec<_>>(),
        );
    }
    let Some(header) = raw_rows.first().cloned() else {
        return Err(ImportError::InvalidWorkbook(
            "the worksheet is empty".to_owned(),
        ));
    };
    let data_rows = raw_rows.into_iter().skip(1).collect::<Vec<_>>();
    let mut rows = rows_from_table(&header, &data_rows, &mut diagnostics);
    for row in &mut rows {
        if formula_rows.contains(&row.line_number) {
            let message = "the worksheet cell uses a formula; formula cells are not evaluated and require review";
            diagnostics.push(Diagnostic::new(
                "spreadsheet_formula",
                Some(row.line_number),
                None,
                message,
            ));
            row.included = false;
            row.diagnostic = Some(match row.diagnostic.take() {
                Some(existing) if !existing.is_empty() => format!("{existing}; {message}"),
                _ => message.to_owned(),
            });
        }
    }
    duplicate_position_diagnostics(&mut rows, &mut diagnostics);
    apply_row_diagnostics_to_rows(&mut rows, &diagnostics);
    Ok(ParsedEnvelope {
        metadata: None,
        rows,
        diagnostics,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_preserves_quotes_unicode_and_reports_bad_rows() {
        let csv = include_str!("../../../design/curations/examples/review.csv").as_bytes();
        let parsed = parse_delimited(csv, b',').expect("parse");
        assert_eq!(parsed.rows.len(), 3);
        assert_eq!(parsed.rows[2].printed_release, "Blue, Again");
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|item| item.code == "missing_artist")
        );
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|item| item.code == "duplicate_position")
        );
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|item| item.code == "invalid_rank")
        );
        assert!(parsed.metadata.is_none());
    }

    #[test]
    fn tsv_handles_embedded_newlines_and_bom() {
        let tsv =
            "\u{feff}Position\tRank\tArtist\tRelease\tYear\n1\t1\tLumière\tÉté Indien\t1980\n";
        let parsed = parse_delimited(tsv.as_bytes(), b'\t').expect("parse");
        assert_eq!(parsed.rows[0].printed_artist, "Lumière");
        assert_eq!(parsed.rows[0].printed_year, Some(1980));
    }

    #[test]
    fn portable_envelope_round_trips_and_accepts_null_rank_bonus_rows() {
        let json = br#"{
          "formatVersion": 1,
          "sourceKey": "eds",
          "sourceName": "Editors",
          "curationKey": "ranked",
          "editionKey": "1980",
          "title": "Editors",
          "classification": "editorial",
          "ordering": "ranked",
          "scoringSuggested": true,
          "weightSuggested": 1.25,
          "entries": [
            {"position":1,"rank":1,"artist":"A","release":"R","year":1980,"tier":null,"raw":"A \u2014 R (1980)"},
            {"position":2,"rank":null,"artist":"B","release":"S","year":null,"tier":"Honorable","raw":"B \u2014 S"}
          ]
        }"#;
        let parsed = parse_portable_json(json).expect("parse");
        let metadata = parsed.metadata.expect("metadata");
        assert_eq!(metadata.weight_suggested.as_deref(), Some("1.25"));
        assert_eq!(parsed.rows.len(), 2);
        assert_eq!(parsed.rows[0].printed_year, Some(1980));
        assert_eq!(parsed.rows[1].source_rank, None);
        assert_eq!(parsed.diagnostics.len(), 0);
    }

    #[test]
    fn portable_envelope_reports_invalid_rows_without_dropping_them() {
        let json = br#"{
          "formatVersion": 1,
          "sourceKey": "eds",
          "sourceName": "Editors",
          "curationKey": "ranked",
          "editionKey": "1980",
          "title": "Editors",
          "classification": "editorial",
          "ordering": "ranked",
          "scoringSuggested": true,
          "entries": [
            {"position":1,"rank":1,"artist":"A","release":"R","year":0,"tier":null,"raw":"A \u2014 R"},
            {"position":1,"rank":0,"artist":"B","release":"S","year":1900,"tier":null,"raw":"B \u2014 S"}
          ]
        }"#;
        let parsed = parse_portable_json(json).expect("parse");
        assert_eq!(parsed.rows.len(), 2);
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|item| item.code == "invalid_year")
        );
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|item| item.code == "invalid_rank")
        );
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|item| item.code == "duplicate_position")
        );
    }

    #[test]
    fn markdown_table_and_list_are_read_without_inventing_ranks() {
        let table = "| Rank | Artist | Release | Year |\n| --- | --- | --- | --- |\n| 1 | North Window | Paper Satellites | 1980 |\n| 2 | The Intervals | Signal Fires | |\n";
        let parsed = parse_markdown(table.as_bytes()).expect("parse");
        assert_eq!(parsed.rows.len(), 2);
        assert_eq!(parsed.rows[0].source_rank, Some(1));
        assert_eq!(parsed.rows[1].printed_year, None);

        let list = "- North Window — Paper Satellites (1980)\n- The Intervals — Signal Fires\n";
        let parsed = parse_markdown(list.as_bytes()).expect("parse");
        assert_eq!(parsed.rows.len(), 2);
        assert_eq!(parsed.rows[0].source_rank, None);
        assert_eq!(parsed.rows[0].printed_year, Some(1980));
    }

    #[test]
    fn workbook_import_selects_a_worksheet_and_reads_literal_cells() {
        let mut workbook = rust_xlsxwriter::Workbook::new();
        let sheet = workbook.add_worksheet();
        sheet.write_string(0, 0, "Position").expect("header");
        sheet.write_string(0, 1, "Rank").expect("header");
        sheet.write_string(0, 2, "Artist").expect("header");
        sheet.write_string(0, 3, "Release").expect("header");
        sheet.write_string(0, 4, "Year").expect("header");
        sheet.write_number(1, 0, 1.0).expect("position");
        sheet.write_number(1, 1, 1.0).expect("rank");
        sheet.write_string(1, 2, "North Window").expect("artist");
        sheet
            .write_string(1, 3, "Paper Satellites")
            .expect("release");
        sheet.write_number(1, 4, 1980.0).expect("year");
        let bytes = workbook.save_to_buffer().expect("xlsx bytes");
        let parsed = parse_workbook(&bytes, None).expect("parse workbook");
        assert_eq!(parsed.rows.len(), 1);
        assert_eq!(parsed.rows[0].printed_artist, "North Window");
        assert_eq!(parsed.rows[0].source_rank, Some(1));
        assert_eq!(parsed.rows[0].printed_year, Some(1980));
    }

    #[test]
    fn workbook_formula_rows_are_diagnosed_and_excluded_from_automatic_application() {
        let mut workbook = rust_xlsxwriter::Workbook::new();
        let sheet = workbook.add_worksheet();
        sheet.write_string(0, 0, "Position").expect("header");
        sheet.write_string(0, 1, "Rank").expect("header");
        sheet.write_string(0, 2, "Artist").expect("header");
        sheet.write_string(0, 3, "Release").expect("header");
        sheet.write_string(0, 4, "Year").expect("header");
        sheet.write_number(1, 0, 1.0).expect("position");
        sheet.write_formula(1, 1, "=1+1").expect("formula");
        sheet.write_string(1, 2, "North Window").expect("artist");
        sheet
            .write_string(1, 3, "Paper Satellites")
            .expect("release");
        sheet.write_number(1, 4, 1980.0).expect("year");
        let bytes = workbook.save_to_buffer().expect("xlsx bytes");
        let parsed = parse_workbook(&bytes, None).expect("parse workbook");
        assert_eq!(parsed.rows.len(), 1);
        assert!(!parsed.rows[0].included);
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|item| item.code == "spreadsheet_formula")
        );
    }

    #[test]
    fn oversized_and_empty_inputs_fail_closed() {
        assert!(matches!(parse_portable_json(b""), Err(ImportError::Empty)));
        assert!(matches!(parse_markdown(b"   "), Err(ImportError::Empty)));
        assert!(matches!(
            parse_delimited(b" \n ", b','),
            Err(ImportError::Empty)
        ));
        assert!(matches!(parse_paste(b"  \r\n "), Err(ImportError::Empty)));
    }

    #[test]
    fn paste_accepts_pipe_delimited_table_without_markdown_separator() {
        let text = "\nRank|Artist|Release|Year\n1|Dream Theater|Scenes from a Memory|1999\n55|Opeth|Deliverance & Damnation|2002-2003\n100|Redemption|Fullness of Time|2005\n";
        let parsed = parse_paste(text.as_bytes()).expect("parse pipe paste");
        assert_eq!(parsed.rows.len(), 3);
        assert_eq!(parsed.rows[0].source_rank, Some(1));
        assert_eq!(parsed.rows[0].printed_artist, "Dream Theater");
        assert_eq!(parsed.rows[0].printed_release, "Scenes from a Memory");
        assert_eq!(parsed.rows[0].printed_year, Some(1999));
        assert_eq!(parsed.rows[1].source_rank, Some(55));
        assert_eq!(parsed.rows[1].printed_year, None);
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|item| { item.code == "invalid_year" && item.message.contains("2002-2003") })
        );
    }

    #[test]
    fn delimited_auto_detects_semicolon_and_album_alias() {
        let text =
            "\nRank;Band;Album;Release Year\n1;Symphony X;The Divine Wings Of Tragedy;1997\n";
        let parsed = parse_delimited(text.as_bytes(), b',').expect("parse semicolon");
        assert_eq!(parsed.rows.len(), 1);
        assert_eq!(parsed.rows[0].source_rank, Some(1));
        assert_eq!(parsed.rows[0].printed_artist, "Symphony X");
        assert_eq!(
            parsed.rows[0].printed_release,
            "The Divine Wings Of Tragedy"
        );
        assert_eq!(parsed.rows[0].printed_year, Some(1997));
    }

    #[test]
    fn delimited_rejects_unrecognized_headers_and_header_only_input_with_hints() {
        let bad_headers = parse_delimited(b"Foo,Bar\n1,2\n", b',').unwrap_err();
        assert!(matches!(bad_headers, ImportError::InvalidDelimited(_)));
        let msg = bad_headers.to_string();
        assert!(msg.contains("Foo, Bar"), "{msg}");
        assert!(msg.contains("Artist"), "{msg}");

        let header_only = parse_delimited(b"Rank,Artist,Release,Year\n", b',').unwrap_err();
        assert!(matches!(header_only, ImportError::InvalidDelimited(_)));
        assert!(header_only.to_string().contains("no data rows"));
    }

    #[test]
    fn delimited_and_paste_resolve_reordered_rank_album_artist_year_headers() {
        let csv = concat!(
            "Rank,Album,Artist,Year\n",
            "23,\"Light Of Day, Day Of Darkness\",Green Carnation,2001\n",
            "55,Deliverance & Damnation,Opeth,2002-2003\n",
            "59,\"10,000 Days\",Tool,2006\n",
        );
        for parsed in [
            parse_delimited(csv.as_bytes(), b',').expect("parse csv"),
            parse_paste(csv.as_bytes()).expect("parse paste csv"),
        ] {
            assert_eq!(parsed.rows.len(), 3);
            assert_eq!(parsed.rows[0].source_rank, Some(23));
            assert_eq!(
                parsed.rows[0].printed_release,
                "Light Of Day, Day Of Darkness"
            );
            assert_eq!(parsed.rows[0].printed_artist, "Green Carnation");
            assert_eq!(parsed.rows[0].printed_year, Some(2001));

            assert_eq!(parsed.rows[1].source_rank, Some(55));
            assert_eq!(parsed.rows[1].printed_release, "Deliverance & Damnation");
            assert_eq!(parsed.rows[1].printed_artist, "Opeth");
            assert_eq!(parsed.rows[1].printed_year, None);
            assert!(
                parsed.diagnostics.iter().any(|item| {
                    item.code == "invalid_year" && item.message.contains("2002-2003")
                })
            );

            assert_eq!(parsed.rows[2].source_rank, Some(59));
            assert_eq!(parsed.rows[2].printed_release, "10,000 Days");
            assert_eq!(parsed.rows[2].printed_artist, "Tool");
            assert_eq!(parsed.rows[2].printed_year, Some(2006));
        }
    }

    #[test]
    fn import_metadata_omits_unset_extensions_from_json() {
        let mut metadata = ImportMetadata {
            source_key: "local".to_owned(),
            source_name: "Local import".to_owned(),
            curation_key: "test".to_owned(),
            edition_key: "initial".to_owned(),
            title: "Test".to_owned(),
            classification: "editorial".to_owned(),
            ordering: "ranked".to_owned(),
            scoring_suggested: true,
            curator: None,
            source_url: None,
            period: None,
            market: None,
            criteria: None,
            updated: None,
            published: None,
            genre: None,
            tags: Vec::new(),
            expected_size: None,
            weight_suggested: None,
            description: None,
            exclusions: Vec::new(),
            extensions: None,
        };
        let without_ext = serde_json::to_value(&metadata).expect("serialize without extensions");
        assert!(without_ext.get("extensions").is_none(), "{without_ext}");

        metadata.extensions = Some(serde_json::json!({"source": "test"}));
        let with_ext = serde_json::to_value(&metadata).expect("serialize with extensions");
        assert_eq!(
            with_ext.get("extensions"),
            Some(&serde_json::json!({"source": "test"}))
        );
    }
}
