//! Focused source-metadata parsing components (ADR-0094).
//!
//! Each component owns one bounded parsing concern and is called by the source
//! discovery manager in [`crate::ingest::source`]. Keeping directory, filename,
//! equivalence, sidecar decoding and CUE parsing separate keeps each unit
//! independently testable and avoids a single monolithic metadata parser.

pub mod cue;
pub mod directory;
pub mod equivalence;
pub mod filename;
pub mod shared;
pub mod sidecar;
