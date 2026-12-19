//! Versioned interchange document. The document is output, not authority.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

use crate::model::{
    Confidence, FieldKind, Location, MAX_DOCUMENT_BYTES, MAX_DOCUMENT_TRACKS, SourceClass, Value,
};
use crate::util::safe_relative_path;

/// Current normalized document version.
pub const SCHEMA_VERSION: u32 = 2;

/// Context in which a document is being read. Authority comes from this
/// adapter-provided context, never from content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentContext {
    Generated,
    Operator,
    ValidationOnly,
}

/// Release-level resolved fields. Unknown or absent fields are omitted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReleaseFields {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_year: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reissue_year: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}

/// Resolved one track. A source file and segment identify an occurrence; they
/// are not canonical identity and never authorize filesystem operations.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TrackRecord {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disc: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub segment: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub performer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub credits: Vec<CreditRecord>,
}

/// One credit attached to a release or track.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreditRecord {
    pub role: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<String>,
}

/// Disc metadata that is not derivable from a track.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DiscRecord {
    pub disc: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// A non-equivalent collection of values for one target. A precedence choice
/// may still be present while the conflict remains unresolved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConflictRecord {
    pub target: String,
    pub field: String,
    pub resolution: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chosen: Option<Value>,
    pub claims: Vec<ConflictClaim>,
}

/// One competing value in a conflict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConflictClaim {
    pub value: Value,
    pub source: String,
    pub parser: String,
    pub source_class: SourceClass,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
    pub confidence: Confidence,
    pub selected: bool,
}

/// A source referenced by claims. Paths are relative or display names supplied
/// by the adapter, never absolute host paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SourceRecord {
    pub id: String,
    pub path: String,
    pub parser: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub application: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// Winning evidence for a field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProvenanceEntry {
    pub source: String,
    pub parser: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pointer: Option<String>,
    pub confidence: Confidence,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original: Option<String>,
}

/// An operator correction that affected this result. This records the outcome
/// and never grants authority when the document is read later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppliedCorrection {
    pub target: String,
    pub value: Value,
}

/// Typed versioned metadata interchange model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MetadataDocumentV2 {
    pub schema_version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generated_by: Option<String>,
    #[serde(default)]
    pub release: ReleaseFields,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub discs: Vec<DiscRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<TrackRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub credits: Vec<CreditRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<ConflictRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<SourceRecord>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub provenance: BTreeMap<String, ProvenanceEntry>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub applied_corrections: Vec<AppliedCorrection>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: BTreeMap<String, JsonValue>,
}

impl Default for MetadataDocumentV2 {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            generated_by: None,
            release: ReleaseFields::default(),
            discs: Vec::new(),
            tracks: Vec::new(),
            credits: Vec::new(),
            conflicts: Vec::new(),
            sources: Vec::new(),
            provenance: BTreeMap::new(),
            overrides: BTreeMap::new(),
            applied_corrections: Vec::new(),
            extensions: BTreeMap::new(),
        }
    }
}

/// Semantic validation error with a stable field path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError {
    pub path: String,
    pub code: &'static str,
    pub message: String,
}

/// Whether a document can be used as ingestion metadata, independent of valid
/// syntax. Missing required fields and unresolved conflicts are readiness
/// problems, not schema errors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Readiness {
    pub ready: bool,
    pub missing_fields: Vec<String>,
    pub unresolved_conflicts: usize,
}

impl MetadataDocumentV2 {
    /// True when no unresolved conflict blocks a decision.
    #[must_use]
    pub fn has_unresolved_conflicts(&self) -> bool {
        self.conflicts
            .iter()
            .any(|conflict| conflict.resolution == "unresolved")
    }

    /// Evaluate existing publication-shaped required fields. This does not
    /// replace API domain validation.
    #[must_use]
    pub fn readiness(&self) -> Readiness {
        let mut missing = Vec::new();
        if self.release.artist.as_deref().is_none_or(str::is_empty) {
            missing.push("release.artist".to_owned());
        }
        if self.release.title.as_deref().is_none_or(str::is_empty) {
            missing.push("release.title".to_owned());
        }
        if self.release.year.is_none() {
            missing.push("release.year".to_owned());
        }
        if self.tracks.is_empty() {
            missing.push("tracks".to_owned());
        }
        for (index, track) in self.tracks.iter().enumerate() {
            if track.title.as_deref().is_none_or(str::is_empty) {
                missing.push(format!("tracks[{index}].title"));
            }
            if track.number.is_none() {
                missing.push(format!("tracks[{index}].number"));
            }
        }
        let unresolved_conflicts = self
            .conflicts
            .iter()
            .filter(|conflict| conflict.resolution == "unresolved")
            .count();
        Readiness {
            ready: missing.is_empty() && unresolved_conflicts == 0,
            missing_fields: missing,
            unresolved_conflicts,
        }
    }

    /// Semantic validation separate from JSON Schema validation.
    #[must_use]
    pub fn validate(&self, context: DocumentContext) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        if self.schema_version != SCHEMA_VERSION {
            errors.push(ValidationError {
                path: "schemaVersion".to_owned(),
                code: "UNSUPPORTED_SCHEMA_VERSION",
                message: "only schemaVersion 2 is supported".to_owned(),
            });
        }
        if self.tracks.len() > MAX_DOCUMENT_TRACKS {
            errors.push(ValidationError {
                path: "tracks".to_owned(),
                code: "LIMIT_EXCEEDED",
                message: format!("more than {MAX_DOCUMENT_TRACKS} tracks"),
            });
        }
        if context == DocumentContext::Generated && !self.overrides.is_empty() {
            errors.push(ValidationError {
                path: "overrides".to_owned(),
                code: "GENERATED_OVERRIDE_FORBIDDEN",
                message: "generated documents cannot carry actionable overrides".to_owned(),
            });
        }
        if context != DocumentContext::Operator
            && context != DocumentContext::ValidationOnly
            && !self.overrides.is_empty()
        {
            errors.push(ValidationError {
                path: "overrides".to_owned(),
                code: "OVERRIDE_CONTEXT_REQUIRED",
                message: "overrides are valid only in the reserved operator context".to_owned(),
            });
        }
        for (path, year) in [
            ("release.year", self.release.year),
            ("release.originalYear", self.release.original_year),
            ("release.reissueYear", self.release.reissue_year),
        ] {
            if year.is_some_and(|year| !(1877..=2200).contains(&year)) {
                errors.push(ValidationError {
                    path: path.to_owned(),
                    code: "INVALID_YEAR",
                    message: "year must be 1877..=2200".to_owned(),
                });
            }
        }
        let mut positions = HashSet::new();
        for (index, track) in self.tracks.iter().enumerate() {
            let p = format!("tracks[{index}]");
            if let Some(year) = track
                .segment
                .filter(|segment| !(1..=1_000).contains(segment))
            {
                let _ = year;
                errors.push(ValidationError {
                    path: format!("{p}.segment"),
                    code: "INVALID_SEGMENT",
                    message: "segment must be 1..=1000".to_owned(),
                });
            }
            if let Some(file) = &track.file
                && let Err(reason) = safe_relative_path(file)
            {
                errors.push(ValidationError {
                    path: format!("{p}.file"),
                    code: "UNSAFE_REFERENCE",
                    message: reason.to_owned(),
                });
            }
            if (track.disc.is_some_and(|disc| disc == 0))
                || track
                    .number
                    .is_none_or(|number| number == 0 || number > 5_000)
            {
                errors.push(ValidationError {
                    path: format!("{p}.number"),
                    code: "INVALID_POSITION",
                    message: "disc and track positions must be positive and bounded".to_owned(),
                });
            }
            if let (Some(disc), Some(number)) = (track.disc, track.number)
                && !positions.insert((disc, number))
            {
                errors.push(ValidationError {
                    path: format!("{p}.number"),
                    code: "DUPLICATE_POSITION",
                    message: format!("disc {disc} track {number} appears more than once"),
                });
            }
        }
        for source in &self.sources {
            if source.path.starts_with('/') || source.path.contains(":\\") {
                errors.push(ValidationError {
                    path: format!("sources[{}].path", source.id),
                    code: "ABSOLUTE_PROVENANCE_PATH",
                    message: "persisted provenance cannot contain absolute host paths".to_owned(),
                });
            }
        }
        for key in self.overrides.keys() {
            if key.starts_with("track[") && key.contains(".file") {
                errors.push(ValidationError {
                    path: format!("overrides.{key}"),
                    code: "IDENTITY_OVERRIDE_FORBIDDEN",
                    message: "a correction cannot redirect a track to another file".to_owned(),
                });
            }
        }
        errors.sort_by(|left, right| left.path.cmp(&right.path).then(left.code.cmp(right.code)));
        errors
    }

    /// Deterministic compact JSON with a trailing newline.
    ///
    /// # Errors
    /// Returns serialization or size-limit failures.
    pub fn to_json(&self) -> Result<String, String> {
        let mut json = serde_json::to_string_pretty(self)
            .map_err(|error| format!("cannot serialize metadata document: {error}"))?;
        json.push('\n');
        if json.len() > MAX_DOCUMENT_BYTES {
            return Err(format!(
                "metadata document is {} bytes; the limit is {MAX_DOCUMENT_BYTES}",
                json.len()
            ));
        }
        Ok(json)
    }

    /// Parse explicit v2 content. Unsupported versions are an error rather than
    /// a legacy interpretation.
    ///
    /// # Errors
    /// Returns a bounded diagnostic string for malformed, duplicated, unknown
    /// or unsupported content.
    pub fn from_json(input: &str, context: DocumentContext) -> Result<Self, String> {
        if input.len() > MAX_DOCUMENT_BYTES {
            return Err(format!(
                "metadata document exceeds the {MAX_DOCUMENT_BYTES}-byte limit"
            ));
        }
        let value = crate::parsers::json::parse_unique_json(input)?;
        let Some(version) = value.get("schemaVersion") else {
            return Err("legacy or unversioned metadata is not a v2 document".to_owned());
        };
        if version.as_u64() != Some(u64::from(SCHEMA_VERSION)) {
            return Err(format!(
                "unsupported explicit schemaVersion {version}; v2 parsing was not attempted"
            ));
        }
        let document: Self = serde_json::from_value(value)
            .map_err(|error| format!("metadata document does not match the v2 schema: {error}"))?;
        let errors = document.validate(context);
        if errors.is_empty() {
            Ok(document)
        } else {
            Err(errors
                .iter()
                .map(|error| format!("{} [{}]: {}", error.path, error.code, error.message))
                .collect::<Vec<_>>()
                .join("; "))
        }
    }

    /// Canonical field comparison key. Kept here so adapters do not duplicate
    /// normalization semantics.
    #[must_use]
    pub fn values_equivalent(field: FieldKind, left: &Value, right: &Value) -> bool {
        left.equivalent(right, field.semantics())
    }
}
