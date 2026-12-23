//! In-app notifications and per-account notification subscriptions (S5-04/D4).
//!
//! The inbox contains only sanitized operational events for the caller's account.
//! Subscriptions choose channels, a minimum severity and an optional event
//! allowlist; delivery fanout, deduplication/aggregation and retries are server-side.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use melodee_domain::public_id::kind;
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, default_page_size, max_page_size, path_id, system_now_ms};
use crate::http::AppState;
use crate::notify::{self, Subscription, SubscriptionError};

/// Inbox query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxQuery {
    /// Page size.
    pub limit: Option<u32>,
    /// Only unread notifications.
    pub unread_only: Option<bool>,
}

/// Inbox notification.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboxDto {
    /// Public id.
    pub id: String,
    /// Event kind.
    pub event_kind: String,
    /// Severity.
    pub severity: String,
    /// Sanitized summary.
    pub summary: String,
    /// Aggregated occurrences.
    pub occurrences: i32,
    /// Created epoch milliseconds.
    pub created_at_millis: i64,
    /// Last occurrence epoch milliseconds.
    pub last_occurred_at_millis: Option<i64>,
    /// Read epoch milliseconds.
    pub read_at_millis: Option<i64>,
}

/// Inbox page.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InboxPage {
    /// Notifications, newest first.
    pub items: Vec<InboxDto>,
}

/// Read-all result.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MarkedDto {
    /// Notifications marked read.
    pub updated: u64,
}

/// Subscription DTO.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SubscriptionDto {
    /// `in_app`, `email` or `telegram`.
    pub channel: String,
    /// `info`, `warning` or `critical`.
    pub minimum_severity: String,
    /// Whether it is active.
    pub enabled: bool,
    /// Optional event allowlist (empty means all).
    #[serde(default)]
    pub event_kinds: Vec<String>,
}

/// Subscription list.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionList {
    /// Subscriptions.
    pub items: Vec<SubscriptionDto>,
}

/// Subscription replacement body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SubscriptionBody {
    /// Complete replacement set.
    pub items: Vec<SubscriptionDto>,
}

fn api(state: &AppState) -> Result<std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .cloned()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
}

fn require_interactive(authenticated: &Authenticated) -> Result<(), ApiError> {
    if authenticated.automation_scopes.is_some() {
        return Err(ApiError::forbidden(
            "an interactive session is required to manage notifications",
        ));
    }
    Ok(())
}

fn map_subscription(error: SubscriptionError) -> ApiError {
    match error {
        SubscriptionError::Invalid(message) => {
            ApiError::bad_request("invalid_subscription", message)
        }
        SubscriptionError::NotFound => ApiError::not_found("account"),
        SubscriptionError::Store(error) => {
            ApiError::from_store(crate::store::StoreError::Database(error))
        }
    }
}

/// `GET /api/v1/notifications`
pub async fn inbox(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<InboxQuery>,
) -> Result<Json<InboxPage>, ApiError> {
    require_interactive(&authenticated)?;
    let api = api(&state)?;
    let max_size = max_page_size();
    let limit = query.limit.unwrap_or_else(default_page_size);
    if limit == 0 || limit > max_size {
        return Err(ApiError::bad_request(
            "invalid_limit",
            format!("limit must be 1-{max_size}"),
        ));
    }
    let items = notify::inbox(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        i32::try_from(limit).unwrap_or(25),
        query.unread_only.unwrap_or(false),
    )
    .await
    .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    Ok(Json(InboxPage {
        items: items
            .into_iter()
            .map(|item| InboxDto {
                id: item.id,
                event_kind: item.event_kind,
                severity: item.severity,
                summary: item.summary,
                occurrences: item.occurrences,
                created_at_millis: item.created_at_ms,
                last_occurred_at_millis: item.last_occurred_at_ms,
                read_at_millis: item.read_at_ms,
            })
            .collect(),
    }))
}

/// `PUT /api/v1/notifications/{notification_id}/read`
pub async fn mark_read(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(notification_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    require_interactive(&authenticated)?;
    let api = api(&state)?;
    let notification = path_id::<kind::Operation>(&notification_id, "notification")?;
    let updated = notify::mark_read(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        notification.as_uuid(),
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    if !updated {
        return Err(ApiError::not_found("notification"));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// `PUT /api/v1/notifications/read-all`
pub async fn mark_all_read(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<MarkedDto>, ApiError> {
    require_interactive(&authenticated)?;
    let api = api(&state)?;
    let updated = notify::mark_all_read(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    Ok(Json(MarkedDto { updated }))
}

/// `GET /api/v1/auth/notification-subscriptions`
pub async fn subscriptions(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<SubscriptionList>, ApiError> {
    require_interactive(&authenticated)?;
    let api = api(&state)?;
    let items = notify::subscriptions(api.pool(), authenticated.account.public_id().as_uuid())
        .await
        .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    Ok(Json(SubscriptionList {
        items: items
            .into_iter()
            .map(|subscription| SubscriptionDto {
                channel: subscription.channel,
                minimum_severity: subscription.minimum_severity,
                enabled: subscription.enabled,
                event_kinds: subscription.event_kinds,
            })
            .collect(),
    }))
}

/// `PUT /api/v1/auth/notification-subscriptions`
pub async fn set_subscriptions(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<SubscriptionBody>,
) -> Result<Json<SubscriptionList>, ApiError> {
    require_interactive(&authenticated)?;
    let api = api(&state)?;
    let replacement: Vec<Subscription> = body
        .items
        .iter()
        .map(|item| Subscription {
            channel: item.channel.clone(),
            minimum_severity: item.minimum_severity.clone(),
            enabled: item.enabled,
            event_kinds: item.event_kinds.clone(),
        })
        .collect();
    notify::set_subscriptions(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        &replacement,
    )
    .await
    .map_err(map_subscription)?;
    subscriptions(State(state), Extension(authenticated)).await
}
