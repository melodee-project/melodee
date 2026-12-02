//! Replay-safe capture of committed effects.
//!
//! Execution is at-least-once; the observable business effect must be exactly
//! once. The ledger enforces that by keying effects with
//! `(operation, source generation)`:
//!
//! * a retry of the same key returns the previously committed effect and adds no
//!   counters;
//! * a retry with different content for the same key is a conflict, not a
//!   silent overwrite;
//! * a changed source generation is a new key and therefore a new operation
//!   subject;
//! * an attempt is always counted separately from the effect.
//!
//! This is the pure model that the S1 persistence layer must mirror. A database
//! unique constraint on the same key is the durable enforcement.

use crate::reporting::Timestamp;
use crate::reporting::milestones::OperationTimeline;
use crate::reporting::outcome::{CommittedEffects, IngestionOutcome, TerminalOutcome};
use crate::reporting::{AttemptId, EffectId, EffectKey};
use std::collections::BTreeMap;

/// One committed, replay-safe effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectRecord {
    /// Idempotency key.
    pub key: EffectKey,
    /// Durable effect identifier returned to a retrying caller.
    pub effect: EffectId,
    /// The attempt that first committed it.
    pub attempt: AttemptId,
    /// Independent dispositions and counters.
    pub outcome: IngestionOutcome,
    /// Quality policy revision in force.
    pub policy_revision: u16,
    /// Evidence registry revision in force.
    pub registry_version: u16,
    /// Commit instant.
    pub committed_at: Timestamp,
    /// Durable milestones at commit time.
    pub timeline: OperationTimeline,
}

/// The input to [`EffectLedger::record_effect`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureRecord {
    /// Caller-generated effect identifier (stable across retries).
    pub effect: EffectId,
    /// The attempt currently running.
    pub attempt: AttemptId,
    /// Idempotency key.
    pub key: EffectKey,
    /// Outcome and counters.
    pub outcome: IngestionOutcome,
    /// Policy revision.
    pub policy_revision: u16,
    /// Registry revision.
    pub registry_version: u16,
    /// Commit instant.
    pub committed_at: Timestamp,
    /// Milestones recorded for this operation generation.
    pub timeline: OperationTimeline,
}

/// Result of recording an effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureOutcome {
    /// The effect was committed now.
    Recorded,
    /// The key was already committed; nothing was counted again.
    AlreadyCommitted {
        /// The effect identifier to return to the caller.
        existing: EffectId,
    },
}

/// Rejection reasons for a capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureError {
    /// A different effect claims the same `(operation, generation)` key.
    Conflict {
        /// The contested key.
        key: EffectKey,
        /// The already-committed effect.
        existing: EffectId,
    },
    /// An outcome with no committed counters must be recorded as a terminal
    /// attempt, not as an effect.
    NothingCommitted,
}

impl core::fmt::Display for CaptureError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Conflict { key, existing } => write!(
                formatter,
                "effect key {}:{} is already committed as {existing}",
                key.operation.public_id(),
                key.generation.0
            ),
            Self::NothingCommitted => formatter.write_str(
                "the outcome committed no counters; record it as a terminal attempt instead",
            ),
        }
    }
}

impl core::error::Error for CaptureError {}

/// An in-memory, replay-safe effect ledger for contract tests.
#[derive(Debug, Clone, Default)]
pub struct EffectLedger {
    records: BTreeMap<EffectKey, EffectRecord>,
    attempts: u64,
    terminal_attempts: BTreeMap<&'static str, u64>,
}

impl EffectLedger {
    /// An empty ledger.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Count an execution attempt.
    pub fn record_attempt(&mut self) {
        self.attempts = self.attempts.saturating_add(1);
    }

    /// Record a completed attempt that committed no effect (rejection, review or
    /// durable failure).
    pub fn record_terminal_attempt(&mut self, outcome: TerminalOutcome) {
        self.record_attempt();
        *self.terminal_attempts.entry(outcome.as_str()).or_insert(0) += 1;
    }

    /// Record a committed effect idempotently.
    ///
    /// # Errors
    /// Returns [`CaptureError::NothingCommitted`] when the outcome carries no
    /// counters, and [`CaptureError::Conflict`] when the key already maps to a
    /// different effect.
    pub fn record_effect(
        &mut self,
        capture: CaptureRecord,
    ) -> Result<CaptureOutcome, CaptureError> {
        self.record_attempt();
        if !capture.outcome.has_effects() {
            return Err(CaptureError::NothingCommitted);
        }
        if let Some(existing) = self.records.get(&capture.key) {
            if existing.effect == capture.effect {
                return Ok(CaptureOutcome::AlreadyCommitted {
                    existing: existing.effect,
                });
            }
            return Err(CaptureError::Conflict {
                key: capture.key,
                existing: existing.effect,
            });
        }
        let record = EffectRecord {
            key: capture.key,
            effect: capture.effect,
            attempt: capture.attempt,
            outcome: capture.outcome,
            policy_revision: capture.policy_revision,
            registry_version: capture.registry_version,
            committed_at: capture.committed_at,
            timeline: capture.timeline,
        };
        self.records.insert(record.key, record);
        Ok(CaptureOutcome::Recorded)
    }

    /// Execution attempts seen, including retries.
    #[must_use]
    pub fn attempts(&self) -> u64 {
        self.attempts
    }

    /// Distinct committed effects.
    #[must_use]
    pub fn effect_count(&self) -> usize {
        self.records.len()
    }

    /// Counts of attempts that ended without a committed effect.
    #[must_use]
    pub fn terminal_attempts(&self) -> &BTreeMap<&'static str, u64> {
        &self.terminal_attempts
    }

    /// The committed record for a key.
    #[must_use]
    pub fn get(&self, key: &EffectKey) -> Option<&EffectRecord> {
        self.records.get(key)
    }

    /// Summed committed effects across the ledger.
    #[must_use]
    pub fn totals(&self) -> CommittedEffects {
        let mut totals = CommittedEffects::default();
        for record in self.records.values() {
            let effects = record.outcome.effects;
            totals.tracks_created += effects.tracks_created;
            totals.tracks_reused += effects.tracks_reused;
            totals.artists_created += effects.artists_created;
            totals.releases_created += effects.releases_created;
            totals.memberships_added += effects.memberships_added;
            totals.assets_created += effects.assets_created;
            totals.assets_reused += effects.assets_reused;
            totals.metadata_fields_updated += effects.metadata_fields_updated;
        }
        totals
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quality::ReasonCode;
    use crate::reporting::outcome::{AudioDisposition, MembershipAction, MetadataEffect};
    use crate::reporting::{OperationId, SourceGeneration};

    fn key(generation: u32) -> EffectKey {
        EffectKey::new(OperationId::generate(), SourceGeneration(generation))
    }

    fn record(key: EffectKey, effect: EffectId, outcome: IngestionOutcome) -> CaptureRecord {
        CaptureRecord {
            effect,
            attempt: AttemptId::generate(),
            key,
            outcome,
            policy_revision: 1,
            registry_version: 1,
            committed_at: Timestamp::from_millis(1_000),
            timeline: OperationTimeline::new(),
        }
    }

    fn new_publication(track: bool) -> IngestionOutcome {
        IngestionOutcome {
            terminal: if track {
                TerminalOutcome::NewPublication
            } else {
                TerminalOutcome::EquivalentReused
            },
            audio: if track {
                AudioDisposition::NewAsset
            } else {
                AudioDisposition::ReusedAsset
            },
            membership: MembershipAction::Added,
            metadata: MetadataEffect::Unchanged,
            reason: None,
            effects: CommittedEffects {
                tracks_created: u32::from(track),
                tracks_reused: u32::from(!track),
                assets_created: u32::from(track),
                assets_reused: u32::from(!track),
                memberships_added: 1,
                ..CommittedEffects::default()
            },
        }
    }

    #[test]
    fn retry_returns_the_existing_effect_without_double_counting() {
        let mut ledger = EffectLedger::new();
        let key = key(1);
        let effect = EffectId::generate();
        assert_eq!(
            ledger
                .record_effect(record(key, effect, new_publication(true)))
                .expect("first commit"),
            CaptureOutcome::Recorded
        );
        assert_eq!(
            ledger
                .record_effect(record(key, effect, new_publication(true)))
                .expect("retry"),
            CaptureOutcome::AlreadyCommitted { existing: effect }
        );
        assert_eq!(ledger.attempts(), 2, "both attempts are counted");
        assert_eq!(ledger.effect_count(), 1, "one committed effect");
        assert_eq!(ledger.totals().tracks_created, 1);
        assert_eq!(ledger.totals().memberships_added, 1);
    }

    #[test]
    fn changed_content_under_one_key_is_a_conflict() {
        let mut ledger = EffectLedger::new();
        let key = key(1);
        let first = EffectId::generate();
        ledger
            .record_effect(record(key, first, new_publication(true)))
            .expect("commit");
        let second = EffectId::generate();
        assert_eq!(
            ledger.record_effect(record(key, second, new_publication(false))),
            Err(CaptureError::Conflict {
                key,
                existing: first
            })
        );
        assert_eq!(ledger.effect_count(), 1);
        assert_eq!(ledger.totals().tracks_created, 1);
    }

    #[test]
    fn a_new_source_generation_is_a_new_effect() {
        let mut ledger = EffectLedger::new();
        let operation = OperationId::generate();
        let first = EffectKey::new(operation, SourceGeneration::first());
        let second = EffectKey::new(operation, SourceGeneration::first().next().expect("next"));
        ledger
            .record_effect(record(first, EffectId::generate(), new_publication(true)))
            .expect("first generation");
        ledger
            .record_effect(record(second, EffectId::generate(), new_publication(true)))
            .expect("second generation");
        assert_eq!(ledger.effect_count(), 2);
        assert_eq!(ledger.totals().tracks_created, 2);
    }

    #[test]
    fn an_outcome_without_effects_must_be_a_terminal_attempt() {
        let mut ledger = EffectLedger::new();
        let rejected = IngestionOutcome::rejected(ReasonCode::RequiredFieldMissing);
        assert_eq!(
            ledger.record_effect(record(key(1), EffectId::generate(), rejected)),
            Err(CaptureError::NothingCommitted)
        );
        ledger.record_terminal_attempt(TerminalOutcome::Rejected);
        assert_eq!(ledger.effect_count(), 0);
        assert_eq!(ledger.attempts(), 2);
        assert_eq!(ledger.terminal_attempts().get("rejected"), Some(&1));
    }

    #[test]
    fn compilation_case_counts_disjoint_outcomes_and_only_needed_audio() {
        // 15 existing Tracks + 3 new Tracks = 18 inputs, 18 memberships, 3 assets.
        let mut ledger = EffectLedger::new();
        let operation = OperationId::generate();
        let reuse = IngestionOutcome {
            terminal: TerminalOutcome::EquivalentReused,
            audio: AudioDisposition::ReusedAsset,
            membership: MembershipAction::Added,
            metadata: MetadataEffect::Unchanged,
            reason: Some(ReasonCode::ExactBytesReused),
            effects: CommittedEffects {
                tracks_reused: 15,
                assets_reused: 15,
                memberships_added: 15,
                ..CommittedEffects::default()
            },
        };
        let new = IngestionOutcome {
            effects: CommittedEffects {
                tracks_created: 3,
                assets_created: 3,
                memberships_added: 3,
                ..CommittedEffects::default()
            },
            ..new_publication(true)
        };
        ledger
            .record_effect(record(
                EffectKey::new(operation, SourceGeneration(1)),
                EffectId::generate(),
                reuse,
            ))
            .expect("reuse effect");
        ledger
            .record_effect(record(
                EffectKey::new(operation, SourceGeneration(2)),
                EffectId::generate(),
                new,
            ))
            .expect("new effect");

        let totals = ledger.totals();
        assert_eq!(totals.tracks_created, 3);
        assert_eq!(totals.tracks_reused, 15);
        assert_eq!(totals.assets_created, 3, "no audio for reused Tracks");
        assert_eq!(totals.memberships_added, 18);
    }
}
