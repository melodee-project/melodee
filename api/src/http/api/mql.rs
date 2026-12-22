//! MQL validation and execution endpoints (S4 C1).
//!
//! MQL is server-owned: clients submit text, the server validates it against the
//! published `mql/1` registry and compiles it to parameterized SQL. Account
//! authorization is injected by the server, and the response never exposes the
//! compiled SQL.

use axum::Json;
use axum::extract::{Extension, State};
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, catalog::TrackDto, default_page_size, max_page_size};
use crate::http::AppState;
use crate::mql::{self, MqlError};

/// Validation request.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidateBody {
    /// MQL source.
    pub query: String,
}

/// Validation response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ValidationDto {
    /// Whether the query is executable.
    pub valid: bool,
    /// MQL version.
    pub version: &'static str,
    /// AST node count when valid.
    pub node_count: Option<usize>,
    /// Stable errors with source byte ranges.
    pub errors: Vec<MqlError>,
}

/// Execution request.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteBody {
    /// MQL source.
    pub query: String,
    /// Page size (1–100, default 25).
    pub limit: Option<u32>,
    /// Opaque cursor from a previous page.
    pub cursor: Option<String>,
}

/// Execution response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteDto {
    /// MQL version.
    pub version: &'static str,
    /// Matching Tracks in deterministic order.
    pub items: Vec<TrackDto>,
    /// Cursor for the next page.
    pub next_cursor: Option<String>,
}


/// `GET /api/v1/mql/fields`
pub async fn fields() -> Json<mql::Registry> {
    Json(mql::registry())
}

/// `POST /api/v1/mql/validate`
pub async fn validate(Json(body): Json<ValidateBody>) -> Json<ValidationDto> {
    match mql::parse(&body.query) {
        Ok(program) => Json(ValidationDto {
            valid: true,
            version: program.version(),
            node_count: Some(program.nodes),
            errors: Vec::new(),
        }),
        Err(errors) => Json(ValidationDto {
            valid: false,
            version: mql::MQL_VERSION,
            node_count: None,
            errors,
        }),
    }
}

/// `POST /api/v1/mql/execute`
pub async fn execute(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<ExecuteBody>,
) -> Result<Json<ExecuteDto>, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let max_size = max_page_size();
    let limit = body.limit.unwrap_or_else(default_page_size);
    if limit == 0 || limit > max_size {
        return Err(ApiError::bad_request(
            "invalid_limit",
            format!("limit must be 1-{max_size}"),
        ));
    }
    let program = mql::parse(&body.query).map_err(ApiError::mql)?;
    let cursor = match body.cursor.as_deref() {
        None => None,
        Some(value) => Some(mql::decode_cursor(value).ok_or_else(|| {
            ApiError::bad_request("invalid_cursor", "the cursor is not a valid MQL position")
        })?),
    };
    let mut page = mql::execute(
        api.pool(),
        authenticated.account_key,
        &authenticated.account_public(),
        &program,
        cursor.as_ref(),
        limit,
    )
    .await
    .map_err(ApiError::from_store)?;
    crate::store::query::fill_track_context(api.pool(), &mut page.items)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ExecuteDto {
        version: mql::MQL_VERSION,
        items: page.items.into_iter().map(TrackDto::from).collect(),
        next_cursor: page.next_cursor,
    }))
}
