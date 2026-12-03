//! Canonical metadata edit endpoints (PROD-02).
//!
//! Each endpoint is capability-gated by `admin_catalog`, requires the revision the
//! editor read, and returns the new revision. A stale revision is `409
//! revision_conflict`; a protected field is `409 lock_conflict`; neither
//! overwrites the other edit. The Admin UI re-reads the entity on conflict so the
//! operator can compare and retry.
//!
//! No endpoint replaces a canonical identity: Listener state, Release memberships
//! and asset references remain attached to the same internal identity.

use axum::Json;
use axum::extract::{Extension, Path, State};
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, path_id, require_capability};
use crate::http::AppState;
use crate::store::editing::{self, CreditEdit, EditResult};
use crate::store::editing::{ARTIST_KINDS, CREDIT_ROLES, RELEASE_CLASSIFICATIONS};
use melodee_domain::public_id::{PublicId, kind};

const CAPABILITY: &str = "admin_catalog";

/// Edit result.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EditResultDto {
    /// New revision after the edit.
    pub revision: i64,
}

impl From<EditResult> for EditResultDto {
    fn from(result: EditResult) -> Self {
        Self {
            revision: result.revision,
        }
    }
}

/// Artist edit body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistEditBody {
    /// Revision the editor read.
    pub revision: i64,
    /// New display name.
    pub display_name: Option<String>,
    /// New sort name; an empty string clears it.
    pub sort_name: Option<String>,
    /// New Artist kind.
    pub kind: Option<String>,
}

/// Release edit body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseEditBody {
    /// Revision the editor read.
    pub revision: i64,
    /// New title.
    pub title: Option<String>,
    /// New canonical original year.
    pub original_year: Option<i16>,
    /// New main Artist public id.
    pub main_artist_id: Option<String>,
    /// New classification.
    pub classification: Option<String>,
}

/// Track edit body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackEditBody {
    /// Revision the editor read.
    pub revision: i64,
    /// New title.
    pub title: Option<String>,
}

/// One credit input.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreditInput {
    /// Credited Artist public id.
    pub artist_id: String,
    /// Credit role.
    pub role: String,
    /// Position within the role.
    pub position: i16,
    /// Optional retained billing text.
    pub billing_text: Option<String>,
}

/// Track credits replacement body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackCreditsBody {
    /// Revision the editor read.
    pub revision: i64,
    /// Complete bounded credit set.
    pub credits: Vec<CreditInput>,
}

/// `PUT /api/v1/admin/artists/{artist_id}`
pub async fn update_artist(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
    Json(body): Json<ArtistEditBody>,
) -> Result<Json<EditResultDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let artist = path_id::<kind::Artist>(&artist_id, "artist")?;
    if body.revision < 1 {
        return Err(ApiError::bad_request(
            "invalid_revision",
            "revision must be at least 1",
        ));
    }
    let result = editing::update_artist(
        api.pool(),
        artist,
        body.revision,
        body.display_name.as_deref(),
        body.sort_name.as_deref(),
        body.kind.as_deref(),
        &authenticated.account_public(),
        "administrative canonical correction",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(EditResultDto::from(result)))
}

/// `PUT /api/v1/admin/releases/{release_id}`
pub async fn update_release(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
    Json(body): Json<ReleaseEditBody>,
) -> Result<Json<EditResultDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let release = path_id::<kind::Release>(&release_id, "release")?;
    if body.revision < 1 {
        return Err(ApiError::bad_request(
            "invalid_revision",
            "revision must be at least 1",
        ));
    }
    let main_artist = body
        .main_artist_id
        .as_deref()
        .map(|value| path_id::<kind::Artist>(value, "mainArtistId"))
        .transpose()?;
    let result = editing::update_release(
        api.pool(),
        release,
        body.revision,
        body.title.as_deref(),
        body.original_year,
        main_artist,
        body.classification.as_deref(),
        &authenticated.account_public(),
        "administrative canonical correction",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(EditResultDto::from(result)))
}

/// `PUT /api/v1/admin/tracks/{track_id}`
pub async fn update_track(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
    Json(body): Json<TrackEditBody>,
) -> Result<Json<EditResultDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let track = path_id::<kind::Track>(&track_id, "track")?;
    let Some(title) = body.title.as_deref() else {
        return Err(ApiError::bad_request("invalid_edit", "title is required"));
    };
    if body.revision < 1 {
        return Err(ApiError::bad_request(
            "invalid_revision",
            "revision must be at least 1",
        ));
    }
    let result = editing::update_track(
        api.pool(),
        track,
        body.revision,
        title,
        &authenticated.account_public(),
        "administrative canonical correction",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(EditResultDto::from(result)))
}

/// `PUT /api/v1/admin/tracks/{track_id}/credits`
pub async fn replace_track_credits(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
    Json(body): Json<TrackCreditsBody>,
) -> Result<Json<EditResultDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let track = path_id::<kind::Track>(&track_id, "track")?;
    if body.revision < 1 {
        return Err(ApiError::bad_request(
            "invalid_revision",
            "revision must be at least 1",
        ));
    }
    let mut credits = Vec::with_capacity(body.credits.len());
    for credit in &body.credits {
        let artist = path_id::<kind::Artist>(&credit.artist_id, "artistId")?;
        credits.push(CreditEdit {
            artist_id: artist,
            role: credit.role.clone(),
            position: credit.position,
            billing_text: credit.billing_text.clone(),
        });
    }
    let result = editing::replace_track_credits(
        api.pool(),
        track,
        body.revision,
        &credits,
        &authenticated.account_public(),
        "administrative canonical correction",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(EditResultDto::from(result)))
}

/// The accepted enum values, so the Admin UI never invents a vocabulary.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EditVocabularyDto {
    /// Artist kinds.
    pub artist_kinds: Vec<&'static str>,
    /// Release classifications.
    pub release_classifications: Vec<&'static str>,
    /// Track credit roles.
    pub credit_roles: Vec<&'static str>,
}

/// `GET /api/v1/admin/editing/vocabulary`
pub async fn vocabulary(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<EditVocabularyDto>, ApiError> {
    let _api = require_capability(&state, &authenticated, CAPABILITY).await?;
    Ok(Json(EditVocabularyDto {
        artist_kinds: ARTIST_KINDS.to_vec(),
        release_classifications: RELEASE_CLASSIFICATIONS.to_vec(),
        credit_roles: CREDIT_ROLES.to_vec(),
    }))
}

// Keep the public identifier type referenced so the module documents that every
// input is a public identifier, never an internal key.
#[allow(dead_code)]
type _PublicArtist = PublicId<kind::Artist>;
