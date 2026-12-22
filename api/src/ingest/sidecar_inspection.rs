//! Read-only inspection of one operator-supplied sidecar.
//!
//! The inspector calls the same bounded parsers used by inbound discovery and
//! never reads a filesystem, resolves a referenced file or writes a record. It
//! turns their accepted fields and diagnostics into a bounded presentation
//! report. It is an administrative diagnostic, not an audit or metadata source.

use melodee_metadata::{InputRole, Outcome, ParseContext, Registry, Severity};
use serde::Serialize;

use crate::ingest::metadata::cue::CueSheet;
use crate::ingest::source::{
    JsonMetadata, M3uPlaylist, MAX_SIDECAR_BYTES, NfoInfo, SfvInventory, SourceError,
    TextSidecarMetadata, parse_cue, parse_json_metadata, parse_log_metadata, parse_m3u, parse_nfo,
    parse_sfv, parse_text_metadata,
};

/// Largest number of rows rendered in one report table.
pub const MAX_TABLE_ROWS: usize = 200;
/// Largest number of diagnostics rendered in one report.
pub const MAX_INSPECTION_DIAGNOSTICS: usize = 100;
const MAX_FILE_NAME_BYTES: usize = 255;

/// A rejected inspection request. The file itself is inspectable but the request
/// is outside the supported surface or limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectionInputError {
    /// The supplied filename is not a safe basename.
    InvalidName,
    /// The extension is not a supported sidecar.
    UnsupportedType,
    /// The file exceeds the shared sidecar byte limit.
    TooLarge,
}

/// One supported sidecar format.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SidecarFormat {
    /// Stable format identifier.
    pub id: &'static str,
    /// Operator-facing format name.
    pub label: &'static str,
    /// Extensions accepted for this format.
    pub extensions: &'static [&'static str],
    /// Short statement of the parser scope.
    pub description: &'static str,
}

/// Static description of the inspector surface.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SidecarInspectorManifest {
    /// Shared sidecar byte limit.
    pub max_bytes: u64,
    /// Maximum table rows displayed in one section.
    pub max_table_rows: usize,
    /// Maximum diagnostics displayed.
    pub max_diagnostics: usize,
    /// Supported sidecar formats.
    pub formats: Vec<SidecarFormat>,
}

/// Supported sidecar formats and bounds. No caller state is involved.
#[must_use]
pub fn manifest() -> SidecarInspectorManifest {
    SidecarInspectorManifest {
        max_bytes: MAX_SIDECAR_BYTES,
        max_table_rows: MAX_TABLE_ROWS,
        max_diagnostics: MAX_INSPECTION_DIAGNOSTICS,
        formats: vec![
            SidecarFormat {
                id: "cue",
                label: "CUE sheet",
                extensions: &["cue"],
                description: "Release metadata and declared track positions.",
            },
            SidecarFormat {
                id: "nfo",
                label: "NFO metadata",
                extensions: &["nfo"],
                description: "Recognised Kodi-style release and track fields.",
            },
            SidecarFormat {
                id: "m3u",
                label: "M3U playlist",
                extensions: &["m3u", "m3u8"],
                description: "Playlist metadata and relative entries.",
            },
            SidecarFormat {
                id: "sfv",
                label: "SFV checksums",
                extensions: &["sfv"],
                description: "Declared CRC-32 entries; checksums are not verified.",
            },
            SidecarFormat {
                id: "log",
                label: "Rip log",
                extensions: &["log"],
                description: "Release and track evidence extracted from a rip log.",
            },
            SidecarFormat {
                id: "txt",
                label: "Text log",
                extensions: &["txt"],
                description: "Release and track evidence extracted from a text log.",
            },
            SidecarFormat {
                id: "json",
                label: "JSON metadata",
                extensions: &["json"],
                description: "Allowlisted metadata fields; melodee-metadata.json is identified as an operator override.",
            },
        ],
    }
}

/// Stable parse outcome.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum InspectionOutcome {
    /// The parser accepted the file without warnings or errors.
    Parsed,
    /// The parser accepted part of the file or reported warnings/errors.
    ParsedWithWarnings,
    /// The file could not be decoded or the selected parser rejected it.
    Unparsed,
}

/// Facts about the supplied file.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InspectedFile {
    /// Safe basename supplied by the client.
    pub name: String,
    /// Exact byte length.
    pub bytes: usize,
    /// Decoder-selected encoding label.
    pub encoding: Option<String>,
    /// Whether the encoding was inferred rather than declared.
    pub encoding_inferred: Option<bool>,
    /// Decoded line count.
    pub line_count: Option<usize>,
    /// Decoded non-blank line count.
    pub non_blank_line_count: Option<usize>,
    /// Longest decoded line in characters.
    pub longest_line_chars: Option<usize>,
}

/// Selected parser identity.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InspectedParser {
    /// Stable parser kind.
    pub kind: String,
    /// Operator-facing parser label.
    pub label: String,
    /// Whether the file is ordinary evidence or the reserved operator override.
    pub role: &'static str,
}

/// One displayed statistic.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InspectedMetric {
    /// Stable metric key.
    pub key: String,
    /// Operator-facing label.
    pub label: String,
    /// Display value.
    pub value: String,
}

/// One field in a field section.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InspectedField {
    /// Field label.
    pub label: String,
    /// Display value.
    pub value: String,
}

/// One bounded report section.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InspectedSection {
    /// Stable section key.
    pub key: String,
    /// Operator-facing title.
    pub title: String,
    /// Field rows when this is a fields section.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<InspectedField>>,
    /// Column labels when this is a table section.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub columns: Option<Vec<String>>,
    /// Display rows when this is a table section.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rows: Option<Vec<Vec<String>>>,
    /// Total table rows before display truncation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_rows: Option<usize>,
    /// Whether table rows were omitted from the display.
    #[serde(skip_serializing_if = "is_false")]
    pub truncated: bool,
}

/// One parser diagnostic.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InspectedDiagnostic {
    /// `info`, `warning` or `error`.
    pub severity: String,
    /// Stable diagnostic code.
    pub code: String,
    /// Bounded human explanation.
    pub message: String,
    /// One-based source line when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// Pointer or file location when the parser supplied one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
}

/// Diagnostic counts and bounded display items.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InspectedDiagnostics {
    /// Count of informational diagnostics.
    pub info: usize,
    /// Count of warning diagnostics.
    pub warning: usize,
    /// Count of error diagnostics.
    pub error: usize,
    /// Total diagnostics before display truncation.
    pub total: usize,
    /// Whether display items were omitted.
    pub truncated: bool,
    /// First bounded diagnostics in stable order.
    pub items: Vec<InspectedDiagnostic>,
}

/// Complete inspection of one sidecar.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SidecarInspectionReport {
    /// Report contract version.
    pub report_version: u32,
    /// File facts.
    pub file: InspectedFile,
    /// Selected parser.
    pub parser: InspectedParser,
    /// Parse outcome.
    pub outcome: InspectionOutcome,
    /// Recognised counts and size-related summaries.
    pub metrics: Vec<InspectedMetric>,
    /// Parsed fields and tables.
    pub sections: Vec<InspectedSection>,
    /// Bounded parser diagnostics.
    pub diagnostics: InspectedDiagnostics,
    /// Informational notes about this inspection.
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Cue,
    Nfo,
    M3u,
    Sfv,
    Log,
    Txt,
    Json,
    JsonOverride,
}

impl Kind {
    fn parser_id(self) -> &'static str {
        match self {
            Self::Cue => "cue",
            Self::Nfo => "nfo",
            Self::M3u => "m3u",
            Self::Sfv => "sfv",
            Self::Log => "log",
            Self::Txt => "txt",
            Self::Json => "json",
            Self::JsonOverride => "jsonOverride",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Cue => "CUE sheet",
            Self::Nfo => "NFO metadata",
            Self::M3u => "M3U playlist",
            Self::Sfv => "SFV checksums",
            Self::Log => "Rip log",
            Self::Txt => "Text log",
            Self::Json => "JSON metadata",
            Self::JsonOverride => "Melodee metadata override",
        }
    }

    fn role(self) -> &'static str {
        if self == Self::JsonOverride {
            "operatorMetadata"
        } else {
            "evidence"
        }
    }

    fn shared_input(self) -> (&'static str, Option<&'static str>) {
        match self {
            Self::Cue => ("input.cue", Some("cue")),
            Self::Nfo => ("sidecar.nfo", Some("nfo")),
            Self::M3u => ("playlist.m3u", Some("playlist.m3u")),
            Self::Sfv => ("checksums.sfv", Some("sfv")),
            Self::Log => ("rip.log", None),
            Self::Txt => ("quality.txt", Some("quality.text")),
            Self::Json | Self::JsonOverride => ("metadata.json", Some("json")),
        }
    }
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde skip helpers borrow.
fn is_false(value: &bool) -> bool {
    !*value
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_FILE_NAME_BYTES
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\\')
        && !name.chars().any(char::is_control)
}

/// Whether a byte length exceeds the shared sidecar bound.
#[must_use]
pub fn exceeds_sidecar_limit(length: usize) -> bool {
    u64::try_from(length).map_or(true, |length| length > MAX_SIDECAR_BYTES)
}

fn classify(name: &str) -> Result<Kind, InspectionInputError> {
    if !valid_name(name) {
        return Err(InspectionInputError::InvalidName);
    }
    let Some((_, extension)) = name.rsplit_once('.') else {
        return Err(InspectionInputError::UnsupportedType);
    };
    if extension.is_empty() {
        return Err(InspectionInputError::UnsupportedType);
    }
    let extension = extension.to_ascii_lowercase();
    if extension == "json" && name.eq_ignore_ascii_case("melodee-metadata.json") {
        return Ok(Kind::JsonOverride);
    }
    match extension.as_str() {
        "cue" => Ok(Kind::Cue),
        "nfo" => Ok(Kind::Nfo),
        "m3u" | "m3u8" => Ok(Kind::M3u),
        "sfv" => Ok(Kind::Sfv),
        "log" => Ok(Kind::Log),
        "txt" => Ok(Kind::Txt),
        "json" => Ok(Kind::Json),
        _ => Err(InspectionInputError::UnsupportedType),
    }
}

fn diagnostics_from_parsed(parsed: &melodee_metadata::ParsedSource) -> Vec<InspectedDiagnostic> {
    parsed
        .diagnostics
        .iter()
        .map(|diagnostic| {
            let (line, location) = match &diagnostic.location {
                Some(melodee_metadata::Location::Line { line }) => (Some(*line), None),
                Some(melodee_metadata::Location::Pointer { pointer }) => {
                    (None, Some(format!("at {pointer}")))
                }
                Some(melodee_metadata::Location::File) => (None, Some("file".to_owned())),
                None => (None, None),
            };
            InspectedDiagnostic {
                severity: severity_label(diagnostic.severity),
                code: diagnostic.code.clone(),
                message: diagnostic.message.clone(),
                line,
                location,
            }
        })
        .collect()
}

fn severity_label(severity: Severity) -> String {
    match severity {
        Severity::Info => "info",
        Severity::Warning => "warning",
        Severity::Error => "error",
    }
    .to_owned()
}

fn add_diagnostic(diagnostics: &mut Vec<InspectedDiagnostic>, diagnostic: InspectedDiagnostic) {
    if !diagnostics.iter().any(|existing| {
        existing.code == diagnostic.code
            && existing.message == diagnostic.message
            && existing.line == diagnostic.line
            && existing.location == diagnostic.location
    }) {
        diagnostics.push(diagnostic);
    }
}

fn malformed_detail(error: &SourceError) -> String {
    match error {
        SourceError::Malformed { detail, .. } => detail.clone(),
        SourceError::TooManyEntries { limit } => {
            format!("the parser limit of {limit} entries was exceeded")
        }
        SourceError::OversizedSidecar { bytes, .. } => {
            format!("the file has {bytes} bytes, above the sidecar limit")
        }
        SourceError::Incomplete { missing } => {
            format!("required fields are missing: {}", missing.join(", "))
        }
        SourceError::UnsafePath { .. } => "an unsafe path was referenced".to_owned(),
        SourceError::RootUnreadable { .. } | SourceError::Io(_) => {
            "the source could not be read".to_owned()
        }
    }
}

fn parse_summary(
    kind: Kind,
    text: &str,
) -> Result<(Vec<InspectedMetric>, Vec<InspectedSection>), SourceError> {
    match kind {
        Kind::Cue => Ok(report_cue(&parse_cue(text)?)),
        Kind::Nfo => Ok(report_nfo(&parse_nfo(text)?)),
        Kind::M3u => Ok(report_m3u(&parse_m3u(text)?)),
        Kind::Sfv => Ok(report_sfv(&parse_sfv(text)?)),
        Kind::Log => Ok(report_text(&parse_log_metadata(text))),
        Kind::Txt => Ok(report_text(&parse_text_metadata(text))),
        Kind::Json | Kind::JsonOverride => Ok(report_json(&parse_json_metadata(text))),
    }
}

fn field(label: &str, value: impl Into<String>) -> InspectedField {
    InspectedField {
        label: label.to_owned(),
        value: value.into(),
    }
}

fn fields_section(key: &str, title: &str, fields: Vec<InspectedField>) -> Option<InspectedSection> {
    if fields.is_empty() {
        return None;
    }
    Some(InspectedSection {
        key: key.to_owned(),
        title: title.to_owned(),
        fields: Some(fields),
        columns: None,
        rows: None,
        total_rows: None,
        truncated: false,
    })
}

fn table_section(
    key: &str,
    title: &str,
    columns: &[&str],
    rows: Vec<Vec<String>>,
) -> InspectedSection {
    let total_rows = rows.len();
    let truncated = total_rows > MAX_TABLE_ROWS;
    let rows = rows.into_iter().take(MAX_TABLE_ROWS).collect();
    InspectedSection {
        key: key.to_owned(),
        title: title.to_owned(),
        fields: None,
        columns: Some(columns.iter().map(|column| (*column).to_owned()).collect()),
        rows: Some(rows),
        total_rows: Some(total_rows),
        truncated,
    }
}

fn metric(key: &str, label: &str, value: usize) -> InspectedMetric {
    InspectedMetric {
        key: key.to_owned(),
        label: label.to_owned(),
        value: value.to_string(),
    }
}

fn dash(value: Option<&str>) -> String {
    value.unwrap_or("—").to_owned()
}

fn dash_u16(value: Option<u16>) -> String {
    value.map_or_else(|| "—".to_owned(), |value| value.to_string())
}

fn cue_time(frames: u64) -> String {
    let total_seconds = frames / 75;
    let minutes = total_seconds / 60;
    let seconds = total_seconds % 60;
    let frames = frames % 75;
    format!("{minutes:02}:{seconds:02}:{frames:02}")
}

fn release_fields(
    title: Option<&str>,
    artist: Option<&str>,
    year: Option<u16>,
) -> Vec<InspectedField> {
    let mut fields = Vec::new();
    if let Some(value) = title {
        fields.push(field("Title", value.to_owned()));
    }
    if let Some(value) = artist {
        fields.push(field("Artist", value.to_owned()));
    }
    if let Some(value) = year {
        fields.push(field("Year", value.to_string()));
    }
    fields
}

fn report_cue(sheet: &CueSheet) -> (Vec<InspectedMetric>, Vec<InspectedSection>) {
    let mut sections = Vec::new();
    if let Some(section) = fields_section(
        "release",
        "Release fields",
        release_fields(
            sheet.title.as_deref(),
            sheet.performer.as_deref(),
            sheet.year,
        ),
    ) {
        sections.push(section);
    }
    let rows = sheet
        .tracks
        .iter()
        .map(|track| {
            vec![
                track.number.to_string(),
                dash(track.title.as_deref()),
                dash(track.performer.as_deref()),
                dash(track.file.as_deref()),
                track
                    .index01_frames
                    .map_or_else(|| "—".to_owned(), cue_time),
            ]
        })
        .collect();
    sections.push(table_section(
        "tracks",
        "Tracks",
        &["Track", "Title", "Performer", "File", "INDEX 01"],
        rows,
    ));
    (
        vec![metric("tracks", "Tracks", sheet.tracks.len())],
        sections,
    )
}

fn report_nfo(info: &NfoInfo) -> (Vec<InspectedMetric>, Vec<InspectedSection>) {
    let mut sections = Vec::new();
    if let Some(section) = fields_section(
        "release",
        "Release fields",
        release_fields(info.title.as_deref(), info.artist.as_deref(), info.year),
    ) {
        sections.push(section);
    }
    let track_count = info.tracks.len();
    if track_count > 0 {
        sections.push(text_tracks_table(info.tracks.clone()));
    }
    (vec![metric("tracks", "Tracks", track_count)], sections)
}

fn text_tracks_table(tracks: Vec<crate::ingest::source::TextTrack>) -> InspectedSection {
    let count = tracks.len();
    let rows = tracks
        .into_iter()
        .map(|track| {
            vec![
                track
                    .number
                    .map_or_else(|| "—".to_owned(), |number| number.to_string()),
                dash(track.title.as_deref()),
            ]
        })
        .collect();
    let mut section = table_section("tracks", "Tracks", &["Track", "Title"], rows);
    section.total_rows = Some(count);
    section
}

fn report_m3u(playlist: &M3uPlaylist) -> (Vec<InspectedMetric>, Vec<InspectedSection>) {
    let mut sections = Vec::new();
    if let Some(section) = fields_section(
        "release",
        "Release fields",
        release_fields(
            playlist.title.as_deref(),
            playlist.artist.as_deref(),
            playlist.year,
        ),
    ) {
        sections.push(section);
    }
    let rows = playlist
        .entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            vec![
                (index + 1).to_string(),
                entry.relative_path.clone(),
                dash(entry.title.as_deref()),
            ]
        })
        .collect();
    sections.push(table_section(
        "entries",
        "Playlist entries",
        &["Order", "Path", "Title"],
        rows,
    ));
    (
        vec![metric("entries", "Entries", playlist.entries.len())],
        sections,
    )
}

fn report_sfv(inventory: &SfvInventory) -> (Vec<InspectedMetric>, Vec<InspectedSection>) {
    let rows = inventory
        .entries
        .iter()
        .map(|entry| vec![entry.relative_path.clone(), entry.crc32.clone()])
        .collect();
    (
        vec![metric(
            "entries",
            "Checksum entries",
            inventory.entries.len(),
        )],
        vec![table_section(
            "entries",
            "Declared checksums",
            &["Path", "CRC-32"],
            rows,
        )],
    )
}

fn report_text(metadata: &TextSidecarMetadata) -> (Vec<InspectedMetric>, Vec<InspectedSection>) {
    let mut sections = Vec::new();
    if let Some(section) = fields_section(
        "release",
        "Extracted release fields",
        release_fields(
            metadata.title.as_deref(),
            metadata.artist.as_deref(),
            metadata.year,
        ),
    ) {
        sections.push(section);
    }
    let track_count = metadata.tracks.len();
    if track_count > 0 {
        sections.push(text_tracks_table(metadata.tracks.clone()));
    }
    let metrics = if track_count == 0 {
        Vec::new()
    } else {
        vec![metric("tracks", "Tracks", track_count)]
    };
    (metrics, sections)
}

fn report_json(metadata: &JsonMetadata) -> (Vec<InspectedMetric>, Vec<InspectedSection>) {
    let mut sections = Vec::new();
    if let Some(section) = fields_section(
        "release",
        "Release fields",
        release_fields(
            metadata.title.as_deref(),
            metadata.main_artist.as_deref(),
            metadata.year,
        ),
    ) {
        sections.push(section);
    }
    if !metadata.tracks.is_empty() {
        let rows = metadata
            .tracks
            .iter()
            .map(|track| {
                vec![
                    dash(track.file.as_deref()),
                    dash_u16(track.number),
                    dash(track.title.as_deref()),
                    dash(track.performer.as_deref()),
                    dash_u16(track.disc),
                ]
            })
            .collect();
        sections.push(table_section(
            "tracks",
            "Tracks",
            &["File", "Track", "Title", "Performer", "Disc"],
            rows,
        ));
    }
    (
        vec![metric("tracks", "Tracks", metadata.tracks.len())],
        sections,
    )
}

fn kind_notes(kind: Kind) -> Vec<&'static str> {
    match kind {
        Kind::Cue => vec![
            "Track positions are the declared INDEX 01 values. Durations and referenced audio are not inferred.",
        ],
        Kind::Nfo => vec!["Only release and track fields recognised by the NFO parser are shown."],
        Kind::M3u => {
            vec!["Every path is shown as declared. Referenced files are not opened or resolved."]
        }
        Kind::Sfv => vec![
            "Checksums are shown as declared. Referenced files are not read and checksums are not verified.",
        ],
        Kind::Log | Kind::Txt => vec![
            "These values are candidate release evidence extracted from text, not authoritative metadata.",
        ],
        Kind::Json => {
            vec!["Only allowlisted metadata fields are extracted from this JSON document."]
        }
        Kind::JsonOverride => vec![
            "The reserved melodee-metadata.json filename identifies operator metadata during ingest. This report shows the fields extracted from the document; operator correction precedence is not resolved here.",
        ],
    }
}

fn decode_error_diagnostic(error: &melodee_metadata::DecodeError) -> InspectedDiagnostic {
    match error {
        melodee_metadata::DecodeError::Binary => InspectedDiagnostic {
            severity: "error".to_owned(),
            code: "encoding.binary".to_owned(),
            message: "The file does not look like bounded text.".to_owned(),
            line: None,
            location: None,
        },
        melodee_metadata::DecodeError::InvalidEncoding(reason) => InspectedDiagnostic {
            severity: "error".to_owned(),
            code: "encoding.invalid".to_owned(),
            message: format!("The declared text encoding is not valid: {reason}"),
            line: None,
            location: None,
        },
        melodee_metadata::DecodeError::AmbiguousLegacy(ambiguity) => InspectedDiagnostic {
            severity: "error".to_owned(),
            code: "encoding.ambiguous".to_owned(),
            message: format!(
                "CP1251 and CP1252 disagree at offset {} (byte 0x{:02x}) on line {} and neither reading is clearly more plausible, so the file was not decoded. Convert the file to UTF-8 and retry.",
                ambiguity.offset, ambiguity.byte, ambiguity.line
            ),
            line: u32::try_from(ambiguity.line).ok(),
            location: None,
        },
    }
}

/// Inspect one supported sidecar without reading or writing any other resource.
///
/// # Errors
/// Returns [`InspectionInputError`] only for an invalid name, unsupported format
/// or size above the shared sidecar limit. Malformed content is reported inside
/// the result.
#[allow(clippy::too_many_lines)] // One linear decode/parse/report pipeline.
pub fn inspect(name: &str, bytes: &[u8]) -> Result<SidecarInspectionReport, InspectionInputError> {
    let kind = classify(name)?;
    if exceeds_sidecar_limit(bytes.len()) {
        return Err(InspectionInputError::TooLarge);
    }

    let mut notes = vec![
        "This inspection reads only this file. It does not verify referenced audio, apply metadata, or change a Release."
            .to_owned(),
    ];
    notes.extend(kind_notes(kind).into_iter().map(str::to_owned));

    let parser = InspectedParser {
        kind: kind.parser_id().to_owned(),
        label: kind.label().to_owned(),
        role: kind.role(),
    };
    let decoded = melodee_metadata::decode(bytes);
    let mut diagnostics = Vec::new();
    let mut metrics = Vec::new();
    let mut sections = Vec::new();

    let (file, outcome, rejected) = match decoded {
        Ok(decoded) => {
            let line_count = decoded.lines;
            let non_blank_line_count = decoded
                .text
                .lines()
                .filter(|line| !line.trim().is_empty())
                .count();
            let longest_line_chars = decoded.text.lines().map(|line| line.chars().count()).max();
            let file = InspectedFile {
                name: name.to_owned(),
                bytes: bytes.len(),
                encoding: Some(decoded.encoding.label().to_owned()),
                encoding_inferred: Some(decoded.inferred),
                line_count: Some(line_count),
                non_blank_line_count: Some(non_blank_line_count),
                longest_line_chars,
            };
            if decoded.text.trim().is_empty() {
                add_diagnostic(
                    &mut diagnostics,
                    InspectedDiagnostic {
                        severity: "warning".to_owned(),
                        code: "input.empty".to_owned(),
                        message: "The file contains no text to inspect.".to_owned(),
                        line: None,
                        location: None,
                    },
                );
                return Ok(build_report(
                    file,
                    parser,
                    InspectionOutcome::Unparsed,
                    metrics,
                    sections,
                    diagnostics,
                    notes,
                ));
            }

            let shared = melodee_metadata::parse_bytes(
                &Registry::production(),
                kind.shared_input().0,
                decoded.text.as_bytes(),
                InputRole::Ordinary,
                &ParseContext::default(),
                kind.shared_input().1,
            )
            .ok();
            if let Some(parsed) = &shared {
                for diagnostic in diagnostics_from_parsed(parsed) {
                    add_diagnostic(&mut diagnostics, diagnostic);
                }
            }

            let parsed = parse_summary(kind, &decoded.text);
            let source_rejected = parsed.is_err();
            if let Err(error) = &parsed {
                add_diagnostic(
                    &mut diagnostics,
                    InspectedDiagnostic {
                        severity: "error".to_owned(),
                        code: "parser.rejected".to_owned(),
                        message: format!("The file was not accepted: {}.", malformed_detail(error)),
                        line: None,
                        location: None,
                    },
                );
            } else if let Ok((found_metrics, found_sections)) = parsed {
                metrics = found_metrics;
                sections = found_sections;
            }

            let bad_shared_outcome = shared.as_ref().is_some_and(|parsed| {
                matches!(
                    parsed.outcome,
                    Outcome::Malformed
                        | Outcome::DecodeFailed
                        | Outcome::LimitExceeded
                        | Outcome::UnsupportedFormat
                        | Outcome::UnsupportedVersion
                )
            });
            let rejected = source_rejected || bad_shared_outcome;
            let has_problem = diagnostics
                .iter()
                .any(|diagnostic| diagnostic.severity != "info");
            let outcome = if rejected {
                InspectionOutcome::Unparsed
            } else if has_problem {
                InspectionOutcome::ParsedWithWarnings
            } else {
                InspectionOutcome::Parsed
            };
            (file, outcome, rejected)
        }
        Err(error) => {
            add_diagnostic(&mut diagnostics, decode_error_diagnostic(&error));
            (
                InspectedFile {
                    name: name.to_owned(),
                    bytes: bytes.len(),
                    encoding: None,
                    encoding_inferred: None,
                    line_count: None,
                    non_blank_line_count: None,
                    longest_line_chars: None,
                },
                InspectionOutcome::Unparsed,
                true,
            )
        }
    };

    if rejected {
        // Sections produced by a parser that rejected the file are not presented
        // as accepted data. The diagnostics above explain the rejection.
        metrics.clear();
        sections.clear();
    }

    Ok(build_report(
        file,
        parser,
        outcome,
        metrics,
        sections,
        diagnostics,
        notes,
    ))
}

fn build_report(
    file: InspectedFile,
    parser: InspectedParser,
    outcome: InspectionOutcome,
    metrics: Vec<InspectedMetric>,
    sections: Vec<InspectedSection>,
    diagnostics: Vec<InspectedDiagnostic>,
    notes: Vec<String>,
) -> SidecarInspectionReport {
    let mut info = 0;
    let mut warning = 0;
    let mut error = 0;
    for diagnostic in &diagnostics {
        match diagnostic.severity.as_str() {
            "warning" => warning += 1,
            "error" => error += 1,
            _ => info += 1,
        }
    }
    let total = diagnostics.len();
    let truncated = total > MAX_INSPECTION_DIAGNOSTICS;
    let items = diagnostics
        .into_iter()
        .take(MAX_INSPECTION_DIAGNOSTICS)
        .collect();
    SidecarInspectionReport {
        report_version: 1,
        file,
        parser,
        outcome,
        metrics,
        sections,
        diagnostics: InspectedDiagnostics {
            info,
            warning,
            error,
            total,
            truncated,
            items,
        },
        notes,
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;

    #[test]
    fn rejects_paths_and_unknown_extensions() {
        assert_eq!(
            classify("../album.cue"),
            Err(InspectionInputError::InvalidName)
        );
        assert_eq!(
            classify("album.flac"),
            Err(InspectionInputError::UnsupportedType)
        );
        assert_eq!(
            classify("album"),
            Err(InspectionInputError::UnsupportedType)
        );
    }

    #[test]
    fn classifies_the_reserved_override_separately() {
        let report =
            inspect("melodee-metadata.json", br#"{"title":"Example"}"#).expect("inspect override");
        assert_eq!(report.parser.kind, "jsonOverride");
        assert_eq!(report.parser.role, "operatorMetadata");
        assert_eq!(report.outcome, InspectionOutcome::Parsed);
        assert!(
            report
                .sections
                .iter()
                .any(|section| section.title == "Release fields")
        );
    }

    #[test]
    fn reports_cue_tracks_without_inventing_duration() {
        let report = inspect(
            "album.cue",
            b"REM DATE 2024\nPERFORMER \"Artist\"\nTITLE \"Album\"\nFILE \"album.flac\" WAVE\nTRACK 01 AUDIO\nTITLE \"One\"\nINDEX 01 00:00:00\n",
        )
        .expect("inspect cue");
        assert_eq!(report.outcome, InspectionOutcome::Parsed);
        let tracks = report
            .sections
            .iter()
            .find(|section| section.key == "tracks")
            .expect("tracks table");
        assert_eq!(tracks.total_rows, Some(1));
        assert_eq!(tracks.rows.as_ref().expect("rows")[0][4], "00:00:00");
    }

    #[test]
    fn decodes_shared_cp1251_cp1252_bytes_and_inspects_the_cue() {
        let cue = b"REM GENRE Euro-Disco\r\nREM DATE 1988\r\nREM COMMENT Coconut \x96 611 811 (Germany)\r\nPERFORMER \"Bad Boys Blue\"\r\nTITLE \"A World Without You\"\r\nFILE \"album.wv\" WAVE\r\n  TRACK 01 AUDIO\r\n    TITLE \"One\"\r\n    INDEX 01 00:00:00\r\n  TRACK 02 AUDIO\r\n    TITLE \"Two\"\r\n    INDEX 01 06:20:68\r\n";
        let report = inspect("album.cue", cue).expect("inspect cue");
        assert_eq!(report.outcome, InspectionOutcome::Parsed);
        assert_eq!(
            report.file.encoding.as_deref(),
            Some("CP1251/CP1252 shared")
        );
        assert_eq!(report.file.encoding_inferred, Some(true));
        assert_eq!(report.diagnostics.error, 0);
        let tracks = report
            .sections
            .iter()
            .find(|section| section.key == "tracks")
            .expect("tracks table");
        assert_eq!(tracks.total_rows, Some(2));
    }

    #[test]
    fn reports_ambiguous_legacy_bytes_with_offset_line_and_code_pages() {
        let cue = b"TITLE \"Song\"\r\nPERFORMER \"\xC0\"\r\n";
        let offset = cue
            .iter()
            .position(|&byte| byte == 0xC0)
            .expect("ambiguous byte position");
        let report = inspect("album.cue", cue).expect("inspect ambiguous cue");
        assert_eq!(report.outcome, InspectionOutcome::Unparsed);
        let diagnostic = report
            .diagnostics
            .items
            .iter()
            .find(|diagnostic| diagnostic.code == "encoding.ambiguous")
            .expect("encoding diagnostic");
        assert_eq!(diagnostic.line, Some(2));
        assert!(diagnostic.message.contains("CP1251 and CP1252"));
        assert!(
            diagnostic
                .message
                .contains(&format!("offset {offset} (byte 0xc0)")),
            "{}",
            diagnostic.message
        );
    }

    #[test]
    fn reports_unsafe_playlist_references_as_rejected() {
        let report =
            inspect("album.m3u", b"http://example.invalid/track.mp3\n").expect("inspect m3u");
        assert_eq!(report.outcome, InspectionOutcome::Unparsed);
        assert!(report.diagnostics.error > 0);
        assert_eq!(report.sections.len(), 0);
    }

    #[test]
    fn reports_malformed_json_as_unparsed_without_evidence() {
        let report = inspect("metadata.json", b"{ not json").expect("inspect malformed json");
        assert_eq!(report.outcome, InspectionOutcome::Unparsed);
        assert_eq!(report.sections.len(), 0);
        assert!(report.diagnostics.error > 0);
    }

    #[test]
    fn reports_recognized_nfo_tracks_with_a_true_count() {
        let report =
            inspect("release.nfo", b"Some notes\n\n01 - One\n02 - Two\n").expect("inspect nfo");
        assert_eq!(
            report
                .metrics
                .iter()
                .find(|metric| metric.key == "tracks")
                .map(|metric| metric.value.as_str()),
            Some("2")
        );
    }

    #[test]
    fn manifest_uses_the_shared_limit_and_lists_every_extension() {
        let manifest = manifest();
        assert_eq!(manifest.max_bytes, MAX_SIDECAR_BYTES);
        let extensions: Vec<&str> = manifest
            .formats
            .iter()
            .flat_map(|format| format.extensions.iter().copied())
            .collect();
        for required in ["cue", "nfo", "m3u", "m3u8", "sfv", "log", "txt", "json"] {
            assert!(extensions.contains(&required), "missing {required}");
        }
    }

    #[test]
    fn reports_binary_input_without_sections() {
        let report = inspect("album.nfo", &[0, 0, 1, 2]).expect("inspect binary");
        assert_eq!(report.outcome, InspectionOutcome::Unparsed);
        assert_eq!(report.diagnostics.error, 1);
        assert_eq!(report.file.encoding, None);
    }

    #[test]
    fn keeps_the_sidecar_bound_and_bounds_tables() {
        let mut playlist = String::new();
        for index in 0..(MAX_TABLE_ROWS + 2) {
            writeln!(playlist, "track-{index}.mp3").expect("write playlist fixture");
        }
        let report = inspect("album.m3u", playlist.as_bytes()).expect("inspect large playlist");
        let section = report
            .sections
            .iter()
            .find(|section| section.key == "entries")
            .expect("entries table");
        assert!(section.truncated);
        assert_eq!(section.total_rows, Some(MAX_TABLE_ROWS + 2));
        assert_eq!(section.rows.as_ref().expect("rows").len(), MAX_TABLE_ROWS);
    }

    #[test]
    fn accepts_the_exact_sidecar_limit_and_rejects_one_more_byte() {
        let mut content = b"x".to_vec();
        content.resize(
            usize::try_from(MAX_SIDECAR_BYTES).expect("sidecar limit fits this target"),
            b'x',
        );
        assert!(inspect("album.txt", &content).is_ok());
        content.push(b'x');
        assert_eq!(
            inspect("album.txt", &content),
            Err(InspectionInputError::TooLarge)
        );
    }
}
