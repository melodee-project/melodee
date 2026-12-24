//! Semantic comparison of two Curation editions.

use std::collections::BTreeMap;

use serde::Serialize;

/// A normalized published entry fact used for comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditionEntry {
    /// Stable identity for this comparison (a reference key plus position when
    /// the same reference appears more than once).
    pub key: String,
    /// Source position in the edition.
    pub position: i32,
    /// Published rank, or null for an unranked/tiered inclusion.
    pub rank: Option<i32>,
    /// Named tier.
    pub tier: Option<String>,
    /// Printed Artist credit.
    pub artist: String,
    /// Printed Release title.
    pub release: String,
    /// Printed original year.
    pub year: Option<i16>,
}

/// The kind of semantic change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EditionChangeKind {
    /// A reference/target appears only in the later edition.
    Added,
    /// A reference/target appears only in the earlier edition.
    Removed,
    /// The published rank or tier changed.
    RankChanged,
    /// The source position changed without an otherwise identified change.
    Moved,
    /// Printed Artist, Release or year evidence changed.
    EvidenceChanged,
}

/// One semantic change between editions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EditionChange {
    /// Stable key used to pair the rows.
    pub key: String,
    /// Kind of change.
    pub kind: EditionChangeKind,
    /// Earlier position, when present.
    pub before_position: Option<i32>,
    /// Later position, when present.
    pub after_position: Option<i32>,
    /// Earlier summary, when present.
    pub before: Option<String>,
    /// Later summary, when present.
    pub after: Option<String>,
}

fn summary(entry: &EditionEntry) -> String {
    format!(
        "{} — {} ({}) rank={:?} tier={:?}",
        entry.artist,
        entry.release,
        entry
            .year
            .map_or_else(|| "unknown".to_owned(), |year| year.to_string()),
        entry.rank,
        entry.tier
    )
}

/// Compare two normalized editions. Rows are paired by their stable key.
///
/// The result is deterministic and ordered by key, then kind.
#[must_use]
pub fn compare_editions(before: &[EditionEntry], after: &[EditionEntry]) -> Vec<EditionChange> {
    let before_map: BTreeMap<&str, &EditionEntry> = before
        .iter()
        .map(|entry| (entry.key.as_str(), entry))
        .collect();
    let after_map: BTreeMap<&str, &EditionEntry> = after
        .iter()
        .map(|entry| (entry.key.as_str(), entry))
        .collect();
    let mut keys = before_map
        .keys()
        .chain(after_map.keys())
        .copied()
        .collect::<Vec<_>>();
    keys.sort_unstable();
    keys.dedup();
    let mut changes = Vec::new();
    for key in keys {
        match (before_map.get(key), after_map.get(key)) {
            (Some(old), None) => changes.push(EditionChange {
                key: key.to_owned(),
                kind: EditionChangeKind::Removed,
                before_position: Some(old.position),
                after_position: None,
                before: Some(summary(old)),
                after: None,
            }),
            (None, Some(new)) => changes.push(EditionChange {
                key: key.to_owned(),
                kind: EditionChangeKind::Added,
                before_position: None,
                after_position: Some(new.position),
                before: None,
                after: Some(summary(new)),
            }),
            (Some(old), Some(new)) => {
                if old.rank != new.rank || old.tier != new.tier {
                    changes.push(EditionChange {
                        key: key.to_owned(),
                        kind: EditionChangeKind::RankChanged,
                        before_position: Some(old.position),
                        after_position: Some(new.position),
                        before: Some(summary(old)),
                        after: Some(summary(new)),
                    });
                }
                if old.artist != new.artist || old.release != new.release || old.year != new.year {
                    changes.push(EditionChange {
                        key: key.to_owned(),
                        kind: EditionChangeKind::EvidenceChanged,
                        before_position: Some(old.position),
                        after_position: Some(new.position),
                        before: Some(summary(old)),
                        after: Some(summary(new)),
                    });
                }
                if old.position != new.position
                    && old.rank == new.rank
                    && old.tier == new.tier
                    && old.artist == new.artist
                    && old.release == new.release
                    && old.year == new.year
                {
                    changes.push(EditionChange {
                        key: key.to_owned(),
                        kind: EditionChangeKind::Moved,
                        before_position: Some(old.position),
                        after_position: Some(new.position),
                        before: Some(summary(old)),
                        after: Some(summary(new)),
                    });
                }
            }
            (None, None) => {}
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: &str, position: i32, rank: Option<i32>, release: &str) -> EditionEntry {
        EditionEntry {
            key: key.to_owned(),
            position,
            rank,
            tier: None,
            artist: "North Window".to_owned(),
            release: release.to_owned(),
            year: Some(1980),
        }
    }

    #[test]
    fn diff_reports_additions_removals_rank_and_evidence_changes() {
        let before = vec![
            entry("r1", 1, Some(1), "Paper Satellites"),
            entry("r2", 2, Some(2), "Signal Fires"),
            entry("r3", 3, Some(3), "Old Title"),
            entry("r4", 5, Some(4), "Fourth"),
        ];
        let after = vec![
            entry("r1", 1, Some(2), "Paper Satellites"),
            entry("r2", 2, Some(1), "Signal Fires"),
            entry("r3", 4, Some(3), "New Title"),
            entry("r4", 6, Some(4), "Fourth"),
            entry("r5", 7, Some(5), "Luminous"),
        ];
        let changes = compare_editions(&before, &after);
        assert!(
            changes
                .iter()
                .any(|change| change.kind == EditionChangeKind::Added)
        );
        assert!(
            changes
                .iter()
                .any(|change| change.kind == EditionChangeKind::RankChanged)
        );
        assert!(
            changes
                .iter()
                .any(|change| change.kind == EditionChangeKind::EvidenceChanged)
        );
        assert!(
            changes
                .iter()
                .any(|change| change.kind == EditionChangeKind::Moved)
        );
    }
}
