//! Required facts, evidence masks and reason codes (S0-03 / MQS-01–MQS-09).
//!
//! A mask is a compact statement of *which independent facts were established*,
//! never a ranking. Two masks are incomparable unless the same registry version
//! produced them. Bit assignments are append-only within a registry version:
//! removing or renumbering a bit would silently change the meaning of stored
//! data, so a different meaning requires a new version and a recomputation.
//!
//! Bit 63 (the sign bit of a signed 64-bit integer) is never used. Masks cross
//! API/MQL/CLI boundaries as hexadecimal text, because a 63-bit integer is not a
//! safe JavaScript number.

use core::fmt;

/// Version of this flag registry. Stored with any persisted assessment.
pub const REGISTRY_VERSION: u16 = 1;

/// Total usable flag positions (0..=62); bit 63 is reserved because it is the
/// sign bit of a signed BIGINT.
pub const MAX_FLAG_BITS: u8 = 63;

/// An established or missing fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Fact {
    /// The source file is regular, readable and nonempty under verified custody.
    SourceReadable = 0,
    /// The container/structure passed the configured inspection level.
    AudioStructureValid = 1,
    /// A positive finite duration was measured.
    DurationKnown = 2,
    /// The Track title is valid display text.
    TrackTitleValid = 3,
    /// The Release-membership Track number is in 1..=5,000.
    TrackNumberValid = 4,
    /// The Release title is valid display text.
    ReleaseTitleValid = 5,
    /// The Release publication year is known and plausible.
    ReleaseYearValid = 6,
    /// Exactly one main Release Artist is resolved.
    MainArtistResolved = 7,
    /// At least one genuinely resolved Track Artist credit exists.
    TrackCreditResolved = 8,
    /// A decodability verification (not a header-only probe) passed.
    AudioDecodeVerified = 9,
    /// A normalized/selected output was verified against the accepted profile.
    OutputProfileVerified = 10,
    /// Typed external identity evidence exists (any provider family).
    ExternalIdentityPresent = 11,
    /// Artwork is selected and validated.
    ArtworkValid = 12,
    /// Canonical Genre assignments exist.
    GenresAssigned = 13,
}

impl Fact {
    /// Every fact, in bit order. Used by registry parity tests.
    pub const ALL: [Self; 14] = [
        Self::SourceReadable,
        Self::AudioStructureValid,
        Self::DurationKnown,
        Self::TrackTitleValid,
        Self::TrackNumberValid,
        Self::ReleaseTitleValid,
        Self::ReleaseYearValid,
        Self::MainArtistResolved,
        Self::TrackCreditResolved,
        Self::AudioDecodeVerified,
        Self::OutputProfileVerified,
        Self::ExternalIdentityPresent,
        Self::ArtworkValid,
        Self::GenresAssigned,
    ];

    /// The bit position of this fact.
    #[must_use]
    pub const fn bit(self) -> u8 {
        self as u8
    }

    /// Whether this fact is required for accepted publication.
    #[must_use]
    pub const fn is_required(self) -> bool {
        self.bit() <= Fact::TrackCreditResolved.bit()
    }

    /// Stable machine-readable name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::SourceReadable => "source_readable",
            Self::AudioStructureValid => "audio_structure_valid",
            Self::DurationKnown => "duration_known",
            Self::TrackTitleValid => "track_title_valid",
            Self::TrackNumberValid => "track_number_valid",
            Self::ReleaseTitleValid => "release_title_valid",
            Self::ReleaseYearValid => "release_year_valid",
            Self::MainArtistResolved => "main_artist_resolved",
            Self::TrackCreditResolved => "track_credit_resolved",
            Self::AudioDecodeVerified => "audio_decode_verified",
            Self::OutputProfileVerified => "output_profile_verified",
            Self::ExternalIdentityPresent => "external_identity_present",
            Self::ArtworkValid => "artwork_valid",
            Self::GenresAssigned => "genres_assigned",
        }
    }
}

/// The required-publication mask for [`REGISTRY_VERSION`] (0x1FF, bits 0–8).
#[must_use]
pub const fn required_mask() -> EvidenceMask {
    EvidenceMask((1_u64 << 9) - 1)
}

/// A set of established facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EvidenceMask(u64);

impl EvidenceMask {
    /// The empty mask.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Build a mask from a raw value, rejecting the sign bit and unknown bits.
    ///
    /// # Errors
    /// Returns [`MaskError`] for values that would exceed this registry (bit 63
    /// or any bit this registry does not define).
    pub fn from_raw(raw: u64) -> Result<Self, MaskError> {
        if raw >> MAX_FLAG_BITS != 0 {
            return Err(MaskError::SignBitSet { raw });
        }
        let known = Fact::ALL
            .iter()
            .fold(0_u64, |acc, fact| acc | (1 << fact.bit()));
        if raw & !known != 0 {
            return Err(MaskError::UnknownBits {
                raw,
                unknown: raw & !known,
            });
        }
        Ok(Self(raw))
    }

    /// Parse the hexadecimal text used at API/MQL/CLI boundaries.
    ///
    /// # Errors
    /// Returns [`MaskError::Malformed`] for non-hexadecimal or oversized input,
    /// or the same errors as [`Self::from_raw`].
    pub fn parse_hex(input: &str) -> Result<Self, MaskError> {
        let trimmed = input.trim();
        let digits = trimmed
            .strip_prefix("0x")
            .or_else(|| trimmed.strip_prefix("0X"))
            .unwrap_or(trimmed);
        if digits.is_empty() || digits.len() > 16 {
            return Err(MaskError::Malformed {
                input: trimmed.chars().take(32).collect(),
            });
        }
        let raw = u64::from_str_radix(digits, 16).map_err(|_| MaskError::Malformed {
            input: trimmed.chars().take(32).collect(),
        })?;
        Self::from_raw(raw)
    }

    /// Add one fact.
    #[must_use]
    pub fn with(self, fact: Fact) -> Self {
        Self(self.0 | (1_u64 << fact.bit()))
    }

    /// Whether one fact is established.
    #[must_use]
    pub fn contains(self, fact: Fact) -> bool {
        self.0 & (1_u64 << fact.bit()) != 0
    }

    /// Mask of facts present in both sides.
    #[must_use]
    pub fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    /// Mask of facts present in either side.
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Facts required by `required` but missing from `self`.
    #[must_use]
    pub fn missing_from(self, required: Self) -> Self {
        Self(required.0 & !self.0)
    }

    /// Whether every required fact is present. This alone is **not** a publish
    /// authorization: identity, blocking concerns and publication checks also
    /// apply (see `admission::evaluate`).
    #[must_use]
    pub fn satisfies(self, required: Self) -> bool {
        self.missing_from(required) == Self::empty()
    }

    /// The raw value for a parameterized BIGINT column. Always nonnegative and
    /// below 2^63.
    #[must_use]
    pub fn raw(self) -> u64 {
        self.0
    }

    /// Lowercase hexadecimal text (no `0x` prefix), the safe boundary form.
    #[must_use]
    pub fn to_hex(self) -> String {
        format!("{:x}", self.0)
    }

    /// The fact names this mask establishes, in bit order.
    #[must_use]
    pub fn names(self) -> Vec<&'static str> {
        Fact::ALL
            .iter()
            .filter(|fact| self.contains(**fact))
            .map(|fact| fact.name())
            .collect()
    }
}

impl fmt::Display for EvidenceMask {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "0x{:x}", self.0)
    }
}

/// Rejection reasons for a mask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaskError {
    /// Bit 63 is not a usable fact position.
    SignBitSet {
        /// The rejected raw value.
        raw: u64,
    },
    /// A bit this registry version does not define was set.
    UnknownBits {
        /// The rejected raw value.
        raw: u64,
        /// The undefined bits.
        unknown: u64,
    },
    /// The input was not hexadecimal text.
    Malformed {
        /// The rejected input, bounded for logging.
        input: String,
    },
}

impl fmt::Display for MaskError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SignBitSet { raw } => write!(
                formatter,
                "mask {raw} uses bit 63, which is reserved for the BIGINT sign"
            ),
            Self::UnknownBits { raw, unknown } => write!(
                formatter,
                "mask {raw} sets bits {unknown:#x}, which registry v{REGISTRY_VERSION} does not define"
            ),
            Self::Malformed { input } => {
                write!(formatter, "mask {input:?} is not hexadecimal")
            }
        }
    }
}

impl core::error::Error for MaskError {}

/// Where a fact's evidence came from.
///
/// Source identity stays separate from the mask: a mask says *what* was
/// established, this says *which evidence* established it. Provider presence is
/// not itself a quality fact, and a provider plus its own local mirror is not
/// independent corroboration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EvidenceSource {
    /// The source file name.
    FileName,
    /// A parent directory name.
    Directory,
    /// Embedded tags.
    Tags,
    /// An NFO sidecar.
    Nfo,
    /// A CUE sheet.
    Cue,
    /// An M3U/M3U8 playlist.
    M3u,
    /// An SFV checksum inventory.
    Sfv,
    /// The validated Melodee Catalog itself.
    Catalog,
    /// A local MusicBrainz-derived snapshot.
    LocalMusicBrainz,
    /// An approved online provider.
    Provider(ProviderFamily),
    /// An authorized editor decision or lock.
    Editorial,
    /// An AIR suggestion (never independent proof).
    AirSuggestion,
}

impl EvidenceSource {
    /// Whether this source is a validated Melodee Catalog decision.
    #[must_use]
    pub fn is_catalog(self) -> bool {
        self == Self::Catalog
    }

    /// Whether this source is an authorized editorial decision.
    #[must_use]
    pub fn is_editorial(self) -> bool {
        self == Self::Editorial
    }

    /// Whether this source is an AI suggestion rather than evidence.
    #[must_use]
    pub fn is_ai_suggestion(self) -> bool {
        self == Self::AirSuggestion
    }

    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FileName => "file_name",
            Self::Directory => "directory",
            Self::Tags => "tags",
            Self::Nfo => "nfo",
            Self::Cue => "cue",
            Self::M3u => "m3u",
            Self::Sfv => "sfv",
            Self::Catalog => "catalog",
            Self::LocalMusicBrainz => "local_musicbrainz",
            Self::Provider(family) => family.as_str(),
            Self::Editorial => "editorial",
            Self::AirSuggestion => "air_suggestion",
        }
    }
}

/// Distinct online metadata families. Two calls to the same family are one
/// source for independence purposes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProviderFamily {
    /// `MusicBrainz` web service.
    MusicBrainz,
    /// Apple iTunes Search/Lookup.
    ITunes,
    /// Spotify.
    Spotify,
    /// Another approved provider.
    Other,
}

impl ProviderFamily {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MusicBrainz => "provider_musicbrainz",
            Self::ITunes => "provider_itunes",
            Self::Spotify => "provider_spotify",
            Self::Other => "provider_other",
        }
    }
}

/// Stable machine-readable reasons for a decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReasonCode {
    /// A required fact was not established.
    RequiredFieldMissing,
    /// Track/Artist/Release identity is unresolved.
    IdentityUnresolved,
    /// The bytes were already known and reused.
    ExactBytesReused,
    /// An equivalent candidate was not preferred.
    EquivalentPreferredRetained,
    /// A verified candidate became the preferred asset.
    PreferredUpgradeVerified,
    /// Quality evidence did not establish an improvement.
    QualityTieRetained,
    /// An explicit lock kept the incumbent value or asset.
    LockedFieldRetained,
    /// Source lineage is not established.
    SourceLineageUnknown,
    /// Verification of normalized output failed.
    OutputValidationFailed,
    /// Input audio is invalid or not decodable under policy.
    AudioInvalid,
    /// The content class is deliberately excluded from the music catalog
    /// (spoken word: audiobooks and radio plays, ADR-0079).
    ContentExcluded,
    /// Evidence contradicted an accepted value.
    ContradictoryField,
    /// The assessment predates the current policy or input revision.
    AssessmentStale,
    /// The policy is a reference rubric that has not been calibrated.
    PolicyNotCalibrated,
    /// Evidence is insufficient to choose without review.
    ReviewRequired,
    /// Measured clipping was detected in the audio evidence.
    ClippingDetected,
    /// Reported playback evidence is insufficient to qualify as a play.
    PlaybackEvidenceInsufficient,
}

impl ReasonCode {
    /// Stable wire name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RequiredFieldMissing => "required_field_missing",
            Self::IdentityUnresolved => "identity_unresolved",
            Self::ExactBytesReused => "exact_bytes_reused",
            Self::EquivalentPreferredRetained => "equivalent_preferred_retained",
            Self::PreferredUpgradeVerified => "preferred_upgrade_verified",
            Self::QualityTieRetained => "quality_tie_retained",
            Self::LockedFieldRetained => "locked_field_retained",
            Self::SourceLineageUnknown => "source_lineage_unknown",
            Self::OutputValidationFailed => "output_validation_failed",
            Self::AudioInvalid => "audio_invalid",
            Self::ContentExcluded => "content_excluded",
            Self::ContradictoryField => "contradictory_field",
            Self::AssessmentStale => "assessment_stale",
            Self::PolicyNotCalibrated => "policy_not_calibrated",
            Self::ReviewRequired => "review_required",
            Self::ClippingDetected => "clipping_detected",
            Self::PlaybackEvidenceInsufficient => "playback_evidence_insufficient",
        }
    }
}

impl fmt::Display for ReasonCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn required_mask_is_the_documented_0x1ff() {
        assert_eq!(required_mask().raw(), 0x1FF);
        assert_eq!(required_mask().to_hex(), "1ff");
        let required: Vec<_> = Fact::ALL.iter().filter(|f| f.is_required()).collect();
        assert_eq!(required.len(), 9);
    }

    #[test]
    fn bits_are_unique_and_append_only_ordered() {
        let mut seen = 0_u64;
        for (index, fact) in Fact::ALL.iter().enumerate() {
            assert_eq!(usize::from(fact.bit()), index, "bit order must match ALL");
            let bit = 1_u64 << fact.bit();
            assert_eq!(seen & bit, 0, "duplicate bit for {}", fact.name());
            seen |= bit;
        }
        assert_eq!(
            seen,
            required_mask().raw() | (seen & !required_mask().raw())
        );
    }

    #[test]
    fn mask_arithmetic_and_missing_facts() {
        let present = EvidenceMask::empty()
            .with(Fact::SourceReadable)
            .with(Fact::DurationKnown);
        assert!(present.contains(Fact::DurationKnown));
        assert!(!present.contains(Fact::TrackTitleValid));

        let missing = present.missing_from(required_mask());
        assert!(missing.contains(Fact::TrackTitleValid));
        assert!(!missing.contains(Fact::DurationKnown));
        assert!(!present.satisfies(required_mask()));

        let complete = EvidenceMask::from_raw(required_mask().raw()).expect("valid");
        assert!(complete.satisfies(required_mask()));
    }

    #[test]
    fn sign_bit_and_unknown_bits_are_rejected() {
        assert!(matches!(
            EvidenceMask::from_raw(1_u64 << 63),
            Err(MaskError::SignBitSet { .. })
        ));
        assert!(matches!(
            EvidenceMask::from_raw(1_u64 << 20),
            Err(MaskError::UnknownBits { .. })
        ));
        assert!(matches!(
            EvidenceMask::parse_hex("1ff"),
            Ok(mask) if mask == required_mask()
        ));
        assert!(matches!(
            EvidenceMask::parse_hex("zz"),
            Err(MaskError::Malformed { .. })
        ));
    }

    #[test]
    fn masks_have_stable_text_forms() {
        let mask = EvidenceMask::empty()
            .with(Fact::SourceReadable)
            .with(Fact::TrackCreditResolved);
        assert_eq!(mask.to_hex(), "101");
        assert_eq!(mask.to_string(), "0x101");
        assert_eq!(
            EvidenceMask::parse_hex(&mask.to_hex()).expect("round trip"),
            mask
        );
        assert_eq!(
            mask.names(),
            vec!["source_readable", "track_credit_resolved"]
        );
    }

    #[test]
    fn ai_suggestions_are_not_catalog_evidence() {
        assert!(!EvidenceSource::AirSuggestion.is_catalog());
        assert!(EvidenceSource::AirSuggestion.is_ai_suggestion());
        assert!(EvidenceSource::Catalog.is_catalog());
        assert!(EvidenceSource::Editorial.is_editorial());
    }
}
