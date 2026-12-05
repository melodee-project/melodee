//! Curated release charts.
//!
//! Read-only for listeners: hidden charts are absent and every item exposes the
//! printed artist/album plus the linked Release when one exists.

use axum::Json;
use axum::extract::{Path, Query, State};
use serde::{Deserialize, Serialize};

use super::{ApiError, ListResponse};
use crate::http::AppState;
use crate::store::charts;

/// Chart list query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartListQuery {
    /// Page size.
    pub limit: Option<i64>,
}

/// Chart summary DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChartSummaryDto {
    /// Public identifier (the slug).
    pub id: String,
    /// URL slug.
    pub slug: String,
    /// Title.
    pub title: String,
    /// Publishing source name.
    pub source_name: Option<String>,
    /// Publishing source URL.
    pub source_url: Option<String>,
    /// Chart year.
    pub year: Option<i16>,
    /// Description.
    pub description: Option<String>,
    /// Tags.
    pub tags: Vec<String>,
    /// Item count.
    pub item_count: i64,
    /// Whether a generated playlist is enabled.
    pub is_generated_playlist_enabled: bool,
}

impl From<charts::ChartSummary> for ChartSummaryDto {
    fn from(summary: charts::ChartSummary) -> Self {
        Self {
            id: summary.slug.clone(),
            slug: summary.slug,
            title: summary.title,
            source_name: summary.source_name,
            source_url: summary.source_url,
            year: summary.year,
            description: summary.description,
            tags: summary.tags,
            item_count: summary.item_count,
            is_generated_playlist_enabled: summary.is_generated_playlist_enabled,
        }
    }
}

/// One ranked chart item DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChartItemDto {
    /// Rank (1 is the top).
    pub rank: i32,
    /// Printed artist name.
    pub artist_name: String,
    /// Printed album title.
    pub album_title: String,
    /// Printed release year.
    pub release_year: Option<i16>,
    /// Linked Release public id, when linked.
    pub release_id: Option<String>,
    /// Linked Release title, when linked.
    pub release_title: Option<String>,
    /// Linked Release artwork, when linked.
    pub artwork_url: Option<String>,
}

impl From<charts::ChartItem> for ChartItemDto {
    fn from(item: charts::ChartItem) -> Self {
        let release_id = item
            .release_public_id
            .map(|public_id| public_id.hyphenated().to_string());
        let artwork_url = release_id
            .as_ref()
            .map(|id| format!("/api/v1/artworks/release/{id}"));
        Self {
            rank: item.rank,
            artist_name: item.artist_name,
            album_title: item.album_title,
            release_year: item.release_year.or(item.linked_year),
            release_id,
            release_title: item.release_title,
            artwork_url,
        }
    }
}

/// Chart detail DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChartDetailDto {
    /// Summary fields.
    #[serde(flatten)]
    pub chart: ChartSummaryDto,
    /// Ranked items.
    pub items: Vec<ChartItemDto>,
}

/// `GET /api/v1/charts`
pub async fn list(
    State(state): State<AppState>,
    Query(query): Query<ChartListQuery>,
) -> Result<Json<ListResponse<ChartSummaryDto>>, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let limit = query.limit.unwrap_or(50);
    if !(1..=charts::MAX_CHART_PAGE).contains(&limit) {
        return Err(ApiError::bad_request(
            "invalid_limit",
            format!("limit must be 1-{}", charts::MAX_CHART_PAGE),
        ));
    }
    let items = charts::list(api.pool(), limit)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ListResponse {
        items: items.into_iter().map(ChartSummaryDto::from).collect(),
        next_cursor: None,
    }))
}

/// `GET /api/v1/charts/{slug}`
pub async fn detail(
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> Result<Json<ChartDetailDto>, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let detail = charts::detail(api.pool(), &slug)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("chart"))?;
    Ok(Json(ChartDetailDto {
        chart: ChartSummaryDto::from(detail.summary),
        items: detail.items.into_iter().map(ChartItemDto::from).collect(),
    }))
}
