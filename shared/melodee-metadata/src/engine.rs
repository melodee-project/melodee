//! Bounded single-input execution: decode once, select, parse once.

use crate::decode::{self, DecodeError, DecodedText};
use crate::model::{
    Capability, Diagnostic, InputRole, Location, MAX_CLAIMS, MAX_DIAGNOSTIC_DETAILS,
    MAX_SIDECAR_BYTES, Outcome, ParseContext, ParserInput, Severity, Structure,
};
use crate::registry::{Registry, Selection};

/// Input larger than the shared safety bound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    UnknownParser(String),
    LimitExceeded { limit: usize, actual: usize },
}

/// Successful or diagnosed parse of one supplied input. No filesystem is read.
#[derive(Debug, Clone)]
pub struct ParsedSource {
    pub name: String,
    pub bytes: usize,
    pub role: InputRole,
    pub decoded: Option<DecodedText>,
    pub selection: Selection,
    pub normal_selection: Option<Selection>,
    pub parser_id: Option<String>,
    pub application: Option<String>,
    pub version: Option<String>,
    pub capability: Option<Capability>,
    pub outcome: Outcome,
    pub claims: Vec<crate::model::Claim>,
    pub diagnostics: Vec<Diagnostic>,
    pub structure: Structure,
    pub unsupported_version: bool,
}

impl ParsedSource {
    #[must_use]
    pub fn reason_codes(&self) -> Vec<&str> {
        self.diagnostics
            .iter()
            .map(|item| item.code.as_str())
            .collect()
    }

    #[must_use]
    pub fn warning_count(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|item| item.severity == Severity::Warning)
            .count()
    }

    #[must_use]
    pub fn error_count(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|item| item.severity == Severity::Error)
            .count()
    }
}

/// Parse already-bounded bytes. The caller owns the file read and all filesystem
/// safety; this function only examines the supplied bytes.
///
/// # Errors
/// Returns [`EngineError`] for an unknown forced parser or an input exceeding
/// the shared byte limit. Decode and parse failures are reported in the result.
pub fn parse_bytes(
    registry: &Registry,
    name: &str,
    bytes: &[u8],
    role: InputRole,
    context: &ParseContext<'_>,
    forced: Option<&str>,
) -> Result<ParsedSource, EngineError> {
    if bytes.len() > MAX_SIDECAR_BYTES {
        return Err(EngineError::LimitExceeded {
            limit: MAX_SIDECAR_BYTES,
            actual: bytes.len(),
        });
    }
    let extension = name
        .rsplit_once('.')
        .map_or_else(String::new, |(_, extension)| extension.to_ascii_lowercase());
    let decoded = match decode::decode(bytes) {
        Ok(decoded) => decoded,
        Err(error) => {
            let mut diagnostics = vec![match error {
                DecodeError::Binary => Diagnostic::new(
                    "BINARY_INPUT",
                    Severity::Error,
                    "content looks binary and was not sent to text parsers",
                ),
                DecodeError::InvalidEncoding(reason) => Diagnostic::new(
                    "DECODE_INVALID",
                    Severity::Error,
                    format!("declared text encoding is invalid: {reason}"),
                ),
                DecodeError::AmbiguousLegacy(ambiguity) => Diagnostic::new(
                    "DECODE_AMBIGUOUS",
                    Severity::Error,
                    format!(
                        "CP1251 and CP1252 disagree at offset {} (byte 0x{:02x}) on line {} and neither reading is clearly more plausible, so the legacy bytes were not decoded",
                        ambiguity.offset, ambiguity.byte, ambiguity.line
                    ),
                )
                .at(Location::Line {
                    line: u32::try_from(ambiguity.line).unwrap_or(u32::MAX),
                }),
            }];
            diagnostics.push(Diagnostic::new(
                "RECOMMEND_VERIFY_ENCODING",
                Severity::Info,
                "convert the sample to UTF-8 without changing its layout and retry",
            ));
            let selection = empty_selection("input did not decode as bounded text");
            return Ok(ParsedSource {
                name: name.to_owned(),
                bytes: bytes.len(),
                role,
                decoded: None,
                selection,
                normal_selection: None,
                parser_id: None,
                application: None,
                version: None,
                capability: None,
                outcome: Outcome::DecodeFailed,
                claims: Vec::new(),
                diagnostics,
                structure: Structure::None,
                unsupported_version: false,
            });
        }
    };
    let input = ParserInput {
        name,
        extension: &extension,
        text: &decoded.text,
        role,
    };
    let normal = registry.select(&input);
    let (selection, normal_selection) = match forced {
        Some(id) => match registry.force(&input, id) {
            Ok(selection) => (selection, Some(normal)),
            Err(unknown) => return Err(EngineError::UnknownParser(unknown)),
        },
        None => (normal, None),
    };
    if selection.ambiguous || selection.selected.is_none() {
        let mut diagnostics = Vec::new();
        if selection.ambiguous {
            diagnostics.push(Diagnostic::new(
                "PARSER_AMBIGUOUS",
                Severity::Error,
                selection.reason.clone(),
            ));
        } else {
            diagnostics.push(Diagnostic::new(
                "NO_SUITABLE_PARSER",
                Severity::Error,
                selection.reason.clone(),
            ));
        }
        return Ok(ParsedSource {
            name: name.to_owned(),
            bytes: bytes.len(),
            role,
            decoded: Some(decoded),
            parser_id: None,
            application: None,
            version: None,
            capability: None,
            outcome: if selection.ambiguous {
                Outcome::Ambiguous
            } else {
                Outcome::UnsupportedFormat
            },
            claims: Vec::new(),
            diagnostics,
            structure: Structure::None,
            unsupported_version: false,
            selection,
            normal_selection,
        });
    }
    let parser_id = selection.selected.clone().unwrap_or_default();
    let Some(parser) = registry.find(&parser_id) else {
        return Err(EngineError::UnknownParser(parser_id));
    };
    let mut output = parser.parse(&input, context);
    for claim in &mut output.claims {
        name.clone_into(&mut claim.source_id);
    }
    if let Some(selection) = &normal_selection
        && selection.selected.as_deref() != Some(parser_id.as_str())
    {
        output.diagnostics.push(Diagnostic::new(
            "PARSER_FORCED_INCOMPATIBLE",
            Severity::Warning,
            format!(
                "parser {parser_id} was forced; normal detection {}",
                selection.selected.as_deref().map_or_else(
                    || "did not match a parser".to_owned(),
                    |id| format!("selected {id}")
                )
            ),
        ));
    }
    if !selection.supported_version && !output.unsupported_version {
        output.unsupported_version = true;
        output.diagnostics.push(Diagnostic::new(
            "UNSUPPORTED_VERSION_SUBSET",
            Severity::Warning,
            "the detected version is outside the parser's reviewed set; use only the explicitly reported safe subset",
        ));
    }
    if output.claims.len() > MAX_CLAIMS {
        output.claims.truncate(MAX_CLAIMS);
        output.diagnostics.push(Diagnostic::new(
            "LIMIT_EXCEEDED",
            Severity::Error,
            format!("parser produced more than {MAX_CLAIMS} claims; output was bounded"),
        ));
    }
    let application = output
        .application
        .clone()
        .or_else(|| selection.application.clone())
        .filter(|value| value != "unrecognized application");
    let version = output.version.clone().or_else(|| selection.version.clone());
    let mut diagnostics = output.diagnostics;
    bound_diagnostics(&mut diagnostics);
    let has_limit = diagnostics
        .iter()
        .any(|item| item.code == "LIMIT_EXCEEDED" && item.severity == Severity::Error);
    let has_error = diagnostics
        .iter()
        .any(|item| item.severity == Severity::Error);
    let has_warning = diagnostics
        .iter()
        .any(|item| item.severity == Severity::Warning);
    let has_claims = !output.claims.is_empty();
    let inventory = matches!(output.structure, Structure::Inventory { .. })
        || matches!(
            output.capability,
            Capability::Inventory | Capability::Verification
        );
    let forced_incompatible = normal_selection
        .as_ref()
        .is_some_and(|normal| normal.selected.as_deref() != Some(parser_id.as_str()));
    let outcome = if has_limit {
        Outcome::LimitExceeded
    } else if !has_claims {
        if forced_incompatible {
            Outcome::NoMetadata
        } else if output.unsupported_version {
            Outcome::UnsupportedVersion
        } else if has_error {
            if diagnostics
                .iter()
                .any(|item| item.code == "DOCUMENT_NOT_EVIDENCE")
            {
                Outcome::NoMetadata
            } else {
                Outcome::Malformed
            }
        } else if inventory {
            Outcome::Success
        } else {
            Outcome::NoMetadata
        }
    } else if has_error || has_warning {
        Outcome::Partial
    } else {
        Outcome::Success
    };
    Ok(ParsedSource {
        name: name.to_owned(),
        bytes: bytes.len(),
        role,
        decoded: Some(decoded),
        selection,
        normal_selection,
        parser_id: Some(parser_id),
        application,
        version,
        capability: Some(output.capability),
        outcome,
        claims: output.claims,
        diagnostics,
        structure: output.structure,
        unsupported_version: output.unsupported_version,
    })
}

fn empty_selection(reason: &str) -> Selection {
    Selection {
        selected: None,
        application: None,
        version: None,
        supported_version: true,
        ambiguous: false,
        forced: false,
        candidates: Vec::new(),
        rejected: Vec::new(),
        reason: reason.to_owned(),
    }
}

fn bound_diagnostics(diagnostics: &mut Vec<Diagnostic>) {
    if diagnostics.len() <= MAX_DIAGNOSTIC_DETAILS {
        return;
    }
    let omitted = diagnostics.len() - MAX_DIAGNOSTIC_DETAILS;
    diagnostics.truncate(MAX_DIAGNOSTIC_DETAILS);
    diagnostics.push(
        Diagnostic::new(
            "DIAGNOSTIC_DETAIL_OMITTED",
            Severity::Info,
            format!("{omitted} additional diagnostic details were omitted; counts remain complete"),
        )
        .at(Location::File),
    );
}
