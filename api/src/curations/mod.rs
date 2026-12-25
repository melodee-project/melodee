//! Curation import, publication and reporting application support.
//!
//! The API owns all durable decisions and calculations; imported document text
//! is untrusted evidence and never executable configuration.

pub mod diff;
pub mod fetch;
pub mod html;
pub mod import;

pub use html::{HtmlDocument, HtmlOptions, parse_html};
pub use import::{
    CreditOrder, Diagnostic, DraftRow, ImportError, ImportMetadata, ParsedEnvelope,
    PortableCuration, PortableEntry, PortableTarget, parse_delimited, parse_markdown, parse_paste,
    parse_portable_json, parse_workbook,
};
