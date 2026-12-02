//! Authenticated operator diagnostics for authentication-mail delivery (SEC-28).
//!
//! The read is gated by the `admin_accounts` capability and requires an
//! interactive administrative session (automation credentials are refused by the
//! central route/scope policy). It returns only bounded, non-secret delivery
//! health. Public sign-in and recovery responses remain generic.

use axum::Json;
use axum::extract::{Extension, State};
use melodee_domain::reporting::Timestamp;
use serde::Serialize;

use super::{ApiError, Authenticated, require_capability, system_now_ms};
use crate::auth::mail_delivery::{self, MailDeliveryHealth};
use crate::http::AppState;

/// Operator-facing delivery diagnostics DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MailDiagnosticsDto {
    /// Whether authentication mail delivery is configured.
    pub configured: bool,
    /// `unconfigured`, `unknown`, `healthy` or `degraded`.
    pub state: String,
    /// A failure is newer than the last success.
    pub degraded: bool,
    /// The failure record is older than the staleness threshold.
    pub stale: bool,
    /// Staleness threshold in milliseconds.
    pub stale_after_ms: i64,
    /// Last successful delivery, epoch milliseconds.
    pub last_success_at_millis: Option<i64>,
    /// Last failed delivery, epoch milliseconds.
    pub last_failure_at_millis: Option<i64>,
    /// Stable non-secret failure reason code.
    pub last_failure_reason: Option<String>,
    /// Delivery purpose of the last failure.
    pub last_failure_operation: Option<String>,
}

impl From<MailDeliveryHealth> for MailDiagnosticsDto {
    fn from(health: MailDeliveryHealth) -> Self {
        Self {
            configured: health.configured,
            state: health.state.to_owned(),
            degraded: health.degraded,
            stale: health.stale,
            stale_after_ms: i64::try_from(health.stale_after_ms).unwrap_or(i64::MAX),
            last_success_at_millis: health.last_success_at_ms,
            last_failure_at_millis: health.last_failure_at_ms,
            last_failure_reason: health.last_failure_reason,
            last_failure_operation: health.last_failure_operation,
        }
    }
}

/// `GET /api/v1/admin/auth/mail-diagnostics`
pub async fn get(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<MailDiagnosticsDto>, ApiError> {
    let api = require_capability(&state, &authenticated, "admin_accounts").await?;
    let configured = api.magic_link_delivery().is_some();
    let health = mail_delivery::health(
        api.pool(),
        configured,
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(health.into()))
}
