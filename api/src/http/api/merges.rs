//! Bounded merge-journal reads (PROD-06).
//!
//! An operator can inspect the recorded source/surviving identities, the actor,
//! the reason and the moved-reference inventory. The response states explicitly
//! whether a supported reversal is still possible; it never presents history as
//! automatically reversible or re-reversible.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, ListResponse, path_id, require_capability};
use crate::http::AppState;
use crate::store::merge_history::{self, MERGE_REVERSAL_WINDOW_DAYS};
use melodee_domain::public_id::kind;

const CAPABILITY: &str = "admin_catalog";

/// One merge-journal row.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MergeDto {
    /// Merge public id.
    pub id: String,
    /// Source Track public id.
    pub from_track_id: String,
    /// Source Track title.
    pub from_track_title: String,
    /// Surviving Track public id.
    pub to_track_id: String,
    /// Surviving Track title.
    pub to_track_title: String,
    /// Administrator actor.
    pub actor: String,
    /// Recorded reason.
    pub reason: String,
    /// Merge epoch milliseconds.
    pub merged_at_millis: i64,
    /// Reversal epoch milliseconds, when reversed.
    pub reversed_at_millis: Option<i64>,
    /// Reversal actor.
    pub reversed_by: Option<String>,
    /// Reversal reason.
    pub reversed_reason: Option<String>,
    /// Moved canonical references.
    pub moved_references: i64,
    /// Source credits coalesced into the survivor.
    pub dropped_credits: i64,
    /// Journaled favorites.
    pub favorite_records: i64,
    /// Journaled listener-history summaries.
    pub history_summary_records: i64,
    /// Whether a supported reversal is still possible.
    pub reversible: bool,
    /// Documented reversal window in days.
    pub reversal_window_days: i64,
}

impl From<merge_history::MergeJournalEntry> for MergeDto {
    fn from(row: merge_history::MergeJournalEntry) -> Self {
        Self {
            id: row.public_id.to_hyphenated(),
            from_track_id: row.from_track.to_hyphenated(),
            from_track_title: row.from_title,
            to_track_id: row.to_track.to_hyphenated(),
            to_track_title: row.to_title,
            actor: row.actor,
            reason: row.reason,
            merged_at_millis: row.merged_at_ms,
            reversed_at_millis: row.reversed_at_ms,
            reversed_by: row.reversed_by,
            reversed_reason: row.reversed_reason,
            moved_references: row.moved_references,
            dropped_credits: row.dropped_credits,
            favorite_records: row.favorite_records,
            history_summary_records: row.history_summary_records,
            reversible: row.reversible,
            reversal_window_days: MERGE_REVERSAL_WINDOW_DAYS,
        }
    }
}

/// One moved-reference count.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceKindDto {
    /// Reference kind.
    pub kind: String,
    /// Count.
    pub count: i64,
}

/// One dropped source credit.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DroppedCreditDto {
    /// Credited Artist public id.
    pub artist_id: String,
    /// Role.
    pub role: String,
    /// Position.
    pub position: i16,
    /// Retained billing text.
    pub billing_text: Option<String>,
}

/// Merge-journal detail.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MergeDetailDto {
    /// Journal summary.
    #[serde(flatten)]
    pub merge: MergeDto,
    /// Moved references grouped by kind.
    pub references_by_kind: Vec<ReferenceKindDto>,
    /// Source credits coalesced into the survivor.
    pub dropped_credit_rows: Vec<DroppedCreditDto>,
    /// Whether a dropped source asset lock is journaled.
    pub dropped_asset_lock: bool,
    /// Dropped source field-lock fields.
    pub dropped_field_locks: Vec<String>,
}

/// Journal list query.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MergeListQuery {
    /// Page size (1-100, default 25).
    pub limit: Option<u32>,
    /// Opaque cursor (merge public id).
    pub cursor: Option<String>,
}

/// `GET /api/v1/admin/merges`
pub async fn list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<MergeListQuery>,
) -> Result<Json<ListResponse<MergeDto>>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let max_limit = super::max_page_size();
    let limit = query.limit.unwrap_or_else(super::default_page_size);
    if limit == 0 || limit > max_limit {
        return Err(ApiError::bad_request(
            "invalid_page",
            format!("limit must be between 1 and {max_limit}"),
        ));
    }
    let after = query
        .cursor
        .as_deref()
        .map(|value| path_id::<kind::Merge>(value, "cursor"))
        .transpose()?;
    let mut rows = merge_history::merge_journal_page(api.pool(), i64::from(limit) + 1, after)
        .await
        .map_err(ApiError::from_store)?;
    let next_cursor = if u32::try_from(rows.len()).unwrap_or(0) > limit {
        rows.truncate(limit as usize);
        rows.last().map(|row| row.public_id.to_hyphenated())
    } else {
        None
    };
    Ok(Json(ListResponse {
        items: rows.into_iter().map(MergeDto::from).collect(),
        next_cursor,
    }))
}

/// `GET /api/v1/admin/merges/{merge_id}`
pub async fn detail(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(merge_id): Path<String>,
) -> Result<Json<MergeDetailDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let merge = path_id::<kind::Merge>(&merge_id, "merge")?;
    let row = merge_history::merge_journal_detail(api.pool(), merge)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("merge"))?;
    Ok(Json(MergeDetailDto {
        merge: MergeDto::from(row.merge),
        references_by_kind: row
            .references_by_kind
            .into_iter()
            .map(|(kind, count)| ReferenceKindDto { kind, count })
            .collect(),
        dropped_credit_rows: row
            .dropped_credit_rows
            .into_iter()
            .map(
                |(artist_id, role, position, billing_text)| DroppedCreditDto {
                    artist_id: artist_id.to_hyphenated(),
                    role,
                    position,
                    billing_text,
                },
            )
            .collect(),
        dropped_asset_lock: row.dropped_asset_lock,
        dropped_field_locks: row.dropped_field_locks,
    }))
}
