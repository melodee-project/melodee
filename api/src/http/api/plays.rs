//! Native play-event contract.
//!
//! A play is a client-reported listening fact, qualified centrally under a
//! versioned policy. Fetching/streaming bytes cannot create one. Events are
//! idempotent by client event identity within the authenticated account, and an
//! imported historical source can never count as a new live play.

use axum::Json;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use melodee_domain::public_id::kind;
use melodee_domain::reporting::{
    CompletionStatus, ListeningEvent, PlaybackEventKey, PlaybackSource, Qualification, Timestamp,
    qualify_play,
};
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, path_id};
use crate::http::AppState;
use crate::store::query;
use crate::store::reporting::{self, NewListeningEvent, RecordOutcome};

/// Largest accepted reported playback duration (24 hours in milliseconds).
pub const MAX_PLAYED_MS: u64 = 24 * 60 * 60 * 1_000;

/// Play submission body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayRequest {
    /// Client-generated event identity, stable across retries.
    pub event_id: String,
    /// Canonical Track public id.
    pub track_id: String,
    /// Reported listened duration.
    pub played_ms: u64,
    /// `completed`, `skipped`, `interrupted` or `unknown`.
    pub completion: String,
    /// Client occurrence instant in Unix milliseconds; server time when absent.
    pub occurred_at_millis: Option<u64>,
}

/// Play submission result.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlayResponse {
    /// Echoed client event identity.
    pub event_id: String,
    /// Canonical Track.
    pub track_id: String,
    /// `qualified`, `not_qualified` or `unknown_coverage`.
    pub qualification: &'static str,
    /// Stable qualification reason, when not qualified.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
    /// Whether this call stored a new event (false for an idempotent replay).
    pub recorded: bool,
    /// Policy revision used for the decision.
    pub policy_revision: u16,
}

/// `POST /api/v1/plays`
pub async fn record(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(request): Json<PlayRequest>,
) -> Result<(StatusCode, Json<PlayResponse>), ApiError> {
    let api = api(&state)?;
    let policy = api.policy();
    let track_id = path_id::<kind::Track>(&request.track_id, "track")?;
    if request.played_ms > MAX_PLAYED_MS {
        return Err(ApiError::unprocessable(
            "invalid_play",
            "playedMs exceeds the accepted bound",
        ));
    }
    let completion = parse_completion(&request.completion)?;
    let key = PlaybackEventKey::new("native", &request.event_id)
        .map_err(|error| ApiError::unprocessable("invalid_play", error.to_string()))?;
    let track = query::track_key(api.pool(), track_id.as_uuid())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("track"))?;
    let duration = query::playback_duration(api.pool(), track)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("track"))?;
    let Some(duration) = duration.filter(|value| *value > 0) else {
        return Err(ApiError::conflict(
            "track_not_playable",
            "the track has no verified preferred asset duration",
        ));
    };
    let occurred_at = Timestamp::from_millis(
        request
            .occurred_at_millis
            .unwrap_or_else(super::system_now_ms),
    );
    let event = ListeningEvent {
        key: key.clone(),
        listener_namespace: "account".to_owned(),
        listener_id: authenticated.account_public(),
        track,
        membership: None,
        occurred_at,
        played_ms: request.played_ms,
        source: PlaybackSource::NativeApi,
        completion,
        policy_revision: policy.revision,
    };
    let qualification = qualify_play(&event, u64::try_from(duration).ok(), &policy);
    let (qualification_name, reason) = match qualification {
        Qualification::Qualified { .. } => ("qualified", None),
        Qualification::NotQualified { reason } => ("not_qualified", Some(reason.as_str())),
        Qualification::UnknownCoverage => ("unknown_coverage", None),
    };
    let outcome = reporting::record_listening_event(
        api.pool(),
        &NewListeningEvent {
            listener_namespace: &event.listener_namespace,
            listener_id: &event.listener_id,
            event_namespace: event.key.namespace(),
            event_value: event.key.value(),
            track,
            played_ms: event.played_ms,
            source: event.source.as_str(),
            completion: event.completion.as_str(),
            qualification: qualification_name,
            policy_revision: event.policy_revision,
            occurred_at: event.occurred_at,
        },
    )
    .await
    .map_err(ApiError::from_store)?;
    let recorded = matches!(outcome, RecordOutcome::Recorded(_));
    // Clear live Now Playing presence when this device reports finishing,
    // skipping, or interrupting the Track currently marked as playing (never
    // clearing if the device has already started streaming the next Track).
    if matches!(
        completion,
        CompletionStatus::Completed | CompletionStatus::Skipped | CompletionStatus::Interrupted
    ) && let Some(device_key) = super::stream::native_device_key(&authenticated)
    {
        let _ = crate::store::now_playing::clear_if_track(
            api.pool(),
            authenticated.account.public_id().as_uuid(),
            &device_key,
            track_id,
        )
        .await;
    }
    Ok((
        if recorded {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        },
        Json(PlayResponse {
            event_id: request.event_id,
            track_id: track_id.to_hyphenated(),
            qualification: qualification_name,
            reason,
            recorded,
            policy_revision: policy.revision,
        }),
    ))
}

fn parse_completion(value: &str) -> Result<CompletionStatus, ApiError> {
    match value {
        "completed" => Ok(CompletionStatus::Completed),
        "skipped" => Ok(CompletionStatus::Skipped),
        "interrupted" => Ok(CompletionStatus::Interrupted),
        "unknown" => Ok(CompletionStatus::Unknown),
        _ => Err(ApiError::unprocessable(
            "invalid_play",
            "completion must be completed, skipped, interrupted or unknown",
        )),
    }
}

fn api(state: &AppState) -> Result<&std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
}
