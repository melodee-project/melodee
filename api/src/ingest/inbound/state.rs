//! Watcher scan-state policy: stable-handled failures, ignored paths and source revisions (ADR-0094).

use std::collections::{BTreeMap, HashMap, HashSet};

use sqlx::types::Uuid;

use crate::store::auto_ingest::AlbumState;

/// Build the emission-time skip map from watcher scan state.
///
/// A directory qualifies when its last watcher job reached a terminal state
/// (`failed`/`cancelled`), the job committed no ingestion effect (a committed
/// effect still needs the consumption pass), a seen signature is recorded and
/// the seen signature still equals the accepted signature — the directory has
/// not changed since the terminal job. The scan compares the directory's live
/// signature against the recorded seen signature at walk time, so a directory
/// that changed afterwards is never skipped. This is the ADR-0055
/// continuation: handled, unchanged candidates are skipped at emission instead
/// of consuming the per-scan budget.
///
/// A directory whose content changed after the terminal job carries
/// `seen != signature` and must stay emittable: ADR-0051's quiescence gate
/// then observes it unchanged once and re-enqueues it. Skipping it here would
/// strand it forever, because the defer records the new signature as seen and
/// the next scan would treat the directory as stable.
pub fn stable_handled_skip_map<S: std::hash::BuildHasher>(
    states: &BTreeMap<String, AlbumState>,
    committed_jobs: &HashSet<Uuid, S>,
) -> HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for (source_path, state) in states {
        if state.is_ignored() || !state.is_current_revision() {
            continue;
        }
        let terminal = matches!(
            state.last_job_state.as_deref(),
            Some("failed" | "cancelled")
        );
        if !terminal {
            continue;
        }
        let Some(job) = state.last_job_public_id else {
            continue;
        };
        if committed_jobs.contains(&job.as_uuid()) {
            continue;
        }
        let Some(seen) = &state.seen_signature else {
            continue;
        };
        if seen != &state.signature {
            // Changed since the accepted job: keep it emittable so the
            // ADR-0051 quiescence gate can re-enqueue it once stable.
            continue;
        }
        map.insert(source_path.clone(), seen.clone());
    }
    map
}

/// Source paths an operator has ignored/quarantined: skipped at emission.
#[must_use]
pub fn ignored_paths(states: &BTreeMap<String, AlbumState>) -> HashSet<String> {
    states
        .iter()
        .filter(|(_, state)| state.is_ignored())
        .map(|(path, _)| path.clone())
        .collect()
}

/// Whether a recorded state is current enough to drive the quiescence gate.
///
/// States from an older source policy revision are treated like a first
/// sighting so a parser improvement re-evaluates them once (ADR-0094).
#[must_use]
pub fn effective_state(state: Option<&AlbumState>) -> Option<&AlbumState> {
    state.filter(|value| !value.is_ignored() && value.is_current_revision())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(revision: i32, ignored: bool) -> AlbumState {
        AlbumState {
            source_path: "complete/Album".to_owned(),
            signature: "sig".to_owned(),
            seen_signature: Some("sig".to_owned()),
            last_job_state: Some("failed".to_owned()),
            last_job_public_id: Some(melodee_domain::public_id::PublicId::<
                melodee_domain::public_id::kind::Job,
            >::generate()),
            source_revision: revision,
            ignored_at_ms: ignored.then_some(1),
            ignored_by: ignored.then(|| "operator".to_owned()),
            ignore_reason: ignored.then(|| "reason".to_owned()),
        }
    }

    #[test]
    fn stale_revision_and_ignored_states_are_not_stable_handled() {
        let mut states = BTreeMap::new();
        states.insert(
            "current".to_owned(),
            state(crate::store::auto_ingest::INBOUND_SOURCE_REVISION, false),
        );
        states.insert(
            "stale".to_owned(),
            state(
                crate::store::auto_ingest::INBOUND_SOURCE_REVISION - 1,
                false,
            ),
        );
        states.insert(
            "ignored".to_owned(),
            state(crate::store::auto_ingest::INBOUND_SOURCE_REVISION, true),
        );
        let committed = HashSet::new();
        let map = stable_handled_skip_map(&states, &committed);
        assert!(map.contains_key("current"));
        assert!(!map.contains_key("stale"));
        assert!(!map.contains_key("ignored"));
        assert_eq!(ignored_paths(&states).len(), 1);
        assert!(ignored_paths(&states).contains("ignored"));
        assert!(effective_state(states.get("stale")).is_none());
    }
}
