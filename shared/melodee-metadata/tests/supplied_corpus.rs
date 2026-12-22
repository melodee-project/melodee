//! Qualification smoke tests against the supplied design corpus. These files
//! stay in `design/` and are not packaged; the maintained fixture subset carries
//! reviewed expectations for the distributable tests.

use std::fs;
use std::path::PathBuf;

use melodee_metadata::{
    EngineError, InputRole, Outcome, ParseContext, Registry, ResolutionInput, SourceInfo,
    parse_bytes, resolve,
};
use serde::Deserialize;
use unicode_normalization::UnicodeNormalization;

fn corpus() -> Option<PathBuf> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../design/test-sidecar-files/02-public-logs");
    path.is_dir().then_some(path)
}

#[test]
fn supplied_eac_and_xld_layouts_are_recognized_without_claiming_unseen_versions() {
    let Some(corpus) = corpus() else {
        return;
    };
    let registry = Registry::production();
    let mut checked = 0_usize;
    for directory in ["eac", "xld"] {
        for entry in fs::read_dir(corpus.join(directory)).expect("corpus directory") {
            let entry = entry.expect("entry");
            if entry.file_type().expect("type").is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.to_ascii_lowercase().ends_with(".log") {
                continue;
            }
            let bytes = fs::read(entry.path()).expect("read sample");
            let parsed = parse_bytes(
                &registry,
                &name,
                &bytes,
                InputRole::Ordinary,
                &ParseContext::default(),
                None,
            )
            .expect("bounded sample");
            assert!(
                matches!(parsed.parser_id.as_deref(), Some("eac.log" | "xld.log")),
                "{name}: expected EAC/XLD recognition, got {:?} ({:?})",
                parsed.parser_id,
                parsed.reason_codes()
            );
            assert!(
                !matches!(
                    parsed.outcome,
                    Outcome::UnsupportedFormat | Outcome::DecodeFailed | Outcome::Malformed
                ),
                "{name}: unexpected outcome {:?} ({:?})",
                parsed.outcome,
                parsed.reason_codes()
            );
            assert!(parsed.application.is_some(), "{name}: application unknown");
            checked += 1;
        }
    }
    assert!(
        checked >= 10,
        "expected the supplied EAC/XLD samples, checked {checked}"
    );
}

#[derive(Debug, Deserialize)]
struct CorpusManifest {
    sidecars: Vec<CorpusSidecar>,
}

#[derive(Debug, Deserialize)]
struct CorpusSidecar {
    path: String,
    target: String,
    #[serde(default)]
    expect: CorpusExpect,
}

#[derive(Debug, Default, Deserialize)]
struct CorpusExpect {
    #[serde(default)]
    release: serde_json::Map<String, serde_json::Value>,
    #[serde(default)]
    absent: serde_json::Value,
    #[serde(default)]
    tracks: Vec<CorpusTrack>,
}

#[derive(Debug, Default, Deserialize)]
struct CorpusTrack {
    number: Option<u16>,
    disc: Option<u16>,
    file: Option<String>,
    segment: Option<u16>,
    title: Option<String>,
}

#[test]
#[allow(clippy::too_many_lines)]
fn supplied_manifest_curated_corpus_matches_expected_outcomes_and_fields() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../design/test-sidecar-files");
    let manifest_path = root.join("reference/manifest.json");
    if !manifest_path.is_file() {
        return;
    }
    let manifest: CorpusManifest =
        serde_json::from_str(&fs::read_to_string(&manifest_path).expect("read manifest"))
            .expect("parse manifest");
    let registry = Registry::production();
    let mut checked = 0_usize;

    for entry in &manifest.sidecars {
        let file_path = root.join(&entry.path);
        let bytes = fs::read(&file_path).expect("read curated sidecar");
        let name = file_path
            .file_name()
            .and_then(|n| n.to_str())
            .expect("utf-8 filename");
        let role = if name.eq_ignore_ascii_case("melodee-metadata.json") {
            InputRole::Operator
        } else {
            InputRole::Ordinary
        };

        let result = parse_bytes(
            &registry,
            name,
            &bytes,
            role,
            &ParseContext::default(),
            None,
        );

        if entry.target == "LIMIT_EXCEEDED" {
            let ok = match &result {
                Err(EngineError::LimitExceeded { .. }) => true,
                Ok(parsed) => {
                    parsed.outcome == Outcome::LimitExceeded
                        || parsed.reason_codes().contains(&"LINE_TOO_LONG")
                }
                Err(_) => false,
            };
            assert!(
                ok,
                "{}: expected LIMIT_EXCEEDED, got {result:?}",
                entry.path
            );
            checked += 1;
            continue;
        }

        let parsed = result.unwrap_or_else(|err| panic!("{}: {err:?}", entry.path));
        match entry.target.as_str() {
            "SUCCESS" => assert!(
                matches!(parsed.outcome, Outcome::Success | Outcome::Partial),
                "{}: expected SUCCESS/PARTIAL, got {:?} ({:?})",
                entry.path,
                parsed.outcome,
                parsed.reason_codes()
            ),
            "INVENTORY" => {
                assert_eq!(
                    parsed.outcome,
                    Outcome::Success,
                    "{}: inventory",
                    entry.path
                );
                assert!(
                    parsed.claims.is_empty(),
                    "{}: inventory must emit zero claims",
                    entry.path
                );
            }
            "NO_METADATA" => assert!(
                parsed.claims.is_empty()
                    && matches!(
                        parsed.outcome,
                        Outcome::NoMetadata | Outcome::Success | Outcome::UnsupportedFormat
                    ),
                "{}: expected NO_METADATA, got {:?} ({:?})",
                entry.path,
                parsed.outcome,
                parsed.reason_codes()
            ),
            "PARTIAL" => assert_eq!(
                parsed.outcome,
                Outcome::Partial,
                "{}: expected PARTIAL, got {:?} ({:?})",
                entry.path,
                parsed.outcome,
                parsed.reason_codes()
            ),
            "MALFORMED" => assert!(
                matches!(parsed.outcome, Outcome::Malformed | Outcome::Partial)
                    && !parsed.diagnostics.is_empty(),
                "{}: expected MALFORMED/PARTIAL, got {:?}",
                entry.path,
                parsed.outcome
            ),
            "DECODE_FAILED" => assert_eq!(
                parsed.outcome,
                Outcome::DecodeFailed,
                "{}: expected DECODE_FAILED",
                entry.path
            ),
            "UNSAFE_REFERENCE" => assert!(
                parsed.reason_codes().contains(&"UNSAFE_REFERENCE"),
                "{}: expected UNSAFE_REFERENCE, got {:?}",
                entry.path,
                parsed.reason_codes()
            ),
            "UNSUPPORTED_FORMAT" | "TEST_ONLY" => {
                let is_binary_reject = parsed.outcome == Outcome::DecodeFailed
                    && parsed.reason_codes().contains(&"BINARY_INPUT");
                assert!(
                    parsed.outcome == Outcome::UnsupportedFormat || is_binary_reject,
                    "{}: expected UNSUPPORTED_FORMAT, got {:?}",
                    entry.path,
                    parsed.outcome
                );
            }
            "UNSUPPORTED_VERSION" => assert!(
                matches!(
                    parsed.outcome,
                    Outcome::UnsupportedVersion | Outcome::UnsupportedFormat
                ),
                "{}: expected UNSUPPORTED_VERSION/FORMAT, got {:?}",
                entry.path,
                parsed.outcome
            ),
            "EXTENSION" => {
                if entry.path.ends_with("shift_jis-local.cue") {
                    assert_eq!(parsed.outcome, Outcome::DecodeFailed, "{}", entry.path);
                } else {
                    assert!(
                        matches!(parsed.outcome, Outcome::Success | Outcome::Partial),
                        "{}: expected EXTENSION support, got {:?} ({:?})",
                        entry.path,
                        parsed.outcome,
                        parsed.reason_codes()
                    );
                }
            }
            "REVIEW" | "PROPOSED" | "AMBIGUOUS" => {}
            other => panic!("{}: unknown manifest target {other}", entry.path),
        }

        if !parsed.claims.is_empty() {
            let resolution = resolve(ResolutionInput {
                claims: parsed.claims.clone(),
                sources: vec![SourceInfo {
                    id: parsed.name.clone(),
                    path: parsed.name.clone(),
                    parser: parsed.parser_id.clone().unwrap_or_default(),
                    application: parsed.application.clone(),
                    version: parsed.version.clone(),
                }],
                audio_files: Vec::new(),
            });
            let doc = resolution.document;
            if matches!(entry.target.as_str(), "SUCCESS" | "EXTENSION") {
                if let Some(expected_artist) =
                    entry.expect.release.get("artist").and_then(|v| v.as_str())
                {
                    let actual = doc
                        .release
                        .artist
                        .as_deref()
                        .map(|s| s.nfc().collect::<String>());
                    assert_eq!(
                        actual.as_deref(),
                        Some(expected_artist.nfc().collect::<String>().as_str()),
                        "{}: release artist mismatch",
                        entry.path
                    );
                }
                if let Some(expected_title) =
                    entry.expect.release.get("title").and_then(|v| v.as_str())
                {
                    let actual = doc
                        .release
                        .title
                        .as_deref()
                        .map(|s| s.nfc().collect::<String>());
                    assert_eq!(
                        actual.as_deref(),
                        Some(expected_title.nfc().collect::<String>().as_str()),
                        "{}: release title mismatch",
                        entry.path
                    );
                }
                if let Some(expected_year) = entry
                    .expect
                    .release
                    .get("year")
                    .and_then(serde_json::Value::as_u64)
                {
                    assert_eq!(
                        doc.release.year.map(u64::from),
                        Some(expected_year),
                        "{}: release year mismatch",
                        entry.path
                    );
                }
            }
            if let Some(absent_list) = entry
                .expect
                .absent
                .as_object()
                .and_then(|obj| obj.get("release"))
                .and_then(|v| v.as_array())
            {
                for field in absent_list {
                    if field.as_str() == Some("year") {
                        assert_eq!(
                            doc.release.year, None,
                            "{}: release year must remain absent",
                            entry.path
                        );
                    }
                }
            }
            if std::path::Path::new(&entry.path)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("nfo"))
            {
                assert_eq!(
                    doc.tracks.len(),
                    entry.expect.tracks.len(),
                    "{}: track count",
                    entry.path
                );
                for (index, expected) in entry.expect.tracks.iter().enumerate() {
                    let actual = &doc.tracks[index];
                    if let Some(number) = expected.number {
                        assert_eq!(
                            actual.number,
                            Some(number),
                            "{}: track {index} number",
                            entry.path
                        );
                    }
                    if let Some(disc) = expected.disc {
                        assert_eq!(
                            actual.disc,
                            Some(disc),
                            "{}: track {index} disc",
                            entry.path
                        );
                    }
                    if let Some(file) = expected.file.as_deref() {
                        assert_eq!(
                            actual.file.as_deref(),
                            Some(file),
                            "{}: track {index} file",
                            entry.path
                        );
                    }
                    if let Some(segment) = expected.segment {
                        assert_eq!(
                            actual.segment,
                            Some(segment),
                            "{}: track {index} segment",
                            entry.path
                        );
                    }
                    if let Some(title) = expected.title.as_deref() {
                        assert_eq!(
                            actual.title.as_deref(),
                            Some(title),
                            "{}: track {index} title",
                            entry.path
                        );
                    }
                }
            }
        }
        checked += 1;
    }

    assert!(
        checked >= 110,
        "expected >= 110 curated entries, checked {checked}"
    );
}

#[test]
fn supplied_new_format_examples_parse_with_expected_parsers() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../design/test-sidecar-files/03-examples");
    if !root.is_dir() {
        return;
    }
    let registry = Registry::production();
    let expected = [
        ("logs/dbpoweramp-r17.log", "dbpoweramp.log"),
        ("logs/cuetools-2.2.2.log", "cuetools.log"),
        ("integrity/checksums-md5-v1.md5", "checksum"),
        ("integrity/checksums-sha256-v1.sha256", "checksum"),
        ("integrity/fingerprints-v1.ffp", "ffp"),
        ("lyrics/01-opening-track.lrc", "lyrics.lrc"),
        ("ffmetadata/album.ffmeta", "ffmetadata"),
        ("toc/album.toc", "toc"),
    ];
    for (rel, expected_parser) in expected {
        let path = root.join(rel);
        let bytes = fs::read(&path).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        let name = path.file_name().and_then(|n| n.to_str()).expect("utf-8");
        let parsed = parse_bytes(
            &registry,
            name,
            &bytes,
            InputRole::Ordinary,
            &ParseContext::default(),
            None,
        )
        .unwrap_or_else(|e| panic!("{rel}: {e:?}"));
        assert_eq!(
            parsed.parser_id.as_deref(),
            Some(expected_parser),
            "{rel}: wrong parser"
        );
        assert_eq!(parsed.outcome, Outcome::Success, "{rel}: expected SUCCESS");
    }
}

#[test]
fn supplemental_kodi_album_nfo_parses_xml_and_plain_tracklist() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../design/test-sidecar-files/03-examples/nfo/metadata-nfo-kodi-album-v1.nfo");
    if !root.is_file() {
        return;
    }
    let bytes = fs::read(&root).expect("read supplemental nfo");
    let parsed = parse_bytes(
        &Registry::production(),
        "metadata-nfo-kodi-album-v1.nfo",
        &bytes,
        InputRole::Ordinary,
        &ParseContext::default(),
        None,
    )
    .expect("parse supplemental nfo");
    assert_eq!(parsed.parser_id.as_deref(), Some("nfo"));
    assert_eq!(parsed.outcome, Outcome::Success);
    let resolution = resolve(ResolutionInput {
        claims: parsed.claims,
        sources: vec![SourceInfo {
            id: parsed.name.clone(),
            path: parsed.name.clone(),
            parser: "nfo".to_owned(),
            application: parsed.application.clone(),
            version: parsed.version.clone(),
        }],
        audio_files: Vec::new(),
    });
    let doc = resolution.document;
    assert_eq!(doc.release.artist.as_deref(), Some("Example Artist"));
    assert_eq!(doc.release.title.as_deref(), Some("Example Album"));
    assert_eq!(doc.release.year, Some(2001));
    assert_eq!(doc.tracks.len(), 2);
    assert_eq!(doc.tracks[0].number, Some(1));
    assert_eq!(doc.tracks[0].title.as_deref(), Some("Opening Track"));
    assert_eq!(doc.tracks[1].number, Some(2));
    assert_eq!(doc.tracks[1].title.as_deref(), Some("Second Track"));
}
