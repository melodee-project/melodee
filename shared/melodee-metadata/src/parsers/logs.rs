//! Rip-log application families and the conservative generic log fallback.
//!
//! EAC versions are claimed only from the layouts represented by reviewed
//! samples. Unknown versions may still receive a positively identified family
//! subset, with an explicit warning.

use crate::model::{
    Capability, Claim, Detection, Diagnostic, FieldKey, FieldKind, Location, MAX_LINE_CHARS,
    MetadataParser, ParseContext, ParseOutput, ParserDescriptor, ParserInput, Severity,
    SourceClass, Structure, TrackRef,
};
use crate::util::{clean_text, parse_year, safe_relative_path};

static CAPABILITIES: [Capability; 2] = [Capability::Metadata, Capability::Inventory];
static EXTENSIONS: [&str; 1] = ["log"];
static FIELDS: [&str; 11] = [
    "application",
    "version",
    "release title",
    "release artist",
    "year",
    "genre",
    "track position",
    "track title",
    "track artist",
    "file",
    "counts",
];

static EAC_EXT: [&str; 1] = ["log"];
static EAC_APPS: [&str; 1] = ["Exact Audio Copy"];
static EAC_VERSIONS: [&str; 6] = ["legacy 2006", "0.99", "1.0 beta", "1.5", "1.6", "1.8"];
static EAC_FIELDS: [&str; 10] = [
    "version",
    "release title",
    "release artist",
    "year",
    "track position",
    "track title",
    "track artist",
    "file",
    "rip date (diagnostic only)",
    "TOC/inventory",
];
static EAC: ParserDescriptor = ParserDescriptor {
    id: "eac.log",
    family: "rip-log",
    description: "Exact Audio Copy extraction logs, version- and section-aware",
    extensions: &EAC_EXT,
    applications: &EAC_APPS,
    supported_versions: &EAC_VERSIONS,
    fields: &EAC_FIELDS,
    capabilities: &CAPABILITIES,
    priority: 90,
    fallback: false,
};

static XLD_APPS: [&str; 1] = ["X Lossless Decoder"];
static XLD_VERSIONS: [&str; 4] = ["20090320", "20100711", "20161007", "20170729"];
static XLD: ParserDescriptor = ParserDescriptor {
    id: "xld.log",
    family: "rip-log",
    description: "X Lossless Decoder extraction logs",
    extensions: &EXTENSIONS,
    applications: &XLD_APPS,
    supported_versions: &XLD_VERSIONS,
    fields: &FIELDS,
    capabilities: &CAPABILITIES,
    priority: 88,
    fallback: false,
};

static EZCD_APPS: [&str; 2] = ["EZ CD Audio Converter", "EZ-CD"];
static EZCD_VERSIONS: [&str; 1] = ["recognized family layout"];
static EZCD: ParserDescriptor = ParserDescriptor {
    id: "ezcd.log",
    family: "rip-log",
    description: "EZ CD Audio Converter logs recognized by positive structure",
    extensions: &EXTENSIONS,
    applications: &EZCD_APPS,
    supported_versions: &EZCD_VERSIONS,
    fields: &FIELDS,
    capabilities: &CAPABILITIES,
    priority: 86,
    fallback: false,
};

static GENERIC_APPS: [&str; 1] = ["unrecognized application"];
static GENERIC_VERSIONS: [&str; 1] = ["key/value fallback"];
static GENERIC: ParserDescriptor = ParserDescriptor {
    id: "generic.log",
    family: "rip-log",
    description: "Conservative key/value fallback for positively structured text logs",
    extensions: &EXTENSIONS,
    applications: &GENERIC_APPS,
    supported_versions: &GENERIC_VERSIONS,
    fields: &FIELDS,
    capabilities: &CAPABILITIES,
    priority: 20,
    fallback: true,
};

static WHIPPER_APPS: [&str; 1] = ["whipper"];
static WHIPPER_VERSIONS: [&str; 3] = ["0.7", "0.9", "0.10"];
static WHIPPER: ParserDescriptor = ParserDescriptor {
    id: "whipper.log",
    family: "rip-log",
    description: "whipper YAML extraction logs",
    extensions: &EXTENSIONS,
    applications: &WHIPPER_APPS,
    supported_versions: &WHIPPER_VERSIONS,
    fields: &FIELDS,
    capabilities: &CAPABILITIES,
    priority: 90,
    fallback: false,
};

static DBPOWERAMP_APPS: [&str; 1] = ["dBpoweramp"];
static DBPOWERAMP_VERSIONS: [&str; 1] = ["recognized family layout"];
static DBPOWERAMP: ParserDescriptor = ParserDescriptor {
    id: "dbpoweramp.log",
    family: "rip-log",
    description: "dBpoweramp CD Ripper extraction logs",
    extensions: &EXTENSIONS,
    applications: &DBPOWERAMP_APPS,
    supported_versions: &DBPOWERAMP_VERSIONS,
    fields: &FIELDS,
    capabilities: &CAPABILITIES,
    priority: 87,
    fallback: false,
};

static CUETOOLS_APPS: [&str; 2] = ["CUETools", "CUERipper"];
static CUETOOLS_VERSIONS: [&str; 1] = ["recognized family layout"];
static CUETOOLS: ParserDescriptor = ParserDescriptor {
    id: "cuetools.log",
    family: "rip-log",
    description: "CUETools / CUERipper extraction and verification logs",
    extensions: &EXTENSIONS,
    applications: &CUETOOLS_APPS,
    supported_versions: &CUETOOLS_VERSIONS,
    fields: &FIELDS,
    capabilities: &CAPABILITIES,
    priority: 87,
    fallback: false,
};

/// Exact Audio Copy log parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct EacLogParser;
/// X Lossless Decoder log parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct XldLogParser;
/// EZ CD Audio Converter log parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct EzcdLogParser;
/// whipper YAML log parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct WhipperLogParser;
/// dBpoweramp log parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct DbpowerampLogParser;
/// CUETools / CUERipper log parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct CuetoolsLogParser;
/// Generic fallback log parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct GenericLogParser;

impl MetadataParser for EacLogParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &EAC
    }
    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        detect_eac(input.text)
    }
    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        parse_log(input.text, LogKind::Eac)
    }
}

impl MetadataParser for XldLogParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &XLD
    }
    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        detect_xld(input.text)
    }
    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        parse_log(input.text, LogKind::Xld)
    }
}

impl MetadataParser for EzcdLogParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &EZCD
    }
    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        detect_ezcd(input.text)
    }
    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        parse_log(input.text, LogKind::Ezcd)
    }
}

impl MetadataParser for GenericLogParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &GENERIC
    }
    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        detect_generic(input.text)
    }
    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        parse_log(input.text, LogKind::Generic)
    }
}

impl MetadataParser for WhipperLogParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &WHIPPER
    }
    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        detect_whipper(input.text)
    }
    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        parse_whipper(input.text)
    }
}

impl MetadataParser for DbpowerampLogParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &DBPOWERAMP
    }
    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        detect_dbpoweramp(input.text)
    }
    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        parse_dbpoweramp(input.text)
    }
}

impl MetadataParser for CuetoolsLogParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &CUETOOLS
    }
    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        detect_cuetools(input.text)
    }
    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        parse_cuetools(input.text)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LogKind {
    Eac,
    Xld,
    Ezcd,
    Generic,
}

impl LogKind {
    const fn application(self) -> Option<&'static str> {
        match self {
            Self::Eac => Some("Exact Audio Copy"),
            Self::Xld => Some("X Lossless Decoder"),
            Self::Ezcd => Some("EZ CD Audio Converter"),
            Self::Generic => None,
        }
    }

    const fn descriptor(self) -> &'static ParserDescriptor {
        match self {
            Self::Eac => &EAC,
            Self::Xld => &XLD,
            Self::Ezcd => &EZCD,
            Self::Generic => &GENERIC,
        }
    }
}

fn first_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .take(30)
        .map(|line| line.trim().trim_start_matches('\u{feff}'))
}

fn detect_eac(text: &str) -> Detection {
    for line in first_lines(text) {
        let lower = line.to_ascii_lowercase();
        if let Some(version) = eac_version(line) {
            let supported = is_supported_eac(&version);
            return Detection::strong(
                "Exact Audio Copy",
                Some(version),
                supported,
                98,
                "Exact Audio Copy product header",
            );
        }
        if lower.starts_with("eac extraction logfile") || lower.contains("exact audio copy") {
            return Detection::strong(
                "Exact Audio Copy",
                None,
                true,
                95,
                "Exact Audio Copy log header",
            );
        }
    }
    Detection::absent()
}

fn eac_version(line: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    let product = lower
        .find("exact audio copy")
        .or_else(|| lower.find("exactaudiocopy"))?;
    let after = &line[product + "exact audio copy".len().min(line.len() - product)..];
    let after = after.trim_start();
    let after = after
        .strip_prefix('V')
        .or_else(|| after.strip_prefix('v'))
        .unwrap_or(after)
        .trim();
    let end = after
        .find(" from ")
        .or_else(|| after.find(" from"))
        .unwrap_or(after.len());
    let version = after[..end].trim();
    if version.is_empty() || version.len() > 40 {
        return None;
    }
    Some(version.to_owned())
}

fn is_supported_eac(version: &str) -> bool {
    let lower = version.to_ascii_lowercase();
    lower.starts_with("0.99")
        || lower.starts_with("1.0")
        || lower.starts_with("1.5")
        || lower.starts_with("1.6")
        || lower.starts_with("1.8")
}

fn detect_xld(text: &str) -> Detection {
    for line in first_lines(text) {
        let lower = line.to_ascii_lowercase();
        if lower.contains("x lossless decoder") || lower.contains("xld extraction logfile") {
            let version = lower
                .split("version")
                .nth(1)
                .and_then(|rest| rest.split_whitespace().next())
                .map(ToOwned::to_owned);
            let supported = version
                .as_deref()
                .is_none_or(|ver| XLD_VERSIONS.contains(&ver));
            return Detection::strong(
                "X Lossless Decoder",
                version,
                supported,
                96,
                "XLD product header",
            );
        }
    }
    Detection::absent()
}

fn detect_ezcd(text: &str) -> Detection {
    for line in first_lines(text) {
        let lower = line.to_ascii_lowercase();
        if lower.contains("ez cd audio converter") || lower.contains("ez-cd audio") {
            return Detection::strong(
                "EZ CD Audio Converter",
                None,
                true,
                94,
                "EZ-CD product header",
            );
        }
    }
    Detection::absent()
}

fn detect_generic(text: &str) -> Detection {
    let mut keyed = 0_usize;
    let mut artist_album_found = false;
    let mut quoted_found = false;
    let mut tracks = false;
    let mut has_log_marker = false;
    for line in first_lines(text) {
        let lower = line.to_ascii_lowercase();
        if parse_track_header(line).is_some() {
            tracks = true;
        }
        if lower.contains("rip date")
            || lower.contains("extraction")
            || lower.starts_with("date:")
            || matches!(lower.as_str(), "[disc]" | "[album]" | "[release]")
        {
            has_log_marker = true;
        }
        if let Some((key, _)) = line.split_once(':') {
            if matches!(
                key.trim().to_ascii_lowercase().as_str(),
                "artist" | "album" | "title" | "year" | "genre" | "filename"
            ) {
                keyed += 1;
            }
        }
        if artist_album(line).is_some() {
            artist_album_found = true;
        }
        if artist_album_quoted(line).is_some() {
            quoted_found = true;
        }
    }
    if (keyed >= 1 || artist_album_found) && has_log_marker {
        Detection::strong(
            "unrecognized application",
            None,
            true,
            68,
            "structured log header with rip/scope markers",
        )
    } else if ((keyed >= 2 || (keyed >= 1 && artist_album_found)) && tracks)
        || (quoted_found && text.lines().filter(|l| !l.trim().is_empty()).count() == 1)
    {
        Detection::strong(
            "unrecognized application",
            None,
            true,
            22,
            "key/value log structure with track sections",
        )
    } else {
        Detection::absent()
    }
}

#[allow(clippy::too_many_lines)]
fn parse_log(text: &str, kind: LogKind) -> ParseOutput {
    let mut out = ParseOutput {
        application: kind.application().map(ToOwned::to_owned),
        ..ParseOutput::default()
    };
    let mut version: Option<String> = None;
    let mut track_number: Option<u16> = None;
    let mut header_consumed = false;
    let mut rip_date_reported = false;
    let mut tracks_seen = 0_usize;
    let mut lines_seen = 0_usize;
    for (index, raw) in text.lines().enumerate() {
        let line_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
        if raw.chars().count() > MAX_LINE_CHARS {
            out.diagnostics.push(
                Diagnostic::new(
                    "LINE_TOO_LONG",
                    Severity::Warning,
                    "a log line exceeds the accepted length and was ignored",
                )
                .at(Location::Line { line: line_number }),
            );
            continue;
        }
        lines_seen += 1;
        let line = raw.trim().trim_start_matches('\u{feff}').trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if version.is_none() {
            version = match kind {
                LogKind::Eac if eac_version(line).is_some() => eac_version(line),
                LogKind::Xld => lower
                    .split("version")
                    .nth(1)
                    .and_then(|rest| rest.split_whitespace().next())
                    .map(ToOwned::to_owned),
                LogKind::Ezcd => lower
                    .split("version")
                    .nth(1)
                    .and_then(|rest| rest.split_whitespace().next())
                    .map(ToOwned::to_owned),
                _ => None,
            };
        }
        if kind == LogKind::Eac
            && version.is_none()
            && (lower.contains("logfile from") || lower.contains("exact audio copy"))
        {
            version = Some("legacy 2006".to_owned());
        }
        if lower.contains("extraction logfile from")
            || lower.contains("log creation date")
            || lower.starts_with("rip date")
            || lower.starts_with("date:")
            || (kind == LogKind::Eac && lower.contains("extraction logfile from"))
        {
            if !rip_date_reported {
                rip_date_reported = true;
                out.diagnostics.push(
                    Diagnostic::new(
                        "RIP_DATE_IGNORED",
                        Severity::Info,
                        "extraction or verification date cannot establish a release year",
                    )
                    .at(Location::Line { line: line_number }),
                );
            }
            continue;
        }
        if matches!(lower.as_str(), "[disc]" | "[album]" | "[release]") {
            track_number = None;
            continue;
        }
        if let Some(number) = parse_track_header(line) {
            track_number = Some(number);
            tracks_seen += 1;
            continue;
        }
        if track_number.is_some() {
            if let Some((key, value)) = line.split_once(':') {
                let key = key.trim().to_ascii_lowercase();
                let value = value.trim().trim_matches('"').trim();
                let Some(value) = clean_text(value) else {
                    continue;
                };
                let number = track_number.unwrap_or_default();
                let location = Location::Line { line: line_number };
                match key.as_str() {
                    "title" | "name" => push_track(
                        &mut out,
                        FieldKind::TrackTitle,
                        number,
                        None,
                        value,
                        location,
                    ),
                    "artist" | "performer" => push_track(
                        &mut out,
                        FieldKind::TrackArtist,
                        number,
                        None,
                        value,
                        location,
                    ),
                    "filename" | "file" => match safe_relative_path(&value) {
                        Ok(file) => push_track(
                            &mut out,
                            FieldKind::TrackFile,
                            number,
                            Some(file.clone()),
                            file,
                            location,
                        ),
                        Err(reason) => out.diagnostics.push(
                            Diagnostic::new(
                                "UNSAFE_REFERENCE",
                                Severity::Warning,
                                format!("log file reference was ignored: {reason}"),
                            )
                            .at(location),
                        ),
                    },
                    _ => {}
                }
            } else if !header_consumed && let Some((artist, album)) = artist_album(line) {
                push_release(&mut out, FieldKind::ReleaseArtist, artist, line_number);
                push_release(&mut out, FieldKind::ReleaseTitle, album, line_number);
            }
            continue;
        }
        if !header_consumed {
            if let Some((artist, album)) = artist_album(line).or_else(|| artist_album_quoted(line))
            {
                push_release(&mut out, FieldKind::ReleaseArtist, artist, line_number);
                push_release(&mut out, FieldKind::ReleaseTitle, album, line_number);
                header_consumed = true;
                continue;
            }
        }
        if let Some((key, value)) = line.split_once(':') {
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim().trim_matches('"').trim();
            let Some(value) = clean_text(value) else {
                continue;
            };
            let location = Location::Line { line: line_number };
            match key.as_str() {
                "title" | "album" => {
                    push_release(&mut out, FieldKind::ReleaseTitle, value, line_number);
                }
                "artist" | "album artist" | "albumartist" => {
                    push_release(&mut out, FieldKind::ReleaseArtist, value, line_number);
                }
                "year" => {
                    if let Some(year) = parse_year(&value) {
                        out.claims.push(Claim::year(
                            FieldKey::Release(FieldKind::ReleaseYear),
                            year,
                            source_for(kind),
                            kind.descriptor().id,
                            location,
                        ));
                    }
                }
                "genre" => push_release(&mut out, FieldKind::Genre, value, line_number),
                _ => {}
            }
        }
    }
    let supported = match (kind, version.as_deref()) {
        (LogKind::Eac, Some(version)) => is_supported_eac(version),
        (LogKind::Eac, None) => true,
        (LogKind::Xld, Some(version)) => XLD_VERSIONS.contains(&version),
        (LogKind::Xld, None) => true,
        _ => true,
    };
    if !supported {
        out.diagnostics.push(Diagnostic::new(
            "UNSUPPORTED_VERSION_SUBSET",
            Severity::Warning,
            format!(
                "{} version {} is outside the reviewed set; only structurally safe common fields were retained",
                kind.application().unwrap_or("the unidentified application"),
                version.as_deref().unwrap_or("unknown")
            ),
        ));
    }
    if kind == LogKind::Generic {
        out.diagnostics.push(Diagnostic::new(
            "GENERIC_LOG_FALLBACK",
            Severity::Info,
            "a conservative log fallback extracted recognized key/value fields without identifying the application",
        ));
    }
    out.version = version;
    out.unsupported_version = !supported;
    out.structure = Structure::Inventory {
        kind: "rip-log",
        entries: tracks_seen,
        items: Vec::new(),
    };
    if tracks_seen == 0
        && out.claims.iter().all(|claim| {
            matches!(
                claim.key,
                FieldKey::Release(
                    FieldKind::ReleaseArtist | FieldKind::ReleaseYear | FieldKind::Genre
                )
            )
        })
    {
        out.diagnostics.push(Diagnostic::new(
            "LOG_TRACKS_NOT_FOUND",
            Severity::Info,
            "no track sections were recognized in this log",
        ));
    }
    let _ = lines_seen;
    out
}

fn source_for(kind: LogKind) -> SourceClass {
    match kind {
        LogKind::Eac | LogKind::Xld | LogKind::Ezcd => SourceClass::RipLog,
        LogKind::Generic => SourceClass::RipLog,
    }
}

fn parse_track_header(line: &str) -> Option<u16> {
    let trimmed = line.trim();
    let trimmed = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .map_or(trimmed, str::trim);
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("track ") {
        return None;
    }
    if trimmed.contains('|') {
        return None;
    }
    let rest = trimmed[6..].trim_start();
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    digits
        .parse::<u16>()
        .ok()
        .filter(|value| (1..=5_000).contains(value))
}

fn artist_album_quoted(line: &str) -> Option<(String, String)> {
    if line.contains("://") || line.chars().count() > 500 || line.contains('|') {
        return None;
    }
    let (left, right) = line.split_once(" - \"")?;
    let album = right.strip_suffix('"')?.trim();
    let artist = left.trim();
    if artist.is_empty() || album.is_empty() || artist.contains(':') {
        return None;
    }
    Some((artist.to_owned(), album.to_owned()))
}

fn detect_whipper(text: &str) -> Detection {
    for line in first_lines(text) {
        let lower = line.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("log created by: whipper ") {
            let offset = "log created by: whipper ".len();
            let version = line
                .get(offset..)
                .and_then(|s| s.split_whitespace().next())
                .map(ToOwned::to_owned);
            let supported = version
                .as_deref()
                .is_some_and(|v| WHIPPER_VERSIONS.iter().any(|prefix| v.starts_with(prefix)));
            let _ = rest;
            return Detection::strong("whipper", version, supported, 97, "whipper YAML log header");
        }
    }
    Detection::absent()
}

fn parse_whipper(text: &str) -> ParseOutput {
    let mut out = ParseOutput {
        application: Some("whipper".to_owned()),
        ..ParseOutput::default()
    };
    let mut version: Option<String> = None;
    let mut in_cd_metadata = false;
    let mut in_release_block = false;
    let mut in_toc = false;
    let mut in_tracks = false;
    let mut current_track: Option<u16> = None;
    let mut toc_entries = 0_usize;
    let mut rip_date_reported = false;

    for (index, raw) in text.lines().enumerate() {
        let line_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
        if raw.chars().count() > MAX_LINE_CHARS {
            out.diagnostics.push(
                Diagnostic::new(
                    "LINE_TOO_LONG",
                    Severity::Warning,
                    "a whipper log line exceeds the accepted length and was ignored",
                )
                .at(Location::Line { line: line_number }),
            );
            continue;
        }
        let trimmed = raw.trim_start_matches('\u{feff}');
        let indent = trimmed.len() - trimmed.trim_start().len();
        let line = trimmed.trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if version.is_none() && lower.starts_with("log created by: whipper ") {
            version = line
                .get("log created by: whipper ".len()..)
                .and_then(|s| s.split_whitespace().next())
                .map(ToOwned::to_owned);
            continue;
        }
        if lower.starts_with("log creation date:") {
            if !rip_date_reported {
                rip_date_reported = true;
                out.diagnostics.push(
                    Diagnostic::new(
                        "RIP_DATE_IGNORED",
                        Severity::Info,
                        "extraction or verification date cannot establish a release year",
                    )
                    .at(Location::Line { line: line_number }),
                );
            }
            continue;
        }
        if indent == 0 && line.ends_with(':') {
            in_cd_metadata = lower == "cd metadata:";
            in_toc = lower == "toc:";
            in_tracks = lower == "tracks:";
            in_release_block = false;
            current_track = None;
            continue;
        }
        if in_cd_metadata {
            if indent <= 2 {
                in_release_block = false;
            }
            if lower == "release:" {
                in_release_block = true;
                continue;
            }
            if in_release_block {
                if let Some((key, value)) = line.split_once(':') {
                    let key = key.trim().to_ascii_lowercase();
                    let value = value.trim();
                    match key.as_str() {
                        "artist" => {
                            push_release(&mut out, FieldKind::ReleaseArtist, value, line_number);
                        }
                        "title" => {
                            push_release(&mut out, FieldKind::ReleaseTitle, value, line_number);
                        }
                        _ => {}
                    }
                }
                continue;
            }
            if let Some(rest) = line
                .strip_prefix("Release:")
                .or_else(|| line.strip_prefix("release:"))
            {
                let rest = rest.trim();
                if let Some((artist, title)) = rest.split_once(" - ") {
                    push_release(
                        &mut out,
                        FieldKind::ReleaseArtist,
                        artist.trim(),
                        line_number,
                    );
                    push_release(&mut out, FieldKind::ReleaseTitle, title.trim(), line_number);
                } else if !rest.is_empty() {
                    push_release(&mut out, FieldKind::ReleaseTitle, rest, line_number);
                }
            }
            continue;
        }
        if in_toc {
            if indent == 2 && line.ends_with(':') {
                if line.trim_end_matches(':').parse::<u16>().is_ok() {
                    toc_entries += 1;
                }
            }
            continue;
        }
        if in_tracks {
            if indent == 2 && line.ends_with(':') {
                let head = line.trim_end_matches(':').trim();
                let num_str = head
                    .strip_prefix("Track ")
                    .or_else(|| head.strip_prefix("track "))
                    .unwrap_or(head);
                current_track = num_str
                    .trim()
                    .parse::<u16>()
                    .ok()
                    .filter(|n| (1..=5_000).contains(n));
                continue;
            }
            if let Some(number) = current_track
                && let Some((key, value)) = line.split_once(':')
                && key.trim().eq_ignore_ascii_case("filename")
                && let Ok(file) = safe_relative_path(value.trim())
            {
                push_track(
                    &mut out,
                    FieldKind::TrackFile,
                    number,
                    Some(file.clone()),
                    file,
                    Location::Line { line: line_number },
                );
            }
        }
    }
    let supported = version
        .as_deref()
        .is_none_or(|v| WHIPPER_VERSIONS.iter().any(|prefix| v.starts_with(prefix)));
    if !supported {
        out.diagnostics.push(Diagnostic::new(
            "UNSUPPORTED_VERSION_SUBSET",
            Severity::Warning,
            format!(
                "whipper version {} is outside the reviewed set; only structurally safe common fields were retained",
                version.as_deref().unwrap_or("unknown")
            ),
        ));
    }
    out.version = version;
    out.unsupported_version = !supported;
    out.structure = Structure::Inventory {
        kind: "rip-log",
        entries: toc_entries,
        items: Vec::new(),
    };
    out
}

fn detect_dbpoweramp(text: &str) -> Detection {
    for line in first_lines(text) {
        let lower = line.to_ascii_lowercase();
        if lower.contains("dbpoweramp release ") || lower.contains("dbpoweramp music converter") {
            let version = lower
                .split("release ")
                .nth(1)
                .and_then(|rest| rest.split_whitespace().next())
                .map(|v| {
                    let start = line
                        .len()
                        .saturating_sub(lower.split("release ").nth(1).map_or(0, str::len));
                    line.get(start..start + v.len()).unwrap_or(v).to_owned()
                });
            return Detection::strong("dBpoweramp", version, true, 95, "dBpoweramp product header");
        }
    }
    Detection::absent()
}

fn parse_dbpoweramp(text: &str) -> ParseOutput {
    let mut out = parse_log(text, LogKind::Generic);
    out.diagnostics.retain(|d| d.code != "GENERIC_LOG_FALLBACK");
    out.application = Some("dBpoweramp".to_owned());
    for line in first_lines(text) {
        let lower = line.to_ascii_lowercase();
        if let Some(rest) = lower.split("release ").nth(1) {
            out.version = rest.split_whitespace().next().map(str::to_ascii_uppercase);
            break;
        }
    }
    out
}

fn detect_cuetools(text: &str) -> Detection {
    for line in first_lines(text) {
        let lower = line.to_ascii_lowercase();
        if lower.contains("[cuetools log;") || lower.contains("cueripper") {
            let version = lower
                .split("version:")
                .nth(1)
                .or_else(|| lower.split("cueripper ").nth(1))
                .and_then(|rest| rest.split([';', ' ', ']']).find(|s| !s.is_empty()))
                .map(|v| v.trim_start_matches('v').to_owned());
            return Detection::strong(
                "CUETools",
                version,
                true,
                95,
                "CUETools / CUERipper log header",
            );
        }
    }
    Detection::absent()
}

fn parse_cuetools(text: &str) -> ParseOutput {
    let mut out = parse_log(text, LogKind::Generic);
    out.diagnostics.retain(|d| d.code != "GENERIC_LOG_FALLBACK");
    out.application = Some("CUETools".to_owned());
    let mut rip_date_reported = out.diagnostics.iter().any(|d| d.code == "RIP_DATE_IGNORED");
    for (index, raw) in text.lines().enumerate() {
        let line_number = u32::try_from(index + 1).unwrap_or(u32::MAX);
        let line = raw.trim().trim_start_matches('\u{feff}');
        let lower = line.to_ascii_lowercase();
        if !rip_date_reported && lower.contains("[cuetools log;") && lower.contains("date:") {
            rip_date_reported = true;
            out.diagnostics.push(
                Diagnostic::new(
                    "RIP_DATE_IGNORED",
                    Severity::Info,
                    "extraction or verification date cannot establish a release year",
                )
                .at(Location::Line { line: line_number }),
            );
        }
        if out.version.is_none()
            && let Some(ver) = lower
                .split("version:")
                .nth(1)
                .or_else(|| lower.split("cueripper ").nth(1))
                .and_then(|rest| rest.split([';', ' ', ']']).find(|s| !s.is_empty()))
        {
            out.version = Some(ver.trim_start_matches('v').to_owned());
        }
    }
    out
}

fn artist_album(line: &str) -> Option<(String, String)> {
    if line.contains("://")
        || line.chars().count() > 500
        || line.contains('|')
        || line.to_ascii_lowercase().contains("http")
    {
        return None;
    }
    let (left, right) = line.split_once(" / ")?;
    let left = left.trim();
    let right = right.trim().trim_matches('"').trim();
    if left.is_empty()
        || right.is_empty()
        || left.chars().count() > 200
        || right.chars().count() > 300
        || left.contains(':')
        || left.contains('/')
    {
        return None;
    }
    Some((left.to_owned(), right.trim_end_matches(" (CD)").to_owned()))
}

fn push_release(out: &mut ParseOutput, field: FieldKind, value: impl Into<String>, line: u32) {
    if let Some(value) = clean_text(&value.into()) {
        out.claims.push(Claim::text(
            FieldKey::Release(field),
            value,
            SourceClass::RipLog,
            "log",
            Location::Line { line },
        ));
    }
}

fn push_track(
    out: &mut ParseOutput,
    field: FieldKind,
    number: u16,
    file: Option<String>,
    value: String,
    location: Location,
) {
    let reference = TrackRef {
        disc: None,
        number: Some(number),
        file,
        segment: None,
    };
    if let Some(value) = clean_text(&value) {
        out.claims.push(Claim::text(
            FieldKey::Track {
                track: reference,
                field,
            },
            value,
            SourceClass::RipLog,
            "log",
            location,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eac_version_is_required_for_a_supported_claim() {
        let text = "Exact Audio Copy V1.6 from 23. October 2020\n\nArtist / Album\n\nTrack  1\n     Title: One\n";
        let input = ParserInput {
            name: "rip.log",
            extension: "log",
            text,
            role: crate::model::InputRole::Ordinary,
        };
        let detection = EacLogParser.detect(&input);
        assert_eq!(detection.version.as_deref(), Some("1.6"));
        let output = EacLogParser.parse(&input, &ParseContext::default());
        assert!(
            output
                .claims
                .iter()
                .any(|claim| matches!(claim.key, FieldKey::Release(FieldKind::ReleaseTitle)))
        );
    }

    #[test]
    fn extraction_date_is_not_a_year() {
        let text = "Exact Audio Copy V1.6 from 23. October 2020\nEAC extraction logfile from 19. December 2024, 14:05\nArtist / Album\nTrack  1\n Title: One\n";
        let output = parse_log(text, LogKind::Eac);
        assert!(
            !output
                .claims
                .iter()
                .any(|claim| matches!(claim.key, FieldKey::Release(FieldKind::ReleaseYear)))
        );
        assert!(
            output
                .diagnostics
                .iter()
                .any(|item| item.code == "RIP_DATE_IGNORED")
        );
    }
}
