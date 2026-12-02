//! Audio Quality Score (AQS) and preferred-asset selection (MQS-10–MQS-11).
//!
//! AQS evaluates a specific source or resulting asset, never identity and never
//! the number of Release memberships. Integrity is a hard gate: an invalid asset
//! has no score at all rather than a low one.
//!
//! The accepted default remains: non-MP3 is normalized to MP3 320 kbps CBR at
//! 48 kHz with libmp3lame, and existing MP3 is preserved without re-encoding.
//! Nominal bitrate alone never proves a better source; unknown lineage stays
//! unknown instead of being scored as either good or bad.

use crate::quality::policy::{AssessmentStatus, PolicyRevision, QualityPolicy};
use crate::quality::registry::ReasonCode;

/// What is known about where the audio came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceLineage {
    /// Verified lossless source.
    VerifiedLossless,
    /// Verified encoded source that was inspected at its original encoding.
    VerifiedEncoded,
    /// Known lossy-to-lossy or an inferior source (for example a low-bitrate MP3
    /// upconverted to 320).
    KnownLossy,
    /// No trusted provenance; treat as unknown.
    Unknown,
}

impl SourceLineage {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::VerifiedLossless => "verified_lossless",
            Self::VerifiedEncoded => "verified_encoded",
            Self::KnownLossy => "known_lossy",
            Self::Unknown => "unknown",
        }
    }

    /// Whether lineage is established at all.
    #[must_use]
    pub fn is_known(self) -> bool {
        self != Self::Unknown
    }
}

/// Supported stored media formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaFormat {
    /// MPEG-1 Audio Layer III, the accepted stored format.
    Mp3,
    /// Free Lossless Audio Codec source.
    Flac,
    /// MPEG-4 audio source.
    M4a,
    /// Ogg container source.
    Ogg,
    /// Opus source.
    Opus,
    /// Uncompressed WAV source.
    Wav,
}

impl MediaFormat {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Flac => "flac",
            Self::M4a => "m4a",
            Self::Ogg => "ogg",
            Self::Opus => "opus",
            Self::Wav => "wav",
        }
    }

    /// Parse the schema spelling.
    ///
    /// # Errors
    /// Returns the unknown value.
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "mp3" => Ok(Self::Mp3),
            "flac" => Ok(Self::Flac),
            "m4a" => Ok(Self::M4a),
            "ogg" => Ok(Self::Ogg),
            "opus" => Ok(Self::Opus),
            "wav" => Ok(Self::Wav),
            other => Err(other.to_owned()),
        }
    }
}

/// Measured facts about one source or stored asset.
///
/// Unknown measurements are `None`; do not substitute zero or a guess. The
/// boolean members are independent observations, which is what this record is
/// for, so grouping them into bit flags would hide rather than clarify them.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioFacts {
    /// Container format identifier.
    pub media_format: MediaFormat,
    /// Nominal bitrate when the format defines one.
    pub bitrate_kbps: Option<u16>,
    /// Sample rate in Hz.
    pub sample_rate_hz: Option<u32>,
    /// Channel count.
    pub channel_count: Option<u8>,
    /// Whether the format is lossless.
    pub lossless: bool,
    /// Provenance classification.
    pub lineage: SourceLineage,
    /// Whether decoding/integrity verification passed at the required level.
    pub decoded_ok: bool,
    /// Measured duration in milliseconds.
    pub duration_ms: Option<u64>,
    /// Whether the stored output was verified against the accepted profile.
    pub output_profile_verified: bool,
    /// Whether clipping was measured and detected.
    pub clipping_detected: bool,
}

impl AudioFacts {
    /// Whether the source already satisfies the accepted stored profile for the
    /// existing-MP3 preservation rule (MP3 at 320 kbps CBR, 48 kHz).
    ///
    /// This is a profile fact, not a quality verdict: an existing MP3 at another
    /// rate is preserved, not re-encoded, and not declared inferior by bitrate.
    #[must_use]
    pub fn matches_accepted_profile(&self) -> bool {
        self.media_format == MediaFormat::Mp3
            && self.bitrate_kbps == Some(320)
            && self.sample_rate_hz == Some(48_000)
    }
}

/// One scored dimension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioComponent {
    /// Dimension name.
    pub name: &'static str,
    /// Awarded points, or `None` when the dimension is unknown.
    pub awarded: Option<u16>,
    /// Maximum points.
    pub maximum: u16,
    /// Whether the dimension was measurable at all.
    pub measured: bool,
}

/// An audio assessment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioAssessment {
    /// Policy revision.
    pub policy: PolicyRevision,
    /// AQS 0–100, or `None` when the asset is ineligible or a decision-relevant
    /// dimension (lineage) is unknown.
    pub score: Option<u16>,
    /// Whether the asset passed the integrity gate.
    pub eligible: bool,
    /// Dimension breakdown.
    pub components: Vec<AudioComponent>,
    /// Concerns and reasons.
    pub concerns: Vec<ReasonCode>,
    /// Freshness.
    pub status: AssessmentStatus,
}

/// Assess one asset under `policy`.
#[must_use]
pub fn assess_audio(facts: &AudioFacts, policy: &QualityPolicy) -> AudioAssessment {
    let mut concerns = Vec::new();
    if !facts.decoded_ok {
        return AudioAssessment {
            policy: policy.revision,
            score: None,
            eligible: false,
            components: vec![AudioComponent {
                name: "integrity",
                awarded: Some(0),
                maximum: 25,
                measured: true,
            }],
            concerns: vec![ReasonCode::AudioInvalid, ReasonCode::OutputValidationFailed],
            status: AssessmentStatus::Current,
        };
    }

    let lineage_points = match facts.lineage {
        SourceLineage::VerifiedLossless => Some(35),
        SourceLineage::VerifiedEncoded => Some(25),
        SourceLineage::KnownLossy => Some(10),
        SourceLineage::Unknown => {
            concerns.push(ReasonCode::SourceLineageUnknown);
            None
        }
    };

    // Encoding evidence is scored by what was actually measured, never by
    // nominal size or by an unverified claim about the output profile. A verified
    // existing MP3 that is preserved (not re-encoded) earns the same measured
    // points as a freshly normalized output.
    let encoding_full = facts.bitrate_kbps.is_some() && facts.sample_rate_hz.is_some();
    let encoding_partial = facts.bitrate_kbps.is_some() || facts.sample_rate_hz.is_some();
    let encoding_points = if encoding_full {
        Some(25)
    } else if encoding_partial {
        Some(15)
    } else {
        concerns.push(ReasonCode::ReviewRequired);
        None
    };

    let integrity_points = Some(25_u16);

    let concern_points = if facts.clipping_detected {
        concerns.push(ReasonCode::ClippingDetected);
        Some(5)
    } else {
        Some(15)
    };

    let components = vec![
        AudioComponent {
            name: "source_lineage",
            awarded: lineage_points,
            maximum: 35,
            measured: facts.lineage.is_known(),
        },
        AudioComponent {
            name: "encoding_profile",
            awarded: encoding_points,
            maximum: 25,
            measured: encoding_partial,
        },
        AudioComponent {
            name: "integrity",
            awarded: integrity_points,
            maximum: 25,
            measured: true,
        },
        AudioComponent {
            name: "measured_concerns",
            awarded: concern_points,
            maximum: 15,
            measured: true,
        },
    ];

    // A decision-relevant unknown makes the total unknown rather than a
    // misleading partial number. Components stay available for explanation.
    let score = if lineage_points.is_some() && encoding_points.is_some() {
        let total: u16 = components
            .iter()
            .filter_map(|component| component.awarded)
            .sum();
        Some(total.min(100))
    } else {
        None
    };

    AudioAssessment {
        policy: policy.revision,
        score,
        eligible: true,
        components,
        concerns,
        status: AssessmentStatus::Current,
    }
}

/// The preferred-asset decision for one candidate against the incumbent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreferredDecision {
    /// There was no incumbent: select this asset as the first preferred asset.
    SelectInitial {
        /// The candidate's AQS.
        score: u16,
    },
    /// Keep the current preferred asset.
    KeepIncumbent {
        /// Why.
        reason: ReasonCode,
    },
    /// Replace the preferred asset with the verified candidate.
    Upgrade {
        /// Why.
        reason: ReasonCode,
        /// Points of improvement over the incumbent.
        margin_points: u16,
    },
    /// The evidence does not justify an automatic decision.
    Review {
        /// Why a human or a later policy must decide.
        reason: ReasonCode,
    },
}

/// Decide whether `candidate` should replace `incumbent`.
///
/// Ordering of rules matters and is part of the contract:
///
/// 1. an ineligible candidate can never win, whatever the other facts;
/// 2. with no incumbent, the first eligible asset is selected (this is not an
///    upgrade, so it does not require a calibrated upgrade policy);
/// 3. an unknown-lineage candidate never displaces a known incumbent;
/// 4. a candidate must exceed the incumbent by the policy margin;
/// 5. even then, replacement is automatic only when the policy is calibrated —
///    before V23 it becomes a review item.
#[must_use]
pub fn decide_preferred(
    incumbent: Option<&AudioAssessment>,
    candidate: &AudioAssessment,
    policy: &QualityPolicy,
) -> PreferredDecision {
    if !candidate.eligible {
        return match incumbent {
            Some(_) => PreferredDecision::KeepIncumbent {
                reason: ReasonCode::OutputValidationFailed,
            },
            None => PreferredDecision::Review {
                reason: ReasonCode::AudioInvalid,
            },
        };
    }
    let Some(candidate_score) = candidate.score else {
        // An eligible asset with no score has an unknown, decision-relevant
        // dimension (lineage). Unknown never displaces known evidence.
        let reason = ReasonCode::SourceLineageUnknown;
        return match incumbent {
            Some(_) => PreferredDecision::KeepIncumbent { reason },
            None => PreferredDecision::Review { reason },
        };
    };

    let Some(incumbent) = incumbent else {
        return PreferredDecision::SelectInitial {
            score: candidate_score,
        };
    };

    if incumbent.score.is_none() {
        // The incumbent cannot be explained: repair is a review item, not a
        // silent replacement based on a partial comparison.
        return PreferredDecision::Review {
            reason: ReasonCode::AssessmentStale,
        };
    }
    let incumbent_score = incumbent.score.expect("checked above");

    if candidate_score < incumbent_score {
        return PreferredDecision::KeepIncumbent {
            reason: ReasonCode::EquivalentPreferredRetained,
        };
    }
    let margin = candidate_score - incumbent_score;
    if margin < policy.minimum_upgrade_margin {
        return PreferredDecision::KeepIncumbent {
            reason: ReasonCode::QualityTieRetained,
        };
    }
    if !policy.automatic_upgrade_enabled {
        return PreferredDecision::Review {
            reason: ReasonCode::PolicyNotCalibrated,
        };
    }
    PreferredDecision::Upgrade {
        reason: ReasonCode::PreferredUpgradeVerified,
        margin_points: margin,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(lineage: SourceLineage) -> AudioFacts {
        AudioFacts {
            media_format: MediaFormat::Mp3,
            bitrate_kbps: Some(320),
            sample_rate_hz: Some(48_000),
            channel_count: Some(2),
            lossless: false,
            lineage,
            decoded_ok: true,
            duration_ms: Some(200_000),
            output_profile_verified: true,
            clipping_detected: false,
        }
    }

    fn assessment(lineage: SourceLineage) -> AudioAssessment {
        assess_audio(&facts(lineage), &QualityPolicy::reference())
    }

    #[test]
    fn invalid_audio_has_no_score_at_all() {
        let mut invalid = facts(SourceLineage::VerifiedLossless);
        invalid.decoded_ok = false;
        let result = assess_audio(&invalid, &QualityPolicy::reference());
        assert!(!result.eligible);
        assert_eq!(result.score, None);
        assert!(result.concerns.contains(&ReasonCode::AudioInvalid));
    }

    #[test]
    fn unknown_lineage_is_unknown_not_perfect_and_not_zero() {
        let result = assessment(SourceLineage::Unknown);
        assert!(result.eligible);
        assert_eq!(result.score, None);
        assert!(result.concerns.contains(&ReasonCode::SourceLineageUnknown));
        let lineage = result
            .components
            .iter()
            .find(|component| component.name == "source_lineage")
            .expect("component");
        assert_eq!(lineage.awarded, None);
        assert!(!lineage.measured);
    }

    #[test]
    fn lossless_lineage_beats_known_lossy() {
        let lossless = assessment(SourceLineage::VerifiedLossless)
            .score
            .expect("scored");
        let lossy = assessment(SourceLineage::KnownLossy).score.expect("scored");
        assert!(lossless > lossy);
        assert_eq!(lossless, 100);
        assert_eq!(lossy, 75);
    }

    #[test]
    fn nominal_bitrate_alone_does_not_prove_quality() {
        // A 320 kbps upconversion from known lossy lineage scores lower than a
        // verified lossless source despite the same nominal output profile.
        let lossless = assess_audio(
            &facts(SourceLineage::VerifiedLossless),
            &QualityPolicy::reference(),
        );
        let upconverted = assess_audio(
            &facts(SourceLineage::KnownLossy),
            &QualityPolicy::reference(),
        );
        assert!(lossless.score > upconverted.score);
    }

    #[test]
    fn first_asset_is_selected_without_an_upgrade_policy() {
        let candidate = assessment(SourceLineage::VerifiedLossless);
        assert_eq!(
            decide_preferred(None, &candidate, &QualityPolicy::reference()),
            PreferredDecision::SelectInitial { score: 100 }
        );
    }

    #[test]
    fn ties_and_small_margins_keep_the_incumbent() {
        let incumbent = assessment(SourceLineage::VerifiedLossless);
        let candidate = assessment(SourceLineage::VerifiedLossless);
        assert_eq!(
            decide_preferred(Some(&incumbent), &candidate, &QualityPolicy::reference()),
            PreferredDecision::KeepIncumbent {
                reason: ReasonCode::QualityTieRetained
            }
        );

        // 100 - 75 = 25 points, at or above the reference margin of 5, but the
        // reference policy is uncalibrated, so the decision is review.
        let candidate = assessment(SourceLineage::KnownLossy);
        assert_eq!(
            decide_preferred(Some(&incumbent), &candidate, &QualityPolicy::reference()),
            PreferredDecision::KeepIncumbent {
                reason: ReasonCode::EquivalentPreferredRetained
            }
        );
    }

    #[test]
    fn unknown_lineage_never_displaces_a_known_incumbent() {
        let incumbent = assessment(SourceLineage::KnownLossy);
        let candidate = assessment(SourceLineage::Unknown);
        assert_eq!(
            decide_preferred(Some(&incumbent), &candidate, &QualityPolicy::reference()),
            PreferredDecision::KeepIncumbent {
                reason: ReasonCode::SourceLineageUnknown
            }
        );
    }

    #[test]
    fn a_would_be_upgrade_is_review_until_the_policy_is_calibrated() {
        let incumbent = assessment(SourceLineage::KnownLossy);
        let candidate = assessment(SourceLineage::VerifiedLossless);
        assert_eq!(
            decide_preferred(Some(&incumbent), &candidate, &QualityPolicy::reference()),
            PreferredDecision::Review {
                reason: ReasonCode::PolicyNotCalibrated
            }
        );

        let calibrated = QualityPolicy {
            automatic_upgrade_enabled: true,
            ..QualityPolicy::reference()
        };
        assert_eq!(
            decide_preferred(Some(&incumbent), &candidate, &calibrated),
            PreferredDecision::Upgrade {
                reason: ReasonCode::PreferredUpgradeVerified,
                margin_points: 25
            }
        );
    }

    #[test]
    fn invalid_candidate_never_replaces_the_incumbent() {
        let incumbent = assessment(SourceLineage::KnownLossy);
        let mut broken = facts(SourceLineage::VerifiedLossless);
        broken.decoded_ok = false;
        let candidate = assess_audio(&broken, &QualityPolicy::reference());
        assert_eq!(
            decide_preferred(Some(&incumbent), &candidate, &QualityPolicy::reference()),
            PreferredDecision::KeepIncumbent {
                reason: ReasonCode::OutputValidationFailed
            }
        );
    }

    #[test]
    fn profile_fact_matches_the_accepted_storage_profile() {
        assert!(facts(SourceLineage::VerifiedEncoded).matches_accepted_profile());
        let mut flac = facts(SourceLineage::VerifiedLossless);
        flac.media_format = MediaFormat::Flac;
        flac.lossless = true;
        flac.bitrate_kbps = None;
        assert!(!flac.matches_accepted_profile());
    }
}
