//! Unified administrative log viewer endpoint.
//!
//! Reads from the process-local bounded in-memory tracing ring buffer (never
//! PostgreSQL) and requires `admin_jobs`.

use axum::Json;
use axum::extract::{Extension, Query, State};
use serde::Deserialize;

use super::{ApiError, Authenticated, default_page_size, max_page_size, require_capability};
use crate::http::AppState;
use crate::telemetry::{self, LogPage, LogQuery};

const CAPABILITY: &str = "admin_jobs";

/// Query parameters for `GET /api/v1/admin/logs`.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct AdminLogsQuery {
    /// Free-text substring filter across message, target, level and structured fields.
    pub q: Option<String>,
    /// Optional severity filter (`error`, `warn`, `info`, `debug`, `trace`).
    pub level: Option<String>,
    /// Optional target/module substring filter.
    pub target: Option<String>,
    /// Optional sequence cursor returned by the previous page.
    pub cursor: Option<String>,
    /// Page size (`1..=max_page_size`, defaults to configured `default_page_size`).
    pub limit: Option<u32>,
}

/// `GET /api/v1/admin/logs`
pub async fn list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<AdminLogsQuery>,
) -> Result<Json<LogPage>, ApiError> {
    require_capability(&state, &authenticated, CAPABILITY).await?;

    let max_limit = max_page_size();
    let limit = query.limit.unwrap_or_else(default_page_size);
    if !(1..=max_limit).contains(&limit) {
        return Err(ApiError::bad_request(
            "invalid_page",
            format!("limit must be between 1 and {max_limit}"),
        ));
    }

    let level = match query
        .level
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => None,
        Some(raw) => {
            let upper = raw.to_ascii_uppercase();
            if matches!(
                upper.as_str(),
                "ERROR" | "WARN" | "INFO" | "DEBUG" | "TRACE"
            ) {
                Some(upper)
            } else {
                return Err(ApiError::bad_request(
                    "invalid_level",
                    "level must be one of error, warn, info, debug, trace",
                ));
            }
        }
    };

    let before_seq = match query
        .cursor
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => None,
        Some(raw) => Some(raw.parse::<u64>().map_err(|_| {
            ApiError::bad_request("invalid_cursor", "cursor must be a valid log sequence id")
        })?),
    };

    let page = telemetry::query_logs(&LogQuery {
        q: query.q,
        level,
        target: query.target,
        before_seq,
        limit: usize::try_from(limit).unwrap_or(25),
    });

    Ok(Json(page))
}
