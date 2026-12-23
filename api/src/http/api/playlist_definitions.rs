//! Personal dynamic playlist definition routes and read-only metadata.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use melodee_domain::public_id::kind;
use melodee_domain::reporting::Timestamp;
use serde::Deserialize;

use super::dynamic_playlists::{
    ActiveBody, ActiveResponse, CreatedDefinitionDto, DefinitionBody, DefinitionMetadataDto,
    DefinitionPageDto, DefinitionsListQuery, decode_list_cursor, definition_digest, digest,
    encode_list_cursor, idempotency_key, map_definition_error, map_store, personal_actor,
    set_cursor_parts,
};
use super::{ApiError, Authenticated, path_id, system_now_ms};
use crate::http::AppState;
use crate::playlist::definition as definition_service;
use crate::playlist::export::{DefinitionDocument, definition_document};
use crate::store::playlists::{
    DefinitionFilter, DefinitionSort, DefinitionView, ManagementScope, ResultOrder, Visibility,
};

fn api(state: &AppState) -> Result<std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .cloned()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
}

fn now() -> Timestamp {
    Timestamp::from_millis(system_now_ms())
}

/// Optional revision query for definition export.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportQuery {
    /// Expected revision; a stale value is `409 revision_conflict`.
    pub revision: Option<i64>,
}

fn filter_digest(query: &DefinitionsListQuery, view: &str) -> String {
    digest(&format!(
        "view={view}|q={}|state={}|visibility={}|order={}|sort={}",
        query.q.as_deref().unwrap_or(""),
        query.state.as_deref().unwrap_or("all"),
        query.visibility.as_deref().unwrap_or(""),
        query.order.as_deref().unwrap_or(""),
        query.list_sort.as_deref().unwrap_or("title_asc"),
    ))
}

/// `GET /api/v1/playlists/definitions`
///
/// # Errors
/// Returns validation, authorization or persistence failures.
#[allow(clippy::too_many_lines)]
pub async fn list_definitions(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<DefinitionsListQuery>,
) -> Result<Json<DefinitionPageDto>, ApiError> {
    let app = api(&state)?;
    let actor = personal_actor(&state, &authenticated).await?;
    let view = match query.view.as_deref().unwrap_or("mine") {
        "mine" => DefinitionView::Mine,
        "shared" => DefinitionView::Shared,
        _ => {
            return Err(ApiError::bad_request(
                "invalid_view",
                "view must be mine or shared",
            ));
        }
    };
    let sort = match query.list_sort.as_deref().unwrap_or("title_asc") {
        "title_asc" => DefinitionSort::TitleAsc,
        "updated_desc" => DefinitionSort::UpdatedDesc,
        _ => {
            return Err(ApiError::bad_request(
                "invalid_list_sort",
                "listSort must be title_asc or updated_desc",
            ));
        }
    };
    let max_size = super::max_page_size();
    let limit = query.limit.unwrap_or_else(super::default_page_size);
    if !(1..=max_size).contains(&limit) {
        return Err(ApiError::bad_request(
            "invalid_limit",
            format!("limit must be 1-{max_size}"),
        ));
    }
    let view_name = if view == DefinitionView::Shared {
        "shared"
    } else {
        "mine"
    };
    let filter_digest = filter_digest(&query, view_name);
    let (after_title_key, after_updated_ms, after_public_id) = match query.cursor.as_deref() {
        None => (None, None, None),
        Some(value) => {
            let position = decode_list_cursor(value, sort, &filter_digest)?;
            set_cursor_parts(position, sort)
        }
    };
    let (active, visibility) = if view == DefinitionView::Shared {
        (Some(true), Some(Visibility::Public))
    } else {
        (
            match query.state.as_deref() {
                None | Some("" | "all") => None,
                Some("active") => Some(true),
                Some("inactive") => Some(false),
                Some(_) => {
                    return Err(ApiError::bad_request(
                        "invalid_state",
                        "state must be active, inactive or all",
                    ));
                }
            },
            match query.visibility.as_deref() {
                None | Some("") => None,
                Some("private") => Some(Visibility::Private),
                Some("public") => Some(Visibility::Public),
                Some(_) => {
                    return Err(ApiError::bad_request(
                        "invalid_visibility",
                        "visibility must be private or public",
                    ));
                }
            },
        )
    };
    let result_order = match query.order.as_deref() {
        None | Some("") => None,
        Some(value) => Some(
            ResultOrder::parse(value)
                .ok_or_else(|| ApiError::bad_request("invalid_order", "unknown result order"))?,
        ),
    };
    let filter = DefinitionFilter {
        view,
        q: query.q.as_deref(),
        active,
        visibility,
        result_order,
        sort,
        after_title_key: after_title_key.as_deref(),
        after_updated_ms,
        after_public_id,
        limit,
    };
    let page = definition_service::list(app.pool(), &actor, &filter)
        .await
        .map_err(map_definition_error)?;
    let next_cursor = if page.has_more {
        page.items
            .last()
            .map(|item| encode_list_cursor(sort, &filter_digest, item))
    } else {
        None
    };
    Ok(Json(DefinitionPageDto {
        items: page
            .items
            .iter()
            .map(|summary| {
                DefinitionMetadataDto::from_summary(
                    summary,
                    crate::playlist::authorization::permissions_for(&actor, summary),
                )
            })
            .collect(),
        next_cursor,
    }))
}

/// `POST /api/v1/playlists/definitions`
///
/// # Errors
/// Returns validation, idempotency or persistence failures.
pub async fn create_definition(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    headers: HeaderMap,
    Json(body): Json<DefinitionBody>,
) -> Result<(StatusCode, Json<CreatedDefinitionDto>), ApiError> {
    let app = api(&state)?;
    let actor = personal_actor(&state, &authenticated).await?;
    let key = idempotency_key(&headers)?;
    let input = body.input()?;
    let semantic = definition_digest(&input, "personal");
    if let Some(receipt) = crate::store::playlist_imports::find_receipt(
        app.pool(),
        authenticated.account_key,
        "create_personal_definition",
        &key,
    )
    .await
    .map_err(map_store)?
    {
        if receipt.semantic_digest != semantic {
            return Err(ApiError::conflict(
                "idempotency_conflict",
                "the idempotency key was used for a different definition",
            ));
        }
        let playlist = melodee_domain::public_id::PublicId::<kind::Playlist>::from_uuid(
            receipt.result_public_id,
        );
        let resolved = definition_service::read(app.pool(), &actor, playlist)
            .await
            .map_err(map_definition_error)?;
        return Ok((
            StatusCode::OK,
            Json(CreatedDefinitionDto {
                playlist_id: resolved.summary.public_id.to_hyphenated(),
                revision: receipt.applied_revision,
                replayed: true,
            }),
        ));
    }
    let created = definition_service::create(
        app.pool(),
        &actor,
        now(),
        ManagementScope::Personal,
        &input,
        body.is_active.unwrap_or(true),
    )
    .await
    .map_err(map_definition_error)?;
    crate::store::playlist_imports::insert_receipt(
        app.pool(),
        authenticated.account_key,
        "create_personal_definition",
        &key,
        &semantic,
        created.public_id.as_uuid(),
        created.revision,
    )
    .await
    .map_err(map_store)?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedDefinitionDto {
            playlist_id: created.public_id.to_hyphenated(),
            revision: created.revision,
            replayed: false,
        }),
    ))
}

/// `GET /api/v1/playlists/{playlist_id}/metadata`
///
/// # Errors
/// Returns not-found or persistence failures.
pub async fn get_metadata(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(playlist_id): Path<String>,
) -> Result<Json<DefinitionMetadataDto>, ApiError> {
    let app = api(&state)?;
    let actor = personal_actor(&state, &authenticated).await?;
    let playlist = path_id::<kind::Playlist>(&playlist_id, "playlist")?;
    let resolved = definition_service::read(app.pool(), &actor, playlist)
        .await
        .map_err(map_definition_error)?;
    Ok(Json(DefinitionMetadataDto::from_resolved(&resolved)))
}

/// `PUT /api/v1/playlists/{playlist_id}/active`
///
/// # Errors
/// Returns not-found, revision or persistence failures.
pub async fn set_active(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(playlist_id): Path<String>,
    Json(body): Json<ActiveBody>,
) -> Result<Json<ActiveResponse>, ApiError> {
    let app = api(&state)?;
    let actor = personal_actor(&state, &authenticated).await?;
    let playlist = path_id::<kind::Playlist>(&playlist_id, "playlist")?;
    let resolved = definition_service::read(app.pool(), &actor, playlist)
        .await
        .map_err(map_definition_error)?;
    if resolved.summary.management_scope != ManagementScope::Personal {
        return Err(ApiError::not_found("playlist"));
    }
    let revision = definition_service::set_active(
        app.pool(),
        &actor,
        now(),
        playlist,
        body.revision,
        body.is_active,
    )
    .await
    .map_err(map_definition_error)?;
    Ok(Json(ActiveResponse { revision }))
}

/// `GET /api/v1/playlists/{playlist_id}/definition?revision=`
///
/// # Errors
/// Returns not-found, policy, revision or persistence failures.
pub async fn export_definition(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(playlist_id): Path<String>,
    Query(query): Query<ExportQuery>,
) -> Result<Json<DefinitionDocument>, ApiError> {
    export_definition_inner(&state, &authenticated, &playlist_id, query.revision).await
}

async fn export_definition_inner(
    state: &AppState,
    authenticated: &Authenticated,
    playlist_id: &str,
    expected: Option<i64>,
) -> Result<Json<DefinitionDocument>, ApiError> {
    let app = api(state)?;
    let actor = personal_actor(state, authenticated).await?;
    let playlist = path_id::<kind::Playlist>(playlist_id, "playlist")?;
    let resolved = definition_service::read(app.pool(), &actor, playlist)
        .await
        .map_err(map_definition_error)?;
    if let Some(expected) = expected
        && expected != resolved.summary.revision
    {
        return Err(ApiError::conflict(
            "revision_conflict",
            "the playlist changed; refresh and retry with the current revision",
        ));
    }
    if resolved.summary.kind != crate::store::playlists::PlaylistKind::Dynamic {
        return Err(ApiError::bad_request(
            "invalid_kind",
            "the definition export route requires a dynamic playlist",
        ));
    }
    let instance = super::portability::instance_id(app.public_base_url());
    definition_document(&resolved.summary, &instance)
        .map(Json)
        .ok_or_else(|| {
            ApiError::conflict(
                "result_policy_required",
                "save an explicit result policy before exporting this definition",
            )
        })
}

/// Administrative catalog export (includes inactive definitions).
///
/// # Errors
/// Returns authorization, not-found, policy or revision failures.
pub async fn admin_export_definition(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(playlist_id): Path<String>,
    Query(query): Query<ExportQuery>,
) -> Result<Json<DefinitionDocument>, ApiError> {
    let app = api(&state)?;
    let actor = personal_actor(&state, &authenticated).await?;
    let playlist = path_id::<kind::Playlist>(&playlist_id, "playlist")?;
    let resolved = definition_service::read(app.pool(), &actor, playlist)
        .await
        .map_err(map_definition_error)?;
    if resolved.summary.management_scope != ManagementScope::Catalog || !actor.admin_catalog {
        return Err(ApiError::not_found("playlist"));
    }
    if let Some(expected) = query.revision
        && expected != resolved.summary.revision
    {
        return Err(ApiError::conflict(
            "revision_conflict",
            "the playlist changed; refresh and retry with the current revision",
        ));
    }
    let instance = super::portability::instance_id(app.public_base_url());
    definition_document(&resolved.summary, &instance)
        .map(Json)
        .ok_or_else(|| {
            ApiError::conflict(
                "result_policy_required",
                "save an explicit result policy before exporting this definition",
            )
        })
}
