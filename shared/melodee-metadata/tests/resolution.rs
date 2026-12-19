use std::collections::BTreeMap;

use melodee_metadata::document::DocumentContext;
use melodee_metadata::{
    Claim, FieldKey, FieldKind, InputRole, Location, ParseContext, Registry, ResolutionInput,
    SourceClass, SourceInfo, TrackRef, Value, parse_bytes, resolve,
};

fn source(id: &str) -> SourceInfo {
    SourceInfo {
        id: id.to_owned(),
        path: id.to_owned(),
        parser: id.to_owned(),
        application: None,
        version: None,
    }
}

fn release_year(class: SourceClass, year: u16) -> Claim {
    Claim::year(
        FieldKey::Release(FieldKind::ReleaseYear),
        year,
        class,
        "release",
        Location::File,
    )
}

#[test]
fn strong_release_year_disagreement_is_retained_until_corrected() {
    let input = ResolutionInput {
        claims: vec![
            release_year(SourceClass::Cue, 2001),
            release_year(SourceClass::Json, 2002),
        ],
        sources: vec![source("release")],
        audio_files: Vec::new(),
    };
    let resolved = resolve(input);
    assert_eq!(
        resolved.document.release.year,
        Some(2001),
        "the deterministic precedence candidate remains visible"
    );
    assert_eq!(resolved.document.conflicts.len(), 1);
    assert_eq!(resolved.document.conflicts[0].resolution, "unresolved");
    assert!(!resolved.document.readiness().ready);

    let corrected = resolve(ResolutionInput {
        claims: vec![
            release_year(SourceClass::Cue, 2001),
            release_year(SourceClass::Json, 2002),
            release_year(SourceClass::Operator, 2002),
        ],
        sources: vec![source("release")],
        audio_files: Vec::new(),
    });
    assert_eq!(corrected.document.release.year, Some(2002));
    assert_eq!(
        corrected.document.conflicts[0].resolution,
        "explicit_correction"
    );
    assert_eq!(corrected.document.readiness().unresolved_conflicts, 0);
    assert_eq!(corrected.document.applied_corrections.len(), 1);
}

#[test]
fn filename_only_fills_an_absence_without_creating_a_conflict() {
    let tracked = TrackRef {
        disc: None,
        number: Some(1),
        file: Some("01 - Song.flac".to_owned()),
        segment: None,
    };
    let resolved = resolve(ResolutionInput {
        claims: vec![
            Claim::text(
                FieldKey::Track {
                    track: tracked.clone(),
                    field: FieldKind::TrackTitle,
                },
                "Song",
                SourceClass::Cue,
                "release",
                Location::File,
            ),
            Claim::text(
                FieldKey::Track {
                    track: tracked,
                    field: FieldKind::TrackTitle,
                },
                "Other",
                SourceClass::Filename,
                "release",
                Location::File,
            ),
        ],
        sources: vec![source("release")],
        audio_files: Vec::new(),
    });
    assert_eq!(resolved.document.tracks[0].title.as_deref(), Some("Song"));
    assert_eq!(resolved.document.conflicts.len(), 0);
}

#[test]
fn numbered_correction_does_not_attach_to_duplicate_positions() {
    let mut claims = Vec::new();
    for file in ["a.flac", "b.flac"] {
        let reference = TrackRef {
            disc: Some(1),
            number: Some(1),
            file: Some(file.to_owned()),
            segment: None,
        };
        claims.push(Claim::text(
            FieldKey::Track {
                track: reference,
                field: FieldKind::TrackTitle,
            },
            format!("Title {file}"),
            SourceClass::Cue,
            "release",
            Location::File,
        ));
    }
    claims.push(Claim::text(
        FieldKey::Track {
            track: TrackRef {
                disc: Some(1),
                number: Some(1),
                file: None,
                segment: None,
            },
            field: FieldKind::TrackTitle,
        },
        "Ambiguous correction",
        SourceClass::Operator,
        "melodee-metadata.json",
        Location::File,
    ));
    let ambiguous = resolve(ResolutionInput {
        claims,
        sources: vec![source("release")],
        audio_files: vec!["a.flac".to_owned(), "b.flac".to_owned()],
    });
    assert!(
        ambiguous
            .diagnostics
            .iter()
            .any(|item| item.code == "INVALID_OVERRIDE_TARGET")
    );
    assert_eq!(ambiguous.document.applied_corrections.len(), 0);
    assert!(
        ambiguous
            .document
            .tracks
            .iter()
            .all(|track| { track.title.as_deref() != Some("Ambiguous correction") })
    );

    let scoped = resolve(ResolutionInput {
        claims: vec![Claim::text(
            FieldKey::Track {
                track: TrackRef {
                    disc: Some(1),
                    number: Some(1),
                    file: Some("b.flac".to_owned()),
                    segment: None,
                },
                field: FieldKind::TrackTitle,
            },
            "Scoped correction",
            SourceClass::Operator,
            "melodee-metadata.json",
            Location::File,
        )],
        sources: vec![source("release")],
        audio_files: vec!["a.flac".to_owned(), "b.flac".to_owned()],
    });
    let track = scoped
        .document
        .tracks
        .iter()
        .find(|track| track.file.as_deref() == Some("b.flac"))
        .expect("track b");
    assert_eq!(track.title.as_deref(), Some("Scoped correction"));
    assert_eq!(scoped.document.applied_corrections.len(), 1);
}

#[test]
fn extraction_date_is_not_a_release_year() {
    let input = "Exact Audio Copy V1.6 from 23. October 2020\nEAC extraction logfile from 19. December 2024, 14:05\nArtist / Album\nTrack 1\n Title: One\n";
    let parsed = parse_bytes(
        &Registry::production(),
        "rip.log",
        input.as_bytes(),
        InputRole::Ordinary,
        &ParseContext::default(),
        None,
    )
    .expect("parse");
    let resolved = resolve(ResolutionInput {
        claims: parsed.claims,
        sources: vec![source("rip.log")],
        audio_files: Vec::new(),
    });
    assert_eq!(resolved.document.release.year, None);
    assert_eq!(resolved.diagnostics.len(), 0);
}

#[test]
fn generated_document_cannot_carry_actionable_overrides() {
    let mut document = melodee_metadata::MetadataDocumentV2::default();
    document.release.year = Some(1981);
    document.overrides = BTreeMap::from([("release.year".to_owned(), Value::Year(2024))]);
    let errors = document.validate(DocumentContext::Generated);
    assert!(
        errors
            .iter()
            .any(|error| error.code == "GENERATED_OVERRIDE_FORBIDDEN")
    );
}

#[test]
fn explicit_unknown_schema_version_never_falls_back_to_legacy() {
    let input = r#"{"schemaVersion":99,"release":{"title":"A"}}"#;
    let error =
        melodee_metadata::MetadataDocumentV2::from_json(input, DocumentContext::ValidationOnly)
            .expect_err("unsupported");
    assert!(error.contains("unsupported explicit schemaVersion"));
}

#[test]
fn ordinary_v2_document_is_not_ingested_as_evidence() {
    let input = r#"{"schemaVersion":2,"generatedBy":"melodee","release":{"title":"A"}}"#;
    let parsed = parse_bytes(
        &Registry::production(),
        "copy.json",
        input.as_bytes(),
        InputRole::Ordinary,
        &ParseContext::default(),
        None,
    )
    .expect("parse");
    assert_eq!(parsed.claims.len(), 0);
    assert_eq!(parsed.outcome, melodee_metadata::Outcome::NoMetadata);
    assert!(parsed.reason_codes().contains(&"DOCUMENT_NOT_EVIDENCE"));
}
