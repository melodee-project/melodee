//! Single-file diagnostics and parser inventory commands.

use std::path::Path;
use std::time::Instant;

use melodee_metadata::report::DiagnosticReport;
use melodee_metadata::{
    InputRole, Outcome, ParsedSource, Registry, Resolution, ResolutionInput, SourceInfo,
    parse_bytes, resolve,
};
use serde_json::{Value, json};

use super::io::{ReadFailure, display_name, read_limited, write_new, write_stderr, write_stdout};
use super::reporting::{render_parser_list, render_parser_show, render_report, sanitize};
use super::{ParseSidecarArgs, ParsersCommand};
use crate::error::{CliError, Result};
use crate::output::Output;
use crate::{Cli, Outcome as CliOutcome};

pub(super) fn run(cli: &Cli, args: ParseSidecarArgs) -> Result<CliOutcome> {
    let started = Instant::now();
    if matches!(cli.output, Output::Csv) {
        return Err(CliError::usage(
            "CSV is not supported for sidecar diagnostics; use the default table or -o json",
        ));
    }
    if args.show_metadata && matches!(cli.output, Output::Csv) {
        return Err(CliError::usage(
            "--show-metadata emits JSON and cannot be combined with CSV",
        ));
    }
    let registry = Registry::production();
    if let Some(id) = args.parser.as_deref()
        && registry.find(id).is_none()
    {
        let available = registry.ids().join(", ");
        return Err(CliError::usage(format!(
            "unknown parser {id:?}; registered parsers: {available}"
        )));
    }
    let name = display_name(&args.file);
    let input = match read_limited(&args.file, melodee_metadata::MAX_SIDECAR_BYTES) {
        Ok(input) => input,
        Err(ReadFailure::Limit { actual }) => {
            let report = DiagnosticReport::failure(
                &name,
                actual,
                Outcome::LimitExceeded,
                "LIMIT_EXCEEDED",
                "input exceeds the shared sidecar byte limit and was not read further",
                "Reduce or split the input within the documented limits before retrying.",
            );
            return finish(cli, &args, report, None, started.elapsed());
        }
        Err(ReadFailure::Io(message)) => {
            let report = DiagnosticReport::failure(
                &name,
                0,
                Outcome::IoError,
                "IO_ERROR",
                &message,
                "Check that the path exists and is a regular file, then retry.",
            );
            return finish(cli, &args, report, None, started.elapsed());
        }
    };
    let role = if input.name.eq_ignore_ascii_case("melodee-metadata.json") {
        InputRole::Operator
    } else {
        InputRole::Ordinary
    };
    let parsed = match parse_bytes(
        &registry,
        &input.name,
        &input.bytes,
        role,
        &melodee_metadata::ParseContext::default(),
        args.parser.as_deref(),
    ) {
        Ok(parsed) => parsed,
        Err(melodee_metadata::EngineError::UnknownParser(id)) => {
            return Err(CliError::usage(format!("unknown parser {id:?}")));
        }
        Err(melodee_metadata::EngineError::LimitExceeded { actual, .. }) => {
            let report = DiagnosticReport::failure(
                &name,
                actual,
                Outcome::LimitExceeded,
                "LIMIT_EXCEEDED",
                "input exceeds the shared sidecar byte limit",
                "Reduce or split the input within the documented limits before retrying.",
            );
            return finish(cli, &args, report, None, started.elapsed());
        }
    };
    let resolution = if parsed.claims.is_empty() {
        None
    } else {
        Some(resolve(ResolutionInput {
            claims: parsed.claims.clone(),
            sources: source_info(&parsed),
            audio_files: Vec::new(),
        }))
    };
    let mut report =
        DiagnosticReport::from_execution(&parsed, resolution.as_ref(), args.explain, args.verbose);
    adjust_resolution_outcome(&mut report, resolution.as_ref());
    finish(cli, &args, report, resolution.as_ref(), started.elapsed())
}

fn source_info(parsed: &ParsedSource) -> Vec<SourceInfo> {
    vec![SourceInfo {
        id: parsed.name.clone(),
        path: parsed.name.clone(),
        parser: parsed
            .parser_id
            .clone()
            .unwrap_or_else(|| "unknown".to_owned()),
        application: parsed.application.clone(),
        version: parsed.version.clone(),
    }]
}

fn adjust_resolution_outcome(report: &mut DiagnosticReport, resolution: Option<&Resolution>) {
    let resolution_error = resolution.is_some_and(|resolution| {
        resolution
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == melodee_metadata::Severity::Error)
    });
    if report.outcome == Outcome::Success
        && (report.counts.unresolved_conflicts > 0 || resolution_error)
    {
        report.outcome = Outcome::Partial;
        report.summary =
            "Usable data was recovered, but resolution found a problem that needs review."
                .to_owned();
    }
}

fn finish(
    cli: &Cli,
    args: &ParseSidecarArgs,
    report: DiagnosticReport,
    resolution: Option<&Resolution>,
    elapsed: std::time::Duration,
) -> Result<CliOutcome> {
    let exit = report.outcome.exit_code(args.strict);
    if args.show_metadata {
        let Some(document) = resolution.map(|resolution| &resolution.document) else {
            write_stderr(
                format!(
                    "No normalized metadata contribution is available ({}{}).\n",
                    super::reporting::outcome_label(report.outcome),
                    report
                        .reason_codes
                        .first()
                        .map_or_else(String::new, |code| format!(", {code}"))
                )
                .as_bytes(),
            );
            return Ok(CliOutcome::Exit(if exit == 0 { 4 } else { exit }));
        };
        if !report.metadata_available {
            write_stderr(
                "No normalized metadata contribution is available; this input supplies inventory or verification evidence only.\n"
                    .as_bytes(),
            );
            return Ok(CliOutcome::Exit(if exit == 0 { 4 } else { exit }));
        }
        for diagnostic in &report.diagnostics {
            if diagnostic.severity != melodee_metadata::Severity::Info {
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
        let json = match document.to_json() {
            Ok(json) => json,
            Err(message) => {
                write_stderr(format!("No metadata emitted: {message}\n").as_bytes());
                return Ok(CliOutcome::Exit(4));
            }
        };
        if let Some(path) = &args.out {
            write_new(path, json.as_bytes(), Some(&args.file))?;
        } else {
            write_stdout(json.as_bytes())?;
        }
        return Ok(CliOutcome::Exit(exit));
    }
    let machine = matches!(cli.output, Output::Json);
    let bytes = if machine {
        match report.to_json() {
            Ok(json) => json,
            Err(message) => return Err(CliError::io(message)),
        }
    } else {
        let mut rendered = render_report(&report, args.verbose, args.explain);
        rendered.push_str(&format!(
            "Elapsed              {:.3}s\n",
            elapsed.as_secs_f64()
        ));
        rendered
    };
    if let Some(path) = &args.out {
        write_new(path, bytes.as_bytes(), Some(&args.file))?;
    } else {
        write_stdout(bytes.as_bytes())?;
    }
    Ok(CliOutcome::Exit(exit))
}

pub(super) fn parsers(cli: &Cli, command: &ParsersCommand) -> Result<CliOutcome> {
    if matches!(cli.output, Output::Csv) {
        return Err(CliError::usage(
            "CSV is not supported for parser inventory; use the default table or -o json",
        ));
    }
    let registry = Registry::production();
    match command {
        ParsersCommand::List => {
            let descriptors = registry.inventory();
            if matches!(cli.output, Output::Json) {
                let parsers: Vec<Value> = descriptors
                    .iter()
                    .map(|descriptor| descriptor_json(descriptor))
                    .collect();
                let value = json!({
                    "parserInventoryVersion": 1,
                    "parsers": parsers
                });
                let mut text = serde_json::to_string_pretty(&value)
                    .map_err(|error| CliError::io(error.to_string()))?;
                text.push('\n');
                write_stdout(text.as_bytes())?;
            } else {
                write_stdout(render_parser_list(&descriptors).as_bytes())?;
            }
        }
        ParsersCommand::Show { id } => {
            let Some(descriptor) = registry
                .inventory()
                .into_iter()
                .find(|descriptor| descriptor.id == id)
            else {
                return Err(CliError::usage(format!(
                    "unknown parser {id:?}; registered parsers: {}",
                    registry.ids().join(", ")
                )));
            };
            if matches!(cli.output, Output::Json) {
                let mut text = serde_json::to_string_pretty(&descriptor_json(descriptor))
                    .map_err(|error| CliError::io(error.to_string()))?;
                text.push('\n');
                write_stdout(text.as_bytes())?;
            } else {
                write_stdout(render_parser_show(descriptor).as_bytes())?;
            }
        }
    }
    Ok(CliOutcome::Exit(0))
}

fn descriptor_json(descriptor: &melodee_metadata::ParserDescriptor) -> Value {
    json!({
        "id": descriptor.id,
        "family": descriptor.family,
        "description": descriptor.description,
        "applications": descriptor.applications,
        "supportedVersions": descriptor.supported_versions,
        "extensions": descriptor.extensions,
        "fields": descriptor.fields,
        "capabilities": descriptor.capabilities.iter().map(|capability| format!("{capability:?}").to_ascii_lowercase()).collect::<Vec<_>>(),
        "fallback": descriptor.fallback,
        "limits": {
            "bytes": melodee_metadata::MAX_SIDECAR_BYTES,
            "lineCharacters": melodee_metadata::MAX_LINE_CHARS,
            "cueTracks": melodee_metadata::MAX_CUE_TRACKS,
            "playlistEntries": melodee_metadata::MAX_PLAYLIST_ENTRIES
        }
    })
}

/// Read and parse one sidecar for a directory command without resolving it.
pub(super) fn read_sidecar_for_directory(
    path: &Path,
    relative_name: &str,
) -> std::result::Result<ParsedSource, ReadFailure> {
    let input = read_limited(path, melodee_metadata::MAX_SIDECAR_BYTES)?;
    let registry = Registry::production();
    let role = if relative_name.eq_ignore_ascii_case("melodee-metadata.json") {
        InputRole::Operator
    } else {
        InputRole::Ordinary
    };
    parse_bytes(
        &registry,
        relative_name,
        &input.bytes,
        role,
        &melodee_metadata::ParseContext::default(),
        None,
    )
    .map_err(|_| ReadFailure::Io("parser execution failed".to_owned()))
}
