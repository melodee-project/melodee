//! Directory inspection, generation, validation and bounded coverage scans.
//! These commands read local files only and never initiate ingestion.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use clap::Args;
use melodee_metadata::document::DocumentContext;
use melodee_metadata::{
    Claim, Confidence, Diagnostic, FieldKey, FieldKind, InputRole, Location, MetadataDocumentV2,
    Outcome, ParseContext, ParsedSource, Registry, Resolution, ResolutionInput, Severity,
    SourceClass, SourceInfo, TrackRef, parse_bytes, resolve,
};
use serde::Serialize;
use serde_json::{Value as JsonValue, json};

use super::io::{ReadFailure, display_name, read_limited, write_new, write_stderr, write_stdout};
use super::reporting::{outcome_label, sanitize};
use super::sidecar::read_sidecar_for_directory;
use crate::error::{CliError, Result};
use crate::output::Output;
use crate::{Cli, Outcome as CliOutcome};

const SCAN_MAX_ENTRIES: usize = 50_000;
const SCAN_MAX_CANDIDATES: usize = 5_000;
const SCAN_MAX_DECODED: usize = 64 * 1024 * 1024;
const SCAN_MAX_DEPTH: usize = 8;
const SIDECAR_EXTENSIONS: &[&str] = &[
    "cue", "json", "nfo", "m3u", "m3u8", "pls", "xspf", "log", "txt", "sfv", "accurip", "md5",
    "sha1", "sha256", "ffp", "lrc", "ffmeta", "toc",
];
const AUDIO_EXTENSIONS: &[&str] = &[
    "aac", "aif", "aifc", "aiff", "alac", "ape", "dff", "dsf", "flac", "m4a", "mka", "mp3", "oga",
    "ogg", "opus", "wav", "wma", "wv",
];

#[derive(Args, Debug, Clone)]
pub struct InspectArgs {
    /// Release directory to inspect. Referenced audio is never played.
    pub directory: PathBuf,
}

#[derive(Args, Debug, Clone)]
pub struct GenerateArgs {
    /// Release directory to analyze.
    pub directory: PathBuf,
    /// Write the document to a new safe file instead of stdout.
    #[arg(long, value_name = "FILE")]
    pub out: Option<PathBuf>,
}

#[derive(Args, Debug, Clone)]
pub struct ValidateArgs {
    /// Legacy unversioned or schemaVersion 2 metadata file.
    pub file: PathBuf,
}

#[derive(Args, Debug, Clone)]
pub struct ScanArgs {
    /// Directory tree to survey.
    pub directory: PathBuf,
    /// Visit subdirectories with the bounded traversal budget.
    #[arg(long)]
    pub recursive: bool,
    /// Include every unsupported location and reason in the report.
    #[arg(long)]
    pub report_unsupported: bool,
}

#[derive(Debug, Clone)]
struct SidecarFile {
    path: PathBuf,
    relative: String,
}

#[derive(Debug, Clone, Default)]
struct Inventory {
    sidecars: Vec<SidecarFile>,
    audio: Vec<String>,
    diagnostics: Vec<Diagnostic>,
    io_errors: usize,
    entries: usize,
    truncated: bool,
    excluded_reserved: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SourceSummary {
    path: String,
    outcome: Outcome,
    parser: Option<String>,
    application: Option<String>,
    version: Option<String>,
    warnings: usize,
    errors: usize,
    reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Inspection {
    report_version: u32,
    directory: String,
    sources: Vec<SourceSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    document: Option<MetadataDocumentV2>,
    readiness: melodee_metadata::Readiness,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    diagnostics: Vec<Diagnostic>,
    evidence_gaps: Vec<String>,
}

#[derive(Debug, Clone)]
struct Analysis {
    inspection: Inspection,
    resolution: Option<Resolution>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScanFile {
    path: String,
    outcome: Outcome,
    parser: Option<String>,
    version: Option<String>,
    reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScanReport {
    report_version: u32,
    directory: String,
    recursive: bool,
    files: usize,
    truncated: bool,
    io_errors: usize,
    outcomes: BTreeMap<String, usize>,
    parsers: BTreeMap<String, usize>,
    versions: BTreeMap<String, usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unsupported: Vec<ScanFile>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    diagnostics: Vec<Diagnostic>,
}

pub(crate) fn inspect(cli: &Cli, args: &InspectArgs) -> Result<CliOutcome> {
    reject_csv(cli, "inspection")?;
    let analysis = analyze_directory(&args.directory).map_err(root_error)?;
    if matches!(cli.output, Output::Json) {
        let mut text = serde_json::to_string_pretty(&analysis.inspection)
            .map_err(|error| CliError::io(error.to_string()))?;
        text.push('\n');
        write_stdout(text.as_bytes())?;
    } else {
        write_stdout(render_inspection(&analysis).as_bytes())?;
    }
    let limit = analysis
        .inspection
        .diagnostics
        .iter()
        .any(|item| item.code == "LIMIT_EXCEEDED");
    Ok(CliOutcome::Exit(if limit { 4 } else { 0 }))
}

pub(crate) fn generate(cli: &Cli, args: &GenerateArgs) -> Result<CliOutcome> {
    reject_csv(cli, "metadata generation")?;
    let analysis = analyze_directory(&args.directory).map_err(root_error)?;
    let Some(resolution) = &analysis.resolution else {
        write_stderr(
            b"No normalized metadata contribution is available; no document was emitted.\n",
        );
        return Ok(CliOutcome::Exit(4));
    };
    if !inspection_has_contribution(&analysis.inspection, resolution) {
        write_stderr(
            b"No normalized metadata contribution is available; no document was emitted.\n",
        );
        return Ok(CliOutcome::Exit(4));
    }
    let json = match resolution.document.to_json() {
        Ok(json) => json,
        Err(message) => {
            write_stderr(format!("No document emitted: {message}\n").as_bytes());
            return Ok(CliOutcome::Exit(4));
        }
    };
    for diagnostic in &analysis.inspection.diagnostics {
        if diagnostic.severity != Severity::Info {
            write_stderr(
                format!(
                    "Warning: {}: {}\n",
                    sanitize(&diagnostic.code, 60),
                    sanitize(&diagnostic.message, 400)
                )
                .as_bytes(),
            );
        }
    }
    if let Some(path) = &args.out {
        write_new(path, json.as_bytes(), Some(&args.directory))?;
    } else {
        write_stdout(json.as_bytes())?;
    }
    Ok(CliOutcome::Exit(0))
}

fn inspection_has_contribution(inspection: &Inspection, resolution: &Resolution) -> bool {
    inspection.document.is_some()
        && (resolution.document.release.title.is_some()
            || resolution.document.release.artist.is_some()
            || resolution.document.release.year.is_some()
            || !resolution.document.tracks.is_empty())
}

fn analyze_directory(root: &Path) -> std::result::Result<Analysis, String> {
    let inventory = inventory(
        root,
        false,
        melodee_metadata::MAX_SOURCE_DEPTH,
        2_000,
        false,
    )?;
    let mut sources = Vec::new();
    let mut parsed_sources: Vec<ParsedSource> = Vec::new();
    let mut claims = Vec::new();
    let mut source_infos = Vec::new();
    let mut diagnostics = inventory.diagnostics.clone();
    let mut vinyl_positions: BTreeMap<String, u16> = BTreeMap::new();
    let mut parsed_vinyl: Vec<(&str, char, u16)> = Vec::new();
    for path in &inventory.audio {
        let name = path.rsplit('/').next().unwrap_or(path.as_str());
        let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        if let Some((side, num, _)) = parse_vinyl_stem(stem) {
            parsed_vinyl.push((path.as_str(), side, num));
        }
    }
    if !parsed_vinyl.is_empty() {
        let mut unique_keys: BTreeSet<(char, u16)> = BTreeSet::new();
        let all_unique = parsed_vinyl
            .iter()
            .all(|(_, side, num)| unique_keys.insert((*side, *num)));
        if all_unique {
            let mut ordered = parsed_vinyl;
            ordered.sort_by_key(|(_, side, num)| (*side, *num));
            for (idx, (path, _, _)) in ordered.into_iter().enumerate() {
                if let Ok(seq) = u16::try_from(idx + 1) {
                    vinyl_positions.insert(path.to_owned(), seq);
                }
            }
        }
    }
    for path in &inventory.audio {
        let (filename_claims, info) = filename_evidence(path, vinyl_positions.get(path).copied());
        claims.extend(filename_claims);
        source_infos.push(info);
    }
    if let Some((directory_claims, info)) = directory_evidence(root) {
        claims.extend(directory_claims);
        source_infos.push(info);
    }
    for file in &inventory.sidecars {
        if file.relative.eq_ignore_ascii_case("melodee-metadata.json") {
            // Reserved correction file is parsed with operator context.
        } else if file
            .relative
            .to_ascii_lowercase()
            .ends_with("/melodee-metadata.json")
        {
            diagnostics.push(Diagnostic::new(
                "RESERVED_FILENAME_NOT_ROOT",
                Severity::Warning,
                format!(
                    "{} uses the reserved name outside the release root and was not treated as corrections",
                    file.relative
                ),
            ));
            continue;
        }
        match read_sidecar_for_directory(&file.path, &file.relative) {
            Ok(parsed) => {
                sources.push(SourceSummary {
                    path: file.relative.clone(),
                    outcome: parsed.outcome,
                    parser: parsed.parser_id.clone(),
                    application: parsed.application.clone(),
                    version: parsed.version.clone(),
                    warnings: parsed.warning_count(),
                    errors: parsed.error_count(),
                    reasons: parsed
                        .reason_codes()
                        .into_iter()
                        .map(ToOwned::to_owned)
                        .collect(),
                });
                claims.extend(parsed.claims.clone());
                source_infos.push(SourceInfo {
                    id: file.relative.clone(),
                    path: file.relative.clone(),
                    parser: parsed
                        .parser_id
                        .clone()
                        .unwrap_or_else(|| "unknown".to_owned()),
                    application: parsed.application.clone(),
                    version: parsed.version.clone(),
                });
                parsed_sources.push(parsed);
            }
            Err(ReadFailure::Io(message)) => {
                sources.push(SourceSummary {
                    path: file.relative.clone(),
                    outcome: Outcome::IoError,
                    parser: None,
                    application: None,
                    version: None,
                    warnings: 0,
                    errors: 1,
                    reasons: vec!["IO_ERROR".to_owned()],
                });
                diagnostics.push(
                    Diagnostic::new("SIDECAR_READ_FAILED", Severity::Error, message)
                        .for_field(file.relative.clone()),
                );
            }
            Err(ReadFailure::Limit { actual }) => {
                sources.push(SourceSummary {
                    path: file.relative.clone(),
                    outcome: Outcome::LimitExceeded,
                    parser: None,
                    application: None,
                    version: None,
                    warnings: 0,
                    errors: 1,
                    reasons: vec!["LIMIT_EXCEEDED".to_owned()],
                });
                diagnostics.push(Diagnostic::new(
                    "LIMIT_EXCEEDED",
                    Severity::Error,
                    format!(
                        "{} is {actual} bytes; the sidecar limit is {}",
                        file.relative,
                        melodee_metadata::MAX_SIDECAR_BYTES
                    ),
                ));
            }
        }
    }
    let resolution = if claims.is_empty() {
        None
    } else {
        let resolved = resolve(ResolutionInput {
            claims,
            sources: source_infos,
            audio_files: inventory.audio.clone(),
        });
        diagnostics.extend(resolved.diagnostics.clone());
        Some(resolved)
    };
    let document = resolution
        .as_ref()
        .map(|resolution| resolution.document.clone());
    let readiness = document.as_ref().map_or_else(
        || melodee_metadata::Readiness {
            ready: false,
            missing_fields: vec![
                "release.artist".to_owned(),
                "release.title".to_owned(),
                "release.year".to_owned(),
                "tracks".to_owned(),
            ],
            unresolved_conflicts: 0,
        },
        MetadataDocumentV2::readiness,
    );
    let mut evidence_gaps = vec![
        "Embedded audio tags were not probed by this local command; results may be less complete than server ingestion with media tools.".to_owned(),
        "Release ancestor-name evidence is not inferred by this local command.".to_owned(),
    ];
    if inventory.io_errors > 0 {
        evidence_gaps.push(format!(
            "{} file or directory entry could not be read; the analysis is incomplete.",
            inventory.io_errors
        ));
    }
    if inventory.truncated {
        evidence_gaps.push(
            "The release file bound was reached; remaining inputs were not inspected.".to_owned(),
        );
    }
    if !inventory.excluded_reserved.is_empty() {
        evidence_gaps.push(format!(
            "{} reserved-name file(s) outside the operator root context were excluded.",
            inventory.excluded_reserved.len()
        ));
    }
    bound_diagnostics(&mut diagnostics);
    let inspection = Inspection {
        report_version: 1,
        directory: root.file_name().map_or_else(
            || "directory".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        ),
        sources,
        document,
        readiness,
        diagnostics,
        evidence_gaps,
    };
    Ok(Analysis {
        inspection,
        resolution,
    })
}

fn parse_vinyl_stem(stem: &str) -> Option<(char, u16, &str)> {
    let mut chars = stem.chars();
    let side = chars.next()?;
    if !side.is_ascii_alphabetic() {
        return None;
    }
    let side_upper = side.to_ascii_uppercase();
    if !('A'..='L').contains(&side_upper) {
        return None;
    }
    let after_side = &stem[side.len_utf8()..];
    let digits_len = after_side.bytes().take_while(u8::is_ascii_digit).count();
    if digits_len == 0 || digits_len > 2 {
        return None;
    }
    let num: u16 = after_side[..digits_len].parse().ok()?;
    if !(1..=30).contains(&num) {
        return None;
    }
    let after_num = &after_side[digits_len..];
    if !after_num
        .chars()
        .next()
        .is_some_and(|first| matches!(first, ' ' | '.' | '-' | '_'))
    {
        return None;
    }
    let title = after_num.trim_start_matches([' ', '-', '.', '_']).trim();
    Some((side_upper, num, title))
}

fn filename_evidence(relative: &str, vinyl_number: Option<u16>) -> (Vec<Claim>, SourceInfo) {
    let mut claims = Vec::new();
    let name = relative.rsplit('/').next().unwrap_or(relative);
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let (number, title) = if let Some(vinyl_num) = vinyl_number
        && let Some((_, _, vinyl_title)) = parse_vinyl_stem(stem)
    {
        (Some(vinyl_num), vinyl_title)
    } else {
        let digits = name.chars().take_while(char::is_ascii_digit).count();
        let number = if digits > 0 {
            name[..digits]
                .parse::<u16>()
                .ok()
                .filter(|value| (1..=5_000).contains(value))
        } else {
            None
        };
        let title = stem[digits..]
            .trim_start()
            .trim_start_matches(['.', '-', ' '])
            .trim();
        (number, title)
    };
    if let Some(number) = number {
        let reference = TrackRef {
            disc: None,
            number: Some(number),
            file: Some(relative.to_owned()),
            segment: None,
        };
        claims.push(
            Claim::numeric(
                FieldKey::Track {
                    track: reference.clone(),
                    field: FieldKind::TrackNumber,
                },
                u32::from(number),
                SourceClass::Filename,
                relative,
                Location::File,
            )
            .with_confidence(Confidence::Low),
        );
        if title.chars().count() > 1 {
            claims.push(
                Claim::text(
                    FieldKey::Track {
                        track: reference,
                        field: FieldKind::TrackTitle,
                    },
                    title,
                    SourceClass::Filename,
                    relative,
                    Location::File,
                )
                .with_confidence(Confidence::Low),
            );
        }
    }
    (
        claims,
        SourceInfo {
            id: relative.to_owned(),
            path: relative.to_owned(),
            parser: "filename".to_owned(),
            application: None,
            version: None,
        },
    )
}

fn directory_evidence(root: &Path) -> Option<(Vec<Claim>, SourceInfo)> {
    let name = root.file_name()?.to_str()?.trim();
    if name.is_empty() {
        return None;
    }
    let mut claims = Vec::new();
    let mut title = name.to_owned();
    let mut year = None;
    if let Some(start) = title.find('[')
        && let Some(end) = title[start..].find(']')
    {
        let inner = &title[start + 1..start + end];
        if inner.len() == 4 && inner.bytes().all(|byte| byte.is_ascii_digit()) {
            year = inner.parse::<u16>().ok();
            title.replace_range(start..=start + end, "");
        }
    }
    let title = title.trim().trim_matches('-').trim();
    if !title.is_empty() {
        claims.push(
            Claim::text(
                FieldKey::Release(FieldKind::ReleaseTitle),
                title,
                SourceClass::Directory,
                ".",
                Location::File,
            )
            .with_confidence(Confidence::Low),
        );
    }
    if let Some(year) = year {
        claims.push(
            Claim::year(
                FieldKey::Release(FieldKind::ReleaseYear),
                year,
                SourceClass::Directory,
                ".",
                Location::File,
            )
            .with_confidence(Confidence::Low),
        );
    }
    if claims.is_empty() {
        return None;
    }
    Some((
        claims,
        SourceInfo {
            id: ".".to_owned(),
            path: ".".to_owned(),
            parser: "directory".to_owned(),
            application: None,
            version: None,
        },
    ))
}

pub(crate) fn validate(cli: &Cli, args: &ValidateArgs) -> Result<CliOutcome> {
    reject_csv(cli, "validation")?;
    let name = display_name(&args.file);
    let input = match read_limited(&args.file, melodee_metadata::MAX_DOCUMENT_BYTES) {
        Ok(input) => input,
        Err(ReadFailure::Limit { actual }) => {
            return emit_validation(
                cli,
                json!({
                    "validationReportVersion": 1,
                    "file": name,
                    "valid": false,
                    "schemaValid": false,
                    "releaseReady": false,
                    "outcome": "LIMIT_EXCEEDED",
                    "errors": [{"path":"", "code":"LIMIT_EXCEEDED", "message": format!("file is {actual} bytes; the document limit is {}", melodee_metadata::MAX_DOCUMENT_BYTES)}]
                }),
                4,
            );
        }
        Err(ReadFailure::Io(message)) => {
            return emit_validation(
                cli,
                json!({
                    "validationReportVersion": 1,
                    "file": name,
                    "valid": false,
                    "schemaValid": false,
                    "releaseReady": false,
                    "outcome": "IO_ERROR",
                    "errors": [{"path":"", "code":"IO_ERROR", "message": message}]
                }),
                5,
            );
        }
    };
    let Ok(text) = std::str::from_utf8(&input.bytes) else {
        return emit_validation(
            cli,
            json!({
                "validationReportVersion": 1,
                "file": name,
                "valid": false,
                "schemaValid": false,
                "releaseReady": false,
                "outcome": "DECODE_FAILED",
                "errors": [{"path":"", "code":"DECODE_FAILED", "message":"validation currently requires UTF-8 encoded JSON"}]
            }),
            4,
        );
    };
    let version = serde_json::from_str::<JsonValue>(text)
        .ok()
        .and_then(|value| value.get("schemaVersion").cloned());
    if let Some(version) = version {
        if version.as_u64() != Some(2) {
            return emit_validation(
                cli,
                json!({
                    "validationReportVersion": 1,
                    "file": name,
                    "mode": "v2",
                    "valid": false,
                    "schemaValid": false,
                    "releaseReady": false,
                    "outcome": "UNSUPPORTED_VERSION",
                    "errors": [{"path":"schemaVersion", "code":"UNSUPPORTED_SCHEMA_VERSION", "message": format!("explicit schemaVersion {version} is not supported; no legacy interpretation was attempted")}]
                }),
                4,
            );
        }
        return match MetadataDocumentV2::from_json(text, DocumentContext::ValidationOnly) {
            Ok(document) => {
                let readiness = document.readiness();
                let report = json!({
                    "validationReportVersion": 1,
                    "file": name,
                    "mode": "v2",
                    "valid": true,
                    "schemaValid": true,
                    "releaseReady": readiness.ready,
                    "readiness": readiness,
                    "outcome": "SUCCESS"
                });
                emit_validation(cli, report, 0)
            }
            Err(message) => emit_validation(
                cli,
                json!({
                    "validationReportVersion": 1,
                    "file": name,
                    "mode": "v2",
                    "valid": false,
                    "schemaValid": false,
                    "releaseReady": false,
                    "outcome": "MALFORMED",
                    "errors": message.split("; ").map(|part| json!({"path":"", "code":"SCHEMA", "message": part})).collect::<Vec<_>>()
                }),
                4,
            ),
        };
    }
    // Legacy validation never grants override authority. The JSON parser's
    // ordinary role accepts existing legacy aliases and rejects a v2 document.
    let registry = Registry::production();
    let parsed = parse_bytes(
        &registry,
        &name,
        &input.bytes,
        InputRole::Ordinary,
        &ParseContext::default(),
        None,
    );
    match parsed {
        Ok(parsed) => {
            let errors: Vec<_> = parsed
                .diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.severity == Severity::Error)
                .collect();
            if !errors.is_empty() || parsed.parser_id.as_deref() != Some("json") {
                let report = json!({
                    "validationReportVersion": 1,
                    "file": name,
                    "mode": "legacy",
                    "valid": false,
                    "schemaValid": false,
                    "releaseReady": false,
                    "outcome": "MALFORMED",
                    "errors": errors.iter().map(|diagnostic| json!({
                        "path": "",
                        "code": diagnostic.code,
                        "message": diagnostic.message
                    })).collect::<Vec<_>>()
                });
                return emit_validation(cli, report, 4);
            }
            let resolved = resolve(ResolutionInput {
                claims: parsed.claims.clone(),
                sources: vec![SourceInfo {
                    id: name.clone(),
                    path: name.clone(),
                    parser: "json".to_owned(),
                    application: parsed.application.clone(),
                    version: None,
                }],
                audio_files: Vec::new(),
            });
            let readiness = resolved.document.readiness();
            let report = json!({
                "validationReportVersion": 1,
                "file": name,
                "mode": "legacy",
                "valid": true,
                "schemaValid": true,
                "releaseReady": readiness.ready,
                "readiness": readiness,
                "outcome": "SUCCESS",
                "warnings": parsed.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Warning).map(|diagnostic| json!({"code":diagnostic.code,"message":diagnostic.message})).collect::<Vec<_>>()
            });
            emit_validation(cli, report, 0)
        }
        Err(_) => emit_validation(
            cli,
            json!({
                "validationReportVersion": 1,
                "file": name,
                "mode": "legacy",
                "valid": false,
                "schemaValid": false,
                "releaseReady": false,
                "outcome": "MALFORMED",
                "errors": [{"path":"", "code":"JSON_INVALID", "message":"legacy metadata is not valid JSON with unique keys"}]
            }),
            4,
        ),
    }
}

fn emit_validation(cli: &Cli, value: JsonValue, exit: u8) -> Result<CliOutcome> {
    if matches!(cli.output, Output::Json) {
        let mut text = serde_json::to_string_pretty(&value)
            .map_err(|error| CliError::io(error.to_string()))?;
        text.push('\n');
        write_stdout(text.as_bytes())?;
    } else {
        let mut text = String::new();
        text.push_str(&format!(
            "{:<20} {}\n",
            if exit == 0 { "VALID" } else { "INVALID" },
            sanitize(value["file"].as_str().unwrap_or("unknown"), 120)
        ));
        text.push_str(&format!(
            "Mode                 {}\n",
            sanitize(value["mode"].as_str().unwrap_or("unknown"), 30)
        ));
        text.push_str(&format!(
            "Schema valid         {}\n",
            value["schemaValid"].as_bool().unwrap_or(false)
        ));
        text.push_str(&format!(
            "Release ready        {}\n",
            value["releaseReady"].as_bool().unwrap_or(false)
        ));
        if let Some(readiness) = value.get("readiness") {
            if let Some(missing) = readiness["missingFields"].as_array() {
                for field in missing {
                    text.push_str(&format!(
                        "Missing              {}\n",
                        sanitize(field.as_str().unwrap_or("unknown"), 120)
                    ));
                }
            }
            if let Some(conflicts) = readiness["unresolvedConflicts"].as_u64()
                && conflicts > 0
            {
                text.push_str(&format!("Unresolved conflicts {conflicts}\n"));
            }
        }
        if let Some(errors) = value["errors"].as_array() {
            for error in errors {
                text.push_str(&format!(
                    "Error                {} {}\n",
                    sanitize(error["code"].as_str().unwrap_or("invalid"), 60),
                    sanitize(error["message"].as_str().unwrap_or(""), 240)
                ));
            }
        }
        write_stdout(text.as_bytes())?;
    }
    Ok(CliOutcome::Exit(exit))
}

pub(crate) fn scan(cli: &Cli, args: &ScanArgs) -> Result<CliOutcome> {
    reject_csv(cli, "scan")?;
    let inventory = inventory(
        &args.directory,
        args.recursive,
        SCAN_MAX_DEPTH,
        SCAN_MAX_CANDIDATES,
        true,
    )
    .map_err(root_error)?;
    let mut outcomes: BTreeMap<String, usize> = BTreeMap::new();
    let mut parsers: BTreeMap<String, usize> = BTreeMap::new();
    let mut versions: BTreeMap<String, usize> = BTreeMap::new();
    let mut unsupported = Vec::new();
    let mut diagnostics = inventory.diagnostics.clone();
    let mut decoded_total = 0_usize;
    let mut io_errors = inventory.io_errors;
    let mut files = 0_usize;
    for file in &inventory.sidecars {
        if decoded_total >= SCAN_MAX_DECODED {
            diagnostics.push(Diagnostic::new(
                "LIMIT_EXCEEDED",
                Severity::Error,
                "recursive scan reached its aggregate decoded-byte budget; remaining files were not parsed",
            ));
            break;
        }
        let input = match read_limited(&file.path, melodee_metadata::MAX_SIDECAR_BYTES) {
            Ok(input) => input,
            Err(ReadFailure::Limit { .. }) => {
                let entry = ScanFile {
                    path: file.relative.clone(),
                    outcome: Outcome::LimitExceeded,
                    parser: None,
                    version: None,
                    reasons: vec!["LIMIT_EXCEEDED".to_owned()],
                };
                files += 1;
                *outcomes.entry("LIMIT_EXCEEDED".to_owned()).or_default() += 1;
                if args.report_unsupported {
                    unsupported.push(entry);
                }
                continue;
            }
            Err(ReadFailure::Io(message)) => {
                io_errors += 1;
                diagnostics.push(
                    Diagnostic::new("SCAN_READ_FAILED", Severity::Error, message)
                        .for_field(file.relative.clone()),
                );
                continue;
            }
        };
        decoded_total = decoded_total.saturating_add(input.bytes.len());
        let role = if file.relative.eq_ignore_ascii_case("melodee-metadata.json") {
            InputRole::Operator
        } else {
            InputRole::Ordinary
        };
        let parsed = match parse_bytes(
            &Registry::production(),
            &file.relative,
            &input.bytes,
            role,
            &ParseContext::default(),
            None,
        ) {
            Ok(parsed) => parsed,
            Err(_) => continue,
        };
        files += 1;
        let outcome = parsed.outcome.label().to_owned();
        *outcomes.entry(outcome.clone()).or_default() += 1;
        *parsers
            .entry(
                parsed
                    .parser_id
                    .clone()
                    .unwrap_or_else(|| "none".to_owned()),
            )
            .or_default() += 1;
        *versions
            .entry(
                parsed
                    .version
                    .clone()
                    .unwrap_or_else(|| "unknown".to_owned()),
            )
            .or_default() += 1;
        let failing = !matches!(parsed.outcome, Outcome::Success | Outcome::Partial);
        if args.report_unsupported && failing {
            unsupported.push(ScanFile {
                path: file.relative.clone(),
                outcome: parsed.outcome,
                parser: parsed.parser_id.clone(),
                version: parsed.version.clone(),
                reasons: parsed
                    .reason_codes()
                    .into_iter()
                    .map(ToOwned::to_owned)
                    .collect(),
            });
        }
    }
    bound_diagnostics(&mut diagnostics);
    let report = ScanReport {
        report_version: 1,
        directory: args.directory.file_name().map_or_else(
            || "directory".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        ),
        recursive: args.recursive,
        files,
        truncated: inventory.truncated,
        io_errors,
        outcomes,
        parsers,
        versions,
        unsupported,
        diagnostics,
    };
    let exit =
        if io_errors > 0 {
            5
        } else if report.outcomes.iter().any(|(outcome, count)| {
            *count > 0 && !matches!(outcome.as_str(), "SUCCESS" | "PARTIAL")
        }) || report.truncated
        {
            4
        } else {
            0
        };
    if matches!(cli.output, Output::Json) {
        let mut text = serde_json::to_string_pretty(&report)
            .map_err(|error| CliError::io(error.to_string()))?;
        text.push('\n');
        write_stdout(text.as_bytes())?;
    } else {
        write_stdout(render_scan(&report).as_bytes())?;
    }
    Ok(CliOutcome::Exit(exit))
}

fn bound_diagnostics(diagnostics: &mut Vec<Diagnostic>) {
    if diagnostics.len() <= melodee_metadata::MAX_DIAGNOSTIC_DETAILS {
        return;
    }
    let omitted = diagnostics.len() - melodee_metadata::MAX_DIAGNOSTIC_DETAILS;
    diagnostics.truncate(melodee_metadata::MAX_DIAGNOSTIC_DETAILS);
    diagnostics.push(Diagnostic::new(
        "DIAGNOSTIC_DETAIL_OMITTED",
        Severity::Info,
        format!("{omitted} additional diagnostic details were omitted"),
    ));
}

fn render_scan(report: &ScanReport) -> String {
    let mut out = format!(
        "Scan {}   {} files   recursive: {}{}\n",
        report.directory,
        report.files,
        if report.recursive { "yes" } else { "no" },
        if report.truncated {
            "   TRUNCATED AT LIMIT"
        } else {
            ""
        }
    );
    for (outcome, count) in &report.outcomes {
        out.push_str(&format!("{outcome:<20} {count}\n"));
    }
    for (parser, count) in &report.parsers {
        out.push_str(&format!("parser {parser:<18} {count}\n"));
    }
    for (version, count) in &report.versions {
        out.push_str(&format!("version {version:<17} {count}\n"));
    }
    if !report.unsupported.is_empty() {
        out.push_str("\nUnsupported / failing files\n");
        for file in &report.unsupported {
            out.push_str(&format!(
                "{}   {}   {}\n",
                sanitize(&file.path, 160),
                outcome_label(file.outcome),
                sanitize(&file.reasons.join(", "), 160)
            ));
        }
    }
    if report.io_errors > 0 {
        out.push_str(&format!(
            "\n{} entry or file read failure(s)\n",
            report.io_errors
        ));
    }
    out
}

fn render_inspection(analysis: &Analysis) -> String {
    let inspection = &analysis.inspection;
    let mut out = format!(
        "INSPECT {}   {} source(s)\n",
        sanitize(&inspection.directory, 100),
        inspection.sources.len()
    );
    if inspection.sources.is_empty() {
        out.push_str("No sidecar sources were found.\n");
    }
    for source in &inspection.sources {
        out.push_str(&format!(
            "{:<20} {:<16} {:<16} {}\n",
            outcome_label(source.outcome),
            sanitize(source.parser.as_deref().unwrap_or("no parser"), 16),
            sanitize(source.version.as_deref().unwrap_or("unknown"), 16),
            sanitize(&source.path, 160)
        ));
        for reason in &source.reasons {
            out.push_str(&format!("    {}\n", sanitize(reason, 120)));
        }
    }
    if let Some(document) = &inspection.document {
        if !document.release.title.is_none()
            || document.release.artist.is_some()
            || document.release.year.is_some()
        {
            out.push('\n');
            if let Some(artist) = &document.release.artist {
                out.push_str(&format!("Release artist  {}\n", sanitize(artist, 120)));
            }
            if let Some(title) = &document.release.title {
                out.push_str(&format!("Release title   {}\n", sanitize(title, 120)));
            }
            if let Some(year) = document.release.year {
                out.push_str(&format!("Release year    {year}\n"));
            }
        }
        for track in &document.tracks {
            out.push_str(&format!(
                "Track {:<3} {}-{:<3} {}\n",
                track
                    .number
                    .map_or_else(|| "?".to_owned(), |value| value.to_string()),
                track
                    .disc
                    .map_or_else(|| "?".to_owned(), |value| value.to_string()),
                track
                    .number
                    .map_or_else(|| "?".to_owned(), |value| value.to_string()),
                sanitize(track.title.as_deref().unwrap_or("(missing title)"), 120)
            ));
        }
        if !document.conflicts.is_empty() {
            out.push_str("\nConflicts\n");
            for conflict in &document.conflicts {
                out.push_str(&format!(
                    "{} {}: {}\n",
                    sanitize(&conflict.field, 40),
                    sanitize(&conflict.target, 80),
                    conflict.resolution
                ));
            }
        }
    }
    out.push_str("\nReadiness\n");
    if inspection.readiness.ready {
        out.push_str("Ready for the next validation stage.\n");
    } else {
        for field in &inspection.readiness.missing_fields {
            out.push_str(&format!("Missing {}\n", sanitize(field, 100)));
        }
        if inspection.readiness.unresolved_conflicts > 0 {
            out.push_str(&format!(
                "Unresolved conflicts: {}\n",
                inspection.readiness.unresolved_conflicts
            ));
        }
    }
    if !inspection.evidence_gaps.is_empty() {
        out.push_str("\nEvidence gaps\n");
        for gap in &inspection.evidence_gaps {
            out.push_str(&format!("- {}\n", sanitize(gap, 240)));
        }
    }
    out
}

fn reject_csv(cli: &Cli, operation: &str) -> Result<()> {
    if matches!(cli.output, Output::Csv) {
        return Err(CliError::usage(format!(
            "CSV is not supported for {operation}; use the default table or -o json"
        )));
    }
    Ok(())
}

fn root_error(message: String) -> CliError {
    CliError::io(message)
}

fn inventory(
    root: &Path,
    recursive: bool,
    max_depth: usize,
    max_files: usize,
    scan_mode: bool,
) -> std::result::Result<Inventory, String> {
    let metadata = fs::symlink_metadata(root)
        .map_err(|error| format!("cannot inspect {}: {error}", display_name(root)))?;
    if metadata.file_type().is_symlink() {
        return Err(format!(
            "{} is a symbolic link; link traversal is not accepted",
            display_name(root)
        ));
    }
    if !metadata.is_dir() {
        return Err(format!("{} is not a directory", display_name(root)));
    }
    let mut inventory = Inventory::default();
    let mut stack = vec![(root.to_path_buf(), String::new(), 0_usize)];
    while let Some((directory, relative, depth)) = stack.pop() {
        let mut entries = match fs::read_dir(&directory) {
            Ok(entries) => entries
                .filter_map(std::result::Result::ok)
                .collect::<Vec<_>>(),
            Err(error) => {
                inventory.io_errors += 1;
                inventory.diagnostics.push(Diagnostic::new(
                    "DIRECTORY_UNREADABLE",
                    Severity::Error,
                    format!("{}: {}", sanitize(&relative, 120), error.kind()),
                ));
                continue;
            }
        };
        entries.sort_by_key(|entry| entry.file_name());
        let mut child_directories = Vec::new();
        for entry in entries {
            inventory.entries += 1;
            if inventory.entries > SCAN_MAX_ENTRIES {
                inventory.truncated = true;
                if !scan_mode {
                    inventory.diagnostics.push(Diagnostic::new(
                        "LIMIT_EXCEEDED",
                        Severity::Error,
                        "directory entry budget was reached",
                    ));
                }
                break;
            }
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                inventory.io_errors += 1;
                inventory.diagnostics.push(Diagnostic::new(
                    "NON_UTF8_NAME",
                    Severity::Warning,
                    "an entry with a non-UTF-8 name was skipped for safety",
                ));
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let child_relative = if relative.is_empty() {
                name.to_owned()
            } else {
                format!("{relative}/{name}")
            };
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                inventory.io_errors += 1;
                continue;
            };
            if kind.is_symlink() {
                inventory.diagnostics.push(Diagnostic::new(
                    "SYMLINK_SKIPPED",
                    Severity::Info,
                    format!(
                        "{} was skipped; symbolic links are not followed",
                        sanitize(&child_relative, 120)
                    ),
                ));
                continue;
            }
            if kind.is_dir() {
                if recursive && depth < max_depth && !name.starts_with('.') {
                    child_directories.push((path, child_relative, depth + 1));
                }
                continue;
            }
            if !kind.is_file() {
                inventory.diagnostics.push(Diagnostic::new(
                    "NONREGULAR_SKIPPED",
                    Severity::Info,
                    format!(
                        "{} is not a regular file and was skipped",
                        sanitize(&child_relative, 120)
                    ),
                ));
                continue;
            }
            let extension = name
                .rsplit_once('.')
                .map(|(_, extension)| extension.to_ascii_lowercase())
                .unwrap_or_default();
            if AUDIO_EXTENSIONS.contains(&extension.as_str()) {
                if inventory.audio.len() < melodee_metadata::MAX_SOURCE_FILES {
                    inventory.audio.push(child_relative);
                } else {
                    inventory.truncated = true;
                }
            } else if SIDECAR_EXTENSIONS.contains(&extension.as_str())
                || name.eq_ignore_ascii_case("melodee-metadata.json")
            {
                if inventory.sidecars.len() >= max_files {
                    inventory.truncated = true;
                    if !scan_mode {
                        inventory.diagnostics.push(Diagnostic::new(
                            "LIMIT_EXCEEDED",
                            Severity::Error,
                            format!("sidecar candidate budget of {max_files} was reached"),
                        ));
                    }
                    continue;
                }
                if name.eq_ignore_ascii_case("melodee-metadata.json")
                    && !child_relative.eq_ignore_ascii_case("melodee-metadata.json")
                {
                    inventory.excluded_reserved.push(child_relative.clone());
                    continue;
                }
                inventory.sidecars.push(SidecarFile {
                    path,
                    relative: child_relative,
                });
            }
        }
        for child in child_directories.into_iter().rev() {
            stack.push(child);
        }
    }
    if !scan_mode
        && inventory.sidecars.len() + inventory.audio.len() > melodee_metadata::MAX_SOURCE_FILES
    {
        inventory.truncated = true;
        inventory.diagnostics.push(Diagnostic::new(
            "LIMIT_EXCEEDED",
            Severity::Error,
            "release exceeds the bounded source file count",
        ));
    }
    inventory
        .sidecars
        .sort_by(|left, right| left.relative.cmp(&right.relative));
    inventory.audio.sort();
    Ok(inventory)
}
