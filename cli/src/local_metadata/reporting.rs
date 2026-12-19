//! Plain-text rendering for local diagnostics. All untrusted values pass
//! through terminal sanitization and no ANSI styling is emitted.

use std::fmt::Write as _;

use melodee_metadata::report::DiagnosticReport;
use melodee_metadata::{Outcome, ParserDescriptor};

pub(super) fn outcome_label(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Success => "SUCCESS",
        Outcome::Partial => "PARTIAL",
        Outcome::UnsupportedFormat => "UNSUPPORTED_FORMAT",
        Outcome::UnsupportedVersion => "UNSUPPORTED_VERSION",
        Outcome::Ambiguous => "AMBIGUOUS",
        Outcome::Malformed => "MALFORMED",
        Outcome::NoMetadata => "NO_METADATA",
        Outcome::DecodeFailed => "DECODE_FAILED",
        Outcome::LimitExceeded => "LIMIT_EXCEEDED",
        Outcome::IoError => "IO_ERROR",
    }
}

pub(super) fn sanitize(value: &str, limit: usize) -> String {
    let mut out = String::new();
    for character in value.chars().take(limit) {
        if character.is_control()
            || matches!(
                character,
                '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}'
            )
        {
            let _ = write!(out, "\\u{{{:04x}}}", u32::from(character));
        } else {
            out.push(character);
        }
    }
    if value.chars().count() > limit {
        out.push_str("...");
    }
    out
}

pub(super) fn render_report(report: &DiagnosticReport, verbose: bool, explain: bool) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{:<19} {}",
        outcome_label(report.outcome),
        sanitize(&report.summary, 180)
    );
    let file = &report.file;
    let encoding = file.encoding.as_deref().unwrap_or("unknown");
    let lines = file
        .lines
        .map_or_else(|| "unknown".to_owned(), |lines| lines.to_string());
    let _ = writeln!(
        out,
        "File                 {}   {} bytes   {}{}   {lines} lines",
        sanitize(&file.name, 120),
        file.bytes,
        sanitize(encoding, 40),
        if file.encoding_inferred {
            " (inferred)"
        } else {
            ""
        }
    );
    let parser_id = report.parser.id.as_deref().unwrap_or("unknown");
    let application = report.parser.application.as_deref().unwrap_or("unknown");
    let version = report.parser.version.as_deref().unwrap_or("unknown");
    let _ = writeln!(
        out,
        "Parser               {}{}   application: {application}   version: {version}",
        sanitize(parser_id, 80),
        if report.parser.forced {
            " (forced)"
        } else {
            ""
        }
    );
    let _ = writeln!(
        out,
        "Selection            {}",
        sanitize(&report.parser.rationale, 180)
    );
    if !report.parser.supported_version {
        let _ = writeln!(
            out,
            "Version support      not established for this exact version"
        );
    }
    if !report.fields.is_empty() {
        out.push('\n');
        let _ = writeln!(out, "{:<22} {:<32} Source", "Field", "Value");
        for field in &report.fields {
            let location = field
                .location
                .as_ref()
                .map(|location| location.label())
                .unwrap_or_default();
            let source = if location.is_empty() {
                field.source.clone()
            } else {
                format!("{} {location}", field.source)
            };
            let _ = writeln!(
                out,
                "{:<22} {:<32} {}",
                sanitize(&field.field, 22),
                sanitize(&field.value, 32),
                sanitize(&source, 80)
            );
        }
    }
    if !report.tracks.is_empty() {
        out.push('\n');
        let _ = writeln!(out, "{:<6} {:<6} {:<34} Title", "Disc", "Track", "File");
        for track in &report.tracks {
            let _ = writeln!(
                out,
                "{:<6} {:<6} {:<34} {}",
                track
                    .disc
                    .map_or_else(|| "?".to_owned(), |value| value.to_string()),
                track
                    .number
                    .map_or_else(|| "?".to_owned(), |value| value.to_string()),
                sanitize(track.file.as_deref().unwrap_or("unknown"), 34),
                sanitize(track.title.as_deref().unwrap_or("unknown"), 80)
            );
        }
    }
    if !report.diagnostics.is_empty() {
        out.push('\n');
        for diagnostic in report.diagnostics.iter().take(50) {
            let location = diagnostic
                .location
                .as_ref()
                .map(|location| format!("{} ", location.label()))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "{location}{:<28} {}",
                sanitize(&diagnostic.code, 28),
                sanitize(&diagnostic.message, 160)
            );
        }
        if report.diagnostics.len() > 50 {
            let _ = writeln!(
                out,
                "... {} further diagnostics in the machine report",
                report.diagnostics.len() - 50
            );
        }
    }
    if verbose {
        if !report.selection.is_empty() {
            out.push('\n');
            let _ = writeln!(out, "Candidates");
            for candidate in &report.selection {
                let _ = writeln!(
                    out,
                    "  {:<18} rank {:<3} {} {}",
                    sanitize(&candidate.parser, 18),
                    candidate.evidence_rank,
                    if candidate.selected {
                        "selected"
                    } else {
                        "not selected"
                    },
                    sanitize(&candidate.reason, 100)
                );
            }
        }
        if !report.rejected_parsers.is_empty() {
            let _ = writeln!(
                out,
                "Rejected parsers: {}",
                report
                    .rejected_parsers
                    .iter()
                    .take(40)
                    .map(|id| sanitize(id, 40))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }
    if explain && !report.explain.is_empty() {
        out.push('\n');
        let _ = writeln!(out, "Decision trace");
        for event in report.explain.iter().take(100) {
            let _ = writeln!(
                out,
                "  {:<9} {:<26} {}",
                sanitize(&event.stage, 9),
                sanitize(&event.code, 26),
                sanitize(&event.detail, 140)
            );
        }
    }
    out.push('\n');
    let _ = writeln!(
        out,
        "{} track entries, {} usable titles, {} warning(s), {} error(s), {} conflict(s), {} unresolved",
        report.counts.track_entries,
        report.counts.usable_titles,
        report.counts.warnings,
        report.counts.errors,
        report.counts.conflicts,
        report.counts.unresolved_conflicts
    );
    if !report.metadata_available {
        out.push_str("No normalized metadata contribution is available.\n");
    }
    let _ = writeln!(
        out,
        "Next                 {}",
        sanitize(&report.next_action, 200)
    );
    out
}

pub(super) fn render_parser_list(descriptors: &[&ParserDescriptor]) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{:<19} {:<12} {:<12} Extensions / capability",
        "Parser", "Family", "Version"
    );
    for descriptor in descriptors {
        let _ = writeln!(
            out,
            "{:<19} {:<12} {:<12} {}",
            descriptor.id,
            descriptor.family,
            descriptor
                .supported_versions
                .first()
                .copied()
                .unwrap_or("unknown"),
            descriptor.extensions.join(", ")
        );
    }
    out
}

pub(super) fn render_parser_show(descriptor: &ParserDescriptor) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Parser       {}", descriptor.id);
    let _ = writeln!(out, "Family       {}", descriptor.family);
    let _ = writeln!(out, "Description  {}", descriptor.description);
    let _ = writeln!(out, "Applications {}", descriptor.applications.join(", "));
    let _ = writeln!(
        out,
        "Versions     {}",
        descriptor.supported_versions.join(", ")
    );
    let _ = writeln!(out, "Extensions   {}", descriptor.extensions.join(", "));
    let _ = writeln!(
        out,
        "Capabilities {}",
        descriptor
            .capabilities
            .iter()
            .map(|capability| format!("{capability:?}").to_ascii_lowercase())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(out, "Fields       {}", descriptor.fields.join(", "));
    let _ = writeln!(
        out,
        "Fallback     {}",
        if descriptor.fallback {
            "yes (positive evidence still required)"
        } else {
            "no"
        }
    );
    let _ = writeln!(
        out,
        "Limits       {} bytes, {} line characters; bounded diagnostics and inventory",
        melodee_metadata::MAX_SIDECAR_BYTES,
        melodee_metadata::MAX_LINE_CHARS
    );
    out
}
