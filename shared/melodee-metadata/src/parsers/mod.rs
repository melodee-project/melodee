//! Shipped format parsers. Each module owns one syntax family.

mod cue;
pub(crate) mod json;
mod logs;
mod nfo;
mod playlist;
mod quality;

pub use cue::CueParser;
pub use json::JsonParser;
pub use logs::{EacLogParser, EzcdLogParser, GenericLogParser, XldLogParser};
pub use nfo::NfoParser;
pub use playlist::M3uParser;
pub use quality::{AccurateRipParser, QualityTextParser, SfvParser};
