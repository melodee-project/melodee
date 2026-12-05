//! Native bounded playlist evaluation endpoints and snapshot export.

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use melodee_domain::public_id::kind;
use serde::{Deserialize, Serialize};
use sqlx::types::Uuid;

use super::dynamic_playlists::{
    PreviewBody, ResultPolicyDto, map_definition_error, map_session_error, personal_actor,
};
use super::{ApiError, Authenticated, path_id, system_now_ms};
use crate::http::AppState;
use crate::playlist::evaluation as evaluation_service;
use crate::playlist::export::{self as export_document, SnapshotSource, snapshot_document};
use crate::store::playlist_evaluations::{EvaluationHeader, EvaluationItem};
use crate::store::playlists::ManagementScope;

/// One frozen evaluation occurrence DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationItemDto {
    /// Occurrence UUID.
    pub occurrence_id: String,
    /// 1-based ordinal.
    pub ordinal: i32,
    /// Canonical Track public id.
    pub track_id: String,
    /// Captured title.
    pub title: String,
    /// Captured preferred duration.
    pub duration_millis: Option<i64>,
    /// Whether a playable preferred asset exists now.
    pub available: bool,
}

/// One ordered evaluation page DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationPageDto {
    /// Session public id.
    pub evaluation_id: String,
    /// Source playlist id (saved sessions).
    pub source_playlist_id: Option<String>,
    /// Captured source revision (saved sessions).
    pub revision: Option<i64>,
    /// Draft digest (draft sessions).
    pub draft_digest: Option<String>,
    /// Evaluation creation instant.
    pub evaluated_at_millis: i64,
    /// Fixed expiry instant.
    pub expires_at_millis: i64,
    /// Applied selection mode.
    pub mode: &'static str,
    /// Applied result policy.
    pub applied_policy: ResultPolicyDto,
    /// Capped result count.
    pub result_count: i32,
    /// Whether an extra matching Track existed.
    pub has_more_matches: bool,
    /// Sum of known durations.
    pub known_duration_millis: i64,
    /// Items with unknown duration.
    pub unknown_duration_count: i32,
    /// Ordered items on this page.
    pub items: Vec<EvaluationItemDto>,
    /// Cursor for the next page.
    pub next_cursor: Option<String>,
}

/// Create-evaluation body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateEvaluationBody {
    /// Expected saved revision.
    pub revision: i64,
    /// `explicit` (default) or `automatic`.
    pub mode: Option<String>,
    /// Optional initial page size.
    pub page_size: Option<u32>,
}

/// Page query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluationPageQuery {
    /// Page size 1-100.
    pub page_size: Option<u32>,
    /// Opaque position cursor.
    pub cursor: Option<String>,
}

fn api(state: &AppState) -> Result<std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .cloned()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
}

fn now_ms() -> i64 {
    i64::try_from(system_now_ms()).unwrap_or(i64::MAX)
}

fn item_dto(item: &EvaluationItem) -> EvaluationItemDto {
    EvaluationItemDto {
        occurrence_id: item.occurrence.to_hyphenated(),
        ordinal: item.ordinal,
        track_id: item.track.to_hyphenated(),
        title: item.title.clone(),
        duration_millis: item.duration_ms,
        available: item.available,
    }
}

async fn page_dto(
    state: &AppState,
    header: &EvaluationHeader,
    items: &[EvaluationItem],
    next_cursor: Option<String>,
) -> Result<EvaluationPageDto, ApiError> {
    let app = api(state)?;
    let (source_playlist_id, revision, draft_digest) = match &header.source {
        crate::store::playlist_evaluations::EvaluationSource::Saved {
            playlist_id,
            revision,
        } => {
            let summary = crate::store::playlists::fetch_definition_by_key(
                app.pool(),
                Uuid::nil(),
                *playlist_id,
            )
            .await
            .map_err(super::dynamic_playlists::map_store)?;
            (
                summary.map(|summary| summary.public_id.to_hyphenated()),
                Some(*revision),
                None,
            )
        }
        crate::store::playlist_evaluations::EvaluationSource::Draft { digest, .. } => {
            (None, None, Some(digest.clone()))
        }
    };
    Ok(EvaluationPageDto {
        evaluation_id: header.public_id.to_hyphenated(),
        source_playlist_id,
        revision,
        draft_digest,
        evaluated_at_millis: header.created_at_ms,
        expires_at_millis: header.expires_at_ms,
        mode: if header.selection_mode == "automatic" {
            "automatic"
        } else {
            "explicit"
        },
        applied_policy: ResultPolicyDto {
            order: header.order.as_str().to_owned(),
            max_tracks: header.max_tracks,
        },
        result_count: header.result_count.unwrap_or(0),
        has_more_matches: header.has_more_matches.unwrap_or(false),
        known_duration_millis: header.known_duration_ms.unwrap_or(0),
        unknown_duration_count: header.unknown_duration_count.unwrap_or(0),
        items: items.iter().map(item_dto).collect(),
        next_cursor,
    })
}

/// Evaluate an unsaved draft for the given fixed scope.
///
/// # Errors
/// Returns authorization, validation, quota, timeout or persistence failures.
pub(crate) async fn preview(
    state: &AppState,
    authenticated: &Authenticated,
    scope: ManagementScope,
    body: PreviewBody,
) -> Result<Json<EvaluationPageDto>, ApiError> {
    let app = api(state)?;
    let actor = personal_actor(state, authenticated).await?;
    let input = body.definition.input()?;
    let opened = evaluation_service::begin_draft(
        app.pool(),
        &actor,
        now_ms(),
        scope,
        &input,
        body.mode.as_deref(),
        body.page_size,
        None,
    )
    .await
    .map_err(map_session_error)?;
    let dto = page_dto(state, &opened.header, &opened.items, opened.next_cursor).await?;
    Ok(Json(dto))
}

/// `POST /api/v1/playlists/preview`
///
/// # Errors
/// Returns validation, quota, timeout or persistence failures.
pub async fn preview_personal(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<PreviewBody>,
) -> Result<Json<EvaluationPageDto>, ApiError> {
    preview(&state, &authenticated, ManagementScope::Personal, body).await
}

/// `POST /api/v1/playlists/{playlist_id}/evaluations`
///
/// # Errors
/// Returns authority, policy, quota, timeout or persistence failures.
pub async fn create_evaluation(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(playlist_id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<CreateEvaluationBody>,
) -> Result<(StatusCode, Json<EvaluationPageDto>), ApiError> {
    let app = api(&state)?;
    let actor = personal_actor(&state, &authenticated).await?;
    let playlist = path_id::<kind::Playlist>(&playlist_id, "playlist")?;
    let key = headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 200)
        .map(str::to_owned);
    let opened = evaluation_service::begin_saved(
        app.pool(),
        &actor,
        now_ms(),
        playlist,
        body.revision,
        body.mode.as_deref(),
        body.page_size,
        key.as_deref(),
    )
    .await
    .map_err(map_session_error)?;
    let dto = page_dto(&state, &opened.header, &opened.items, opened.next_cursor).await?;
    Ok((StatusCode::CREATED, Json(dto)))
}

/// `GET /api/v1/playlist-evaluations/{evaluation_id}`
///
/// # Errors
/// Returns invalidation, expiry, authority or persistence failures.
pub async fn get_evaluation(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(evaluation_id): Path<String>,
    Query(query): Query<EvaluationPageQuery>,
) -> Result<Json<EvaluationPageDto>, ApiError> {
    let app = api(&state)?;
    let actor = personal_actor(&state, &authenticated).await?;
    let evaluation = path_id::<kind::PlaylistEvaluation>(&evaluation_id, "evaluation")?;
    let page = evaluation_service::read_page(
        app.pool(),
        &actor,
        now_ms(),
        evaluation,
        query.page_size,
        query.cursor.as_deref(),
    )
    .await
    .map_err(map_session_error)?;
    let dto = page_dto(&state, &page.header, &page.items, page.next_cursor).await?;
    Ok(Json(dto))
}

/// `DELETE /api/v1/playlist-evaluations/{evaluation_id}`
///
/// # Errors
/// Returns persistence failure only; foreign sessions are not found.
pub async fn delete_evaluation(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(evaluation_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let app = api(&state)?;
    let actor = personal_actor(&state, &authenticated).await?;
    let evaluation = path_id::<kind::PlaylistEvaluation>(&evaluation_id, "evaluation")?;
    evaluation_service::cancel(app.pool(), &actor, evaluation)
        .await
        .map_err(map_session_error)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/v1/playlist-evaluations/{evaluation_id}/snapshot`
///
/// # Errors
/// Returns invalidation, expiry, authority or persistence failures.
pub async fn export_snapshot(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(evaluation_id): Path<String>,
) -> Result<Json<export_document::SnapshotDocument>, ApiError> {
    let app = api(&state)?;
    let actor = personal_actor(&state, &authenticated).await?;
    let evaluation = path_id::<kind::PlaylistEvaluation>(&evaluation_id, "evaluation")?;
    let snapshot = evaluation_service::snapshot(app.pool(), &actor, now_ms(), evaluation)
        .await
        .map_err(map_session_error)?;
    let instance = super::portability::instance_id(app.public_base_url());
    let source = match &snapshot.header.source {
        crate::store::playlist_evaluations::EvaluationSource::Saved {
            playlist_id,
            revision,
        } => {
            let summary = crate::store::playlists::fetch_definition_by_key(
                app.pool(),
                authenticated.account.public_id().as_uuid(),
                *playlist_id,
            )
            .await
            .map_err(super::dynamic_playlists::map_store)?;
            SnapshotSource {
                namespace: "melodee".to_owned(),
                instance: instance.clone(),
                id: summary.map_or_else(String::new, |summary| summary.public_id.to_hyphenated()),
                revision: Some(*revision),
            }
        }
        crate::store::playlist_evaluations::EvaluationSource::Draft { .. } => SnapshotSource {
            namespace: "melodee".to_owned(),
            instance: instance.clone(),
            id: snapshot.header.public_id.to_hyphenated(),
            revision: None,
        },
    };
    let contexts = track_contexts(&app, &snapshot.items).await?;
    Ok(Json(snapshot_document(
        &snapshot.header,
        source,
        &snapshot.items,
        &contexts,
        &instance,
        now_ms(),
    )))
}

async fn track_contexts(
    app: &super::NativeApi,
    items: &[EvaluationItem],
) -> Result<HashMap<Uuid, (Option<String>, Option<String>)>, ApiError> {
    let ids: Vec<Uuid> = items.iter().map(|item| item.track.as_uuid()).collect();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Uuid, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT t.public_id, primary_artist.display_name, primary_release.title \
         FROM track t \
         LEFT JOIN LATERAL ( \
             SELECT ar.display_name FROM track_artist_credit c \
             JOIN artist ar ON ar.id = c.artist_id \
             WHERE c.track_id = t.id ORDER BY c.position, c.id LIMIT 1 \
         ) primary_artist ON TRUE \
         LEFT JOIN LATERAL ( \
             SELECT r.title FROM release_membership m \
             JOIN release r ON r.id = m.release_id \
             WHERE m.track_id = t.id AND r.retired_at IS NULL \
             ORDER BY m.id LIMIT 1 \
         ) primary_release ON TRUE \
         WHERE t.public_id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(app.pool())
    .await
    .map_err(|error| {
        map_definition_error(crate::playlist::definition::DefinitionError::Store(
            crate::store::StoreError::Database(error),
        ))
    })?;
    Ok(rows
        .into_iter()
        .map(|(id, artist, release)| (id, (artist, release)))
        .collect())
}
