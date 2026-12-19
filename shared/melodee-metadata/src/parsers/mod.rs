//! Shipped format parsers. Each module owns one syntax family.

mod cue;
mod ffmetadata;
pub(crate) mod json;
mod logs;
mod lyrics;
mod nfo;
mod playlist;
mod quality;
mod toc;

pub use cue::CueParser;
pub use ffmetadata::FfmetadataParser;
pub use json::JsonParser;
pub use logs::{
    CuetoolsLogParser, DbpowerampLogParser, EacLogParser, EzcdLogParser, GenericLogParser,
    WhipperLogParser, XldLogParser,
};
pub use lyrics::LrcParser;
pub use nfo::NfoParser;
pub use playlist::{M3uParser, PlsParser, XspfParser};
pub use quality::{AccurateRipParser, ChecksumParser, FfpParser, QualityTextParser, SfvParser};
pub use toc::TocParser;
