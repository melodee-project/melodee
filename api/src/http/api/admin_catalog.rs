//! Administrative review and editorial correction endpoints (S2-01).
//!
//! All routes require the `admin_catalog` capability. Mutations are revision- or
//! lock-checked where applicable and recorded in the compact operations audit.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use melodee_domain::artist::ArtistAlias;
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::release::ReleaseAlias;
use serde::{Deserialize, Serialize};
use sqlx::types::Uuid;

use super::catalog::ReleaseAliasDto;
use super::{ApiError, Authenticated, ListResponse, PageQuery, path_id, require_capability};
use crate::http::AppState;
use crate::store::StoreError;
use crate::store::artist_alias;
use crate::store::catalog;
use crate::store::correction;
use crate::store::deletion;
use crate::store::operations;
use crate::store::query;
use crate::store::release_alias;
use crate::store::review;

const CAPABILITY: &str = "admin_catalog";

// ------------------------------------------------------------------------- //
// Reviews
// ------------------------------------------------------------------------- //

/// Review queue item.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReviewDto {
    /// Review id.
    pub id: String,
    /// Originating operation id.
    pub operation_id: String,
    /// Source generation.
    pub generation: i32,
    /// Subject.
    pub subject: String,
    /// Reason code.
    pub reason_code: String,
    /// Missing required fields.
    pub missing_fields: Vec<String>,
    /// State.
    pub state: String,
    /// Linked Track public id, when one was committed for the reviewed source.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_id: Option<String>,
    /// Linked Release public id, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_id: Option<String>,
}

/// Review resolution body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveReviewBody {
    /// `resolved` or `rejected`.
    pub state: String,
    /// Audit note.
    pub note: String,
}

/// Queue-wide open review count for one reason.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReviewReasonCountDto {
    /// Stable reason code.
    pub reason_code: String,
    /// Number of open cases with this reason.
    pub count: i64,
}

/// One page of the review queue plus the queue-wide reason breakdown.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReviewPageDto {
    /// Page items.
    pub items: Vec<ReviewDto>,
    /// Cursor for the next page, when the page was full.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// Open cases grouped by reason across the whole queue.
    pub reason_counts: Vec<ReviewReasonCountDto>,
    /// Total open cases across the whole queue.
    pub open_total: i64,
}

/// `GET /api/v1/admin/reviews`
pub async fn list_reviews(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(page): Query<PageQuery>,
) -> Result<Json<ReviewPageDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let page = page.parse()?;
    // The page and the queue-wide breakdown are independent reads; running them
    // together keeps the report consistent with the page in one round trip.
    let (rows, reason_counts, open_total) = tokio::try_join!(
        review::open_reviews_page(api.pool(), page.after, page.limit),
        review::open_review_reason_counts(api.pool()),
        review::open_review_total(api.pool()),
    )
    .map_err(ApiError::from_store)?;
    let items: Vec<ReviewDto> = rows
        .into_iter()
        .map(|item| ReviewDto {
            id: item.public_id.to_hyphenated(),
            operation_id: item.operation.to_hyphenated(),
            generation: item.generation,
            subject: item.subject,
            reason_code: item.reason_code,
            missing_fields: item.missing_fields,
            state: item.state,
            track_id: item.track.map(PublicId::to_hyphenated),
            release_id: item.release.map(PublicId::to_hyphenated),
        })
        .collect();
    let next_cursor = (i64::try_from(items.len()).unwrap_or(i64::MAX) >= page.limit)
        .then(|| items.last().map(|item| item.id.clone()))
        .flatten();
    Ok(Json(ReviewPageDto {
        items,
        next_cursor,
        reason_counts: reason_counts
            .into_iter()
            .map(|item| ReviewReasonCountDto {
                reason_code: item.reason_code,
                count: item.count,
            })
            .collect(),
        open_total,
    }))
}

/// Bulk review deletion body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkDeleteReviewsBody {
    /// Review public ids to remove from the open queue.
    pub review_ids: Vec<String>,
    /// Delete the linked canonical Track as well. Defaults to `true`.
    pub delete_tracks: Option<bool>,
}

/// Bulk review deletion result.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BulkDeleteReviewsResult {
    /// Open queue items removed.
    pub queue_items_removed: i64,
    /// Canonical Tracks deleted through the reviewed link.
    pub tracks_deleted: i64,
    /// Releases that now report as incomplete under the persisted observation.
    pub releases_marked_incomplete: Vec<String>,
}

/// `POST /api/v1/admin/reviews/bulk-delete`
///
/// Removes selected cases from the open queue. When a case is linked to a
/// committed Track and `deleteTracks` is true, the Track is deleted with the
/// same explicit cascade as `DELETE /api/v1/admin/tracks/{track_id}`. Deleting
/// the Track removes its Release memberships, so a Release with a persisted
/// source observation can become incomplete; the affected Release ids are
/// returned for the operator.
pub async fn bulk_delete_reviews(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<BulkDeleteReviewsBody>,
) -> Result<Json<BulkDeleteReviewsResult>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    if body.review_ids.is_empty() || body.review_ids.len() > 100 {
        return Err(ApiError::bad_request(
            "invalid_reviews",
            "reviewIds must contain between 1 and 100 review ids",
        ));
    }
    let delete_tracks = body.delete_tracks.unwrap_or(true);
    let actor = authenticated.account.public_id().to_hyphenated();
    let mut queue_items_removed = 0_i64;
    let mut tracks_deleted = 0_i64;
    let mut releases_marked_incomplete: Vec<String> = Vec::new();
    for raw in &body.review_ids {
        let Ok(public_id) = PublicId::<kind::Review>::parse(raw) else {
            return Err(ApiError::bad_request(
                "invalid_reviews",
                "every reviewIds entry must be a review public id",
            ));
        };
        let Some(link) = review::open_track_link(api.pool(), public_id)
            .await
            .map_err(ApiError::from_store)?
        else {
            // Already closed or unknown: the operation is idempotent.
            continue;
        };
        if delete_tracks && let Some(track) = link.track {
            match deletion::delete_track(api.pool(), track, &actor).await {
                Ok(mut outcome) => {
                    tracks_deleted =
                        tracks_deleted.saturating_add(outcome.report.tracks_deleted.max(0));
                    super::deletion::clean_storage(&api, &mut outcome).await;
                }
                Err(StoreError::NotFound) => {}
                Err(error) => return Err(ApiError::from_store(error)),
            }
        }
        if review::close_deleted_audited(api.pool(), public_id, &actor)
            .await
            .map_err(ApiError::from_store)?
        {
            queue_items_removed = queue_items_removed.saturating_add(1);
        }
        if let Some(release) = link.release
            && review::release_incomplete(api.pool(), release)
                .await
                .map_err(ApiError::from_store)?
                == Some(true)
        {
            let id = release.to_hyphenated();
            if !releases_marked_incomplete.contains(&id) {
                releases_marked_incomplete.push(id);
            }
        }
    }
    Ok(Json(BulkDeleteReviewsResult {
        queue_items_removed,
        tracks_deleted,
        releases_marked_incomplete,
    }))
}

/// `POST /api/v1/admin/reviews/{review_id}/resolve`
pub async fn resolve_review(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(review_id): Path<String>,
    Json(body): Json<ResolveReviewBody>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let public_id = path_id::<kind::Review>(&review_id, "review")?;
    let key = review::review_key(api.pool(), public_id)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("review"))?;
    let source_path = review::review_source_path(api.pool(), key)
        .await
        .map_err(ApiError::from_store)?;
    review::resolve_review_audited(
        api.pool(),
        key,
        &body.state,
        &body.note,
        &authenticated.account_public(),
    )
    .await
    .map_err(ApiError::from_store)?;
    // ADR-0094 C08: an operator decision re-arms the source so the next scan or
    // reconciliation cycle re-evaluates it without a manual re-drop.
    if let Some(source_path) = source_path {
        let actor = authenticated.account_public();
        if let Err(error) =
            crate::ingest::inbound::actions::InboundActionService::rearm_review_source(
                api.pool(),
                &source_path,
                &actor,
            )
            .await
        {
            tracing::warn!(%source_path, %error, "review resolved but source re-arm failed");
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

// ------------------------------------------------------------------------- //
// Locks
// ------------------------------------------------------------------------- //

/// Field-lock DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LockDto {
    /// Field.
    pub field: String,
    /// Protected value.
    pub value: String,
    /// Actor.
    pub actor: String,
    /// Reason.
    pub reason: String,
}

impl From<correction::FieldLock> for LockDto {
    fn from(lock: correction::FieldLock) -> Self {
        Self {
            field: lock.field,
            value: lock.value,
            actor: lock.actor,
            reason: lock.reason,
        }
    }
}

/// Lock set body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockBody {
    /// Protected value.
    pub value: String,
    /// Reason.
    pub reason: String,
}

/// Track lock list.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackLocksDto {
    /// Active field locks.
    pub fields: Vec<LockDto>,
    /// Whether the asset lock is active.
    pub asset_locked: bool,
}

/// Asset lock body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetLockBody {
    /// Reason.
    pub reason: String,
}

/// `GET /api/v1/admin/tracks/{track_id}/locks`
pub async fn track_locks(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
) -> Result<Json<TrackLocksDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let track = path_id::<kind::Track>(&track_id, "track")?;
    let fields = correction::track_field_locks(api.pool(), track)
        .await
        .map_err(ApiError::from_store)?;
    let asset_locked = correction::track_asset_locked(api.pool(), track)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(TrackLocksDto {
        fields: fields.into_iter().map(LockDto::from).collect(),
        asset_locked,
    }))
}

/// `PUT /api/v1/admin/tracks/{track_id}/locks/{field}`
pub async fn set_track_lock(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((track_id, field)): Path<(String, String)>,
    Json(body): Json<LockBody>,
) -> Result<Json<LockDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let track = path_id::<kind::Track>(&track_id, "track")?;
    correction::lock_track_field(
        api.pool(),
        track,
        &field,
        &body.value,
        &authenticated.account_public(),
        &body.reason,
    )
    .await
    .map_err(ApiError::from_store)?;
    operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "lock.track",
        &format!("{}:{field}", track.to_hyphenated()),
        &body.reason,
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(LockDto {
        field,
        value: body.value,
        actor: authenticated.account_public(),
        reason: body.reason,
    }))
}

/// `DELETE /api/v1/admin/tracks/{track_id}/locks/{field}`
pub async fn release_track_lock(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((track_id, field)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let track = path_id::<kind::Track>(&track_id, "track")?;
    correction::release_track_field_lock(api.pool(), track, &field)
        .await
        .map_err(ApiError::from_store)?;
    operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "lock.track.release",
        &format!("{}:{field}", track.to_hyphenated()),
        "released",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `PUT /api/v1/admin/tracks/{track_id}/asset-lock`
pub async fn lock_track_asset(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
    Json(body): Json<AssetLockBody>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let track = path_id::<kind::Track>(&track_id, "track")?;
    correction::lock_track_asset(
        api.pool(),
        track,
        &authenticated.account_public(),
        &body.reason,
    )
    .await
    .map_err(ApiError::from_store)?;
    operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "lock.track_asset",
        &track.to_hyphenated(),
        &body.reason,
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/admin/tracks/{track_id}/asset-lock`
pub async fn release_track_asset(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let track = path_id::<kind::Track>(&track_id, "track")?;
    correction::release_track_asset_lock(api.pool(), track)
        .await
        .map_err(ApiError::from_store)?;
    operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "lock.track_asset.release",
        &track.to_hyphenated(),
        "released",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/v1/admin/releases/{release_id}/locks`
pub async fn release_locks(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
) -> Result<Json<Vec<LockDto>>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let release = path_id::<kind::Release>(&release_id, "release")?;
    let locks = correction::release_field_locks(api.pool(), release)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(locks.into_iter().map(LockDto::from).collect()))
}

/// `PUT /api/v1/admin/releases/{release_id}/locks/{field}`
pub async fn set_release_lock(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((release_id, field)): Path<(String, String)>,
    Json(body): Json<LockBody>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let release = path_id::<kind::Release>(&release_id, "release")?;
    correction::lock_release_field(
        api.pool(),
        release,
        &field,
        &body.value,
        &authenticated.account_public(),
        &body.reason,
    )
    .await
    .map_err(ApiError::from_store)?;
    operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "lock.release",
        &format!("{}:{field}", release.to_hyphenated()),
        &body.reason,
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/admin/releases/{release_id}/locks/{field}`
pub async fn release_release_lock(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((release_id, field)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let release = path_id::<kind::Release>(&release_id, "release")?;
    correction::release_release_field_lock(api.pool(), release, &field)
        .await
        .map_err(ApiError::from_store)?;
    operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "lock.release.release",
        &format!("{}:{field}", release.to_hyphenated()),
        "released",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/v1/admin/artists/{artist_id}/locks`
pub async fn artist_locks(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
) -> Result<Json<Vec<LockDto>>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let artist = path_id::<kind::Artist>(&artist_id, "artist")?;
    let locks = correction::artist_field_locks(api.pool(), artist)
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(locks.into_iter().map(LockDto::from).collect()))
}

/// `PUT /api/v1/admin/artists/{artist_id}/locks/{field}`
pub async fn set_artist_lock(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((artist_id, field)): Path<(String, String)>,
    Json(body): Json<LockBody>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let artist = path_id::<kind::Artist>(&artist_id, "artist")?;
    correction::lock_artist_field(
        api.pool(),
        artist,
        &field,
        &body.value,
        &authenticated.account_public(),
        &body.reason,
    )
    .await
    .map_err(ApiError::from_store)?;
    operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "lock.artist",
        &format!("{}:{field}", artist.to_hyphenated()),
        &body.reason,
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/admin/artists/{artist_id}/locks/{field}`
pub async fn release_artist_lock(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((artist_id, field)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let artist = path_id::<kind::Artist>(&artist_id, "artist")?;
    correction::release_artist_field_lock(api.pool(), artist, &field)
        .await
        .map_err(ApiError::from_store)?;
    operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "lock.artist.release",
        &format!("{}:{field}", artist.to_hyphenated()),
        "released",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

// ------------------------------------------------------------------------- //
// Aliases, match decisions, merge/split and classification
// ------------------------------------------------------------------------- //

/// Alias body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AliasBody {
    /// Alias text.
    pub name: String,
    /// Scoped assertion.
    pub scope: String,
}

/// One administrative Artist alias.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AdminArtistAliasDto {
    /// Stable public alias id.
    pub id: String,
    /// Alias display text.
    pub name: String,
    /// Alias scope.
    pub scope: String,
}

async fn artist_alias_target(
    api: &super::NativeApi,
    artist: PublicId<kind::Artist>,
) -> Result<melodee_domain::ids::ArtistId, ApiError> {
    catalog::artist_key(api.pool(), artist)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("artist"))
}

fn admin_artist_alias_dto(row: artist_alias::ArtistAliasRow) -> AdminArtistAliasDto {
    AdminArtistAliasDto {
        id: row.public_id.hyphenated().to_string(),
        name: row.name,
        scope: row.scope,
    }
}

/// `GET /api/v1/admin/artists/{artist_id}/aliases`
pub async fn list_artist_aliases(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
    Query(page): Query<PageQuery>,
) -> Result<Json<ListResponse<AdminArtistAliasDto>>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let artist = path_id::<kind::Artist>(&artist_id, "artist")?;
    let key = artist_alias_target(&api, artist).await?;
    let page = page.parse()?;
    let rows = artist_alias::list(api.pool(), key, page.limit, page.after)
        .await
        .map_err(ApiError::from_store)?;
    let items: Vec<AdminArtistAliasDto> = rows.into_iter().map(admin_artist_alias_dto).collect();
    Ok(Json(ListResponse::paginate(items, page.limit, |alias| {
        alias.id.clone()
    })))
}

/// `POST /api/v1/admin/artists/{artist_id}/aliases`
pub async fn create_alias(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
    Json(body): Json<AliasBody>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let artist = path_id::<kind::Artist>(&artist_id, "artist")?;
    let key = artist_alias_target(&api, artist).await?;
    let alias = ArtistAlias::new(key, &body.name, &body.scope)
        .map_err(|error| ApiError::unprocessable("invalid_alias", error.to_string()))?;
    catalog::add_artist_alias(api.pool(), &alias)
        .await
        .map_err(ApiError::from_store)?;
    operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "artist.alias",
        &artist.to_hyphenated(),
        &format!("name={} scope={}", body.name, body.scope),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::CREATED)
}

/// `PATCH /api/v1/admin/artists/{artist_id}/aliases/{alias_id}`
pub async fn update_artist_alias(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((artist_id, alias_id)): Path<(String, String)>,
    Json(body): Json<AliasBody>,
) -> Result<Json<AdminArtistAliasDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let artist = path_id::<kind::Artist>(&artist_id, "artist")?;
    let key = artist_alias_target(&api, artist).await?;
    let alias_id = Uuid::parse_str(&alias_id).map_err(|_| ApiError::invalid_id("alias"))?;
    let alias = ArtistAlias::new(key, &body.name, &body.scope)
        .map_err(|error| ApiError::unprocessable("invalid_alias", error.to_string()))?;
    let row = artist_alias::update(api.pool(), key, alias_id, &alias)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("alias"))?;
    operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "artist.alias.update",
        &artist.to_hyphenated(),
        &format!(
            "alias={} name={} scope={}",
            row.public_id.hyphenated(),
            row.name,
            row.scope
        ),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(admin_artist_alias_dto(row)))
}

/// `DELETE /api/v1/admin/artists/{artist_id}/aliases/{alias_id}`
pub async fn delete_artist_alias(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((artist_id, alias_id)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let artist = path_id::<kind::Artist>(&artist_id, "artist")?;
    let key = artist_alias_target(&api, artist).await?;
    let alias_id = Uuid::parse_str(&alias_id).map_err(|_| ApiError::invalid_id("alias"))?;
    let deleted = artist_alias::delete(api.pool(), key, alias_id)
        .await
        .map_err(ApiError::from_store)?;
    if !deleted {
        return Err(ApiError::not_found("alias"));
    }
    operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "artist.alias.delete",
        &artist.to_hyphenated(),
        &format!("alias={}", alias_id.hyphenated()),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn release_alias_target(
    api: &super::NativeApi,
    public_id: PublicId<kind::Release>,
) -> Result<melodee_domain::ids::ReleaseId, ApiError> {
    query::release_key(api.pool(), public_id.as_uuid())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("release"))
}

fn release_alias_dto(row: release_alias::ReleaseAliasRow) -> ReleaseAliasDto {
    ReleaseAliasDto {
        id: row.public_id.hyphenated().to_string(),
        name: row.name,
        scope: row.scope,
    }
}

/// `GET /api/v1/admin/releases/{release_id}/aliases`
pub async fn list_release_aliases(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
    Query(page): Query<PageQuery>,
) -> Result<Json<ListResponse<ReleaseAliasDto>>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let release = path_id::<kind::Release>(&release_id, "release")?;
    let key = release_alias_target(&api, release).await?;
    let page = page.parse()?;
    let rows = release_alias::list(api.pool(), key, page.limit, page.after)
        .await
        .map_err(ApiError::from_store)?;
    let items: Vec<ReleaseAliasDto> = rows.into_iter().map(release_alias_dto).collect();
    Ok(Json(ListResponse::paginate(items, page.limit, |alias| {
        alias.id.clone()
    })))
}

/// `POST /api/v1/admin/releases/{release_id}/aliases`
pub async fn create_release_alias(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
    Json(body): Json<AliasBody>,
) -> Result<(StatusCode, Json<ReleaseAliasDto>), ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let release = path_id::<kind::Release>(&release_id, "release")?;
    let key = release_alias_target(&api, release).await?;
    let alias = ReleaseAlias::new(key, &body.name, &body.scope)
        .map_err(|error| ApiError::unprocessable("invalid_alias", error.to_string()))?;
    let row = release_alias::create(api.pool(), &alias)
        .await
        .map_err(ApiError::from_store)?;
    operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "release.alias.create",
        &release.to_hyphenated(),
        &format!(
            "alias={} name={} scope={}",
            row.public_id.hyphenated(),
            row.name,
            row.scope
        ),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok((StatusCode::CREATED, Json(release_alias_dto(row))))
}

/// `PATCH /api/v1/admin/releases/{release_id}/aliases/{alias_id}`
pub async fn update_release_alias(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((release_id, alias_id)): Path<(String, String)>,
    Json(body): Json<AliasBody>,
) -> Result<Json<ReleaseAliasDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let release = path_id::<kind::Release>(&release_id, "release")?;
    let key = release_alias_target(&api, release).await?;
    let alias_id = Uuid::parse_str(&alias_id).map_err(|_| ApiError::invalid_id("alias"))?;
    let alias = ReleaseAlias::new(key, &body.name, &body.scope)
        .map_err(|error| ApiError::unprocessable("invalid_alias", error.to_string()))?;
    let row = release_alias::update(api.pool(), key, alias_id, &alias)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("alias"))?;
    operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "release.alias.update",
        &release.to_hyphenated(),
        &format!(
            "alias={} name={} scope={}",
            row.public_id.hyphenated(),
            row.name,
            row.scope
        ),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(release_alias_dto(row)))
}

/// `DELETE /api/v1/admin/releases/{release_id}/aliases/{alias_id}`
pub async fn delete_release_alias(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((release_id, alias_id)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let release = path_id::<kind::Release>(&release_id, "release")?;
    let key = release_alias_target(&api, release).await?;
    let alias_id = Uuid::parse_str(&alias_id).map_err(|_| ApiError::invalid_id("alias"))?;
    let deleted = release_alias::delete(api.pool(), key, alias_id)
        .await
        .map_err(ApiError::from_store)?;
    if !deleted {
        return Err(ApiError::not_found("alias"));
    }
    operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "release.alias.delete",
        &release.to_hyphenated(),
        &format!("alias={}", alias_id.hyphenated()),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Match-decision body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchDecisionBody {
    /// Candidate namespace.
    pub scope_namespace: String,
    /// Candidate value.
    pub scope_value: String,
    /// `artist`, `release` or `track`.
    pub subject_kind: String,
    /// Subject public id.
    pub subject_id: String,
    /// `accept` or `reject`.
    pub decision: String,
    /// Compact evidence reference.
    pub evidence_ref: Option<String>,
    /// Reason.
    pub reason: String,
}

/// Match-decision response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MatchDecisionDto {
    /// Decision public id.
    pub id: String,
    /// Decision value.
    pub decision: String,
}

/// `POST /api/v1/admin/match-decisions`
pub async fn record_decision(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<MatchDecisionBody>,
) -> Result<(StatusCode, Json<MatchDecisionDto>), ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let subject = Uuid::parse_str(&body.subject_id)
        .map_err(|_| ApiError::bad_request("invalid_id", "subjectId is not a UUID"))?;
    let outcome = correction::record_match_decision(
        api.pool(),
        &correction::NewMatchDecision {
            scope_namespace: &body.scope_namespace,
            scope_value: &body.scope_value,
            subject_kind: &body.subject_kind,
            subject_public_id: subject,
            decision: &body.decision,
            evidence_ref: body.evidence_ref.as_deref(),
            actor: &authenticated.account_public(),
            reason: &body.reason,
        },
    )
    .await
    .map_err(ApiError::from_store)?;
    let public_id: PublicId<kind::Decision> = match outcome {
        crate::store::reporting::RecordOutcome::Recorded(id)
        | crate::store::reporting::RecordOutcome::AlreadyRecorded(id) => id,
    };
    operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "match.decision",
        &format!("{}:{}", body.scope_namespace, body.scope_value),
        &format!("decision={} subject={}", body.decision, body.subject_id),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok((
        StatusCode::CREATED,
        Json(MatchDecisionDto {
            id: public_id.to_hyphenated(),
            decision: body.decision,
        }),
    ))
}

/// Merge body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeBody {
    /// Surviving Track.
    pub target_track_id: String,
    /// Reason.
    pub reason: String,
}

/// Merge response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MergeDto {
    /// Merge journal id.
    pub merge_id: String,
    /// Retired source.
    pub from: String,
    /// Survivor.
    pub to: String,
    /// Memberships moved.
    pub memberships: u64,
    /// Assets moved.
    pub assets: u64,
    /// Credits moved.
    pub credits: u64,
    /// Favorites preserved.
    pub favorites: u64,
    /// Listening events reattributed.
    pub events: u64,
}

/// `POST /api/v1/admin/tracks/{track_id}/merge`
pub async fn merge_track(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
    Json(body): Json<MergeBody>,
) -> Result<Json<MergeDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let from = path_id::<kind::Track>(&track_id, "track")?;
    let to = path_id::<kind::Track>(&body.target_track_id, "track")?;
    let summary = correction::merge_tracks(
        api.pool(),
        from,
        to,
        &authenticated.account_public(),
        &body.reason,
    )
    .await
    .map_err(ApiError::from_store)?;
    operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "track.merge",
        &summary.merge.to_hyphenated(),
        &format!(
            "from={} to={} reason={}",
            from.to_hyphenated(),
            to.to_hyphenated(),
            body.reason
        ),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(MergeDto {
        merge_id: summary.merge.to_hyphenated(),
        from: from.to_hyphenated(),
        to: to.to_hyphenated(),
        memberships: summary.memberships,
        assets: summary.assets,
        credits: summary.credits,
        favorites: summary.favorites,
        events: summary.events,
    }))
}

/// Split body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitBody {
    /// Reason.
    pub reason: String,
}

/// `POST /api/v1/admin/merges/{merge_id}/split`
pub async fn split_merge(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(merge_id): Path<String>,
    Json(body): Json<SplitBody>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let merge = path_id::<kind::Merge>(&merge_id, "merge")?;
    correction::split_track_merge(
        api.pool(),
        merge,
        &authenticated.account_public(),
        &body.reason,
    )
    .await
    .map_err(ApiError::from_store)?;
    operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "track.split",
        &merge.to_hyphenated(),
        &body.reason,
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Classification body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassificationBody {
    /// New classification.
    pub classification: String,
    /// Revision the caller read.
    pub expected_revision: i64,
    /// Reason.
    pub reason: String,
}

/// Revision response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RevisionDto {
    /// New revision.
    pub revision: i64,
}

/// `PUT /api/v1/admin/releases/{release_id}/classification`
pub async fn set_classification(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
    Json(body): Json<ClassificationBody>,
) -> Result<Json<RevisionDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let release = path_id::<kind::Release>(&release_id, "release")?;
    let revision = correction::update_release_classification(
        api.pool(),
        release,
        &body.classification,
        body.expected_revision,
        &authenticated.account_public(),
        &body.reason,
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(RevisionDto { revision }))
}

/// Preferred-media switch body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreferredAssetBody {
    /// New preferred asset public id.
    pub asset_id: String,
}

/// `POST /api/v1/admin/tracks/{track_id}/preferred`
///
/// Explicit editorial acceptance only. It never runs an automatic quality
/// upgrade: the caller must name a verified asset already owned by the Track.
pub async fn set_preferred_asset(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
    Json(body): Json<PreferredAssetBody>,
) -> Result<StatusCode, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let track_public = path_id::<kind::Track>(&track_id, "track")?;
    let asset_public = PublicId::<kind::MediaAsset>::parse(&body.asset_id)
        .map_err(|_| ApiError::invalid_id("asset"))?;
    let row: Option<(i64, i64, String, bool)> = sqlx::query_as(
        "SELECT t.id, a.id, a.lifecycle_state, EXISTS ( \
            SELECT 1 FROM asset_location l WHERE l.asset_id = a.id AND l.state = 'verified' \
         ) \
         FROM track t JOIN media_asset a ON a.track_id = t.id \
         WHERE t.public_id = $1 AND a.public_id = $2",
    )
    .bind(track_public.as_uuid())
    .bind(asset_public.as_uuid())
    .fetch_optional(api.pool())
    .await
    .map_err(|error| ApiError::from_store(crate::store::StoreError::Database(error)))?;
    let Some((track_raw, asset_raw, lifecycle, verified)) = row else {
        return Err(ApiError::not_found("asset"));
    };
    if lifecycle != "available" || !verified {
        return Err(ApiError::conflict(
            "asset_not_available",
            "the asset is not available with a verified location",
        ));
    }
    let track = melodee_domain::ids::TrackId::new(track_raw)
        .map_err(|error| ApiError::unprocessable("invalid_track", error.to_string()))?;
    let asset = melodee_domain::ids::MediaAssetId::new(asset_raw)
        .map_err(|error| ApiError::unprocessable("invalid_asset", error.to_string()))?;
    catalog::set_preferred_asset(api.pool(), track, asset)
        .await
        .map_err(ApiError::from_store)?;
    operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "track.preferred",
        &track_public.to_hyphenated(),
        &format!("asset={}", asset_public.to_hyphenated()),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// One review evidence fact.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReviewEvidenceDto {
    /// Fact kind (`source_path`, `missing_field`, `reason_code`, `operation`).
    pub kind: String,
    /// Sanitized factual summary.
    pub summary: String,
}

/// One prior review decision.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReviewDecisionDto {
    /// Actor.
    pub actor: String,
    /// Action.
    pub action: String,
    /// Sanitized detail.
    pub detail: String,
    /// Decision time.
    pub at_ms: i64,
}

/// Administrative review detail.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReviewDetailDto {
    /// Review id.
    pub id: String,
    /// Originating operation id.
    pub operation_id: String,
    /// Operation kind.
    pub operation_kind: String,
    /// Source namespace.
    pub namespace: String,
    /// Source generation.
    pub generation: i32,
    /// Discovery time.
    pub discovered_at_ms: i64,
    /// Subject.
    pub subject: String,
    /// Source path, bounded and relative to the configured inbound root.
    pub source_path: Option<String>,
    /// Reason code.
    pub reason_code: String,
    /// Missing required fields.
    pub missing_fields: Vec<String>,
    /// Lifecycle state.
    pub state: String,
    /// Creation time.
    pub created_at_ms: i64,
    /// Resolution time.
    pub resolved_at_ms: Option<i64>,
    /// Resolution note.
    pub resolution_note: Option<String>,
    /// Factual evidence available in the current schema.
    pub evidence: Vec<ReviewEvidenceDto>,
    /// Candidate Artists; empty when the current schema has no stored candidates.
    pub candidate_artists: Vec<serde_json::Value>,
    /// Candidate Releases; empty when unavailable.
    pub candidate_releases: Vec<serde_json::Value>,
    /// Candidate Tracks; empty when unavailable.
    pub candidate_tracks: Vec<serde_json::Value>,
    /// Whether candidate evidence is stored for this review.
    pub candidate_evidence_available: bool,
    /// Applied decision rules currently known.
    pub applied_rules: Vec<String>,
    /// Active identity/asset locks linked to this review, when available.
    pub locks: Vec<serde_json::Value>,
    /// Previous administrative decisions.
    pub previous_decisions: Vec<ReviewDecisionDto>,
    /// Currently available resolution actions.
    pub available_actions: Vec<String>,
}

fn safe_source_path(raw: &str) -> Option<String> {
    if raw.is_empty() || raw.len() > 1000 || raw.contains("..") || raw.contains('\0') {
        return None;
    }
    if raw.starts_with('/') {
        return std::path::Path::new(raw)
            .file_name()
            .and_then(std::ffi::OsStr::to_str)
            .map(ToOwned::to_owned);
    }
    Some(raw.to_owned())
}

/// `GET /api/v1/admin/reviews/{review_id}`
#[allow(clippy::too_many_lines)] // bounded evidence assembly
pub async fn review_detail(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(review_id): Path<String>,
) -> Result<Json<ReviewDetailDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let public_id = path_id::<kind::Review>(&review_id, "review")?;
    let detail = review::review_detail(api.pool(), public_id)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("review"))?;
    let candidates = review::catalog_text_candidates(api.pool(), &detail.subject)
        .await
        .map_err(ApiError::from_store)?;
    let candidate_value = |candidate: &review::CatalogCandidate| {
        serde_json::json!({
            "id": candidate.id.to_string(),
            "label": candidate.label,
            "kind": candidate.kind,
            "source": "catalog_text_match",
            "inferred": true,
            "confidence": null,
        })
    };
    let candidate_artists: Vec<serde_json::Value> = candidates
        .iter()
        .filter(|candidate| candidate.kind == "artist")
        .map(candidate_value)
        .collect();
    let candidate_releases: Vec<serde_json::Value> = candidates
        .iter()
        .filter(|candidate| candidate.kind == "release")
        .map(candidate_value)
        .collect();
    let candidate_tracks: Vec<serde_json::Value> = candidates
        .iter()
        .filter(|candidate| candidate.kind == "track")
        .map(candidate_value)
        .collect();
    let candidate_evidence_available = !candidate_artists.is_empty()
        || !candidate_releases.is_empty()
        || !candidate_tracks.is_empty();
    let mut evidence = vec![ReviewEvidenceDto {
        kind: "operation".to_owned(),
        summary: format!(
            "{} generation {} from {}",
            detail.operation_kind, detail.generation, detail.namespace
        ),
    }];
    if let Some(path) = &detail.source_path {
        evidence.push(ReviewEvidenceDto {
            kind: "source_path".to_owned(),
            summary: path.clone(),
        });
    }
    for field in &detail.missing_fields {
        evidence.push(ReviewEvidenceDto {
            kind: "missing_field".to_owned(),
            summary: field.clone(),
        });
    }
    evidence.push(ReviewEvidenceDto {
        kind: "reason_code".to_owned(),
        summary: detail.reason_code.clone(),
    });
    if candidate_evidence_available {
        evidence.push(ReviewEvidenceDto {
            kind: "catalog_text_match".to_owned(),
            summary: "catalog entries match the review subject text; not identity proof".to_owned(),
        });
    }
    let available_actions = if detail.state == "open" {
        vec!["resolve".to_owned(), "reject".to_owned()]
    } else {
        Vec::new()
    };
    Ok(Json(ReviewDetailDto {
        id: detail.public_id.to_hyphenated(),
        operation_id: detail.operation.to_hyphenated(),
        operation_kind: detail.operation_kind,
        namespace: detail.namespace,
        generation: detail.generation,
        discovered_at_ms: detail.discovered_at_ms,
        subject: detail.subject,
        source_path: detail.source_path.as_deref().and_then(safe_source_path),
        reason_code: detail.reason_code.clone(),
        missing_fields: detail.missing_fields,
        state: detail.state,
        created_at_ms: detail.created_at_ms,
        resolved_at_ms: detail.resolved_at_ms,
        resolution_note: detail.resolution_note,
        evidence,
        candidate_artists,
        candidate_releases,
        candidate_tracks,
        candidate_evidence_available,
        applied_rules: vec![detail.reason_code],
        locks: Vec::new(),
        previous_decisions: detail
            .previous_decisions
            .into_iter()
            .map(|decision| ReviewDecisionDto {
                actor: decision.actor,
                action: decision.action,
                detail: decision.detail,
                at_ms: decision.at_ms,
            })
            .collect(),
        available_actions,
    }))
}
