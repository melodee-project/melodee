//! Durable milestones and time-to-playable/searchable.
//!
//! Elapsed stage times may overlap, so summing them is not wall time. The
//! timeline keeps instants and computes specific spans on demand. An
//! out-of-order milestone marks the timing invalid instead of producing a
//! negative or clamped value.

use crate::reporting::Timestamp;

/// A durable workflow boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Milestone {
    /// The source generation was first discovered.
    Discovered,
    /// The input was confirmed ready (copy completed).
    Ready,
    /// A worker claimed the operation.
    Claimed,
    /// Inspection finished.
    Inspected,
    /// Identity resolution finished.
    Resolved,
    /// Quality assessment finished.
    Assessed,
    /// Normalization finished (or was skipped).
    Normalized,
    /// Durable object publication finished.
    Published,
    /// The Catalog transaction committed.
    Committed,
    /// The content is visible to search.
    Searchable,
    /// The content is playable under normal health.
    Playable,
    /// The operation is finalized (outcome recorded).
    Finalized,
}

impl Milestone {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Discovered => "discovered",
            Self::Ready => "ready",
            Self::Claimed => "claimed",
            Self::Inspected => "inspected",
            Self::Resolved => "resolved",
            Self::Assessed => "assessed",
            Self::Normalized => "normalized",
            Self::Published => "published",
            Self::Committed => "committed",
            Self::Searchable => "searchable",
            Self::Playable => "playable",
            Self::Finalized => "finalized",
        }
    }
}

/// Whether the input produced new playable content or reused existing content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    /// The input published new playable content; a time-to-playable applies.
    NewPublication,
    /// The content was already playable; reuse latency is a different metric and
    /// is not reported as publication latency.
    AlreadyPlayable,
    /// The outcome is unavailable/review; no time-to-playable exists.
    NotAvailable,
}

/// Timing validity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimingStatus {
    /// Every required milestone is present and ordered.
    Valid,
    /// A milestone is missing (for example, the item was rejected before
    /// publication), so no latency can be computed.
    Incomplete,
    /// A milestone arrived earlier than its predecessor (clock skew or
    /// out-of-order observation).
    InvalidClockDelta,
}

/// A computed time-to-playable result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeToPlayable {
    /// Validity of the measurement.
    pub status: TimingStatus,
    /// Elapsed milliseconds from first discovery to playable, when valid.
    pub elapsed_ms: Option<u64>,
}

/// Failure reasons when recording a milestone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MilestoneError {
    /// The same milestone was recorded twice for one operation generation.
    Duplicate {
        /// The duplicated milestone.
        milestone: Milestone,
    },
    /// A milestone arrived out of order.
    OutOfOrder {
        /// The milestone that arrived late.
        milestone: Milestone,
    },
}

impl core::fmt::Display for MilestoneError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Duplicate { milestone } => {
                write!(formatter, "milestone {} recorded twice", milestone.as_str())
            }
            Self::OutOfOrder { milestone } => {
                write!(
                    formatter,
                    "milestone {} arrived out of order",
                    milestone.as_str()
                )
            }
        }
    }
}

impl core::error::Error for MilestoneError {}

/// One operation generation's durable milestones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationTimeline {
    milestones: Vec<(Milestone, Timestamp)>,
    clock_skew: bool,
}

impl OperationTimeline {
    /// An empty timeline.
    #[must_use]
    pub fn new() -> Self {
        Self {
            milestones: Vec::new(),
            clock_skew: false,
        }
    }

    /// Record a milestone instant.
    ///
    /// # Errors
    /// Rejects duplicates and strictly earlier instants. A later observation of
    /// an already recorded milestone is ignored by the caller rather than
    /// overwriting the first durable instant.
    pub fn record(&mut self, milestone: Milestone, at: Timestamp) -> Result<(), MilestoneError> {
        if self
            .milestones
            .iter()
            .any(|(existing, _)| *existing == milestone)
        {
            return Err(MilestoneError::Duplicate { milestone });
        }
        if let Some((_, last)) = self.milestones.last()
            && at < *last
        {
            self.clock_skew = true;
            return Err(MilestoneError::OutOfOrder { milestone });
        }
        self.milestones.push((milestone, at));
        Ok(())
    }

    /// The recorded instant of a milestone.
    #[must_use]
    pub fn at(&self, milestone: Milestone) -> Option<Timestamp> {
        self.milestones
            .iter()
            .find(|(existing, _)| *existing == milestone)
            .map(|(_, at)| *at)
    }

    /// Elapsed milliseconds between two milestones, when both exist and the
    /// order is consistent.
    #[must_use]
    pub fn span_ms(&self, from: Milestone, to: Milestone) -> Option<u64> {
        let start = self.at(from)?;
        let end = self.at(to)?;
        start.elapsed_to(end)
    }

    /// Whether any observation arrived out of order.
    #[must_use]
    pub fn has_clock_skew(&self) -> bool {
        self.clock_skew
    }

    /// Time from first discovery to playable content.
    ///
    /// Only a new publication has this latency. A rejected/review outcome or an
    /// already-playable reuse reports its own status instead of a fabricated
    /// number.
    #[must_use]
    pub fn time_to_playable(&self, availability: Availability) -> TimeToPlayable {
        match availability {
            Availability::NewPublication => {}
            Availability::AlreadyPlayable | Availability::NotAvailable => {
                return TimeToPlayable {
                    status: TimingStatus::Incomplete,
                    elapsed_ms: None,
                };
            }
        }
        if self.clock_skew {
            return TimeToPlayable {
                status: TimingStatus::InvalidClockDelta,
                elapsed_ms: None,
            };
        }
        match self.span_ms(Milestone::Discovered, Milestone::Playable) {
            Some(elapsed) => TimeToPlayable {
                status: TimingStatus::Valid,
                elapsed_ms: Some(elapsed),
            },
            None => TimeToPlayable {
                status: TimingStatus::Incomplete,
                elapsed_ms: None,
            },
        }
    }

    /// Time from first discovery to search visibility.
    #[must_use]
    pub fn time_to_searchable(&self) -> TimeToPlayable {
        if self.clock_skew {
            return TimeToPlayable {
                status: TimingStatus::InvalidClockDelta,
                elapsed_ms: None,
            };
        }
        match self.span_ms(Milestone::Discovered, Milestone::Searchable) {
            Some(elapsed) => TimeToPlayable {
                status: TimingStatus::Valid,
                elapsed_ms: Some(elapsed),
            },
            None => TimeToPlayable {
                status: TimingStatus::Incomplete,
                elapsed_ms: None,
            },
        }
    }
}

impl Default for OperationTimeline {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timeline() -> OperationTimeline {
        let mut timeline = OperationTimeline::new();
        timeline
            .record(Milestone::Discovered, Timestamp::from_millis(1_000))
            .expect("first milestone");
        timeline
            .record(Milestone::Ready, Timestamp::from_millis(1_500))
            .expect("ready");
        timeline
            .record(Milestone::Playable, Timestamp::from_millis(4_000))
            .expect("playable");
        timeline
            .record(Milestone::Searchable, Timestamp::from_millis(4_100))
            .expect("searchable");
        timeline
    }

    #[test]
    fn time_to_playable_starts_at_first_discovery() {
        let timeline = timeline();
        let ttp = timeline.time_to_playable(Availability::NewPublication);
        assert_eq!(ttp.status, TimingStatus::Valid);
        assert_eq!(ttp.elapsed_ms, Some(3_000));
        assert_eq!(
            timeline.time_to_searchable().elapsed_ms,
            Some(3_100),
            "review/queue wait is included, not hidden"
        );
    }

    #[test]
    fn reuse_is_not_reported_as_publication_latency() {
        let timeline = timeline();
        let ttp = timeline.time_to_playable(Availability::AlreadyPlayable);
        assert_eq!(ttp.status, TimingStatus::Incomplete);
        assert_eq!(ttp.elapsed_ms, None);
    }

    #[test]
    fn rejected_items_have_no_time_to_playable() {
        let mut timeline = OperationTimeline::new();
        timeline
            .record(Milestone::Discovered, Timestamp::from_millis(1))
            .expect("discovered");
        let ttp = timeline.time_to_playable(Availability::NotAvailable);
        assert_eq!(ttp.status, TimingStatus::Incomplete);
    }

    #[test]
    fn duplicates_and_out_of_order_instants_are_flagged() {
        let mut timeline = OperationTimeline::new();
        timeline
            .record(Milestone::Discovered, Timestamp::from_millis(500))
            .expect("discovered");
        assert_eq!(
            timeline.record(Milestone::Discovered, Timestamp::from_millis(600)),
            Err(MilestoneError::Duplicate {
                milestone: Milestone::Discovered
            })
        );
        assert_eq!(
            timeline.record(Milestone::Ready, Timestamp::from_millis(400)),
            Err(MilestoneError::OutOfOrder {
                milestone: Milestone::Ready
            })
        );
        assert!(timeline.has_clock_skew());
        assert_eq!(
            timeline
                .time_to_playable(Availability::NewPublication)
                .status,
            TimingStatus::InvalidClockDelta
        );
    }

    #[test]
    fn missing_milestone_is_incomplete_not_zero() {
        let mut timeline = OperationTimeline::new();
        timeline
            .record(Milestone::Discovered, Timestamp::from_millis(10))
            .expect("discovered");
        let ttp = timeline.time_to_playable(Availability::NewPublication);
        assert_eq!(ttp.status, TimingStatus::Incomplete);
        assert_eq!(ttp.elapsed_ms, None);
    }
}
