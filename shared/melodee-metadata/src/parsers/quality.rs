//! Quality and integrity text. These formats describe analysis, inventory or
//! verification evidence; they never turn a checksum or DR value into metadata.

use crate::model::{
    Capability, Claim, Detection, Diagnostic, FieldKey, FieldKind, Location, MAX_LINE_CHARS,
    MetadataParser, ParseContext, ParseOutput, ParserDescriptor, ParserInput, Severity,
    SourceClass, Structure, TrackRef,
};
use crate::util::{clean_text, safe_relative_path};

static EXTENSIONS_TXT: [&str; 1] = ["txt"];
static EXTENSIONS_SFV: [&str; 1] = ["sfv"];
static EXTENSIONS_ACCURIP: [&str; 1] = ["accurip"];
static METADATA: [Capability; 1] = [Capability::Metadata];
static INVENTORY: [Capability; 2] = [Capability::Inventory, Capability::Verification];

static QUALITY_APPS: [&str; 2] = ["DR analysis", "auCDtect-style analysis"];
static QUALITY_VERSIONS: [&str; 1] = ["text layout"];
static QUALITY_FIELDS: [&str; 6] = [
    "Analyzed artist / album",
    "number",
    "title",
    "file",
    "DR values (not metadata)",
    "analysis disposition",
];
static QUALITY: ParserDescriptor = ParserDescriptor {
    id: "quality.text",
    family: "quality",
    description: "DR, auCDtect and analyzed-album text",
    extensions: &EXTENSIONS_TXT,
    applications: &QUALITY_APPS,
    supported_versions: &QUALITY_VERSIONS,
    fields: &QUALITY_FIELDS,
    capabilities: &METADATA,
    priority: 48,
    fallback: false,
};

static SFV_APPS: [&str; 1] = ["SFV checksum inventory"];
static SFV_VERSIONS: [&str; 1] = ["CRC32 inventory"];
static SFV_FIELDS: [&str; 2] = ["relative path", "declared CRC32"];
static SFV: ParserDescriptor = ParserDescriptor {
    id: "sfv",
    family: "integrity",
    description: "SFV checksum declarations; parsing is not verification",
    extensions: &EXTENSIONS_SFV,
    applications: &SFV_APPS,
    supported_versions: &SFV_VERSIONS,
    fields: &SFV_FIELDS,
    capabilities: &INVENTORY,
    priority: 80,
    fallback: false,
};

static AR_APPS: [&str; 1] = ["AccurateRip verification"];
static AR_VERSIONS: [&str; 1] = ["AccurateRip results"];
static AR_FIELDS: [&str; 1] = ["verification counts and disposition"];
static AR: ParserDescriptor = ParserDescriptor {
    id: "accuraterip",
    family: "integrity",
    description: "AccurateRip verification evidence without descriptive metadata",
    extensions: &EXTENSIONS_ACCURIP,
    applications: &AR_APPS,
    supported_versions: &AR_VERSIONS,
    fields: &AR_FIELDS,
    capabilities: &INVENTORY,
    priority: 82,
    fallback: false,
};

static EXTENSIONS_CHECKSUM: [&str; 3] = ["md5", "sha1", "sha256"];
static CHECKSUM_APPS: [&str; 1] = ["Checksum inventory"];
static CHECKSUM_VERSIONS: [&str; 2] = ["GNU digest", "BSD digest"];
static CHECKSUM_FIELDS: [&str; 2] = ["relative path", "declared digest"];
static CHECKSUM: ParserDescriptor = ParserDescriptor {
    id: "checksum",
    family: "integrity",
    description: "MD5, SHA-1, and SHA-256 checksum declarations; parsing is not verification",
    extensions: &EXTENSIONS_CHECKSUM,
    applications: &CHECKSUM_APPS,
    supported_versions: &CHECKSUM_VERSIONS,
    fields: &CHECKSUM_FIELDS,
    capabilities: &INVENTORY,
    priority: 80,
    fallback: false,
};

static EXTENSIONS_FFP: [&str; 1] = ["ffp"];
static FFP_APPS: [&str; 1] = ["FLAC Fingerprint"];
static FFP_VERSIONS: [&str; 1] = ["FFP MD5 inventory"];
static FFP_FIELDS: [&str; 2] = ["relative path", "declared FLAC MD5"];
static FFP: ParserDescriptor = ParserDescriptor {
    id: "ffp",
    family: "integrity",
    description: "FLAC Fingerprint decoded-audio MD5 declarations; parsing is not verification",
    extensions: &EXTENSIONS_FFP,
    applications: &FFP_APPS,
    supported_versions: &FFP_VERSIONS,
    fields: &FFP_FIELDS,
    capabilities: &INVENTORY,
    priority: 79,
    fallback: false,
};

/// DR/auCDtect quality text parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct QualityTextParser;
/// SFV checksum inventory parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct SfvParser;
/// AccurateRip result parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct AccurateRipParser;
/// MD5 / SHA-1 / SHA-256 checksum inventory parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct ChecksumParser;
/// FLAC Fingerprint (.ffp) inventory parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct FfpParser;

impl MetadataParser for QualityTextParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &QUALITY
    }

    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        let mut signal = 0_u8;
        for line in input.text.lines().take(100) {
            let lower = line.trim().to_ascii_lowercase();
            if lower.starts_with("analyzed:") || lower.starts_with("file:") {
                signal += 1;
            }
            if lower.starts_with("dr") && lower.contains(" db") {
                signal += 1;
            }
            if lower.contains("aucdtect")
                || lower.contains("audio analysis")
                || lower.contains("replaygain_")
                || lower.starts_with("replaygain ")
            {
                signal += 1;
            }
        }
        if signal > 0
            && !input.text.to_ascii_lowercase().contains("#extm3u")
            && !input.text.trim_start().starts_with('{')
        {
            Detection::strong(
                "quality text",
                None,
                true,
                52,
                "DR/auCDtect/analyzed markers",
            )
        } else {
            Detection::absent()
        }
    }

    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        let mut out = ParseOutput::default();
        let mut count = 0_usize;
        let mut numbered = 0_usize;
        for (index, raw) in input.text.lines().enumerate() {
            let line_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            if raw.chars().count() > MAX_LINE_CHARS {
                out.diagnostics.push(
                    Diagnostic::new(
                        "LINE_TOO_LONG",
                        Severity::Warning,
                        "a quality line exceeds the accepted length and was ignored",
                    )
                    .at(Location::Line { line: line_number }),
                );
                continue;
            }
            let line = raw.trim().trim_start_matches('\u{feff}').trim();
            if line.is_empty() {
                continue;
            }
            let lower = line.to_ascii_lowercase();
            if let Some(value) = lower
                .strip_prefix("analyzed:")
                .map(|_| line["Analyzed:".len()..].trim())
            {
                if let Some((artist, album)) = value.split_once(" / ") {
                    if let Some(artist) = clean_text(artist) {
                        out.claims.push(Claim::text(
                            FieldKey::Release(FieldKind::ReleaseArtist),
                            artist,
                            SourceClass::QualityText,
                            "quality.text",
                            Location::Line { line: line_number },
                        ));
                    }
                    if let Some(album) = clean_text(album.trim_end_matches(" (CD)")) {
                        out.claims.push(Claim::text(
                            FieldKey::Release(FieldKind::ReleaseTitle),
                            album,
                            SourceClass::QualityText,
                            "quality.text",
                            Location::Line { line: line_number },
                        ));
                    }
                }
                continue;
            }
            if lower.starts_with("file:") {
                count += 1;
                let raw_file = line[5..].trim().trim_matches('"');
                if let Ok(path) = safe_relative_path(raw_file) {
                    let name = path.rsplit('/').next().unwrap_or(&path);
                    if let Some((number, title)) = named_track(name) {
                        let reference = TrackRef {
                            disc: None,
                            number: Some(number),
                            file: Some(path.clone()),
                            segment: None,
                        };
                        out.claims.push(Claim::text(
                            FieldKey::Track {
                                track: reference,
                                field: FieldKind::TrackTitle,
                            },
                            title,
                            SourceClass::QualityText,
                            "quality.text",
                            Location::Line { line: line_number },
                        ));
                    }
                } else {
                    out.diagnostics.push(
                        Diagnostic::new(
                            "UNSAFE_REFERENCE",
                            Severity::Warning,
                            "quality FILE reference was not used",
                        )
                        .at(Location::Line { line: line_number }),
                    );
                }
                continue;
            }
            if lower.starts_with("dr") && lower.contains(" db") {
                if let Some((number, title)) = dr_track(line) {
                    numbered += 1;
                    out.claims.push(Claim::text(
                        FieldKey::Track {
                            track: TrackRef {
                                disc: None,
                                number: Some(number),
                                file: None,
                                segment: None,
                            },
                            field: FieldKind::TrackTitle,
                        },
                        title,
                        SourceClass::QualityText,
                        "quality.text",
                        Location::Line { line: line_number },
                    ));
                }
                continue;
            }
            if numbered < 1_000
                && let Some((number, title)) = numbered_line(line)
            {
                numbered += 1;
                out.claims.push(Claim::text(
                    FieldKey::Track {
                        track: TrackRef {
                            disc: None,
                            number: Some(number),
                            file: None,
                            segment: None,
                        },
                        field: FieldKind::TrackTitle,
                    },
                    title,
                    SourceClass::QualityText,
                    "quality.text",
                    Location::Line { line: line_number },
                ));
            }
        }
        out.structure = Structure::Inventory {
            kind: "quality-text",
            entries: count.max(numbered),
            items: Vec::new(),
        };
        out.diagnostics.push(Diagnostic::new(
            "QUALITY_EVIDENCE_ONLY",
            Severity::Info,
            "DR values and analysis dispositions are evidence, not release metadata or audio verification",
        ));
        out
    }
}

impl MetadataParser for SfvParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &SFV
    }

    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        let mut entries = 0_usize;
        let mut total = 0_usize;
        for line in input
            .text
            .lines()
            .map(|l| l.trim().trim_start_matches('\u{feff}'))
            .filter(|l| !l.is_empty() && !l.starts_with(';') && !l.starts_with('#'))
            .take(50)
        {
            total += 1;
            if parse_sfv_line(line).is_some() {
                entries += 1;
            }
        }
        if entries > 0 && entries == total {
            Detection::strong(
                "SFV checksum inventory",
                None,
                true,
                78,
                "CRC32 + path lines",
            )
        } else {
            Detection::absent()
        }
    }

    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        let mut out = ParseOutput::default();
        let mut entries = 0_usize;
        let mut sfv_items = Vec::new();
        for (index, raw) in input.text.lines().enumerate() {
            let line_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            let line = raw.trim().trim_start_matches('\u{feff}');
            if line.is_empty() || line.starts_with(';') {
                continue;
            }
            let Some((crc, path)) = parse_sfv_line(line) else {
                out.diagnostics.push(
                    Diagnostic::new(
                        "SFV_ENTRY_INVALID",
                        Severity::Warning,
                        "line is not a CRC32 and relative path; no checksum was used",
                    )
                    .at(Location::Line { line: line_number }),
                );
                continue;
            };
            match safe_relative_path(path) {
                Ok(safe) => {
                    entries += 1;
                    if sfv_items.len() < crate::model::MAX_SOURCE_FILES {
                        sfv_items.push(crate::model::InventoryItem {
                            path: safe,
                            declared: crc.to_ascii_lowercase(),
                        });
                    }
                }
                Err(_) => out.diagnostics.push(
                    Diagnostic::new(
                        "UNSAFE_REFERENCE",
                        Severity::Warning,
                        "SFV path is unsafe and was not counted",
                    )
                    .at(Location::Line { line: line_number }),
                ),
            }
        }
        out.structure = Structure::Inventory {
            kind: "sfv",
            entries,
            items: sfv_items,
        };
        out.capability = Capability::Inventory;
        out.diagnostics.push(Diagnostic::new(
            "INVENTORY_ONLY",
            Severity::Info,
            "SFV supplies checksum declarations only; parsing does not verify audio bytes",
        ));
        out
    }
}

impl MetadataParser for AccurateRipParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &AR
    }

    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        let lower = input.text.to_ascii_lowercase();
        if lower.contains("[ctdb tocid:")
            || (lower.contains("accuraterip")
                && (lower.contains("disc id") || lower.contains("track")))
        {
            Detection::strong(
                "AccurateRip verification",
                None,
                true,
                76,
                "AccurateRip / CTDB verification layout",
            )
        } else {
            Detection::absent()
        }
    }

    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        let mut out = ParseOutput::default();
        let tracks = input
            .text
            .lines()
            .filter(|line| {
                let trimmed = line.trim();
                let lower = trimmed.to_ascii_lowercase();
                (lower.starts_with("track") && lower.contains("accurately ripped"))
                    || is_ctdb_track_row(trimmed)
            })
            .count();
        out.structure = Structure::Inventory {
            kind: "accuraterip",
            entries: tracks,
            items: Vec::new(),
        };
        out.capability = Capability::Verification;
        out.diagnostics.push(Diagnostic::new(
            "VERIFICATION_EVIDENCE_ONLY",
            Severity::Info,
            "AccurateRip supplies recorded verification results, not release metadata or fresh audio verification",
        ));
        out
    }
}

impl MetadataParser for ChecksumParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &CHECKSUM
    }

    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        let mut entries = 0_usize;
        let mut total = 0_usize;
        for line in input
            .text
            .lines()
            .map(|l| l.trim().trim_start_matches('\u{feff}'))
            .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with(';'))
            .take(50)
        {
            total += 1;
            if parse_checksum_line(line).is_some() {
                entries += 1;
            }
        }
        if entries > 0 && entries == total {
            Detection::strong(
                "Checksum inventory",
                None,
                true,
                80,
                "MD5/SHA-1/SHA-256 digest + path lines",
            )
        } else {
            Detection::absent()
        }
    }

    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        let mut out = ParseOutput::default();
        let mut entries = 0_usize;
        let mut items = Vec::new();
        for (index, raw) in input.text.lines().enumerate() {
            let line_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            if raw.chars().count() > MAX_LINE_CHARS {
                out.diagnostics.push(
                    Diagnostic::new(
                        "LINE_TOO_LONG",
                        Severity::Warning,
                        "a checksum line exceeds the accepted length and was ignored",
                    )
                    .at(Location::Line { line: line_number }),
                );
                continue;
            }
            let line = raw.trim().trim_start_matches('\u{feff}');
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((digest, path)) = parse_checksum_line(line) else {
                out.diagnostics.push(
                    Diagnostic::new(
                        "CHECKSUM_ENTRY_INVALID",
                        Severity::Warning,
                        "line is not a recognized digest and relative path",
                    )
                    .at(Location::Line { line: line_number }),
                );
                continue;
            };
            match safe_relative_path(path) {
                Ok(safe) => {
                    entries += 1;
                    if items.len() < crate::model::MAX_SOURCE_FILES {
                        items.push(crate::model::InventoryItem {
                            path: safe,
                            declared: digest.to_ascii_lowercase(),
                        });
                    }
                }
                Err(_) => out.diagnostics.push(
                    Diagnostic::new(
                        "UNSAFE_REFERENCE",
                        Severity::Warning,
                        "checksum path is unsafe and was not counted",
                    )
                    .at(Location::Line { line: line_number }),
                ),
            }
        }
        out.structure = Structure::Inventory {
            kind: "checksum",
            entries,
            items,
        };
        out.capability = Capability::Inventory;
        out.diagnostics.push(Diagnostic::new(
            "INVENTORY_ONLY",
            Severity::Info,
            "Checksum manifests supply digest declarations only; parsing does not verify audio bytes",
        ));
        out
    }
}

impl MetadataParser for FfpParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &FFP
    }

    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        let mut entries = 0_usize;
        let mut total = 0_usize;
        for line in input
            .text
            .lines()
            .map(|l| l.trim().trim_start_matches('\u{feff}'))
            .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with(';'))
            .take(50)
        {
            total += 1;
            if parse_ffp_line(line).is_some() {
                entries += 1;
            }
        }
        if entries > 0 && entries == total {
            Detection::strong(
                "FLAC Fingerprint",
                None,
                true,
                79,
                "FLAC filename:md5 lines",
            )
        } else {
            Detection::absent()
        }
    }

    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        let mut out = ParseOutput::default();
        let mut entries = 0_usize;
        let mut items = Vec::new();
        for (index, raw) in input.text.lines().enumerate() {
            let line_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            if raw.chars().count() > MAX_LINE_CHARS {
                out.diagnostics.push(
                    Diagnostic::new(
                        "LINE_TOO_LONG",
                        Severity::Warning,
                        "an FFP line exceeds the accepted length and was ignored",
                    )
                    .at(Location::Line { line: line_number }),
                );
                continue;
            }
            let line = raw.trim().trim_start_matches('\u{feff}');
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((path, digest)) = parse_ffp_line(line) else {
                out.diagnostics.push(
                    Diagnostic::new(
                        "FFP_ENTRY_INVALID",
                        Severity::Warning,
                        "line is not a FLAC path and 32-hex MD5 fingerprint",
                    )
                    .at(Location::Line { line: line_number }),
                );
                continue;
            };
            match safe_relative_path(path) {
                Ok(safe) => {
                    entries += 1;
                    if items.len() < crate::model::MAX_SOURCE_FILES {
                        items.push(crate::model::InventoryItem {
                            path: safe,
                            declared: digest.to_ascii_lowercase(),
                        });
                    }
                }
                Err(_) => out.diagnostics.push(
                    Diagnostic::new(
                        "UNSAFE_REFERENCE",
                        Severity::Warning,
                        "FFP path is unsafe and was not counted",
                    )
                    .at(Location::Line { line: line_number }),
                ),
            }
        }
        out.structure = Structure::Inventory {
            kind: "ffp",
            entries,
            items,
        };
        out.capability = Capability::Inventory;
        out.diagnostics.push(Diagnostic::new(
            "INVENTORY_ONLY",
            Severity::Info,
            "FLAC Fingerprints supply decoded-audio MD5 declarations only; parsing does not verify audio bytes",
        ));
        out
    }
}

fn parse_checksum_line(line: &str) -> Option<(&str, &str)> {
    // BSD format: MD5 (file) = <hex> / SHA256 (file) = <hex>
    if let Some((left, hex)) = line.rsplit_once(" = ") {
        let hex = hex.trim();
        if matches!(hex.len(), 32 | 40 | 64)
            && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
            && let Some((_, rest)) = left.split_once('(')
            && let Some(path) = rest.strip_suffix(')')
            && !path.is_empty()
        {
            return Some((hex, path));
        }
    }
    // GNU format: <hex> [ *]<path>
    let (digest, rest) = line.split_once(char::is_whitespace)?;
    if !matches!(digest.len(), 32 | 40 | 64) || !digest.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return None;
    }
    let path = rest
        .trim_start()
        .strip_prefix(['*', ' '])
        .unwrap_or(rest.trim_start());
    (!path.is_empty()).then_some((digest, path))
}

fn parse_ffp_line(line: &str) -> Option<(&str, &str)> {
    let (path, digest) = line.rsplit_once(':')?;
    let path = path.trim();
    let digest = digest.trim();
    if digest.len() == 32
        && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
        && path.to_ascii_lowercase().ends_with(".flac")
    {
        Some((path, digest))
    } else {
        None
    }
}

fn parse_sfv_line(line: &str) -> Option<(&str, &str)> {
    if let Some((crc, rest)) = line.split_once(char::is_whitespace) {
        if crc.len() == 8 && crc.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            let path = rest
                .trim_start()
                .strip_prefix(['*', ' '])
                .unwrap_or(rest.trim_start());
            if !path.is_empty() && !path.ends_with(':') {
                return Some((crc, path));
            }
        }
    }
    let (path, crc) = line.rsplit_once(char::is_whitespace)?;
    let path = path.trim_end().strip_prefix('*').unwrap_or(path.trim_end());
    (crc.len() == 8
        && crc.bytes().all(|byte| byte.is_ascii_hexdigit())
        && !path.is_empty()
        && !path.ends_with(':'))
    .then_some((crc, path))
}

fn is_ctdb_track_row(line: &str) -> bool {
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 || digits > 3 {
        return false;
    }
    let rest = line[digits..].trim_start();
    let Some(after_open) = rest.strip_prefix('[') else {
        return false;
    };
    let Some((crc, _)) = after_open.split_once(']') else {
        return false;
    };
    crc.len() == 8 && crc.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn named_track(name: &str) -> Option<(u16, String)> {
    let digits = name.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let number = name[..digits].parse::<u16>().ok()?;
    let rest = name[digits..].trim_start();
    let rest = rest
        .strip_prefix(['.', '-', ' ', '_'])
        .unwrap_or(rest)
        .trim_start();
    let title = rest.rsplit_once('.').map_or(rest, |(head, _)| head);
    clean_text(title)
        .filter(|value| value.chars().count() > 1)
        .map(|title| (number, title))
}

fn dr_track(line: &str) -> Option<(u16, String)> {
    let tail = line.rsplit_once(" dB ").map_or(line, |(_, tail)| tail);
    let bytes = tail.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index].is_ascii_digit() && (index == 0 || bytes[index - 1].is_ascii_whitespace()) {
            let start = index;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
            if index < bytes.len()
                && (bytes[index] == b'-' || bytes[index] == b' ')
                && index > start
            {
                while index < bytes.len() && (bytes[index] == b'-' || bytes[index] == b' ') {
                    index += 1;
                }
                let number = tail[start..]
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect::<String>()
                    .parse::<u16>()
                    .ok()?;
                let title = clean_text(&tail[index..])?;
                if title.chars().count() > 1 && !title.to_ascii_lowercase().starts_with("dr") {
                    return Some((number, title));
                }
                break;
            }
        }
        index += 1;
    }
    None
}

fn numbered_line(line: &str) -> Option<(u16, String)> {
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 || digits > 4 {
        return None;
    }
    let number = line[..digits]
        .parse::<u16>()
        .ok()
        .filter(|value| *value > 0)?;
    let rest = line[digits..].trim_start();
    let rest = rest
        .strip_prefix(['.', '-', ')', ':'])
        .unwrap_or(rest)
        .trim_start();
    let title = clean_text(rest)?;
    if title.chars().count() < 2 || title.to_ascii_lowercase().starts_with("dr") {
        return None;
    }
    Some((number, title))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sfv_imposes_no_descriptive_fields() {
        let input = ParserInput {
            name: "album.sfv",
            extension: "sfv",
            text: "12345678 *01 - One.flac\n",
            role: crate::model::InputRole::Ordinary,
        };
        let output = SfvParser.parse(&input, &ParseContext::default());
        assert_eq!(output.claims.len(), 0);
        assert_eq!(output.capability, Capability::Inventory);
        assert!(
            output
                .diagnostics
                .iter()
                .any(|item| item.code == "INVENTORY_ONLY")
        );
    }
}
