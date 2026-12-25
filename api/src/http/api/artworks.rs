//! Artwork upload and immutable derivative delivery (S2-05).

use std::sync::OnceLock;

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Extension, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::{ApiError, Authenticated, path_id, require_capability, system_now_ms};
use crate::artwork::{self, ArtworkError, OwnerKind};
use crate::http::AppState;
use crate::store::StoreError;
use crate::store::query;

const CAPABILITY: &str = "admin_catalog";
/// The owner route is a stable URL, so a replaced cover must become visible on
/// the very next request instead of being served from a stale browser cache.
/// `no-cache` still stores the response but forces revalidation against the
/// strong SHA-256 `ETag` before every reuse: unchanged artwork answers `304`
/// without transferring bytes, while a new revision is fetched immediately.
/// A freshness window (the former `max-age=300`) kept a freshly uploaded cover
/// invisible to clients that had loaded the owner URL moments earlier.
const OWNER_CACHE_CONTROL: &str = "no-cache";

/// Stored artwork DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkDto {
    /// Public id.
    pub id: String,
    /// Revision.
    pub revision: i32,
    /// Source width.
    pub width: u32,
    /// Source height.
    pub height: u32,
    /// Available sizes.
    pub sizes: Vec<u32>,
    /// Immutable path prefix.
    pub base_path: String,
}

/// `POST /api/v1/admin/artworks/{owner_kind}/{owner_id}`
pub async fn upload(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((owner_kind, owner_id)): Path<(String, String)>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<(StatusCode, Json<ArtworkDto>), ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let max_upload = api.max_artwork_bytes();
    if bytes.is_empty() || bytes.len() > max_upload {
        return Err(ApiError::bad_request(
            "invalid_upload",
            format!("artwork body must be between 1 byte and {max_upload} bytes"),
        ));
    }
    let media_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let (kind, owner) = match owner_kind.as_str() {
        "artist" => (
            OwnerKind::Artist,
            path_id::<kind::Artist>(&owner_id, "artist")?.as_uuid(),
        ),
        "release" => (
            OwnerKind::Release,
            path_id::<kind::Release>(&owner_id, "release")?.as_uuid(),
        ),
        "track" => (
            OwnerKind::Track,
            path_id::<kind::Track>(&owner_id, "track")?.as_uuid(),
        ),
        "playlist" => (
            OwnerKind::Playlist,
            path_id::<kind::Playlist>(&owner_id, "playlist")?.as_uuid(),
        ),
        "curation" => (
            OwnerKind::Curation,
            path_id::<kind::Curation>(&owner_id, "curation")?.as_uuid(),
        ),
        _ => {
            return Err(ApiError::bad_request(
                "invalid_owner",
                "owner kind must be artist, release, track, playlist or curation",
            ));
        }
    };
    let prepared = tokio::task::spawn_blocking(move || {
        artwork::prepare_catalog_upload(bytes.as_ref(), &media_type)
    })
    .await
    .map_err(|error| ApiError::internal(format!("artwork worker failed: {error}")))?
    .map_err(artwork_error)?;
    let (volume_id, volume) = api
        .volumes()
        .writable()
        .ok_or_else(|| ApiError::unavailable("no writable storage volume is mounted"))?;
    let volume = volume.clone();
    let record = artwork::import(
        api.pool(),
        &volume,
        volume_id,
        kind,
        owner,
        &prepared,
        "upload",
        artwork::ArtworkRole::Primary,
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(artwork_error)?;
    let base_path = format!(
        "/api/v1/artworks/{}/{}",
        record.public_id.to_hyphenated(),
        record.revision
    );
    Ok((
        StatusCode::CREATED,
        Json(ArtworkDto {
            id: record.public_id.to_hyphenated(),
            revision: record.revision,
            width: record.width,
            height: record.height,
            sizes: record.sizes,
            base_path,
        }),
    ))
}

/// Prune body.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PruneBody {
    /// Derivative revisions to retain per owner.
    #[serde(default = "default_keep")]
    pub keep_revisions: i32,
}

fn default_keep() -> i32 {
    2
}

/// Prune response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PruneDto {
    /// Retention actually used.
    pub keep_revisions: i32,
    /// Derivative rows removed.
    pub removed: u64,
    /// Files removed.
    pub files_removed: u64,
}

/// `POST /api/v1/admin/artworks/prune`
pub async fn prune(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    body: Option<Json<PruneBody>>,
) -> Result<Json<PruneDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    // A legacy request may omit the body entirely; retention defaults to the
    // documented value rather than rejecting an otherwise valid 1.0.x call.
    let keep_revisions = body.map_or_else(default_keep, |Json(body)| body.keep_revisions);
    let rows = artwork::prune(api.pool(), keep_revisions)
        .await
        .map_err(artwork_error)?;
    let mut files_removed = 0_u64;
    for (volume_id, relative_path) in &rows {
        if artwork::path_referenced(api.pool(), relative_path)
            .await
            .map_err(artwork_error)?
        {
            continue;
        }
        let Some(volume) = api.volumes().get(*volume_id) else {
            continue;
        };
        artwork::remove_file(volume, relative_path).map_err(artwork_error)?;
        files_removed = files_removed.saturating_add(1);
    }
    crate::store::operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "artwork.prune",
        "artwork",
        &format!(
            "keep_revisions={} removed={} files={}",
            keep_revisions,
            rows.len(),
            files_removed
        ),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(PruneDto {
        keep_revisions,
        removed: u64::try_from(rows.len()).unwrap_or(u64::MAX),
        files_removed,
    }))
}

/// Default variant width for the owner-addressable artwork route.
const OWNER_VARIANT_SIZE: u32 = 500;

/// `GET /api/v1/artworks/{artwork_id}/{revision}/{size}`
pub async fn variant(
    State(state): State<AppState>,
    authenticated: Option<Extension<Authenticated>>,
    Path((artwork_id, revision, size)): Path<(String, i32, u32)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let artwork_id = path_id::<kind::Artwork>(&artwork_id, "artwork")?;
    serve_variant(
        &state,
        authenticated,
        artwork_id,
        revision,
        size,
        &headers,
        true,
    )
    .await
}

/// `GET /api/v1/artworks/{owner_kind}/{owner_id}`
///
/// Serves the owner's current artwork so a client that knows only an Artist,
/// Release, Track or Playlist public id can render a cover without reading the
/// administrative artwork inventory. A Track without its own artwork falls back
/// to the representative containing Release cover. When the owner exists but no
/// artwork (or release artwork) exists, the built-in placeholder is returned
/// instead of `404`: several clients render an image error as a fatal page/app
/// failure. Playlist privacy is the same rule as the variant route: a private
/// playlist's artwork is served only to its owner, while its placeholder is
/// never used to disclose that the playlist exists.
pub async fn owner_variant(
    State(state): State<AppState>,
    authenticated: Option<Extension<Authenticated>>,
    Path((owner_kind, owner_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let (kind, owner_public_id) = owner_from_path(&owner_kind, &owner_id)?;
    let current = artwork::current(api.pool(), kind, owner_public_id)
        .await
        .map_err(artwork_error)?;
    if let Some(current) = current {
        return serve_variant(
            &state,
            authenticated,
            current.public_id,
            current.revision,
            OWNER_VARIANT_SIZE,
            &headers,
            false,
        )
        .await;
    }
    if kind == OwnerKind::Track {
        // A Track without its own artwork falls back to the representative
        // containing Release cover. Only when no containing Release has artwork
        // does the embedded placeholder serve, preserving the old behavior.
        if let Some(release) =
            query::representative_release_with_artwork(api.pool(), owner_public_id)
                .await
                .map_err(ApiError::from_store)?
            && let Some(release_artwork) =
                artwork::current(api.pool(), OwnerKind::Release, release.as_uuid())
                    .await
                    .map_err(artwork_error)?
        {
            return serve_variant(
                &state,
                authenticated,
                release_artwork.public_id,
                release_artwork.revision,
                OWNER_VARIANT_SIZE,
                &headers,
                false,
            )
            .await;
        }
    }
    if kind == OwnerKind::Playlist {
        let access = playlist_artwork_access(
            api.pool(),
            owner_public_id,
            authenticated
                .as_ref()
                .map(|Extension(authenticated)| authenticated.account_key),
        )
        .await?;
        if access.is_none() {
            return Err(ApiError::not_found("artwork"));
        }
    }
    if !artwork::owner_exists(api.pool(), kind, owner_public_id)
        .await
        .map_err(artwork_error)?
    {
        return Err(ApiError::not_found("artwork"));
    }
    Ok(default_owner_artwork(kind, &headers))
}

/// Return the embedded placeholder for an owner kind with validators.
fn default_owner_artwork(kind: OwnerKind, headers: &HeaderMap) -> Response {
    let bytes = artwork::default_artwork(kind);
    let etag = default_artwork_etag(kind);
    if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        == Some(etag)
    {
        let mut response = StatusCode::NOT_MODIFIED.into_response();
        set_placeholder_headers(&mut response, etag);
        return response;
    }
    let mut response = (StatusCode::OK, bytes).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("image/jpeg"),
    );
    set_placeholder_headers(&mut response, etag);
    response
}

/// Stable strong validator for the embedded placeholder bytes.
fn default_artwork_etag(kind: OwnerKind) -> &'static str {
    static RELEASE_ETAG: OnceLock<String> = OnceLock::new();
    static ARTIST_ETAG: OnceLock<String> = OnceLock::new();
    static PLAYLIST_ETAG: OnceLock<String> = OnceLock::new();
    let cell = match kind {
        OwnerKind::Artist | OwnerKind::Account => &ARTIST_ETAG,
        OwnerKind::Playlist | OwnerKind::Curation => &PLAYLIST_ETAG,
        OwnerKind::Release | OwnerKind::Track => &RELEASE_ETAG,
    };
    cell.get_or_init(|| {
        let digest = Sha256::digest(artwork::default_artwork(kind));
        let mut hex = String::with_capacity(64);
        for byte in digest {
            use std::fmt::Write as _;
            let _ = write!(hex, "{byte:02x}");
        }
        format!("\"sha256:{hex}\"")
    })
}

fn set_placeholder_headers(response: &mut Response, etag: &str) {
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static(OWNER_CACHE_CONTROL),
    );
    if let Ok(value) = header::HeaderValue::from_str(etag) {
        response.headers_mut().insert(header::ETAG, value);
    }
}

/// Shared variant delivery used by both artwork routes.
async fn serve_variant(
    state: &AppState,
    authenticated: Option<Extension<Authenticated>>,
    artwork_id: PublicId<kind::Artwork>,
    revision: i32,
    size: u32,
    headers: &HeaderMap,
    immutable: bool,
) -> Result<Response, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    // Playlist artwork is owner-private unless the playlist is published or an
    // explicit share is active. Catalog artwork stays public and cacheable.
    let owner: Option<(String, sqlx::types::Uuid)> =
        sqlx::query_as("SELECT owner_kind, owner_public_id FROM artwork WHERE public_id = $1")
            .bind(artwork_id.as_uuid())
            .fetch_optional(api.pool())
            .await
            .map_err(|error| ApiError::from_store(StoreError::Database(error)))?;
    let mut private = false;
    if let Some((owner_kind, owner_public)) = owner
        && owner_kind == "playlist"
    {
        let public = playlist_artwork_access(
            api.pool(),
            owner_public,
            authenticated
                .as_ref()
                .map(|Extension(authenticated)| authenticated.account_key),
        )
        .await?
        .ok_or_else(|| ApiError::not_found("artwork"))?;
        private = !public;
    }
    let record = artwork::variant(api.pool(), artwork_id, revision, size)
        .await
        .map_err(artwork_error)?;
    let cache_control = if private {
        "private, no-store"
    } else if immutable {
        "public, max-age=31536000, immutable"
    } else {
        OWNER_CACHE_CONTROL
    };
    let etag = format!("\"sha256:{}\"", record.digest);
    if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        == Some(etag.as_str())
    {
        // Conditional responses carry the same cache policy as the body. A
        // private 304 must not be stored by a shared cache either.
        let mut response = StatusCode::NOT_MODIFIED.into_response();
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            header::HeaderValue::from_static(cache_control),
        );
        if let Ok(value) = header::HeaderValue::from_str(&etag) {
            response.headers_mut().insert(header::ETAG, value);
        }
        return Ok(response);
    }
    let volume = api
        .volumes()
        .get(record.volume_id)
        .ok_or_else(|| ApiError::unavailable("the artwork volume is not mounted"))?
        .clone();
    let record_for_read = record.clone();
    let bytes =
        tokio::task::spawn_blocking(move || artwork::read_variant(&volume, &record_for_read))
            .await
            .map_err(|error| ApiError::internal(format!("artwork worker failed: {error}")))?
            .map_err(artwork_error)?;
    let mut response = (StatusCode::OK, bytes).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("image/jpeg"),
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static(cache_control),
    );
    if let Ok(value) = header::HeaderValue::from_str(&etag) {
        response.headers_mut().insert(header::ETAG, value);
    }
    Ok(response)
}

/// Whether an account may read a playlist's artwork.
///
/// The owner always can; a published playlist is readable; otherwise an active,
/// unexpired, unrevoked share of the playlist is the explicit authorization path.
async fn playlist_artwork_access(
    pool: &sqlx::PgPool,
    playlist: sqlx::types::Uuid,
    account_key: Option<i64>,
) -> Result<Option<bool>, ApiError> {
    let row: Option<(i64, String)> = sqlx::query_as(
        "SELECT account_id, visibility FROM playlist \
         WHERE public_id = $1 AND retired_at IS NULL",
    )
    .bind(playlist)
    .fetch_optional(pool)
    .await
    .map_err(|error| ApiError::from_store(StoreError::Database(error)))?;
    let Some((owner_key, visibility)) = row else {
        return Ok(None);
    };
    if visibility == "public" {
        return Ok(Some(true));
    }
    if account_key.is_some_and(|key| key == owner_key) {
        return Ok(Some(false));
    }
    // An active share does not make the playlist or its artwork anonymous. The
    // global artwork route has no share-token input, so an anonymous caller who
    // does not own the playlist and cannot see it publicly receives 404. A
    // share-recipient artwork surface would have to present and validate the
    // share token explicitly; the mere existence of a share is not proof.
    Ok(None)
}

fn artwork_error(error: ArtworkError) -> ApiError {
    match error {
        ArtworkError::Invalid(detail) => ApiError::bad_request("invalid_image", detail),
        ArtworkError::NotFound => ApiError::not_found("artwork"),
        ArtworkError::Process(detail) => ApiError::internal(detail),
        ArtworkError::Storage(error) => ApiError::unavailable(error.to_string()),
        ArtworkError::Store(error) => ApiError::from_store(error),
    }
}

/// Artwork fetch body.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct FetchBody {
    /// Public HTTPS image URL, or a host in the configured provider allowlist.
    pub url: String,
}

/// `POST /api/v1/admin/artworks/{owner_kind}/{owner_id}/fetch`
pub async fn fetch(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((owner_kind, owner_id)): Path<(String, String)>,
    Json(body): Json<FetchBody>,
) -> Result<(StatusCode, Json<ArtworkDto>), ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let hosts = api.provider_artwork_hosts().to_vec();
    let (kind, owner) = owner_from_path(&owner_kind, &owner_id)?;
    let host = crate::provider_artwork::host_of(&body.url).map_err(provider_error)?;
    let now = Timestamp::from_millis(system_now_ms());
    if !crate::store::provider_circuit::allow(api.pool(), &host, now)
        .await
        .map_err(ApiError::from_store)?
    {
        return Err(ApiError::unavailable(
            "provider host is temporarily circuit-open after repeated failures",
        ));
    }
    let fetched = crate::provider_artwork::fetch(&body.url, &hosts, api.max_artwork_bytes()).await;
    let (bytes, media_type) = match fetched {
        Ok(value) => {
            let _ = crate::store::provider_circuit::record_success(api.pool(), &host).await;
            value
        }
        Err(error) => {
            if !matches!(
                &error,
                crate::provider_artwork::ProviderArtworkError::Invalid(_)
            ) {
                let _ =
                    crate::store::provider_circuit::record_failure(api.pool(), &host, now).await;
            }
            return Err(provider_error(error));
        }
    };
    let prepared =
        tokio::task::spawn_blocking(move || artwork::prepare_catalog_upload(&bytes, &media_type))
            .await
            .map_err(|error| ApiError::internal(format!("artwork worker failed: {error}")))?
            .map_err(artwork_error)?;
    let (volume_id, volume) = api
        .volumes()
        .writable()
        .ok_or_else(|| ApiError::unavailable("no writable storage volume is mounted"))?;
    let volume = volume.clone();
    let record = artwork::import(
        api.pool(),
        &volume,
        volume_id,
        kind,
        owner,
        &prepared,
        "provider",
        artwork::ArtworkRole::Primary,
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(artwork_error)?;
    Ok((StatusCode::CREATED, Json(artwork_dto(record))))
}

fn owner_from_path(
    owner_kind: &str,
    owner_id: &str,
) -> Result<(OwnerKind, sqlx::types::Uuid), ApiError> {
    match owner_kind {
        "artist" => Ok((
            OwnerKind::Artist,
            path_id::<kind::Artist>(owner_id, "artist")?.as_uuid(),
        )),
        "release" => Ok((
            OwnerKind::Release,
            path_id::<kind::Release>(owner_id, "release")?.as_uuid(),
        )),
        "track" => Ok((
            OwnerKind::Track,
            path_id::<kind::Track>(owner_id, "track")?.as_uuid(),
        )),
        "playlist" => Ok((
            OwnerKind::Playlist,
            path_id::<kind::Playlist>(owner_id, "playlist")?.as_uuid(),
        )),
        "curation" => Ok((
            OwnerKind::Curation,
            path_id::<kind::Curation>(owner_id, "curation")?.as_uuid(),
        )),
        _ => Err(ApiError::bad_request(
            "invalid_owner",
            "owner kind must be artist, release, track, playlist or curation",
        )),
    }
}

fn artwork_dto(record: crate::artwork::ArtworkRecord) -> ArtworkDto {
    let base_path = format!(
        "/api/v1/artworks/{}/{}",
        record.public_id.to_hyphenated(),
        record.revision
    );
    ArtworkDto {
        id: record.public_id.to_hyphenated(),
        revision: record.revision,
        width: record.width,
        height: record.height,
        sizes: record.sizes,
        base_path,
    }
}

fn provider_error(error: crate::provider_artwork::ProviderArtworkError) -> ApiError {
    use crate::provider_artwork::ProviderArtworkError as Provider;
    match error {
        Provider::Invalid(detail) => ApiError::unprocessable("invalid_provider_url", detail),
        Provider::Fetch(detail) => ApiError::unprocessable("provider_fetch_failed", detail),
        Provider::TooLarge => ApiError::unprocessable(
            "provider_image_too_large",
            "provider image exceeds the configured artwork maximum",
        ),
        Provider::ContentType => ApiError::unprocessable(
            "invalid_provider_content_type",
            "provider image must be JPEG, PNG or WebP",
        ),
        Provider::Status(status) => ApiError::unprocessable(
            "provider_status",
            format!("provider returned status {status}"),
        ),
        Provider::StatusWithRetry(status, delay) => ApiError::unprocessable(
            "provider_status",
            format!("provider returned status {status} with Retry-After {delay}ms"),
        ),
        Provider::Redirect(reason) => ApiError::unprocessable("provider_redirect_refused", reason),
    }
}

/// Cache budget body.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheBudgetBody {
    /// Maximum derivative-cache bytes to retain.
    pub max_bytes: i64,
}

/// Cache budget result.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CacheBudgetDto {
    /// Requested budget.
    pub max_bytes: i64,
    /// Bytes before pruning.
    pub before_bytes: i64,
    /// Bytes after pruning.
    pub after_bytes: i64,
    /// Variant paths removed.
    pub removed_variants: u64,
    /// Files removed when no remaining reference existed.
    pub files_removed: u64,
}

/// `POST /api/v1/admin/artworks/prune-cache`
pub async fn prune_cache(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    body: Option<Json<CacheBudgetBody>>,
) -> Result<Json<CacheBudgetDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let before = artwork::cache_bytes(api.pool()).await.map_err(|error| {
        tracing::warn!("artwork cache budget read failed");
        artwork_error(error)
    })?;
    // An omitted body preserves the current cache (a no-op burn-down) instead of
    // guessing a destructive default.
    let max_bytes = body.map_or(before, |Json(body)| body.max_bytes);
    let rows = artwork::prune_variants_to_budget(api.pool(), max_bytes)
        .await
        .map_err(|error| {
            tracing::warn!("artwork cache prune failed");
            artwork_error(error)
        })?;
    let mut files_removed = 0_u64;
    for (volume_id, relative_path) in &rows {
        if artwork::path_referenced(api.pool(), relative_path)
            .await
            .map_err(artwork_error)?
        {
            continue;
        }
        let Some(volume) = api.volumes().get(*volume_id) else {
            continue;
        };
        artwork::remove_file(volume, relative_path).map_err(artwork_error)?;
        files_removed = files_removed.saturating_add(1);
    }
    let after = artwork::cache_bytes(api.pool())
        .await
        .map_err(artwork_error)?;
    crate::store::operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "artwork.prune_cache",
        "artwork",
        &format!(
            "max_bytes={} before={} after={} variants={} files={}",
            max_bytes,
            before,
            after,
            rows.len(),
            files_removed
        ),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(CacheBudgetDto {
        max_bytes,
        before_bytes: before,
        after_bytes: after,
        removed_variants: u64::try_from(rows.len()).unwrap_or(u64::MAX),
        files_removed,
    }))
}
