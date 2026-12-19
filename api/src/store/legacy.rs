//! Read-only legacy-export reconciliation against the current Catalog (S2-01).
//!
//! Candidates are reported; they are never auto-accepted and nothing is written.

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::text::search_key;
use serde::Serialize;
use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::legacy_import::PreviewTrack;
use crate::store::StoreError;

/// Maximum rows reconciled in one request.
pub const MAX_RECONCILE_ROWS: usize = 2_000;
/// Native candidates may be this much shorter than the legacy duration.
const NATIVE_SHORTFALL_TOLERANCE_MS: i64 = 2_000;

/// One Catalog candidate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileCandidate {
    /// Canonical Track public id.
    pub track_id: String,
    /// Canonical title.
    pub title: String,
    /// Preferred duration, when known.
    pub duration_ms: Option<i64>,
}

/// Per-row reconciliation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileRow {
    /// Legacy id.
    pub legacy_id: String,
    /// Legacy title.
    pub title: String,
    /// `matched`, `ambiguous` or `unmatched`.
    pub status: String,
    /// Candidate Tracks.
    pub candidates: Vec<ReconcileCandidate>,
}

/// Reconciliation report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileReport {
    /// Rows considered.
    pub rows: u64,
    /// Matched rows.
    pub matched: u64,
    /// Ambiguous rows.
    pub ambiguous: u64,
    /// Unmatched rows.
    pub unmatched: u64,
    /// Per-row outcomes.
    pub outcomes: Vec<ReconcileRow>,
    /// Explicitly no Catalog writes occurred.
    pub writes: bool,
}

/// Reconcile accepted preview rows by normalized title and optional duration.
///
/// # Errors
/// Returns [`StoreError`] for over-limit input or database failure.
pub async fn reconcile(
    pool: &PgPool,
    accepted: &[PreviewTrack],
) -> Result<ReconcileReport, StoreError> {
    if accepted.len() > MAX_RECONCILE_ROWS {
        return Err(StoreError::InvalidInput(
            "reconciliation row limit exceeded".to_owned(),
        ));
    }
    let mut outcomes = Vec::with_capacity(accepted.len());
    let (mut matched, mut ambiguous, mut unmatched) = (0_u64, 0_u64, 0_u64);
    for row in accepted {
        let Some(key) = search_key(&row.title) else {
            unmatched += 1;
            outcomes.push(ReconcileRow {
                legacy_id: row.legacy_id.clone(),
                title: row.title.clone(),
                status: "unmatched".to_owned(),
                candidates: Vec::new(),
            });
            continue;
        };
        let rows: Vec<(Uuid, String, Option<i64>)> = sqlx::query_as(
            "SELECT t.public_id, t.title, a.duration_ms \
             FROM track t LEFT JOIN media_asset a ON a.id = t.preferred_asset_id \
             WHERE t.title_key = $1 AND t.retired_at IS NULL \
             ORDER BY t.id LIMIT 5",
        )
        .bind(key.as_str())
        .fetch_all(pool)
        .await?;
        let candidates: Vec<ReconcileCandidate> = rows
            .into_iter()
            .filter(|(_, _, duration)| match (row.duration_ms, *duration) {
                (Some(expected), Some(actual)) => {
                    actual >= expected - NATIVE_SHORTFALL_TOLERANCE_MS
                }
                _ => true,
            })
            .map(|(id, title, duration_ms)| ReconcileCandidate {
                track_id: PublicId::<kind::Track>::from_uuid(id).to_hyphenated(),
                title,
                duration_ms,
            })
            .collect();
        let status = match candidates.len() {
            0 => {
                unmatched += 1;
                "unmatched"
            }
            1 => {
                matched += 1;
                "matched"
            }
            _ => {
                ambiguous += 1;
                "ambiguous"
            }
        };
        outcomes.push(ReconcileRow {
            legacy_id: row.legacy_id.clone(),
            title: row.title.clone(),
            status: status.to_owned(),
            candidates,
        });
    }
    Ok(ReconcileReport {
        rows: u64::try_from(accepted.len()).unwrap_or(u64::MAX),
        matched,
        ambiguous,
        unmatched,
        outcomes,
        writes: false,
    })
}
