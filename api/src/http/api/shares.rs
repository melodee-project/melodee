//! Public sharing API (S5-03/D3).
//!
//! Owners create explicit, expiring, revocable shares of one playlist, Release or
//! Track. Recipients use an opaque 256-bit token stored only as a digest; they see
//! only the shared scope, never the owner's Catalog, favorites, history or
//! preferences. The API stays headless: recipient-facing pages are a separate
//! application consuming these endpoints.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use melodee_domain::public_id::kind;
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, default_page_size, max_page_size, path_id, system_now_ms};
use crate::http::AppState;
use crate::store::shares::{self, PageCursor, ResolvedShare, ShareKind, ShareSummary};

/// Create body.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CreateBody {
    /// `playlist`, `release` or `track`.
    pub target_kind: String,
    /// Target public id.
    pub target_id: String,
    /// Lifetime in days (1–365, default 30).
    pub expires_in_days: Option<u32>,
    /// Optional metadata-open budget.
    pub max_uses: Option<i32>,
}

/// Created share.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CreatedDto {
    /// Public id.
    pub id: String,
    /// Recipient token; returned exactly once.
    pub token: String,
    /// Relative recipient path (the caller composes the absolute URL).
    pub share_path: String,
    /// Expiry epoch milliseconds.
    pub expires_at_millis: u64,
    /// Use budget.
    pub max_uses: Option<i32>,
}

/// Share inventory row.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ShareDto {
    /// Public id.
    pub id: String,
    /// Target kind.
    pub target_kind: &'static str,
    /// Target public id.
    pub target_id: String,
    /// Target title.
    pub title: Option<String>,
    /// Expiry epoch milliseconds.
    pub expires_at_millis: i64,
    /// Use budget.
    pub max_uses: Option<i32>,
    /// Metadata opens used.
    pub use_count: i32,
    /// Revoked.
    pub revoked: bool,
    /// Created epoch milliseconds.
    pub created_at_millis: i64,
    /// Last used epoch milliseconds.
    pub last_used_millis: Option<i64>,
}

impl From<ShareSummary> for ShareDto {
    fn from(share: ShareSummary) -> Self {
        Self {
            id: share.public_id.to_hyphenated(),
            target_kind: share.kind.as_str(),
            target_id: share.target,
            title: share.title,
            expires_at_millis: share.expires_at_ms,
            max_uses: share.max_uses,
            use_count: share.use_count,
            revoked: share.revoked,
            created_at_millis: share.created_at_ms,
            last_used_millis: share.last_used_ms,
        }
    }
}

/// Share list.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ShareList {
    /// Shares.
    pub items: Vec<ShareDto>,
}

/// Recipient query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipientQuery {
    /// Page size.
    pub limit: Option<u32>,
    /// Opaque composite page cursor.
    pub cursor: Option<String>,
}

/// Recipient item.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecipientItemDto {
    /// Track id.
    pub track_id: String,
    /// Title.
    pub title: String,
    /// Duration milliseconds.
    pub duration_millis: Option<i64>,
    /// Playlist position or Release track position.
    pub position: Option<i32>,
    /// Release disc number.
    pub disc_number: Option<i32>,
    /// Section.
    pub section: Option<String>,
    /// Note.
    pub note: Option<String>,
    /// Playable now.
    pub playable: bool,
    /// Streaming path (present only when playable).
    pub stream_path: Option<String>,
}

/// Recipient view.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecipientView {
    /// Share kind.
    pub kind: &'static str,
    /// Target title.
    pub title: Option<String>,
    /// Share expiry epoch milliseconds.
    pub expires_at_millis: i64,
    /// End of the bounded playback authorization window.
    pub playback_expires_at_millis: i64,
    /// Items page.
    pub items: Vec<RecipientItemDto>,
    /// Opaque next-page cursor.
    pub next_cursor: Option<String>,
}

fn api(state: &AppState) -> Result<std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .cloned()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
}

fn now() -> Timestamp {
    Timestamp::from_millis(system_now_ms())
}

fn kind_from(value: &str) -> Result<ShareKind, ApiError> {
    ShareKind::parse(value).ok_or_else(|| {
        ApiError::bad_request(
            "invalid_target_kind",
            "targetKind must be playlist, release or track",
        )
    })
}

fn share_url_path(token: &str) -> String {
    format!("/api/v1/public/shares/{token}")
}

/// `POST /api/v1/shares`
pub async fn create(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<CreateBody>,
) -> Result<(StatusCode, Json<CreatedDto>), ApiError> {
    let api = api(&state)?;
    let kind = kind_from(&body.target_kind)?;
    let target = match kind {
        ShareKind::Playlist => path_id::<kind::Playlist>(&body.target_id, "playlist")?.as_uuid(),
        ShareKind::Release => path_id::<kind::Release>(&body.target_id, "release")?.as_uuid(),
        ShareKind::Track => path_id::<kind::Track>(&body.target_id, "track")?.as_uuid(),
    };
    let days = body.expires_in_days.unwrap_or(30);
    if days == 0 || days > 365 {
        return Err(ApiError::bad_request(
            "invalid_expiry",
            "expiresInDays must be 1-365",
        ));
    }
    let created = shares::create(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        kind,
        target,
        Some(u64::from(days) * 24 * 60 * 60 * 1_000),
        body.max_uses,
        now(),
    )
    .await
    .map_err(|error| match error {
        crate::store::StoreError::InvalidInput(message) => {
            ApiError::bad_request("invalid_share", message)
        }
        crate::store::StoreError::NotFound => ApiError::not_found("share target"),
        other => ApiError::from_store(other),
    })?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedDto {
            id: created.public_id.to_hyphenated(),
            share_path: share_url_path(&created.token),
            token: created.token,
            expires_at_millis: created.expires_at_ms,
            max_uses: created.max_uses,
        }),
    ))
}

/// `GET /api/v1/shares`
pub async fn list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<RecipientQuery>,
) -> Result<Json<ShareList>, ApiError> {
    let api = api(&state)?;
    let max_size = max_page_size();
    let limit = query.limit.unwrap_or_else(default_page_size);
    if limit == 0 || limit > max_size {
        return Err(ApiError::bad_request(
            "invalid_limit",
            format!("limit must be 1-{max_size}"),
        ));
    }
    let items = shares::list(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        limit,
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(ShareList {
        items: items.into_iter().map(ShareDto::from).collect(),
    }))
}

/// `DELETE /api/v1/shares/{share_id}`
pub async fn revoke(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(share_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let api = api(&state)?;
    let share = path_id::<kind::Operation>(&share_id, "share")?;
    shares::revoke(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        share,
        now(),
    )
    .await
    .map_err(|error| match error {
        crate::store::StoreError::NotFound => ApiError::not_found("share"),
        other => ApiError::from_store(other),
    })?;
    Ok(StatusCode::NO_CONTENT)
}

async fn recipient(
    api: &super::NativeApi,
    token: &str,
) -> Result<(ResolvedShare, Option<String>, i64, i64), ApiError> {
    let opened = shares::resolve(api.pool(), token, now())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("share"))?;
    let title = shares::target_title(api.pool(), &opened.share)
        .await
        .map_err(ApiError::from_store)?;
    let expires: (i64,) = sqlx::query_as(
        "SELECT (EXTRACT(EPOCH FROM expires_at) * 1000)::bigint FROM public_share \
         WHERE public_id = $1",
    )
    .bind(opened.share.public_id.as_uuid())
    .fetch_one(api.pool())
    .await
    .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    Ok((
        opened.share,
        title,
        expires.0,
        opened.playback_expires_at_ms,
    ))
}

/// `GET /api/v1/public/shares/{token}`
pub async fn recipient_view(
    State(state): State<AppState>,
    Path(token): Path<String>,
    Query(query): Query<RecipientQuery>,
) -> Result<Json<RecipientView>, ApiError> {
    let api = api(&state)?;
    let max_size = max_page_size();
    let limit = query.limit.unwrap_or_else(default_page_size);
    if limit == 0 || limit > max_size {
        return Err(ApiError::bad_request(
            "invalid_limit",
            format!("limit must be 1-{max_size}"),
        ));
    }
    // Parse the opaque cursor before charging a metadata use, then verify that
    // it belongs to this share kind.
    let cursor = match query.cursor.as_deref() {
        Some(value) => Some(PageCursor::parse(value).ok_or_else(|| {
            ApiError::bad_request("invalid_cursor", "cursor is not a valid share page cursor")
        })?),
        None => None,
    };
    let (share, title, expires_at_millis, playback_expires_at_millis) =
        recipient(&api, &token).await?;
    if cursor
        .as_ref()
        .is_some_and(|cursor| cursor.kind != share.kind)
    {
        return Err(ApiError::bad_request(
            "invalid_cursor",
            "cursor does not belong to this shared scope",
        ));
    }
    let page = shares::items(api.pool(), &share, cursor.as_ref(), limit)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(RecipientView {
        kind: share.kind.as_str(),
        title,
        expires_at_millis,
        playback_expires_at_millis,
        items: page
            .items
            .into_iter()
            .map(|item| RecipientItemDto {
                track_id: item.track.to_hyphenated(),
                title: item.title,
                duration_millis: item.duration_ms,
                position: item.position,
                disc_number: item.disc_number,
                section: item.section,
                note: item.note,
                playable: item.playable,
                stream_path: item.playable.then(|| {
                    format!(
                        "/api/v1/public/shares/{token}/tracks/{}/stream",
                        item.track.to_hyphenated()
                    )
                }),
            })
            .collect(),
        next_cursor: page.next_cursor,
    }))
}

/// `GET /api/v1/public/shares/{token}/tracks/{track_id}/stream`
pub async fn recipient_stream(
    State(state): State<AppState>,
    Path((token, track_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let api = api(&state)?;
    let track = path_id::<kind::Track>(&track_id, "track")?;
    let share = shares::resolve_for_stream(api.pool(), &token, now())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("share"))?;
    let allowed = shares::contains_track(api.pool(), &share, track.as_uuid())
        .await
        .map_err(ApiError::from_store)?;
    if !allowed {
        return Err(ApiError::not_found("share track"));
    }
    shares::record_stream_access(api.pool(), share.public_id, track.as_uuid())
        .await
        .map_err(ApiError::from_store)?;
    super::stream::serve_track(&api, track.as_uuid(), None, headers).await
}
