//! Executes the labelled quality vectors in `design/evidence/mqs-labeled-vectors.json`.
//!
//! The fixture file is the single source of truth for the expected behavior of the
//! S0-03 reference rubric. These are synthetic expectations, not a calibration
//! corpus and not real media; V23 replaces them with measured evidence before any
//! automatic upgrade policy is enabled.

use melodee_domain::credit::{CreditPosition, CreditRole, TrackCredit, TrackCredits};
use melodee_domain::ids::ArtistId;
use melodee_domain::membership::TrackNumber;
use melodee_domain::quality::{
    self, AdmissionPolicy, AudioFacts, AudioObservation, CandidateMetadata, EvidenceSource,
    FieldName, FieldScoreInput, InspectionLevel, MediaFormat, PolicyRevision, QualityPolicy,
    ScoreGroup, SourceLineage, SourceObservation, TrustLevel,
};
use melodee_domain::release::ReleaseYear;
use melodee_domain::text::DisplayText;
use serde_json::Value;

const FIXTURE: &str = include_str!("../../../design/evidence/mqs-labeled-vectors.json");

fn fixture() -> Value {
    serde_json::from_str(FIXTURE).expect("labelled vectors are valid JSON")
}

fn policy_from(value: &Value) -> QualityPolicy {
    QualityPolicy {
        revision: PolicyRevision(
            u16::try_from(value["revision"].as_u64().unwrap_or(1)).unwrap_or(1),
        ),
        registry_version: quality::REGISTRY_VERSION,
        minimum_upgrade_margin: u16::try_from(
            value["minimum_upgrade_margin"].as_u64().unwrap_or(5),
        )
        .unwrap_or(5),
        automatic_upgrade_enabled: value["automatic_upgrade_enabled"]
            .as_bool()
            .unwrap_or(false),
    }
}

fn inspection_from(value: &str) -> InspectionLevel {
    match value {
        "header_probe" => InspectionLevel::HeaderProbe,
        "bounded_probe" => InspectionLevel::BoundedProbe,
        "full_decode" => InspectionLevel::FullDecode,
        other => panic!("unknown inspection level {other}"),
    }
}

fn trust_from(value: &str) -> TrustLevel {
    match value {
        "missing" => TrustLevel::Missing,
        "weak_observation" => TrustLevel::WeakObservation,
        "consistent_source" => TrustLevel::ConsistentSource,
        "corroborated" => TrustLevel::Corroborated,
        "locked" => TrustLevel::Locked,
        other => panic!("unknown trust level {other}"),
    }
}

fn group_from(value: &str) -> ScoreGroup {
    match value {
        "track_title" => ScoreGroup::TrackTitle,
        "track_credits" => ScoreGroup::TrackCredits,
        "release_title" => ScoreGroup::ReleaseTitle,
        "main_artist" => ScoreGroup::MainArtist,
        "release_year" => ScoreGroup::ReleaseYear,
        "track_number" => ScoreGroup::TrackNumber,
        "external_identity" => ScoreGroup::ExternalIdentity,
        "artwork" => ScoreGroup::Artwork,
        "genres" => ScoreGroup::Genres,
        "other_metadata" => ScoreGroup::OtherMetadata,
        other => panic!("unknown score group {other}"),
    }
}

fn source_from(value: &str) -> EvidenceSource {
    match value {
        "file_name" => EvidenceSource::FileName,
        "directory" => EvidenceSource::Directory,
        "tags" => EvidenceSource::Tags,
        "nfo" => EvidenceSource::Nfo,
        "cue" => EvidenceSource::Cue,
        "m3u" => EvidenceSource::M3u,
        "sfv" => EvidenceSource::Sfv,
        "catalog" => EvidenceSource::Catalog,
        "local_musicbrainz" => EvidenceSource::LocalMusicBrainz,
        "editorial" => EvidenceSource::Editorial,
        "air_suggestion" => EvidenceSource::AirSuggestion,
        "provider_musicbrainz" => EvidenceSource::Provider(quality::ProviderFamily::MusicBrainz),
        "provider_itunes" => EvidenceSource::Provider(quality::ProviderFamily::ITunes),
        "provider_spotify" => EvidenceSource::Provider(quality::ProviderFamily::Spotify),
        "provider_other" => EvidenceSource::Provider(quality::ProviderFamily::Other),
        other => panic!("unknown evidence source {other}"),
    }
}

fn lineage_from(value: &str) -> SourceLineage {
    match value {
        "verified_lossless" => SourceLineage::VerifiedLossless,
        "verified_encoded" => SourceLineage::VerifiedEncoded,
        "known_lossy" => SourceLineage::KnownLossy,
        "unknown" => SourceLineage::Unknown,
        other => panic!("unknown lineage {other}"),
    }
}

fn optional_u16(value: &Value) -> Option<u16> {
    value.as_u64().and_then(|number| u16::try_from(number).ok())
}

fn optional_u32(value: &Value) -> Option<u32> {
    value.as_u64().and_then(|number| u32::try_from(number).ok())
}

fn optional_u8(value: &Value) -> Option<u8> {
    value.as_u64().and_then(|number| u8::try_from(number).ok())
}

fn optional_u64(value: &Value) -> Option<u64> {
    value.as_u64()
}

fn audio_facts(value: &Value) -> AudioFacts {
    AudioFacts {
        media_format: MediaFormat::parse(value["media_format"].as_str().expect("media_format"))
            .expect("known media format"),
        bitrate_kbps: optional_u16(&value["bitrate_kbps"]),
        sample_rate_hz: optional_u32(&value["sample_rate_hz"]),
        channel_count: optional_u8(&value["channel_count"]),
        lossless: value["lossless"].as_bool().unwrap_or(false),
        lineage: lineage_from(value["lineage"].as_str().expect("lineage")),
        decoded_ok: value["decoded_ok"].as_bool().unwrap_or(false),
        duration_ms: optional_u64(&value["duration_ms"]),
        output_profile_verified: value["output_profile_verified"].as_bool().unwrap_or(false),
        clipping_detected: value["clipping_detected"].as_bool().unwrap_or(false),
    }
}

fn title_for(metadata: &Value) -> Option<DisplayText> {
    if let Some(text) = metadata["title"].as_str() {
        return DisplayText::parse(text).ok();
    }
    metadata["title_chars"]
        .as_u64()
        .and_then(|count| usize::try_from(count).ok())
        .and_then(|count| DisplayText::parse(&"é".repeat(count)).ok())
}

fn candidate_metadata(value: &Value) -> CandidateMetadata {
    let artist = ArtistId::new(3).expect("positive artist key");
    let credits = if value["credits"].as_bool().unwrap_or(false) {
        TrackCredits::new(vec![TrackCredit::new(
            artist,
            CreditRole::PrimaryArtist,
            CreditPosition::new(1).expect("position"),
            None,
        )])
        .expect("valid credits")
    } else {
        TrackCredits::new(Vec::new()).expect("empty credits")
    };
    CandidateMetadata {
        title: title_for(value),
        track_number: optional_u16(&value["track_number"])
            .and_then(|number| TrackNumber::new(number).ok()),
        release_title: value["release_title"]
            .as_str()
            .and_then(|text| DisplayText::parse(text).ok()),
        release_year: optional_u16(&value["release_year"])
            .and_then(|year| ReleaseYear::year_only(year, 2026).ok()),
        main_artist: value["main_artist"]
            .as_bool()
            .unwrap_or(false)
            .then_some(artist),
        credits,
        contradictory_fields: value["contradictory_fields"].as_array().map_or_else(
            Vec::new,
            |fields| {
                fields
                    .iter()
                    .filter_map(|field| match field.as_str() {
                        Some("track_title") => Some(FieldName::TrackTitle),
                        Some("track_number") => Some(FieldName::TrackNumber),
                        Some("release_title") => Some(FieldName::ReleaseTitle),
                        Some("release_year") => Some(FieldName::ReleaseYear),
                        Some("main_artist") => Some(FieldName::MainArtist),
                        Some("track_credits") => Some(FieldName::TrackCredits),
                        Some("audio") => Some(FieldName::Audio),
                        Some("duration") => Some(FieldName::Duration),
                        _ => None,
                    })
                    .collect()
            },
        ),
    }
}

fn strings(value: &Value) -> Vec<String> {
    value.as_array().map_or_else(Vec::new, |items| {
        items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect()
    })
}

#[test]
fn admission_vectors_match_expectations() {
    let fixture = fixture();
    let vectors = fixture["admission"].as_array().expect("admission vectors");
    assert!(
        vectors.len() >= 10,
        "the labelled set must stay substantial"
    );

    for vector in vectors {
        let id = vector["id"].as_str().expect("id");
        let source = SourceObservation {
            readable: vector["source"]["readable"].as_bool().unwrap_or(false),
            byte_size: vector["source"]["byte_size"].as_u64().unwrap_or(0),
            inspection: inspection_from(
                vector["source"]["inspection"].as_str().expect("inspection"),
            ),
        };
        let audio = AudioObservation {
            supported_stream: vector["audio"]["supported_stream"]
                .as_bool()
                .unwrap_or(false),
            duration_ms: optional_u64(&vector["audio"]["duration_ms"]),
            decode_failed: vector["audio"]["decode_failed"].as_bool().unwrap_or(false),
        };
        let metadata = candidate_metadata(&vector["metadata"]);
        let admission = quality::evaluate(source, audio, &metadata, &AdmissionPolicy::reference());

        let expect = &vector["expect"];
        assert_eq!(
            admission.publishable,
            expect["publishable"].as_bool().expect("publishable"),
            "vector {id}: blockers {:?}",
            admission.blockers
        );
        let missing: Vec<String> = admission
            .missing_fields()
            .iter()
            .map(|field| field.as_str().to_owned())
            .collect();
        assert_eq!(
            missing,
            strings(&expect["missing_fields"]),
            "vector {id}: missing fields"
        );
        let mut blockers: Vec<String> = admission
            .blockers
            .iter()
            .map(|blocker| blocker.reason.as_str().to_owned())
            .collect();
        blockers.dedup();
        let mut expected = strings(&expect["blockers"]);
        expected.dedup();
        assert_eq!(blockers, expected, "vector {id}: blockers");
    }
}

#[test]
fn metadata_vectors_match_expectations() {
    let fixture = fixture();
    let policy = policy_from(&fixture["policy"]);
    for vector in fixture["metadata"].as_array().expect("metadata vectors") {
        let id = vector["id"].as_str().expect("id");
        let inputs: Vec<FieldScoreInput> = vector["inputs"]
            .as_array()
            .expect("inputs")
            .iter()
            .map(|input| FieldScoreInput {
                group: group_from(input["group"].as_str().expect("group")),
                trust: trust_from(input["trust"].as_str().expect("trust")),
                source: input["source"].as_str().map(source_from),
                conflict: input["conflict"].as_bool().unwrap_or(false),
            })
            .collect();
        let assessment = quality::assess_metadata(&inputs, &policy);
        assert_eq!(
            assessment.score,
            optional_u16(&vector["expect"]["score"]),
            "vector {id}: groups {:?}",
            assessment
                .groups
                .iter()
                .map(|group| (group.group.as_str(), group.awarded))
                .collect::<Vec<_>>()
        );
        let concerns: Vec<String> = assessment
            .concerns
            .iter()
            .map(|reason| reason.as_str().to_owned())
            .collect();
        assert_eq!(
            concerns,
            strings(&vector["expect"]["concerns"]),
            "vector {id}"
        );
        assert_ne!(
            assessment.score, None,
            "vector {id}: duplicate groups never inflate"
        );
        assert_eq!(
            assessment.status,
            quality::AssessmentStatus::Current,
            "vector {id}"
        );
    }
}

#[test]
fn audio_vectors_match_expectations() {
    let fixture = fixture();
    let policy = policy_from(&fixture["policy"]);
    for vector in fixture["audio"].as_array().expect("audio vectors") {
        let id = vector["id"].as_str().expect("id");
        let facts = audio_facts(&vector["facts"]);
        let assessment = quality::assess_audio(&facts, &policy);
        let expect = &vector["expect"];
        assert_eq!(
            assessment.eligible,
            expect["eligible"].as_bool().expect("eligible"),
            "vector {id}"
        );
        assert_eq!(
            assessment.score,
            optional_u16(&expect["score"]),
            "vector {id}: components {:?}",
            assessment.components
        );
        let concerns: Vec<String> = assessment
            .concerns
            .iter()
            .map(|reason| reason.as_str().to_owned())
            .collect();
        assert_eq!(concerns, strings(&expect["concerns"]), "vector {id}");
    }
}

#[test]
fn preferred_asset_vectors_match_expectations() {
    let fixture = fixture();
    for vector in fixture["preferred"].as_array().expect("preferred vectors") {
        let id = vector["id"].as_str().expect("id");
        let policy = policy_from(&vector["policy"]);
        let incumbent = if vector["incumbent"].is_null() {
            None
        } else {
            let facts = audio_facts(&vector["incumbent"]);
            Some(quality::assess_audio(&facts, &policy))
        };
        let candidate_facts = audio_facts(&vector["candidate"]);
        let candidate = quality::assess_audio(&candidate_facts, &policy);
        let decision = quality::decide_preferred(incumbent.as_ref(), &candidate, &policy);

        let expect = &vector["expect"];
        let expected_decision = expect["decision"].as_str().expect("decision");
        let actual = match decision {
            quality::PreferredDecision::SelectInitial { score } => {
                assert_eq!(
                    Some(score),
                    optional_u16(&expect["score"]),
                    "vector {id}: initial score"
                );
                "select_initial".to_owned()
            }
            quality::PreferredDecision::KeepIncumbent { reason } => {
                assert_eq!(
                    reason.as_str(),
                    expect["reason"].as_str().expect("reason"),
                    "vector {id}"
                );
                "keep_incumbent".to_owned()
            }
            quality::PreferredDecision::Upgrade {
                reason,
                margin_points,
            } => {
                assert_eq!(
                    reason.as_str(),
                    expect["reason"].as_str().expect("reason"),
                    "vector {id}"
                );
                assert_eq!(
                    Some(margin_points),
                    optional_u16(&expect["margin_points"]),
                    "vector {id}: margin"
                );
                "upgrade".to_owned()
            }
            quality::PreferredDecision::Review { reason } => {
                assert_eq!(
                    reason.as_str(),
                    expect["reason"].as_str().expect("reason"),
                    "vector {id}"
                );
                "review".to_owned()
            }
        };
        assert_eq!(actual, expected_decision, "vector {id}");
    }
}

#[test]
fn fixture_declares_the_reference_policy_and_uncalibrated_state() {
    let fixture = fixture();
    let policy = policy_from(&fixture["policy"]);
    assert_eq!(policy.revision, PolicyRevision::REFERENCE);
    assert!(
        !policy.automatic_upgrade_enabled,
        "the labelled set must not enable automatic upgrades before V23 calibration"
    );
    assert_eq!(
        fixture["registry_version"].as_u64(),
        Some(u64::from(quality::REGISTRY_VERSION))
    );
}
