//! Reviewed fixture runner. Expectations are checked in from the manifest and
//! are never generated from the code under test at assertion time.

use std::fs;
use std::path::PathBuf;

use melodee_metadata::document::{MetadataDocumentV2, TrackRecord};
use melodee_metadata::{
    InputRole, ParseContext, Registry, ResolutionInput, SourceInfo, parse_bytes, resolve,
};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    fixture_version: u32,
    cases: Vec<Case>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    name: String,
    file: String,
    provenance: String,
    parser: Option<String>,
    outcome: String,
    #[serde(default)]
    release: serde_json::Map<String, serde_json::Value>,
    #[serde(default)]
    tracks: Vec<ExpectedTrack>,
    #[serde(default)]
    reasons_contain: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExpectedTrack {
    number: Option<u16>,
    disc: Option<u16>,
    file: Option<String>,
    segment: Option<u16>,
    title: Option<String>,
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

fn run_case(case: &Case, registry: &Registry) -> Result<MetadataDocumentV2, String> {
    let path = root().join(&case.file);
    let bytes = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("fixture has no UTF-8 name")?;
    let parsed = parse_bytes(
        registry,
        name,
        &bytes,
        InputRole::Ordinary,
        &ParseContext::default(),
        None,
    )
    .map_err(|error| format!("{}: {error:?}", case.name))?;
    let actual_outcome = parsed.outcome.label().to_owned();
    assert_eq!(actual_outcome, case.outcome, "{} outcome", case.name);
    assert_eq!(
        parsed.parser_id.as_deref(),
        case.parser.as_deref(),
        "{} parser",
        case.name
    );
    for reason in &case.reasons_contain {
        assert!(
            parsed.reason_codes().contains(&reason.as_str()),
            "{} expected reason {reason}; got {:?}",
            case.name,
            parsed.reason_codes()
        );
    }
    let resolution = if parsed.claims.is_empty() {
        None
    } else {
        Some(resolve(ResolutionInput {
            claims: parsed.claims.clone(),
            sources: vec![SourceInfo {
                id: parsed.name.clone(),
                path: parsed.name.clone(),
                parser: parsed.parser_id.clone().unwrap_or_default(),
                application: parsed.application.clone(),
                version: parsed.version.clone(),
            }],
            audio_files: Vec::new(),
        }))
    };
    let document = resolution.map_or_else(
        melodee_metadata::MetadataDocumentV2::default,
        |resolution| resolution.document,
    );
    for (key, expected) in &case.release {
        let actual = match key.as_str() {
            "title" => document
                .release
                .title
                .clone()
                .map(serde_json::Value::String),
            "artist" => document
                .release
                .artist
                .clone()
                .map(serde_json::Value::String),
            "year" => document.release.year.map(|year| serde_json::json!(year)),
            other => panic!(
                "{}: unsupported fixture release assertion {other}",
                case.name
            ),
        };
        assert_eq!(
            actual.as_ref(),
            Some(expected),
            "{} release.{key}",
            case.name
        );
    }
    for (index, expected) in case.tracks.iter().enumerate() {
        let actual = document
            .tracks
            .get(index)
            .ok_or_else(|| format!("{}: missing track {index}", case.name))?;
        assert_eq!(actual.number, expected.number, "{} track number", case.name);
        assert_eq!(actual.disc, expected.disc, "{} track disc", case.name);
        assert_eq!(actual.file, expected.file, "{} track file", case.name);
        assert_eq!(
            actual.segment, expected.segment,
            "{} track segment",
            case.name
        );
        assert_eq!(actual.title, expected.title, "{} track title", case.name);
        check_track(actual);
    }
    assert_eq!(
        document.tracks.len(),
        case.tracks.len(),
        "{} track count",
        case.name
    );
    Ok(document)
}

fn check_track(track: &TrackRecord) {
    assert!(track.number.is_none_or(|number| number > 0));
    if let Some(file) = &track.file {
        assert!(!file.starts_with('/'));
        assert!(!file.contains(".."));
    }
}

#[test]
fn all_expectations_are_present_and_discovered() {
    let manifest: Manifest =
        serde_json::from_str(&fs::read_to_string(root().join("cases.json")).expect("manifest"))
            .expect("valid manifest");
    assert_eq!(manifest.fixture_version, 1);
    assert!(!manifest.cases.is_empty());
    let mut seen = std::collections::BTreeSet::new();
    for case in &manifest.cases {
        assert!(
            seen.insert(case.file.clone()),
            "duplicate fixture {}",
            case.file
        );
        assert!(!case.provenance.is_empty(), "{} provenance", case.name);
        assert!(
            root().join(&case.file).is_file(),
            "{} file missing",
            case.name
        );
    }
    for directory in ["verified", "synthetic", "edge"] {
        for entry in fs::read_dir(root().join(directory)).expect("fixture directory") {
            let entry = entry.expect("entry");
            if entry.file_type().expect("type").is_file() {
                let relative = format!("{directory}/{}", entry.file_name().to_string_lossy());
                if relative.ends_with("SOURCES.md") {
                    continue;
                }
                assert!(
                    seen.contains(&relative),
                    "fixture {relative} has no reviewed expectation in cases.json"
                );
            }
        }
    }
}

#[test]
fn reviewed_cases_match_and_serialize_deterministically() {
    let manifest: Manifest =
        serde_json::from_str(&fs::read_to_string(root().join("cases.json")).expect("manifest"))
            .expect("valid manifest");
    let registry = Registry::production();
    for case in &manifest.cases {
        let first = run_case(case, &registry).expect("case execution");
        let second = run_case(case, &registry).expect("case execution");
        assert_eq!(
            first.to_json().expect("first JSON"),
            second.to_json().expect("second JSON"),
            "{} must serialize deterministically",
            case.name
        );
    }
}
