//! Machine diagnostic report, distinct from the normalized metadata document.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::document::MetadataDocumentV2;
use crate::engine::ParsedSource;
use crate::model::{Diagnostic, Location, Outcome, Severity};
use crate::resolver::Resolution;

/// Version of the diagnostic report schema. This is independent of the
/// metadata document's `schemaVersion`.
pub const REPORT_VERSION: u32 = 1;

/// One line of actual decision history, emitted when tracing is requested.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplainEvent {
    pub stage: String,
    pub code: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parser: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
}

/// One parser considered during selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportCandidate {
    pub parser: String,
    pub family: String,
    pub evidence_rank: u8,
    pub selected: bool,
    pub supported_version: bool,
    pub reason: String,
}

/// File facts without claiming unavailable probe context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportFile {
    pub name: String,
    pub bytes: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    pub encoding_inferred: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<usize>,
}

/// Selected parser and detection rationale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportParser {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub family: Option<String>,
    pub application: Option<String>,
    pub version: Option<String>,
    pub selected_by: String,
    pub rationale: String,
    pub forced: bool,
    pub supported_version: bool,
}

/// One resolved field with its strongest evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportField {
    pub field: String,
    pub value: String,
    pub source: String,
    pub parser: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
    pub confidence: String,
}

/// One track row for operator review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportTrack {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disc: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
}

/// Exact totals for the report. Detail arrays may be bounded, totals are not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportCounts {
    pub track_entries: usize,
    pub usable_titles: usize,
    pub warnings: usize,
    pub errors: usize,
    pub conflicts: usize,
    pub unresolved_conflicts: usize,
    pub diagnostics: usize,
}

/// Versioned diagnostic report emitted by the local CLI. No timings are
/// included, so successful reports are deterministic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticReport {
    pub report_version: u32,
    pub outcome: Outcome,
    pub summary: String,
    pub reason_codes: Vec<String>,
    pub file: ReportFile,
    pub parser: ReportParser,
    pub selection: Vec<ReportCandidate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rejected_parsers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<ReportField>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<ReportTrack>,
    #[serde(default)]
    pub diagnostics: Vec<Diagnostic>,
    pub counts: ReportCounts,
    pub metadata_available: bool,
    pub next_action: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub explain: Vec<ExplainEvent>,
}

impl DiagnosticReport {
    /// Build a report from actual parsing and resolution records.
    #[must_use]
    pub fn from_execution(
        parsed: &ParsedSource,
        resolution: Option<&Resolution>,
        explain: bool,
        verbose: bool,
    ) -> Self {
        let document = resolution.map(|resolution| &resolution.document);
        let mut diagnostics = parsed.diagnostics.clone();
        if let Some(resolution) = resolution {
            diagnostics.extend(resolution.diagnostics.clone());
            for conflict in &resolution.document.conflicts {
                diagnostics.push(
                    Diagnostic::new(
                        "METADATA_CONFLICT",
                        if conflict.resolution == "unresolved" {
                            Severity::Error
                        } else {
                            Severity::Info
                        },
                        format!(
                            "{}: {} competing value(s), resolution {}",
                            conflict.field,
                            conflict.claims.len(),
                            conflict.resolution
                        ),
                    )
                    .for_field(conflict.field.clone()),
                );
            }
        }
        let warnings = diagnostics
            .iter()
            .filter(|item| item.severity == Severity::Warning)
            .count();
        let errors = diagnostics
            .iter()
            .filter(|item| item.severity == Severity::Error)
            .count();
        let mut reason_codes: Vec<String> =
            diagnostics.iter().map(|item| item.code.clone()).collect();
        if parsed.parser_id.is_none() {
            reason_codes.push(match parsed.outcome {
                Outcome::Ambiguous => "PARSER_AMBIGUOUS".to_owned(),
                Outcome::UnsupportedFormat => "NO_SUITABLE_PARSER".to_owned(),
                Outcome::DecodeFailed => "DECODE_FAILED".to_owned(),
                _ => "NO_PARSER_MATCH".to_owned(),
            });
        }
        reason_codes.sort();
        reason_codes.dedup();
        let metadata_available = document.is_some_and(has_contribution);
        let summary = summary_for(parsed, metadata_available, warnings, errors);
        let next_action = next_action(parsed.outcome, metadata_available, &diagnostics);
        let selection = if verbose || explain {
            parsed
                .selection
                .candidates
                .iter()
                .map(|candidate| ReportCandidate {
                    parser: candidate.id.clone(),
                    family: candidate.family.clone(),
                    evidence_rank: candidate.score,
                    selected: parsed.selection.selected.as_deref() == Some(candidate.id.as_str()),
                    supported_version: candidate.supported_version,
                    reason: candidate.reason.clone(),
                })
                .collect()
        } else {
            Vec::new()
        };
        let (fields, tracks, conflicts, unresolved) =
            document.map_or((Vec::new(), Vec::new(), 0, 0), |document| {
                let fields = field_rows(document);
                let tracks = document
                    .tracks
                    .iter()
                    .map(|track| ReportTrack {
                        disc: track.disc,
                        number: track.number,
                        file: track.file.clone(),
                        title: track.title.clone(),
                        artist: track.artist.clone(),
                    })
                    .collect();
                (
                    fields,
                    tracks,
                    document.conflicts.len(),
                    document
                        .conflicts
                        .iter()
                        .filter(|conflict| conflict.resolution == "unresolved")
                        .count(),
                )
            });
        let explain_events = if explain {
            explain_events(parsed, resolution)
        } else {
            Vec::new()
        };
        let family = parsed.parser_id.as_deref().and_then(|id| {
            parsed
                .selection
                .candidates
                .iter()
                .find(|candidate| candidate.id == id)
                .map(|candidate| candidate.family.clone())
        });
        let rejected_parsers = if verbose || explain {
            parsed.selection.rejected.clone()
        } else {
            Vec::new()
        };
        Self {
            report_version: REPORT_VERSION,
            outcome: parsed.outcome,
            summary,
            reason_codes,
            file: ReportFile {
                name: parsed.name.clone(),
                bytes: parsed.bytes,
                encoding: parsed
                    .decoded
                    .as_ref()
                    .map(|text| text.encoding.label().to_owned()),
                encoding_inferred: parsed.decoded.as_ref().is_some_and(|text| text.inferred),
                lines: parsed.decoded.as_ref().map(|text| text.lines),
            },
            parser: ReportParser {
                id: parsed.parser_id.clone(),
                family,
                application: parsed.application.clone(),
                version: parsed.version.clone(),
                selected_by: if parsed.selection.forced {
                    "forced".to_owned()
                } else {
                    "detection".to_owned()
                },
                rationale: parsed.selection.reason.clone(),
                forced: parsed.selection.forced,
                supported_version: !parsed.unsupported_version,
            },
            selection,
            rejected_parsers,
            fields,
            tracks,
            counts: ReportCounts {
                track_entries: document.map_or(0, |document| document.tracks.len()),
                usable_titles: document.map_or(0, |document| {
                    document
                        .tracks
                        .iter()
                        .filter(|track| track.title.is_some())
                        .count()
                }),
                warnings,
                errors,
                conflicts,
                unresolved_conflicts: unresolved,
                diagnostics: diagnostics.len(),
            },
            diagnostics,
            metadata_available,
            next_action,
            explain: explain_events,
        }
    }

    /// Deterministic JSON with no ANSI and a trailing newline.
    ///
    /// # Errors
    /// Returns a serialization failure.
    pub fn to_json(&self) -> Result<String, String> {
        let mut value = serde_json::to_string_pretty(self)
            .map_err(|error| format!("cannot serialize diagnostic report: {error}"))?;
        if value.len() > crate::model::MAX_DOCUMENT_BYTES {
            return Err(format!(
                "diagnostic report is {} bytes; the output limit is {}",
                value.len(),
                crate::model::MAX_DOCUMENT_BYTES
            ));
        }
        value.push('\n');
        Ok(value)
    }
}

impl DiagnosticReport {
    /// Build a failure report when no parser execution could occur (for example
    /// a missing file or an oversized input). Machine output stays available on
    /// failure and no parser is invented.
    #[must_use]
    pub fn failure(
        name: &str,
        bytes: usize,
        outcome: Outcome,
        code: &str,
        message: &str,
        next_action: &str,
    ) -> Self {
        Self {
            report_version: REPORT_VERSION,
            outcome,
            summary: summary_for_failure(outcome).to_owned(),
            reason_codes: vec![code.to_owned()],
            file: ReportFile {
                name: name.to_owned(),
                bytes,
                encoding: None,
                encoding_inferred: false,
                lines: None,
            },
            parser: ReportParser {
                id: None,
                family: None,
                application: None,
                version: None,
                selected_by: "none".to_owned(),
                rationale: "no parser ran".to_owned(),
                forced: false,
                supported_version: true,
            },
            selection: Vec::new(),
            rejected_parsers: Vec::new(),
            fields: Vec::new(),
            tracks: Vec::new(),
            diagnostics: vec![Diagnostic::new(code, Severity::Error, message)],
            counts: ReportCounts {
                track_entries: 0,
                usable_titles: 0,
                warnings: 0,
                errors: 1,
                conflicts: 0,
                unresolved_conflicts: 0,
                diagnostics: 1,
            },
            metadata_available: false,
            next_action: next_action.to_owned(),
            explain: Vec::new(),
        }
    }
}

fn summary_for_failure(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::IoError => "The named input could not be read safely.",
        Outcome::LimitExceeded => "A safety limit prevented reading the input.",
        _ => "The input could not be processed.",
    }
}

fn has_contribution(document: &MetadataDocumentV2) -> bool {
    document.release.title.is_some()
        || document.release.artist.is_some()
        || document.release.year.is_some()
        || document.release.original_year.is_some()
        || document.release.reissue_year.is_some()
        || document.release.genre.is_some()
        || !document.tracks.is_empty()
        || !document.credits.is_empty()
}

fn field_rows(document: &MetadataDocumentV2) -> Vec<ReportField> {
    let mut rows = Vec::new();
    for (key, value) in release_values(document) {
        if let Some(provenance) = document.provenance.get(key) {
            rows.push(ReportField {
                field: key.to_owned(),
                value,
                source: provenance.source.clone(),
                parser: provenance.parser.clone(),
                location: provenance
                    .line
                    .map(|line| Location::Line { line })
                    .or_else(|| {
                        provenance
                            .pointer
                            .clone()
                            .map(|pointer| Location::Pointer { pointer })
                    }),
                confidence: format!("{:?}", provenance.confidence).to_ascii_lowercase(),
            });
        }
    }
    rows.sort_by(|left, right| left.field.cmp(&right.field));
    rows
}

fn release_values(document: &MetadataDocumentV2) -> Vec<(&'static str, String)> {
    let mut values = Vec::new();
    if let Some(value) = &document.release.title {
        values.push(("release.title", value.clone()));
    }
    if let Some(value) = &document.release.artist {
        values.push(("release.artist", value.clone()));
    }
    if let Some(value) = document.release.year {
        values.push(("release.year", value.to_string()));
    }
    if let Some(value) = document.release.original_year {
        values.push(("release.originalYear", value.to_string()));
    }
    if let Some(value) = document.release.reissue_year {
        values.push(("release.reissueYear", value.to_string()));
    }
    if let Some(value) = &document.release.genre {
        values.push(("release.genre", value.clone()));
    }
    values
}

fn summary_for(parsed: &ParsedSource, metadata: bool, warnings: usize, errors: usize) -> String {
    match parsed.outcome {
        Outcome::Success if metadata => "Applicable metadata was extracted reliably.".to_owned(),
        Outcome::Success => {
            "Recognized inventory or verification evidence with no descriptive metadata.".to_owned()
        }
        Outcome::Partial => format!(
            "Usable data was recovered with {errors} error(s) and {warnings} warning(s); review the affected items."
        ),
        Outcome::UnsupportedFormat => "No registered parser recognized this content.".to_owned(),
        Outcome::UnsupportedVersion => {
            "The application family was recognized, but this version has no safe supported interpretation.".to_owned()
        }
        Outcome::Ambiguous => {
            "More than one registered interpretation has equally strong evidence.".to_owned()
        }
        Outcome::Malformed => {
            "The recognized structure is invalid and no usable subset was recovered.".to_owned()
        }
        Outcome::NoMetadata => {
            "The input was recognized, but it provides no usable contribution.".to_owned()
        }
        Outcome::DecodeFailed => {
            "The required text could not be decoded without risking corrupt values.".to_owned()
        }
        Outcome::LimitExceeded => {
            "A safety limit prevented complete processing; nothing was silently truncated.".to_owned()
        }
        Outcome::IoError => "The named input or requested output could not be read or written.".to_owned(),
    }
}

fn next_action(outcome: Outcome, metadata: bool, diagnostics: &[Diagnostic]) -> String {
    (match outcome {
        Outcome::Success if metadata => "Preview with --show-metadata or inspect the containing release.".to_owned(),
        Outcome::Success => "No metadata export is available; this format supplies inventory or verification evidence only.".to_owned(),
        Outcome::Partial => "Review the listed diagnostics, correct the source or provide explicit metadata, then retry.".to_owned(),
        Outcome::UnsupportedFormat => "If this is a new application, supply a sanitized sample that preserves bytes, encoding and line endings.".to_owned(),
        Outcome::UnsupportedVersion => "Use a supported version, or supply a sanitized sample of this layout for parser review.".to_owned(),
        Outcome::Ambiguous => "Disambiguate with --parser only for diagnosis; do not treat a forced result as normal selection.".to_owned(),
        Outcome::Malformed => "Repair the source or place only the applicable sidecars in the release; optional logs do not need to block ingestion.".to_owned(),
        Outcome::NoMetadata => "This file will not contribute metadata to automatic ingestion.".to_owned(),
        Outcome::DecodeFailed => "Convert the file to UTF-8 or UTF-16 with a BOM without changing layout, or verify the declared encoding.".to_owned(),
        Outcome::LimitExceeded => "Split or reduce the input within the documented limits before retrying.".to_owned(),
        Outcome::IoError => "Check that the path exists, is a regular readable file and that --out names a new safe location.".to_owned(),
    })
        + if diagnostics.iter().any(|item| item.code == "DOCUMENT_NOT_EVIDENCE") {
            " A generated v2 document is never ingested as sidecar evidence."
        } else {
            ""
        }
}

fn explain_events(parsed: &ParsedSource, resolution: Option<&Resolution>) -> Vec<ExplainEvent> {
    let mut events = Vec::new();
    if let Some(decoded) = &parsed.decoded {
        events.push(ExplainEvent {
            stage: "decode".to_owned(),
            code: if decoded.inferred {
                "ENCODING_INFERRED".to_owned()
            } else {
                "ENCODING_DECLARED".to_owned()
            },
            detail: format!(
                "{} ({})",
                decoded.encoding.label(),
                if decoded.inferred {
                    "inferred, not declared"
                } else {
                    "declared or conclusively detected"
                }
            ),
            parser: None,
            location: None,
        });
    }
    for candidate in &parsed.selection.candidates {
        events.push(ExplainEvent {
            stage: "detect".to_owned(),
            code: if parsed.selection.selected.as_deref() == Some(candidate.id.as_str()) {
                "CANDIDATE_SELECTED".to_owned()
            } else {
                "CANDIDATE_NOT_SELECTED".to_owned()
            },
            detail: format!(
                "evidence rank {}; {}; supported version {}",
                candidate.score, candidate.reason, candidate.supported_version
            ),
            parser: Some(candidate.id.clone()),
            location: None,
        });
    }
    for diagnostic in &parsed.diagnostics {
        events.push(ExplainEvent {
            stage: "parse".to_owned(),
            code: diagnostic.code.clone(),
            detail: diagnostic.message.clone(),
            parser: parsed.parser_id.clone(),
            location: diagnostic.location.clone(),
        });
    }
    if let Some(resolution) = resolution {
        for conflict in &resolution.document.conflicts {
            events.push(ExplainEvent {
                stage: "resolve".to_owned(),
                code: "CONFLICT".to_owned(),
                detail: format!(
                    "{} on {}: {} (chosen by precedence remains visible)",
                    conflict.field, conflict.target, conflict.resolution
                ),
                parser: None,
                location: None,
            });
        }
        for (field, entry) in &resolution.document.provenance {
            events.push(ExplainEvent {
                stage: "resolve".to_owned(),
                code: "FIELD_WINNER".to_owned(),
                detail: format!("{field} from {} via {}", entry.source, entry.parser),
                parser: Some(entry.parser.clone()),
                location: entry.line.map(|line| Location::Line { line }).or_else(|| {
                    entry
                        .pointer
                        .clone()
                        .map(|pointer| Location::Pointer { pointer })
                }),
            });
        }
    }
    events
}

/// Stable count map used by tests and callers that do not need presentation.
#[must_use]
pub fn outcome_counts(report: &DiagnosticReport) -> BTreeMap<&'static str, usize> {
    let mut counts = BTreeMap::new();
    counts.insert("tracks", report.counts.track_entries);
    counts.insert("titles", report.counts.usable_titles);
    counts.insert("warnings", report.counts.warnings);
    counts.insert("errors", report.counts.errors);
    counts
}
