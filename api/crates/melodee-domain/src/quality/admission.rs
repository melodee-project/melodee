//! Admission: required facts, typed status and stable blockers (MQS-01–MQS-05).
//!
//! Admission answers one question: may this input, with this accepted context, be
//! published? It is independent of quality scoring and of identity confidence. A
//! high score never bypasses a missing required fact, and a complete mask never
//! authorizes publication on its own — the mask only states which facts were
//! established.

use crate::credit::TrackCredits;
use crate::ids::ArtistId;
use crate::membership::TrackNumber;
use crate::quality::registry::{EvidenceMask, EvidenceSource, Fact, ReasonCode, required_mask};
use crate::release::ReleaseYear;
use crate::text::DisplayText;

/// How thoroughly the audio was inspected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum InspectionLevel {
    /// Only the container header was read. Cannot prove decodability.
    HeaderProbe,
    /// A bounded probe of stream properties and duration.
    BoundedProbe,
    /// A full decode (or equivalent) completed and matched expectations.
    FullDecode,
}

impl InspectionLevel {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::HeaderProbe => "header_probe",
            Self::BoundedProbe => "bounded_probe",
            Self::FullDecode => "full_decode",
        }
    }
}

/// Status of one fact. Missing and contradictory are different problems and are
/// never collapsed into "the bit is unset".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactStatus {
    /// Established from the named evidence.
    Verified,
    /// Not established; the input simply did not supply it.
    Missing,
    /// Evidence disagrees with an accepted value or with itself.
    Contradictory,
    /// Not evaluated (for example, an inspection step was skipped).
    NotEvaluated,
}

/// One fact with its status and, when verified, its evidence source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactObservation {
    fact: Fact,
    status: FactStatus,
    source: Option<EvidenceSource>,
}

/// Rejection reasons for constructing a fact observation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObservationError {
    /// A verified fact must name the evidence that established it.
    VerifiedWithoutSource {
        /// The fact.
        fact: Fact,
    },
    /// Only verified facts carry a source.
    SourceOnUnverifiedFact {
        /// The fact.
        fact: Fact,
    },
}

impl core::fmt::Display for ObservationError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::VerifiedWithoutSource { fact } => write!(
                formatter,
                "fact {} is verified but names no evidence source",
                fact.name()
            ),
            Self::SourceOnUnverifiedFact { fact } => write!(
                formatter,
                "fact {} carries a source but is not verified",
                fact.name()
            ),
        }
    }
}

impl core::error::Error for ObservationError {}

impl FactObservation {
    /// A verified fact attributed to one evidence source.
    #[must_use]
    pub fn verified(fact: Fact, source: EvidenceSource) -> Self {
        Self {
            fact,
            status: FactStatus::Verified,
            source: Some(source),
        }
    }

    /// A fact the input did not establish.
    #[must_use]
    pub fn missing(fact: Fact) -> Self {
        Self {
            fact,
            status: FactStatus::Missing,
            source: None,
        }
    }

    /// A fact contradicted by evidence.
    #[must_use]
    pub fn contradictory(fact: Fact, source: EvidenceSource) -> Self {
        Self {
            fact,
            status: FactStatus::Contradictory,
            source: Some(source),
        }
    }

    /// A fact that was not evaluated.
    #[must_use]
    pub fn not_evaluated(fact: Fact) -> Self {
        Self {
            fact,
            status: FactStatus::NotEvaluated,
            source: None,
        }
    }

    /// The fact.
    #[must_use]
    pub fn fact(&self) -> Fact {
        self.fact
    }

    /// Its status.
    #[must_use]
    pub fn status(&self) -> FactStatus {
        self.status
    }

    /// Its evidence source, when one applies.
    #[must_use]
    pub fn source(&self) -> Option<EvidenceSource> {
        self.source
    }
}

/// The fields a blocker refers to, for review queues and diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FieldName {
    /// Track title.
    TrackTitle,
    /// Release-membership Track number.
    TrackNumber,
    /// Release title.
    ReleaseTitle,
    /// Release publication year.
    ReleaseYear,
    /// Main Release Artist.
    MainArtist,
    /// Track Artist credits.
    TrackCredits,
    /// Audio stream/structure.
    Audio,
    /// Measured duration.
    Duration,
}

impl FieldName {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TrackTitle => "track_title",
            Self::TrackNumber => "track_number",
            Self::ReleaseTitle => "release_title",
            Self::ReleaseYear => "release_year",
            Self::MainArtist => "main_artist",
            Self::TrackCredits => "track_credits",
            Self::Audio => "audio",
            Self::Duration => "duration",
        }
    }

    /// The required fact this field establishes.
    #[must_use]
    pub fn fact(self) -> Option<Fact> {
        match self {
            Self::TrackTitle => Some(Fact::TrackTitleValid),
            Self::TrackNumber => Some(Fact::TrackNumberValid),
            Self::ReleaseTitle => Some(Fact::ReleaseTitleValid),
            Self::ReleaseYear => Some(Fact::ReleaseYearValid),
            Self::MainArtist => Some(Fact::MainArtistResolved),
            Self::TrackCredits => Some(Fact::TrackCreditResolved),
            Self::Audio => Some(Fact::AudioStructureValid),
            Self::Duration => Some(Fact::DurationKnown),
        }
    }
}

/// One reason admission was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocker {
    /// Stable reason code.
    pub reason: ReasonCode,
    /// The affected field, when one applies.
    pub field: Option<FieldName>,
}

impl Blocker {
    fn new(reason: ReasonCode, field: Option<FieldName>) -> Self {
        Self { reason, field }
    }
}

/// Observed source custody and inspection facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceObservation {
    /// The file is regular, readable and under verified custody.
    pub readable: bool,
    /// Measured size in bytes.
    pub byte_size: u64,
    /// How far the inspection went.
    pub inspection: InspectionLevel,
}

/// Observed audio structure facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioObservation {
    /// At least one supported playable audio stream was found.
    pub supported_stream: bool,
    /// Measured duration in milliseconds, when positive and finite.
    pub duration_ms: Option<u64>,
    /// A decode/verification step failed (truncation, corruption, empty output).
    pub decode_failed: bool,
}

/// Candidate metadata, using validated domain values.
///
/// A value that cannot be constructed ([`DisplayText`], [`TrackNumber`],
/// [`ReleaseYear`]) is `None` here; the type system already refused the invalid
/// input, so admission never has to sanitize it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateMetadata {
    /// Track title.
    pub title: Option<DisplayText>,
    /// Release-membership position.
    pub track_number: Option<TrackNumber>,
    /// Release title.
    pub release_title: Option<DisplayText>,
    /// Release original year.
    pub release_year: Option<ReleaseYear>,
    /// Resolved main Release Artist.
    pub main_artist: Option<ArtistId>,
    /// Structured Track credits.
    pub credits: TrackCredits,
    /// Fields whose evidence contradicts another observation.
    pub contradictory_fields: Vec<FieldName>,
}

impl CandidateMetadata {
    /// Empty metadata (identity and required fields unresolved).
    #[must_use]
    pub fn empty() -> Self {
        Self {
            title: None,
            track_number: None,
            release_title: None,
            release_year: None,
            main_artist: None,
            credits: TrackCredits::new(Vec::new()).expect("empty credits are structurally valid"),
            contradictory_fields: Vec::new(),
        }
    }
}

/// Admission policy: what inspection level is mandatory and whether the output
/// profile must be verified before publication.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdmissionPolicy {
    /// Minimum inspection level for accepted publication.
    pub required_inspection: InspectionLevel,
    /// Whether a normalized output must be verified separately.
    pub require_output_verification: bool,
}

impl AdmissionPolicy {
    /// The reference policy: bounded probe, output verified when normalized.
    #[must_use]
    pub const fn reference() -> Self {
        Self {
            required_inspection: InspectionLevel::BoundedProbe,
            require_output_verification: true,
        }
    }
}

/// The evaluated admission result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Admission {
    /// Facts that were established.
    pub mask: EvidenceMask,
    /// Facts required for publication under this registry.
    pub required: EvidenceMask,
    /// Whether this input may be published.
    pub publishable: bool,
    /// Stable blockers, in a deterministic order.
    pub blockers: Vec<Blocker>,
    /// Non-blocking concerns (for example unknown lineage is not an admission
    /// concern, but contradictory optional evidence is).
    pub concerns: Vec<ReasonCode>,
}

impl Admission {
    /// Required fields the input did not establish.
    #[must_use]
    pub fn missing_fields(&self) -> Vec<FieldName> {
        let missing = self.mask.missing_from(self.required);
        [
            FieldName::Audio,
            FieldName::Duration,
            FieldName::TrackTitle,
            FieldName::TrackNumber,
            FieldName::ReleaseTitle,
            FieldName::ReleaseYear,
            FieldName::MainArtist,
            FieldName::TrackCredits,
        ]
        .into_iter()
        .filter(|field| field.fact().is_some_and(|fact| missing.contains(fact)))
        .collect()
    }
}

/// Build the fact set for one candidate and decide admission.
#[must_use]
pub fn evaluate(
    source: SourceObservation,
    audio: AudioObservation,
    metadata: &CandidateMetadata,
    policy: &AdmissionPolicy,
) -> Admission {
    let facts = collect_facts(source, audio, metadata, *policy);
    let mut mask = EvidenceMask::empty();
    for observation in &facts {
        if observation.status == FactStatus::Verified {
            mask = mask.with(observation.fact);
        }
    }
    let blockers = collect_blockers(mask, audio, metadata);
    let publishable = blockers.is_empty();
    Admission {
        mask,
        required: required_mask(),
        publishable,
        blockers,
        concerns: Vec::new(),
    }
}

fn collect_facts(
    source: SourceObservation,
    audio: AudioObservation,
    metadata: &CandidateMetadata,
    policy: AdmissionPolicy,
) -> Vec<FactObservation> {
    let mut facts: Vec<FactObservation> = Vec::new();

    if source.readable && source.byte_size > 0 {
        facts.push(FactObservation::verified(
            Fact::SourceReadable,
            EvidenceSource::FileName,
        ));
    } else {
        facts.push(FactObservation::missing(Fact::SourceReadable));
    }

    if audio.decode_failed {
        // A stream header can look supported while a bounded/full decode fails
        // (truncated or corrupt frames). That contradicts the audio fact; it must
        // not leave the required bit set because a later score or mask check would
        // then authorize publication of unproven audio.
        facts.push(FactObservation::contradictory(
            Fact::AudioStructureValid,
            EvidenceSource::Tags,
        ));
    } else if audio.supported_stream && source.inspection >= policy.required_inspection {
        facts.push(FactObservation::verified(
            Fact::AudioStructureValid,
            EvidenceSource::Tags,
        ));
    } else if audio.supported_stream {
        // Present but not inspected to the policy level.
        facts.push(FactObservation::not_evaluated(Fact::AudioStructureValid));
    } else {
        facts.push(FactObservation::missing(Fact::AudioStructureValid));
    }

    if audio.supported_stream && audio.duration_ms.is_some_and(|value| value > 0) {
        facts.push(FactObservation::verified(
            Fact::DurationKnown,
            EvidenceSource::Tags,
        ));
    } else {
        facts.push(FactObservation::missing(Fact::DurationKnown));
    }

    facts.push(optional_fact(
        metadata.title.is_some(),
        Fact::TrackTitleValid,
        EvidenceSource::FileName,
    ));
    facts.push(optional_fact(
        metadata.track_number.is_some(),
        Fact::TrackNumberValid,
        EvidenceSource::FileName,
    ));
    facts.push(optional_fact(
        metadata.release_title.is_some(),
        Fact::ReleaseTitleValid,
        EvidenceSource::Tags,
    ));
    facts.push(optional_fact(
        metadata.release_year.is_some(),
        Fact::ReleaseYearValid,
        EvidenceSource::Tags,
    ));
    facts.push(optional_fact(
        metadata.main_artist.is_some(),
        Fact::MainArtistResolved,
        EvidenceSource::Tags,
    ));
    facts.push(optional_fact(
        metadata.credits.has_performance_credit(),
        Fact::TrackCreditResolved,
        EvidenceSource::Tags,
    ));
    facts
}

fn collect_blockers(
    mask: EvidenceMask,
    audio: AudioObservation,
    metadata: &CandidateMetadata,
) -> Vec<Blocker> {
    let mut blockers: Vec<Blocker> = Vec::new();
    for field in &metadata.contradictory_fields {
        blockers.push(Blocker::new(ReasonCode::ContradictoryField, Some(*field)));
    }
    if !mask.contains(Fact::SourceReadable) {
        blockers.push(Blocker::new(ReasonCode::RequiredFieldMissing, None));
    }
    if audio.decode_failed {
        blockers.push(Blocker::new(
            ReasonCode::AudioInvalid,
            Some(FieldName::Audio),
        ));
    }
    for field in [
        FieldName::Audio,
        FieldName::Duration,
        FieldName::TrackTitle,
        FieldName::TrackNumber,
        FieldName::ReleaseTitle,
        FieldName::ReleaseYear,
        FieldName::MainArtist,
        FieldName::TrackCredits,
    ] {
        if field.fact().is_some_and(|fact| {
            !mask.contains(fact) && !blockers.iter().any(|blocker| blocker.field == Some(field))
        }) {
            blockers.push(Blocker::new(ReasonCode::RequiredFieldMissing, Some(field)));
        }
    }
    if metadata.main_artist.is_none() {
        blockers.push(Blocker::new(
            ReasonCode::IdentityUnresolved,
            Some(FieldName::MainArtist),
        ));
    }
    blockers
}

fn optional_fact(present: bool, fact: Fact, source: EvidenceSource) -> FactObservation {
    if present {
        FactObservation::verified(fact, source)
    } else {
        FactObservation::missing(fact)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credit::{CreditPosition, CreditRole, TrackCredit};
    use crate::ids::ArtistId;
    use crate::text::DisplayText;

    fn credits(artist: ArtistId) -> TrackCredits {
        TrackCredits::new(vec![TrackCredit::new(
            artist,
            CreditRole::PrimaryArtist,
            CreditPosition::new(1).expect("position"),
            None,
        )])
        .expect("valid credit set")
    }

    fn metadata() -> CandidateMetadata {
        CandidateMetadata {
            title: Some(DisplayText::parse("Suzanne").expect("title")),
            track_number: Some(TrackNumber::new(1).expect("position")),
            release_title: Some(DisplayText::parse("Suzanne Vega").expect("title")),
            release_year: Some(ReleaseYear::year_only(1985, 2026).expect("year")),
            main_artist: Some(ArtistId::new(3).expect("key")),
            credits: credits(ArtistId::new(3).expect("key")),
            contradictory_fields: Vec::new(),
        }
    }

    fn source() -> SourceObservation {
        SourceObservation {
            readable: true,
            byte_size: 4_096,
            inspection: InspectionLevel::BoundedProbe,
        }
    }

    fn audio() -> AudioObservation {
        AudioObservation {
            supported_stream: true,
            duration_ms: Some(182_000),
            decode_failed: false,
        }
    }

    #[test]
    fn complete_valid_input_is_publishable_with_the_full_required_mask() {
        let admission = evaluate(
            source(),
            audio(),
            &metadata(),
            &AdmissionPolicy::reference(),
        );
        assert!(admission.publishable, "{:?}", admission.blockers);
        assert!(admission.mask.satisfies(admission.required));
        assert_eq!(admission.missing_fields(), Vec::new());
        assert_eq!(admission.mask.raw(), 0x1FF);
    }

    #[test]
    fn zero_byte_and_mislabeled_inputs_are_not_publishable() {
        let admission = evaluate(
            SourceObservation {
                readable: true,
                byte_size: 0,
                inspection: InspectionLevel::BoundedProbe,
            },
            AudioObservation {
                supported_stream: false,
                duration_ms: None,
                decode_failed: false,
            },
            &CandidateMetadata::empty(),
            &AdmissionPolicy::reference(),
        );
        assert!(!admission.publishable);
        assert!(
            admission
                .blockers
                .iter()
                .any(|blocker| blocker.field == Some(FieldName::Audio))
        );
        assert!(
            admission
                .blockers
                .iter()
                .any(|blocker| blocker.reason == ReasonCode::IdentityUnresolved)
        );
    }

    #[test]
    fn header_only_inspection_does_not_establish_the_audio_fact() {
        let admission = evaluate(
            SourceObservation {
                readable: true,
                byte_size: 1_024,
                inspection: InspectionLevel::HeaderProbe,
            },
            audio(),
            &metadata(),
            &AdmissionPolicy::reference(),
        );
        assert!(!admission.publishable);
        assert!(!admission.mask.contains(Fact::AudioStructureValid));
    }

    #[test]
    fn decode_failure_blocks_even_with_complete_metadata() {
        let admission = evaluate(
            source(),
            AudioObservation {
                supported_stream: true,
                duration_ms: Some(10),
                decode_failed: true,
            },
            &metadata(),
            &AdmissionPolicy::reference(),
        );
        assert!(!admission.publishable);
        assert!(
            admission
                .blockers
                .iter()
                .any(|blocker| blocker.reason == ReasonCode::AudioInvalid)
        );
    }

    #[test]
    fn contradictory_evidence_blocks_publication() {
        let mut metadata = metadata();
        metadata.contradictory_fields.push(FieldName::ReleaseYear);
        let admission = evaluate(source(), audio(), &metadata, &AdmissionPolicy::reference());
        assert!(!admission.publishable);
        assert!(
            admission
                .blockers
                .iter()
                .any(|blocker| blocker.reason == ReasonCode::ContradictoryField
                    && blocker.field == Some(FieldName::ReleaseYear))
        );
    }

    #[test]
    fn missing_optional_quality_facts_do_not_block() {
        let mut metadata = metadata();
        metadata.contradictory_fields.clear();
        let admission = evaluate(source(), audio(), &metadata, &AdmissionPolicy::reference());
        // Artwork, genres and external identity are optional enrichment.
        assert!(!admission.mask.contains(Fact::ArtworkValid));
        assert!(admission.publishable);
    }

    #[test]
    fn missing_year_and_credits_are_reported_separately() {
        let mut metadata = metadata();
        metadata.release_year = None;
        metadata.credits = TrackCredits::new(Vec::new()).expect("empty");
        let admission = evaluate(source(), audio(), &metadata, &AdmissionPolicy::reference());
        let missing = admission.missing_fields();
        assert!(missing.contains(&FieldName::ReleaseYear));
        assert!(missing.contains(&FieldName::TrackCredits));
        assert!(!missing.contains(&FieldName::TrackTitle));
    }

    #[test]
    fn verified_fact_requires_an_evidence_source() {
        let observation = FactObservation::verified(Fact::TrackTitleValid, EvidenceSource::Tags);
        assert_eq!(observation.source(), Some(EvidenceSource::Tags));
        assert_eq!(observation.status(), FactStatus::Verified);
        assert_eq!(
            FactObservation::missing(Fact::DurationKnown).status(),
            FactStatus::Missing
        );
    }
}
