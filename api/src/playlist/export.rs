//! Portable definition and evaluated snapshot documents.

use serde::Serialize;

use crate::store::playlist_evaluations::{EvaluationHeader, EvaluationItem};
use crate::store::playlists::{PlaylistSummary, ResultOrder, ResultPolicy};
use sha2::{Digest, Sha256};

/// Native definition interchange schema name.
pub const DEFINITION_SCHEMA: &str = "melodee-dynamic-playlist/1";
/// Evaluated snapshot schema name.
pub const SNAPSHOT_SCHEMA: &str = "melodee-playlist-snapshot/1";

/// Portable source identity.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SourceRef {
    /// Source namespace.
    pub namespace: String,
    /// Source installation instance.
    pub instance: String,
    /// Source reference within the namespace.
    pub id: String,
}

/// Portable result policy.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PolicyDocument {
    /// Order key.
    pub order: &'static str,
    /// Whole-evaluation cap.
    pub max_tracks: i32,
}

impl From<ResultPolicy> for PolicyDocument {
    fn from(policy: ResultPolicy) -> Self {
        Self {
            order: policy.order.as_str(),
            max_tracks: policy.max_tracks,
        }
    }
}

/// Native definition document (`melodee-dynamic-playlist/1`).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DefinitionDocument {
    /// Schema name.
    pub schema: &'static str,
    /// Source identity.
    pub source: SourceRef,
    /// Title.
    pub title: String,
    /// Description.
    pub description: Option<String>,
    /// Kind.
    pub kind: &'static str,
    /// Visibility.
    pub visibility: &'static str,
    /// Lifecycle.
    pub is_active: bool,
    /// MQL version.
    pub mql_version: &'static str,
    /// MQL source.
    pub mql_query: String,
    /// Explicit policy.
    pub result_policy: PolicyDocument,
}

/// Build a portable definition document.
///
/// # Errors
/// Returns `None` when the definition has no explicit bounded policy; callers map
/// that to `result_policy_required`.
#[must_use]
pub fn definition_document(
    summary: &PlaylistSummary,
    instance: &str,
) -> Option<DefinitionDocument> {
    let policy = summary.result_policy?;
    let query = summary.mql_query.clone()?;
    Some(DefinitionDocument {
        schema: DEFINITION_SCHEMA,
        source: SourceRef {
            namespace: "melodee".to_owned(),
            instance: instance.to_owned(),
            id: summary.public_id.to_hyphenated(),
        },
        title: summary.title.clone(),
        description: summary.description.clone(),
        kind: "dynamic",
        visibility: summary.visibility.as_str(),
        is_active: summary.is_active,
        mql_version: "mql/1",
        mql_query: query,
        result_policy: policy.into(),
    })
}

/// Snapshot source metadata.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotSource {
    /// Source namespace.
    pub namespace: String,
    /// Source installation instance.
    pub instance: String,
    /// Source playlist reference.
    pub id: String,
    /// Captured revision for a saved source.
    pub revision: Option<i64>,
}

/// Snapshot Track reference.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotTrack {
    /// Namespace.
    pub namespace: String,
    /// Installation instance.
    pub instance: String,
    /// Canonical Track id in that instance.
    pub id: String,
    /// Captured title.
    pub captured_title: String,
    /// Captured preferred duration in milliseconds.
    pub captured_duration_millis: Option<i64>,
    /// Current primary Artist display name, when resolvable.
    pub artist: Option<String>,
    /// Current primary Release title, when resolvable.
    pub release: Option<String>,
}

/// One ordered snapshot occurrence.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotEntry {
    /// Occurrence UUID.
    pub occurrence_id: String,
    /// 1-based ordinal.
    pub ordinal: i32,
    /// Whether a playable preferred asset exists now.
    pub available: bool,
    /// Track reference.
    pub track: SnapshotTrack,
}

/// Evaluated static snapshot document (`melodee-playlist-snapshot/1`).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotDocument {
    /// Schema name.
    pub schema: &'static str,
    /// Static kind.
    pub kind: &'static str,
    /// Source metadata.
    pub source: SnapshotSource,
    /// Evaluation session id.
    pub evaluation_id: String,
    /// Evaluation creation instant.
    pub evaluated_at_millis: i64,
    /// Export instant.
    pub exported_at_millis: i64,
    /// Applied selection mode.
    pub selection_mode: String,
    /// Applied policy.
    pub result_policy: PolicyDocument,
    /// Ordered occurrences.
    pub entries: Vec<SnapshotEntry>,
}

/// Build the ordered snapshot envelope from a frozen session.
#[must_use]
#[allow(clippy::implicit_hasher)]
pub fn snapshot_document(
    header: &EvaluationHeader,
    source: SnapshotSource,
    items: &[EvaluationItem],
    contexts: &std::collections::HashMap<sqlx::types::Uuid, (Option<String>, Option<String>)>,
    instance: &str,
    exported_at_millis: i64,
) -> SnapshotDocument {
    let entries = items
        .iter()
        .map(|item| {
            let (artist, release) = contexts
                .get(&item.track.as_uuid())
                .cloned()
                .unwrap_or((None, None));
            SnapshotEntry {
                occurrence_id: item.occurrence.to_hyphenated(),
                ordinal: item.ordinal,
                available: item.available,
                track: SnapshotTrack {
                    namespace: "melodee".to_owned(),
                    instance: instance.to_owned(),
                    id: item.track.to_hyphenated(),
                    captured_title: item.title.clone(),
                    captured_duration_millis: item.duration_ms,
                    artist,
                    release,
                },
            }
        })
        .collect();
    SnapshotDocument {
        schema: SNAPSHOT_SCHEMA,
        kind: "static",
        source,
        evaluation_id: header.public_id.to_hyphenated(),
        evaluated_at_millis: header.created_at_ms,
        exported_at_millis,
        selection_mode: header.selection_mode.clone(),
        result_policy: PolicyDocument {
            order: header.order.as_str(),
            max_tracks: header.max_tracks,
        },
        entries,
    }
}

/// Compare two fixed orders for stable route tests.
#[must_use]
pub fn order_name(order: ResultOrder) -> &'static str {
    order.as_str()
}

/// Semantic digest for an import candidate.
///
/// Hashes a fixed normalized field order plus the route-fixed scope, source,
/// mode and expected target, never an unspecified map iteration order.
#[must_use]
pub fn definition_digest_for_import(
    definition: &crate::playlist::definition::DefinitionInput,
    source: &crate::playlist::import::ImportSource,
    scope: &str,
    mode: &str,
) -> String {
    let normalized = serde_json::json!({
        "scope": scope,
        "mode": mode,
        "source": {
            "namespace": source.namespace,
            "instance": source.instance,
            "id": source.reference,
        },
        "title": definition.title.trim(),
        "description": definition.description,
        "visibility": definition.visibility.as_str(),
        "mqlVersion": definition.mql_version,
        "mqlQuery": definition.mql_query.trim(),
        "order": definition.result_policy.order.as_str(),
        "maxTracks": definition.result_policy.max_tracks,
    });
    let bytes = serde_json::to_vec(&normalized).expect("normalized digest serializes");
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let mut hex = String::with_capacity(64);
    for byte in hasher.finalize() {
        use core::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}
