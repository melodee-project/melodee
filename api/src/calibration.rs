//! Reference-rubric calibration harness (S2-04/V23).
//!
//! This harness is **synthetic reference evidence**, not the labelled real-media
//! corpus required to calibrate production weights. It pins the deterministic
//! reference rubric's expected decisions so a weight change that silently alters
//! scoring or enables an automatic upgrade fails ordinary prechecks.

use melodee_domain::quality::{
    AudioFacts, FieldScoreInput, MediaFormat, MetadataAssessment, QualityPolicy, ScoreGroup,
    SourceLineage, TrustLevel, assess_audio, assess_metadata, decide_preferred,
};
use serde::Serialize;

/// Calibration report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationReport {
    /// Policy revision.
    pub policy_revision: u16,
    /// Explicit evidence scope.
    pub evidence_scope: &'static str,
    /// Cases evaluated.
    pub cases: u64,
    /// Cases matching expectations.
    pub passed: u64,
    /// Failing case labels/reasons.
    pub failures: Vec<String>,
    /// Automatic upgrades observed (must be zero under the reference policy).
    pub automatic_upgrades: u64,
    /// Whether automatic upgrade is enabled by the policy.
    pub automatic_upgrade_enabled: bool,
}

/// Run the deterministic reference calibration cases.
#[must_use]
#[allow(clippy::too_many_lines)] // calibrated cases kept together for review
pub fn run_reference() -> CalibrationReport {
    let policy = QualityPolicy::reference();
    let mut report = CalibrationReport {
        policy_revision: policy.revision.0,
        evidence_scope: "synthetic_reference",
        cases: 0,
        passed: 0,
        failures: Vec::new(),
        automatic_upgrades: 0,
        automatic_upgrade_enabled: policy.automatic_upgrade_enabled,
    };

    let required = |trust: TrustLevel| {
        [
            ScoreGroup::TrackTitle,
            ScoreGroup::TrackCredits,
            ScoreGroup::ReleaseTitle,
            ScoreGroup::MainArtist,
            ScoreGroup::ReleaseYear,
            ScoreGroup::TrackNumber,
        ]
        .into_iter()
        .map(|group| FieldScoreInput {
            group,
            trust,
            source: None,
            conflict: false,
        })
        .collect::<Vec<_>>()
    };

    let consistent = assess_metadata(&required(TrustLevel::ConsistentSource), &policy);
    check_metadata(
        &mut report,
        "consistent-required",
        &consistent,
        Some(62),
        false,
    );
    let locked = assess_metadata(&required(TrustLevel::Locked), &policy);
    check_metadata(&mut report, "locked-required", &locked, Some(80), false);

    let mut conflict_inputs = required(TrustLevel::ConsistentSource);
    conflict_inputs[0].conflict = true;
    let contradictory = assess_metadata(&conflict_inputs, &policy);
    check_metadata(
        &mut report,
        "contradictory-title",
        &contradictory,
        Some(47),
        true,
    );

    // Audio: unknown lineage must yield no score, never zero.
    let unknown = assess_audio(
        &AudioFacts {
            media_format: MediaFormat::Flac,
            bitrate_kbps: None,
            sample_rate_hz: Some(48_000),
            channel_count: Some(2),
            lossless: true,
            lineage: SourceLineage::Unknown,
            decoded_ok: true,
            duration_ms: Some(180_000),
            output_profile_verified: true,
            clipping_detected: false,
        },
        &policy,
    );
    report.cases += 1;
    if unknown.score.is_none() {
        report.passed += 1;
    } else {
        report
            .failures
            .push("unknown-lineage-score-not-null".to_owned());
    }

    // A would-be preferred upgrade must remain review under the reference policy.
    let incumbent = assess_audio(
        &AudioFacts {
            media_format: MediaFormat::Mp3,
            bitrate_kbps: Some(192),
            sample_rate_hz: Some(44_100),
            channel_count: Some(2),
            lossless: false,
            lineage: SourceLineage::KnownLossy,
            decoded_ok: true,
            duration_ms: Some(180_000),
            output_profile_verified: false,
            clipping_detected: false,
        },
        &policy,
    );
    let candidate = assess_audio(
        &AudioFacts {
            media_format: MediaFormat::Flac,
            bitrate_kbps: None,
            sample_rate_hz: Some(48_000),
            channel_count: Some(2),
            lossless: true,
            lineage: SourceLineage::VerifiedLossless,
            decoded_ok: true,
            duration_ms: Some(180_000),
            output_profile_verified: true,
            clipping_detected: false,
        },
        &policy,
    );
    let decision = decide_preferred(Some(&incumbent), &candidate, &policy);
    report.cases += 1;
    if matches!(
        decision,
        melodee_domain::quality::PreferredDecision::Review { .. }
    ) {
        report.passed += 1;
    } else {
        report
            .failures
            .push("uncalibrated-upgrade-not-review".to_owned());
        if matches!(
            decision,
            melodee_domain::quality::PreferredDecision::Upgrade { .. }
        ) {
            report.automatic_upgrades = report.automatic_upgrades.saturating_add(1);
        }
    }
    report
}

fn check_metadata(
    report: &mut CalibrationReport,
    name: &str,
    assessment: &MetadataAssessment,
    expected_score: Option<u16>,
    expect_contradictory: bool,
) {
    report.cases += 1;
    let score_ok = assessment.score == expected_score;
    let conflict_ok = assessment
        .concerns
        .contains(&melodee_domain::quality::ReasonCode::ContradictoryField)
        == expect_contradictory;
    if score_ok && conflict_ok {
        report.passed += 1;
    } else {
        report.failures.push(format!(
            "{name}: score={:?} expected={expected_score:?} contradictory={conflict_ok}",
            assessment.score
        ));
    }
}

/// Whether the report has no failures and no automatic upgrades.
#[must_use]
pub fn is_acceptable(report: &CalibrationReport) -> bool {
    report.failures.is_empty() && report.automatic_upgrades == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_calibration_is_deterministic_and_never_auto_upgrades() {
        let first = run_reference();
        let second = run_reference();
        assert_eq!(first, second);
        assert!(first.failures.is_empty(), "{:?}", first.failures);
        assert_eq!(first.automatic_upgrades, 0);
        assert!(!first.automatic_upgrade_enabled);
        assert!(first.passed >= 5);
    }
}
