//! Playback event identity and qualifying-play policy (STAT-06/STAT-07, V14).
//!
//! A play is a reported, qualified listener action. Fetching bytes, buffering,
//! prefetch and compatibility requests are not plays, and no type in this module
//! can be constructed from a byte fetch. Qualification thresholds are policy
//! values with an explicit revision; the reference values are placeholders to be
//! validated in V14, not accepted product thresholds.

use crate::ids::{MembershipId, TrackId};
use crate::quality::ReasonCode;
use crate::reporting::Timestamp;

/// Stable client event identity: a namespace plus a client-generated value.
///
/// The namespace prevents two users or protocols from colliding, and the value
/// makes a replayed submission idempotent.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlaybackEventKey {
    namespace: String,
    value: String,
}

/// Rejection reasons for an event key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKeyError {
    /// A part was blank.
    Blank {
        /// Which part.
        part: &'static str,
    },
    /// A part exceeded its bound.
    TooLong {
        /// Which part.
        part: &'static str,
        /// Measured characters.
        chars: usize,
    },
}

impl core::fmt::Display for EventKeyError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Blank { part } => write!(formatter, "playback event {part} is blank"),
            Self::TooLong { part, chars } => write!(
                formatter,
                "playback event {part} has {chars} characters, the maximum is 200"
            ),
        }
    }
}

impl core::error::Error for EventKeyError {}

impl PlaybackEventKey {
    /// Build a validated key.
    ///
    /// # Errors
    /// Rejects blank or over-long parts.
    pub fn new(namespace: &str, value: &str) -> Result<Self, EventKeyError> {
        validate_part("namespace", namespace)?;
        validate_part("value", value)?;
        Ok(Self {
            namespace: namespace.to_owned(),
            value: value.to_owned(),
        })
    }

    /// The namespace.
    #[must_use]
    pub fn namespace(&self) -> &str {
        &self.namespace
    }

    /// The client event value.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }
}

fn validate_part(part: &'static str, value: &str) -> Result<(), EventKeyError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(EventKeyError::Blank { part });
    }
    let chars = trimmed.chars().count();
    if chars > 200 {
        return Err(EventKeyError::TooLong { part, chars });
    }
    Ok(())
}

/// Where an event came from. There is deliberately no "fetch"/"prefetch" variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlaybackSource {
    /// Native API client.
    NativeApi,
    /// `OpenSubsonic` adapter.
    OpenSubsonic,
    /// Jellyfin adapter.
    Jellyfin,
    /// Imported historical state.
    Import,
}

impl PlaybackSource {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NativeApi => "native_api",
            Self::OpenSubsonic => "opensubsonic",
            Self::Jellyfin => "jellyfin",
            Self::Import => "import",
        }
    }

    /// Whether this source can produce a new qualifying play. Imports carry
    /// historical facts and never count as new listening now.
    #[must_use]
    pub fn produces_live_play(self) -> bool {
        self != Self::Import
    }
}

/// Client-reported completion state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompletionStatus {
    /// The client reported the Track completed.
    Completed,
    /// The listener skipped before the qualifying threshold.
    Skipped,
    /// Playback was interrupted (network, app, device) and the client reported it.
    Interrupted,
    /// The client could not report completion.
    Unknown,
}

impl CompletionStatus {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Skipped => "skipped",
            Self::Interrupted => "interrupted",
            Self::Unknown => "unknown",
        }
    }
}

/// Qualifying-play policy. The revision makes a threshold change visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaybackPolicy {
    /// Policy revision.
    pub revision: u16,
    /// Minimum reported playback duration.
    pub minimum_played_ms: u64,
    /// Minimum fraction of the Track duration, in basis points.
    pub minimum_fraction_basis_points: u32,
}

impl PlaybackPolicy {
    /// Reference policy placeholder for fixtures. **Not validated** by V14.
    #[must_use]
    pub const fn reference() -> Self {
        Self {
            revision: 1,
            minimum_played_ms: 30_000,
            minimum_fraction_basis_points: 5_000,
        }
    }
}

/// One reported playback occurrence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListeningEvent {
    /// Idempotency identity.
    pub key: PlaybackEventKey,
    /// Listener namespace (instance/account source).
    pub listener_namespace: String,
    /// Listener identifier within that namespace.
    pub listener_id: String,
    /// Canonical Track.
    pub track: TrackId,
    /// Verified membership context, when the client reported one.
    pub membership: Option<MembershipId>,
    /// Client occurrence time.
    pub occurred_at: Timestamp,
    /// Reported played milliseconds. Never derived from bytes fetched.
    pub played_ms: u64,
    /// Source/protocol.
    pub source: PlaybackSource,
    /// Completion state.
    pub completion: CompletionStatus,
    /// Policy the client/instance was evaluated under.
    pub policy_revision: u16,
}

/// Outcome of qualification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Qualification {
    /// The event counts as a play.
    Qualified {
        /// Reported played milliseconds.
        played_ms: u64,
        /// Policy revision.
        policy_revision: u16,
    },
    /// The event does not count, with a stable reason.
    NotQualified {
        /// Why.
        reason: ReasonCode,
    },
    /// The evidence is insufficient to decide (unknown duration or unknown
    /// completion). This is not a "no play" verdict.
    UnknownCoverage,
}

/// Decide whether an event is a qualifying play.
///
/// Rules, in order: imported history never produces a new live play; an event
/// evaluated under a different policy revision is stale; a reported duration
/// beyond the Track duration (plus a small tolerance) is contradictory; zero
/// playback is not a play; a skip is not a play; the duration and fraction
/// thresholds both apply; unknown completion is unknown coverage rather than a
/// qualified or rejected play.
#[must_use]
pub fn qualify_play(
    event: &ListeningEvent,
    track_duration_ms: Option<u64>,
    policy: &PlaybackPolicy,
) -> Qualification {
    if !event.source.produces_live_play() {
        return Qualification::NotQualified {
            reason: ReasonCode::ReviewRequired,
        };
    }
    if event.policy_revision != policy.revision {
        return Qualification::NotQualified {
            reason: ReasonCode::AssessmentStale,
        };
    }
    if event.played_ms == 0 {
        return Qualification::NotQualified {
            reason: ReasonCode::PlaybackEvidenceInsufficient,
        };
    }
    let Some(duration) = track_duration_ms else {
        return Qualification::UnknownCoverage;
    };
    // Allow two seconds of client/encoder rounding before declaring a
    // contradiction; an unrealistic duration is evidence of a bad event, not of
    // a very long listen.
    if event.played_ms > duration.saturating_add(2_000) {
        return Qualification::NotQualified {
            reason: ReasonCode::ContradictoryField,
        };
    }
    if event.completion == CompletionStatus::Skipped {
        return Qualification::NotQualified {
            reason: ReasonCode::PlaybackEvidenceInsufficient,
        };
    }
    if event.completion == CompletionStatus::Unknown {
        return Qualification::UnknownCoverage;
    }
    let fraction_ok = u128::from(event.played_ms) * 10_000
        >= u128::from(duration) * u128::from(policy.minimum_fraction_basis_points);
    if event.played_ms >= policy.minimum_played_ms && fraction_ok {
        Qualification::Qualified {
            played_ms: event.played_ms,
            policy_revision: policy.revision,
        }
    } else {
        Qualification::NotQualified {
            reason: ReasonCode::PlaybackEvidenceInsufficient,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::TrackId;

    fn event(played_ms: u64, completion: CompletionStatus) -> ListeningEvent {
        ListeningEvent {
            key: PlaybackEventKey::new("client-abc", "play-1").expect("key"),
            listener_namespace: "instance".to_owned(),
            listener_id: "user-1".to_owned(),
            track: TrackId::new(5).expect("key"),
            membership: None,
            occurred_at: Timestamp::from_millis(1_700_000_000_000),
            played_ms,
            source: PlaybackSource::NativeApi,
            completion,
            policy_revision: PlaybackPolicy::reference().revision,
        }
    }

    #[test]
    fn a_completed_play_past_both_thresholds_qualifies_once() {
        let policy = PlaybackPolicy::reference();
        let qualification = qualify_play(
            &event(200_000, CompletionStatus::Completed),
            Some(210_000),
            &policy,
        );
        assert_eq!(
            qualification,
            Qualification::Qualified {
                played_ms: 200_000,
                policy_revision: 1
            }
        );
    }

    #[test]
    fn skips_short_plays_and_zero_playback_do_not_count() {
        let policy = PlaybackPolicy::reference();
        for (played, completion) in [
            (0, CompletionStatus::Completed),
            (10_000, CompletionStatus::Completed),
            (200_000, CompletionStatus::Skipped),
        ] {
            assert!(matches!(
                qualify_play(&event(played, completion), Some(210_000), &policy),
                Qualification::NotQualified { .. }
            ));
        }
    }

    #[test]
    fn unknown_completion_and_unknown_duration_are_unknown_not_negative() {
        let policy = PlaybackPolicy::reference();
        assert_eq!(
            qualify_play(
                &event(200_000, CompletionStatus::Unknown),
                Some(210_000),
                &policy
            ),
            Qualification::UnknownCoverage
        );
        assert_eq!(
            qualify_play(&event(200_000, CompletionStatus::Completed), None, &policy),
            Qualification::UnknownCoverage
        );
    }

    #[test]
    fn impossible_durations_and_imported_history_do_not_qualify() {
        let policy = PlaybackPolicy::reference();
        assert_eq!(
            qualify_play(
                &event(900_000, CompletionStatus::Completed),
                Some(200_000),
                &policy
            ),
            Qualification::NotQualified {
                reason: ReasonCode::ContradictoryField
            }
        );
        let mut imported = event(200_000, CompletionStatus::Completed);
        imported.source = PlaybackSource::Import;
        assert!(matches!(
            qualify_play(&imported, Some(210_000), &policy),
            Qualification::NotQualified { .. }
        ));
    }

    #[test]
    fn stale_policy_events_are_not_reinterpreted() {
        let mut stale = event(200_000, CompletionStatus::Completed);
        stale.policy_revision = 0;
        assert_eq!(
            qualify_play(&stale, Some(210_000), &PlaybackPolicy::reference()),
            Qualification::NotQualified {
                reason: ReasonCode::AssessmentStale
            }
        );
    }

    #[test]
    fn event_keys_are_bounded() {
        assert!(PlaybackEventKey::new("", "x").is_err());
        assert!(PlaybackEventKey::new("ns", "  ").is_err());
        assert!(PlaybackEventKey::new("ns", &"x".repeat(201)).is_err());
        assert!(PlaybackEventKey::new("ns", &"x".repeat(200)).is_ok());
    }
}
