//! Curation import, publication and reporting application support.
//!
//! The API owns all durable decisions and calculations; imported document text
//! is untrusted evidence and never executable configuration.

pub mod diff;
pub mod import;

pub use import::{
    Diagnostic, DraftRow, ImportError, ImportMetadata, ParsedEnvelope, PortableCuration,
    PortableEntry, PortableTarget, parse_delimited, parse_markdown, parse_portable_json,
    parse_workbook,
};
