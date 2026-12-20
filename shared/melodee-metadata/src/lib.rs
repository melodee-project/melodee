#![allow(
    clippy::too_many_lines,
    clippy::match_same_arms,
    clippy::collapsible_if,
    clippy::collapsible_match,
    clippy::case_sensitive_file_extension_comparisons,
    clippy::needless_pass_by_value,
    clippy::doc_markdown,
    clippy::naive_bytecount
)]

//! Bounded sidecar metadata discovery shared by Melodee ingestion and the
//! offline CLI.
//!
//! The crate is deliberately I/O-free. Adapters read regular files with their
//! own security boundary, supply bounded bytes and optional read-only context,
//! and decide whether a file is the reserved operator correction input. Nothing
//! in this crate resolves a canonical Artist, Release or Track, accesses a
//! database or authorizes filesystem work.

pub mod decode;
pub mod document;
pub mod engine;
pub mod equivalence;
pub mod model;
pub mod parsers;
pub mod registry;
pub mod report;
pub mod resolver;
pub mod util;

pub use decode::{DecodeError, DecodedText, Encoding, LegacyAmbiguity, decode};
pub use document::{
    DocumentContext, MetadataDocumentV2, Readiness, ReleaseFields, TrackRecord, ValidationError,
};
pub use engine::{EngineError, ParsedSource, parse_bytes};
pub use model::{
    Capability, Claim, Confidence, Detection, Diagnostic, FieldKey, FieldKind, InputRole,
    InventoryItem, Location, MAX_CUE_TRACKS, MAX_DIAGNOSTIC_DETAILS, MAX_DOCUMENT_BYTES,
    MAX_DOCUMENT_TRACKS, MAX_LINE_CHARS, MAX_PLAYLIST_ENTRIES, MAX_SIDECAR_BYTES, MAX_SOURCE_DEPTH,
    MAX_SOURCE_FILES, MetadataParser, Outcome, ParseContext, ParseOutput, ParserDescriptor,
    ParserInput, Severity, SourceClass, Structure, TrackRef, Value,
};
pub use registry::{Candidate, Registry, Selection};
pub use report::DiagnosticReport;
pub use resolver::{Resolution, ResolutionInput, SourceInfo, resolve};
