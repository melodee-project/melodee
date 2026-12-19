//! Typed evidence, parser descriptors and stable diagnostic outcomes.

use serde::{Deserialize, Serialize};

use crate::equivalence::{self, FieldSemantics};

/// Shared safety limits. Consumers may apply stricter limits but never raise
/// these values silently.
pub const MAX_SIDECAR_BYTES: usize = 256 * 1024;
pub const MAX_SOURCE_FILES: usize = 2_000;
pub const MAX_SOURCE_DEPTH: usize = 3;
pub const MAX_CUE_TRACKS: usize = 1_000;
pub const MAX_PLAYLIST_ENTRIES: usize = 2_000;
pub const MAX_LINE_CHARS: usize = 4_096;
pub const MAX_DOCUMENT_TRACKS: usize = 2_000;
pub const MAX_DOCUMENT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_DIAGNOSTIC_DETAILS: usize = 200;
pub const MAX_CLAIMS: usize = 40_000;

/// Primary result of one bounded operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Outcome {
    Success,
    Partial,
    UnsupportedFormat,
    UnsupportedVersion,
    Ambiguous,
    Malformed,
    NoMetadata,
    DecodeFailed,
    LimitExceeded,
    IoError,
}

impl Outcome {
    /// Established process exit for a local diagnostic command.
    #[must_use]
    pub const fn exit_code(self, strict: bool) -> u8 {
        match self {
            Self::Success => 0,
            Self::Partial if !strict => 0,
            Self::Partial
            | Self::UnsupportedFormat
            | Self::UnsupportedVersion
            | Self::Ambiguous
            | Self::Malformed
            | Self::NoMetadata
            | Self::DecodeFailed
            | Self::LimitExceeded => 4,
            Self::IoError => 5,
        }
    }

    /// Stable machine label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Success => "SUCCESS",
            Self::Partial => "PARTIAL",
            Self::UnsupportedFormat => "UNSUPPORTED_FORMAT",
            Self::UnsupportedVersion => "UNSUPPORTED_VERSION",
            Self::Ambiguous => "AMBIGUOUS",
            Self::Malformed => "MALFORMED",
            Self::NoMetadata => "NO_METADATA",
            Self::DecodeFailed => "DECODE_FAILED",
            Self::LimitExceeded => "LIMIT_EXCEEDED",
            Self::IoError => "IO_ERROR",
        }
    }

    /// Whether parsed content contains a useful contribution.
    #[must_use]
    pub const fn has_contribution(self) -> bool {
        matches!(self, Self::Success | Self::Partial)
    }
}

/// Severity of one diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Error,
}

/// Location in decoded content. Locations are one-based where numbered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Location {
    /// One-based line.
    Line { line: u32 },
    /// JSON Pointer into a JSON document.
    Pointer { pointer: String },
    /// Source-level location with no line.
    File,
}

impl Location {
    /// Human rendering without any host path.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Line { line } => format!("line {line}"),
            Self::Pointer { pointer } => format!("at {pointer}"),
            Self::File => "file".to_owned(),
        }
    }
}

/// One diagnostic produced by decoding, detection, parsing or resolution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: String,
    pub severity: Severity,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
}

impl Diagnostic {
    #[must_use]
    pub fn new(code: impl Into<String>, severity: Severity, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            severity,
            message: message.into(),
            field: None,
            location: None,
        }
    }

    #[must_use]
    pub fn at(mut self, location: Location) -> Self {
        self.location = Some(location);
        self
    }

    #[must_use]
    pub fn for_field(mut self, field: impl Into<String>) -> Self {
        self.field = Some(field.into());
        self
    }
}

/// Semantic field kind. The variant determines comparison and document shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    ReleaseTitle,
    ReleaseArtist,
    ReleaseYear,
    OriginalYear,
    ReissueYear,
    Genre,
    ReleaseType,
    DiscTitle,
    TrackTitle,
    TrackArtist,
    TrackNumber,
    TrackDisc,
    TrackFile,
    TrackSegment,
    TrackPerformer,
    Credit,
    PlaylistOrder,
    ReleaseDate,
}

impl FieldKind {
    #[must_use]
    pub const fn path_name(self) -> &'static str {
        match self {
            Self::ReleaseTitle => "title",
            Self::ReleaseArtist => "artist",
            Self::ReleaseYear => "year",
            Self::OriginalYear => "originalYear",
            Self::ReissueYear => "reissueYear",
            Self::Genre => "genre",
            Self::ReleaseType => "releaseType",
            Self::DiscTitle => "discTitle",
            Self::TrackTitle => "title",
            Self::TrackArtist => "artist",
            Self::TrackNumber => "number",
            Self::TrackDisc => "disc",
            Self::TrackFile => "file",
            Self::TrackSegment => "segment",
            Self::TrackPerformer => "performer",
            Self::Credit => "credit",
            Self::PlaylistOrder => "order",
            Self::ReleaseDate => "date",
        }
    }

    #[must_use]
    pub const fn semantics(self) -> FieldSemantics {
        match self {
            Self::ReleaseTitle | Self::DiscTitle | Self::TrackTitle => FieldSemantics::Title,
            Self::ReleaseArtist | Self::TrackArtist => FieldSemantics::Artist,
            _ => FieldSemantics::Text,
        }
    }

    #[must_use]
    pub const fn is_descriptive(self) -> bool {
        !matches!(self, Self::PlaylistOrder)
    }
}

/// A source class describes where evidence came from, not whether its value is
/// authoritative. Only the adapter may add explicit operator corrections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceClass {
    Operator,
    Cue,
    Json,
    Nfo,
    EmbeddedTag,
    Playlist,
    RipLog,
    QualityText,
    Filename,
    Directory,
    Ancestor,
    Inventory,
}

impl SourceClass {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Operator => "operator",
            Self::Cue => "cue",
            Self::Json => "json",
            Self::Nfo => "nfo",
            Self::EmbeddedTag => "tag",
            Self::Playlist => "playlist",
            Self::RipLog => "rip-log",
            Self::QualityText => "quality-text",
            Self::Filename => "filename",
            Self::Directory => "directory",
            Self::Ancestor => "ancestor",
            Self::Inventory => "inventory",
        }
    }
}

/// Typed scalar value. Dates and years are never folded into text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Text(String),
    Year(u16),
    Number(u32),
}

impl Value {
    #[must_use]
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(value) => Some(value),
            Self::Year(_) | Self::Number(_) => None,
        }
    }

    #[must_use]
    pub fn equivalent(&self, other: &Self, semantics: FieldSemantics) -> bool {
        match (self, other) {
            (Self::Text(left), Self::Text(right)) => {
                equivalence::equivalent(left, right, semantics)
            }
            (Self::Year(left), Self::Year(right)) => left == right,
            (Self::Number(left), Self::Number(right)) => left == right,
            _ => false,
        }
    }

    #[must_use]
    pub fn display(&self) -> String {
        match self {
            Self::Text(value) => value.clone(),
            Self::Year(value) => value.to_string(),
            Self::Number(value) => value.to_string(),
        }
    }
}

/// Stable document-local reference to a track. It is not a canonical identity.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TrackRef {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disc: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub segment: Option<u16>,
}

impl TrackRef {
    /// A scoped path label used in diagnostics and document keys.
    #[must_use]
    pub fn key(&self) -> String {
        let mut parts = Vec::new();
        if let Some(disc) = self.disc {
            parts.push(format!("disc={disc}"));
        }
        if let Some(number) = self.number {
            parts.push(format!("number={number}"));
        }
        if let Some(file) = &self.file {
            parts.push(format!("file={file}"));
        }
        if let Some(segment) = self.segment {
            parts.push(format!("segment={segment}"));
        }
        if parts.is_empty() {
            "unbound".to_owned()
        } else {
            parts.join(",")
        }
    }
}

/// Field target: release, one disc, or one document-local track.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FieldKey {
    Release(FieldKind),
    Disc { disc: u16, field: FieldKind },
    Track { track: TrackRef, field: FieldKind },
}

impl FieldKey {
    /// Deterministic, safe key used in provenance and diagnostics.
    #[must_use]
    pub fn key(&self) -> String {
        match self {
            Self::Release(field) => format!("release.{}", field.path_name()),
            Self::Disc { disc, field } => format!("disc[{disc}].{}", field.path_name()),
            Self::Track { track, field } => {
                format!("track[{}].{}", track.key(), field.path_name())
            }
        }
    }

    #[must_use]
    pub const fn kind(&self) -> FieldKind {
        match self {
            Self::Release(field) | Self::Disc { field, .. } | Self::Track { field, .. } => *field,
        }
    }
}

/// Confidence category for a value or detection decision. These are defined
/// evidence categories, not probabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

/// One piece of source evidence. A parser may describe its source and values;
/// it cannot create an operator correction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claim {
    pub key: FieldKey,
    pub value: Value,
    pub original: Option<String>,
    pub source: SourceClass,
    pub source_id: String,
    pub location: Location,
    pub confidence: Confidence,
    pub field_rank: u8,
}

impl Claim {
    #[must_use]
    pub fn text(
        key: FieldKey,
        value: impl Into<String>,
        source: SourceClass,
        source_id: impl Into<String>,
        location: Location,
    ) -> Self {
        Self {
            key,
            value: Value::Text(value.into()),
            original: None,
            source,
            source_id: source_id.into(),
            location,
            confidence: Confidence::Medium,
            field_rank: 0,
        }
    }

    #[must_use]
    pub fn year(
        key: FieldKey,
        value: u16,
        source: SourceClass,
        source_id: impl Into<String>,
        location: Location,
    ) -> Self {
        Self {
            key,
            value: Value::Year(value),
            original: None,
            source,
            source_id: source_id.into(),
            location,
            confidence: Confidence::High,
            field_rank: 0,
        }
    }

    #[must_use]
    pub fn numeric(
        key: FieldKey,
        value: u32,
        source: SourceClass,
        source_id: impl Into<String>,
        location: Location,
    ) -> Self {
        Self {
            key,
            value: Value::Number(value),
            original: None,
            source,
            source_id: source_id.into(),
            location,
            confidence: Confidence::High,
            field_rank: 0,
        }
    }

    #[must_use]
    pub fn with_confidence(mut self, confidence: Confidence) -> Self {
        self.confidence = confidence;
        self
    }

    #[must_use]
    pub fn with_rank(mut self, rank: u8) -> Self {
        self.field_rank = rank;
        self
    }
}

/// Format structure retained for adapters. It is never serialized as authority.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CueStructure {
    pub title: Option<String>,
    pub performer: Option<String>,
    pub year: Option<u16>,
    pub files: Vec<String>,
    pub tracks: Vec<CueTrackStructure>,
    pub single_file: bool,
}

/// Structural facts for one CUE track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CueTrackStructure {
    pub number: u16,
    pub title: Option<String>,
    pub performer: Option<String>,
    pub file: Option<String>,
    pub index00_frames: Option<u64>,
    pub index01_frames: Option<u64>,
    pub file_safe: bool,
}

/// Format-specific structure retained in memory, separate from descriptive
/// metadata and never used as a filesystem authorization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Structure {
    None,
    Cue(CueStructure),
    Inventory {
        kind: &'static str,
        entries: usize,
        items: Vec<InventoryItem>,
    },
}

/// One bounded inventory declaration. A checksum is declared, not verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryItem {
    pub path: String,
    pub declared: String,
}

/// What a parser can produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    Metadata,
    Inventory,
    Verification,
}

/// Detection result. `score` is a documented evidence rank, not a probability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    pub recognized: bool,
    pub score: u8,
    pub application: Option<String>,
    pub version: Option<String>,
    pub supported_version: bool,
    pub reason: String,
}

impl Detection {
    #[must_use]
    pub fn absent() -> Self {
        Self {
            recognized: false,
            score: 0,
            application: None,
            version: None,
            supported_version: true,
            reason: "content did not match this parser".to_owned(),
        }
    }

    #[must_use]
    pub fn strong(
        application: impl Into<String>,
        version: Option<String>,
        supported_version: bool,
        score: u8,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            recognized: true,
            score,
            application: Some(application.into()),
            version,
            supported_version,
            reason: reason.into(),
        }
    }
}

/// Static parser metadata used for inventory, selection and documentation.
#[derive(Debug, Clone)]
pub struct ParserDescriptor {
    pub id: &'static str,
    pub family: &'static str,
    pub description: &'static str,
    pub extensions: &'static [&'static str],
    pub applications: &'static [&'static str],
    pub supported_versions: &'static [&'static str],
    pub fields: &'static [&'static str],
    pub capabilities: &'static [Capability],
    pub priority: u8,
    pub fallback: bool,
}

/// What an adapter knows about the named input before parsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputRole {
    /// Ordinary sidecar selected by discovery.
    Ordinary,
    /// The reserved operator correction file at the release root.
    Operator,
    /// Generated output. It may be validated but never consumed.
    Generated,
}

/// Result of one parser invocation.
#[derive(Debug, Clone)]
pub struct ParseOutput {
    pub claims: Vec<Claim>,
    pub diagnostics: Vec<Diagnostic>,
    pub structure: Structure,
    pub capability: Capability,
    pub application: Option<String>,
    pub version: Option<String>,
    pub unsupported_version: bool,
}

impl Default for ParseOutput {
    fn default() -> Self {
        Self {
            claims: Vec::new(),
            diagnostics: Vec::new(),
            structure: Structure::None,
            capability: Capability::Metadata,
            application: None,
            version: None,
            unsupported_version: false,
        }
    }
}

/// Pure parser contract. Detection and parsing receive only supplied text.
pub trait MetadataParser: Send + Sync {
    fn descriptor(&self) -> &'static ParserDescriptor;
    fn detect(&self, input: &ParserInput<'_>) -> Detection;
    fn parse(&self, input: &ParserInput<'_>, context: &ParseContext<'_>) -> ParseOutput;
}

/// Read-only input supplied to a parser.
#[derive(Debug, Clone, Copy)]
pub struct ParserInput<'a> {
    pub name: &'a str,
    pub extension: &'a str,
    pub text: &'a str,
    pub role: InputRole,
}

/// Optional context supplied by an adapter. Parsers cannot fetch anything.
#[derive(Debug, Clone, Default)]
pub struct ParseContext<'a> {
    /// Safe relative paths of audio files already verified by the adapter.
    pub audio_files: &'a [String],
    /// Explicit operator corrections, supplied only by the operator adapter.
    pub corrections: &'a [Claim],
}
