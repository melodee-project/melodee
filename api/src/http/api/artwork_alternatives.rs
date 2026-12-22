//! Transient review-only artwork alternatives (ADR-0100, Phase 7).
//!
//! An explicit operator request may query providers configured in
//! `review_required` mode. Returned candidates are held only in process memory
//! with a short expiry: no provider response, image URL, preview bytes or
//! candidate is written to PostgreSQL or managed storage. An explicit selection
//! revalidates the stored bytes, owner, purpose, lock, exclusions and expected
//! current revision before conditional publication.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use axum::Json;
use axum::body::Body;
use axum::extract::{Extension, Path, State};
use axum::http::{StatusCode, header};
use axum::response::Response;
use melodee_domain::jobs::{JobId, JobKind, ResourceClass};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};
use sqlx::types::Uuid;

use super::artwork_search::purpose_from;
use super::{ApiError, Authenticated, require_capability, system_now_ms};
use crate::artwork::{
    ArtworkPurpose, ArtworkRole, OwnerKind, PreparedImage, PublicationExpectation,
    PublicationOutcome, PublicationProvenance,
};
use crate::artwork_manager;
use crate::artwork_providers::{
    ArtworkRemoteSettings, ProviderCandidate, ProviderOutcome, download_candidate,
    resolve_identities, search_one_with_identity,
};
use crate::http::AppState;
use crate::store::StoreError;
use crate::store::artwork_search;

const CAPABILITY: &str = "admin_catalog";
/// Review candidates live for 30 minutes and are never durable.
const REVIEW_TTL_MS: i64 = 30 * 60 * 1_000;
/// Maximum alternatives returned from one explicit request.
const MAX_ALTERNATIVES: usize = 4;

#[derive(Debug, Clone)]
struct StoredAlternative {
    owner_kind: OwnerKind,
    owner_public_id: Uuid,
    purpose: ArtworkPurpose,
    candidate: ProviderCandidate,
    prepared: PreparedImage,
    identity_evidence: Option<String>,
    expires_at_ms: i64,
}

fn store() -> &'static Mutex<HashMap<Uuid, StoredAlternative>> {
    static STORE: OnceLock<Mutex<HashMap<Uuid, StoredAlternative>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Debug, Clone)]
struct StoredRequest {
    items: Vec<AlternativeDto>,
    diagnostics: Vec<String>,
    expires_at_ms: i64,
}

fn requests() -> &'static Mutex<HashMap<Uuid, StoredRequest>> {
    static REQUESTS: OnceLock<Mutex<HashMap<Uuid, StoredRequest>>> = OnceLock::new();
    REQUESTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn purge_expired(now_ms: i64) {
    if let Ok(mut entries) = store().lock() {
        entries.retain(|_, value| value.expires_at_ms > now_ms);
    }
    if let Ok(mut entries) = requests().lock() {
        entries.retain(|_, value| value.expires_at_ms > now_ms);
    }
}

fn request_state(request_id: Uuid, now_ms: i64) -> Option<StoredRequest> {
    purge_expired(now_ms);
    requests()
        .lock()
        .ok()
        .and_then(|entries| entries.get(&request_id).cloned())
        .filter(|value| value.expires_at_ms > now_ms)
}

/// Request to search review-only alternatives for one owner.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlternativesRequest {
    /// `artist` or `release`.
    pub owner_kind: String,
    /// Owner public id.
    pub owner_id: String,
    /// Required primary purpose.
    pub purpose: String,
}

/// One transient alternative.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AlternativeDto {
    /// Opaque transient candidate id.
    pub id: String,
    /// Provider label.
    pub provider: String,
    /// Source/attribution text.
    pub attribution: Option<String>,
    /// Safe match/review evidence.
    pub evidence: String,
    /// Confidence label.
    pub confidence: String,
    /// Decoded width.
    pub width: u32,
    /// Decoded height.
    pub height: u32,
    /// Expiry epoch milliseconds.
    pub expires_at_millis: i64,
    /// Same-origin preview path. The original provider URL is never exposed.
    pub preview_url: String,
}

/// Alternatives response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AlternativesResponse {
    /// Request status (`pending`, `completed`, `expired` or `failed`).
    pub status: String,
    /// Candidates in provider order.
    pub items: Vec<AlternativeDto>,
    /// Safe per-provider diagnostics.
    pub diagnostics: Vec<String>,
}

/// Asynchronous review search request.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AlternativeRequestDto {
    /// Job/request public id used for polling.
    pub request_id: String,
    /// Request status.
    pub status: String,
}

/// Explicit candidate selection.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectAlternativeBody {
    /// `fill` or `replace`.
    pub intent: String,
    /// Expected current primary id for a replacement.
    pub expected_artwork_id: Option<String>,
    /// Expected current primary revision.
    pub expected_revision: Option<i32>,
    /// Expected current additional id for a gallery replacement.
    pub expected_additional_artwork_id: Option<String>,
    /// Expected current additional revision.
    pub expected_additional_revision: Option<i32>,
    /// Operator reason.
    pub reason: Option<String>,
}

/// Successful selection result.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SelectedAlternativeDto {
    /// New artwork public id.
    pub id: String,
    /// New revision.
    pub revision: i32,
    /// Stable outcome label.
    pub outcome: String,
}

fn owner_from_request(owner_kind: &str, owner_id: &str) -> Result<(OwnerKind, Uuid), ApiError> {
    match owner_kind {
        "artist" => Ok((
            OwnerKind::Artist,
            PublicId::<kind::Artist>::parse(owner_id)
                .map_err(|_| ApiError::invalid_id("artist"))?
                .as_uuid(),
        )),
        "release" => Ok((
            OwnerKind::Release,
            PublicId::<kind::Release>::parse(owner_id)
                .map_err(|_| ApiError::invalid_id("release"))?
                .as_uuid(),
        )),
        _ => Err(ApiError::unprocessable(
            "invalid_owner",
            "ownerKind must be artist or release",
        )),
    }
}

fn interactive_ready(settings: &ArtworkRemoteSettings, provider: &str) -> bool {
    settings.automatic_ready(provider) || settings.review_ready(provider)
}

async fn eligible_owner(
    pool: &sqlx::PgPool,
    kind: OwnerKind,
    owner: Uuid,
) -> Result<bool, StoreError> {
    match kind {
        OwnerKind::Artist => {
            let row: Option<(String,)> = sqlx::query_as(
                "SELECT kind FROM artist WHERE public_id = $1 AND retired_at IS NULL",
            )
            .bind(owner)
            .fetch_optional(pool)
            .await?;
            Ok(row.is_some_and(|(kind,)| kind != "system"))
        }
        OwnerKind::Release => {
            let row: Option<(i32,)> =
                sqlx::query_as("SELECT 1 FROM release WHERE public_id = $1 AND retired_at IS NULL")
                    .bind(owner)
                    .fetch_optional(pool)
                    .await?;
            Ok(row.is_some())
        }
        _ => Ok(false),
    }
}

fn matches_exclusion(
    exclusions: &[(i64, Option<String>, Option<String>, String)],
    digest: &str,
    fingerprint: Option<&str>,
) -> bool {
    exclusions
        .iter()
        .any(|(_, excluded_digest, excluded_fingerprint, _)| {
            excluded_digest.as_deref() == Some(digest)
                || match (fingerprint, excluded_fingerprint.as_deref()) {
                    (Some(left), Some(right)) => {
                        crate::artwork::visual_fingerprints_similar(left, right)
                    }
                    _ => false,
                }
        })
}

async fn current_primary_state(
    pool: &sqlx::PgPool,
    owner_kind: OwnerKind,
    owner: Uuid,
    purpose: ArtworkPurpose,
) -> Result<Option<(Uuid, i32, String, Option<String>)>, StoreError> {
    let row: Option<(Uuid, i32, String, Option<String>)> = sqlx::query_as(
        "SELECT public_id, revision, content_digest, visual_fingerprint FROM artwork \
         WHERE owner_kind = $1 AND owner_public_id = $2 AND role = 'primary' \
           AND purpose = $3 AND retired_at IS NULL",
    )
    .bind(owner_kind.as_str())
    .bind(owner)
    .bind(purpose.as_str())
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

async fn current_additional_state(
    pool: &sqlx::PgPool,
    owner_kind: OwnerKind,
    owner: Uuid,
    purpose: ArtworkPurpose,
    public_id: Uuid,
    revision: i32,
) -> Result<Option<(String, Option<String>)>, StoreError> {
    let row: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT content_digest, visual_fingerprint FROM artwork \
         WHERE public_id = $1 AND revision = $2 AND owner_kind = $3 \
           AND owner_public_id = $4 AND role = 'additional' AND purpose = $5 \
           AND retired_at IS NULL",
    )
    .bind(public_id)
    .bind(revision)
    .bind(owner_kind.as_str())
    .bind(owner)
    .bind(purpose.as_str())
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

async fn consume_budget(
    pool: &sqlx::PgPool,
    settings: &ArtworkRemoteSettings,
    provider: &str,
) -> bool {
    let (allowance, cost, max_spend) = settings.provider_budget(provider);
    artwork_search::consume_provider_budget(pool, provider, allowance, cost, max_spend)
        .await
        .unwrap_or(false)
}

/// Execute one asynchronous review search in the worker.
///
/// Provider calls, budget consumption and candidate validation happen here, not
/// in the HTTP handler. Results are held only in process memory and keyed by
/// the durable job public id carrying the request.
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
pub(crate) async fn execute_review_search(
    pool: &sqlx::PgPool,
    settings: &ArtworkRemoteSettings,
    request_id: Uuid,
    owner_kind: OwnerKind,
    owner: Uuid,
    purpose: ArtworkPurpose,
) -> Result<(usize, Vec<String>), &'static str> {
    if !eligible_owner(pool, owner_kind, owner)
        .await
        .map_err(|_| "review.owner.read")?
    {
        return Err("review.owner");
    }
    let providers: Vec<&str> = settings
        .ordered_for(purpose)
        .into_iter()
        .filter(|(provider, _)| interactive_ready(settings, provider))
        .map(|(provider, _)| provider)
        .collect();
    if providers.is_empty() {
        return Err("review.no_providers");
    }
    let now_ms = i64::try_from(system_now_ms()).unwrap_or(i64::MAX);
    purge_expired(now_ms);
    let exclusions = artwork_search::active_exclusions(pool, owner_kind, owner, purpose)
        .await
        .map_err(|_| "review.exclusions")?;
    let current = current_primary_state(pool, owner_kind, owner, purpose)
        .await
        .map_err(|_| "review.current")?;
    let identity = resolve_identities(pool, settings, owner_kind, owner, true)
        .await
        .unwrap_or_default();
    let floor = artwork_manager::remote_floor(settings, owner_kind, purpose);
    let mut items = Vec::new();
    let mut diagnostics = Vec::new();
    let mut all_candidates = Vec::new();
    for provider in providers {
        if items.len() >= MAX_ALTERNATIVES {
            break;
        }
        if artwork_search::provider_credentials_blocked(pool, provider, now_ms)
            .await
            .unwrap_or(false)
        {
            diagnostics.push(format!("{provider}:credentials_rejected"));
            continue;
        }
        if !consume_budget(pool, settings, provider).await {
            diagnostics.push(format!("{provider}:budget_exhausted"));
            continue;
        }
        let _provider_permit =
            artwork_manager::provider_semaphore(provider, settings.provider_concurrency)
                .acquire_owned()
                .await
                .ok();
        let outcome = search_one_with_identity(
            pool, settings, owner_kind, owner, purpose, provider, &identity,
        )
        .await;
        match outcome {
            ProviderOutcome::Found(candidates) => {
                for candidate in candidates.into_iter().take(settings.max_candidates) {
                    if items.len() >= MAX_ALTERNATIVES {
                        break;
                    }
                    if !consume_budget(pool, settings, provider).await {
                        diagnostics.push(format!("{provider}:budget_exhausted"));
                        break;
                    }
                    let Ok((_, _, prepared)) = download_candidate(
                        pool,
                        settings,
                        &candidate,
                        floor.width,
                        floor.height,
                        floor.max_aspect,
                    )
                    .await
                    else {
                        diagnostics.push(format!("{provider}:candidate_rejected"));
                        continue;
                    };
                    if matches_exclusion(
                        &exclusions,
                        &prepared.digest,
                        prepared.visual_fingerprint.as_deref(),
                    ) || current.as_ref().is_some_and(|(_, _, digest, fingerprint)| {
                        *digest == prepared.digest
                            || match (
                                fingerprint.as_deref(),
                                prepared.visual_fingerprint.as_deref(),
                            ) {
                                (Some(left), Some(right)) => {
                                    crate::artwork::visual_fingerprints_similar(left, right)
                                }
                                _ => false,
                            }
                    }) {
                        diagnostics.push(format!("{provider}:candidate_excluded_or_current"));
                        continue;
                    }
                    let id = PublicId::<kind::ArtworkSearch>::generate().as_uuid();
                    let expires_at_ms = now_ms.saturating_add(REVIEW_TTL_MS);
                    let item = AlternativeDto {
                        id: id.hyphenated().to_string(),
                        provider: provider.to_owned(),
                        attribution: candidate.attribution.clone(),
                        evidence: candidate.evidence.clone(),
                        confidence: candidate.confidence.to_owned(),
                        width: prepared.width,
                        height: prepared.height,
                        expires_at_millis: expires_at_ms,
                        preview_url: format!(
                            "/api/v1/admin/artwork-alternatives/{}/preview",
                            id.hyphenated()
                        ),
                    };
                    all_candidates.push(StoredAlternative {
                        owner_kind,
                        owner_public_id: owner,
                        purpose,
                        candidate,
                        prepared,
                        identity_evidence: identity.publication_evidence().map(str::to_owned),
                        expires_at_ms,
                    });
                    items.push(item);
                }
            }
            ProviderOutcome::Failed(code) => {
                if code == "provider.credentials_rejected" {
                    let _ = artwork_search::record_provider_credential_failure(
                        pool,
                        provider,
                        now_ms.saturating_add(60 * 60 * 1_000),
                    )
                    .await;
                }
                diagnostics.push(format!("{provider}:{code}"));
            }
            ProviderOutcome::Deferred { code, .. }
            | ProviderOutcome::NoIdentity(code)
            | ProviderOutcome::NotReady(code) => {
                diagnostics.push(format!("{provider}:{code}"));
            }
            ProviderOutcome::NoMatch => diagnostics.push(format!("{provider}:no_match")),
        }
    }
    if !items.is_empty()
        && let Ok(mut entries) = store().lock()
    {
        for (item, candidate) in items.iter().zip(all_candidates) {
            if let Ok(id) = Uuid::parse_str(&item.id) {
                entries.insert(id, candidate);
            }
        }
    }
    let expires_at_ms = now_ms.saturating_add(REVIEW_TTL_MS);
    if let Ok(mut entries) = requests().lock() {
        entries.insert(
            request_id,
            StoredRequest {
                items: items.clone(),
                diagnostics: diagnostics.clone(),
                expires_at_ms,
            },
        );
    }
    let kind = if owner_kind == OwnerKind::Artist {
        "artist"
    } else {
        "release"
    };
    let _ = crate::store::operations::audit(
        pool,
        "artwork-review-worker",
        "artwork.alternatives.search",
        &format!("{kind}:{}", owner.hyphenated()),
        &format!("purpose={:?} results={}", purpose.as_str(), items.len()),
    )
    .await;
    Ok((items.len(), diagnostics))
}

/// `POST /api/v1/admin/artwork-alternatives`
pub async fn search(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<AlternativesRequest>,
) -> Result<(StatusCode, Json<AlternativeRequestDto>), ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let (owner_kind, owner) = owner_from_request(&body.owner_kind, &body.owner_id)?;
    let purpose = purpose_from(&body.purpose)?;
    artwork_search::validate_owner_purpose(owner_kind, purpose).map_err(ApiError::from_store)?;
    if !eligible_owner(api.pool(), owner_kind, owner)
        .await
        .map_err(ApiError::from_store)?
    {
        return Err(ApiError::not_found("artwork owner"));
    }
    let settings = ArtworkRemoteSettings::from_env().map_err(|_| {
        ApiError::unprocessable(
            "invalid_configuration",
            "artwork provider configuration is invalid",
        )
    })?;
    let ready = settings
        .ordered_for(purpose)
        .into_iter()
        .any(|(provider, _)| interactive_ready(&settings, provider));
    if !ready {
        return Err(ApiError::unprocessable(
            "no_review_providers",
            "no review-only artwork provider is configured and ready",
        ));
    }
    let job = JobId::generate();
    let request_id = job.public_id().as_uuid();
    let payload = serde_json::json!({
        "review": true,
        "ownerKind": body.owner_kind,
        "ownerId": owner.hyphenated().to_string(),
        "purpose": purpose.as_str(),
    });
    crate::store::jobs::enqueue_with_argument(
        api.pool(),
        job,
        JobKind::ArtworkSearch,
        10,
        &[ResourceClass::Network],
        Timestamp::from_millis(system_now_ms()),
        &payload.to_string(),
    )
    .await
    .map_err(ApiError::from_store)?;
    let _ = crate::store::operations::audit(
        api.pool(),
        &format!("account:{}", authenticated.account_public()),
        "artwork.alternatives.submit",
        &format!("request:{}", request_id.hyphenated()),
        &format!("purpose={:?}", purpose.as_str()),
    )
    .await;
    Ok((
        StatusCode::ACCEPTED,
        Json(AlternativeRequestDto {
            request_id: job.public_id().to_hyphenated(),
            status: "pending".to_owned(),
        }),
    ))
}

/// `GET /api/v1/admin/artwork-alternatives/{request_id}`
pub async fn status(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(request_id): Path<String>,
) -> Result<Json<AlternativesResponse>, ApiError> {
    let _ = require_capability(&state, &authenticated, CAPABILITY).await?;
    let request_id =
        Uuid::parse_str(&request_id).map_err(|_| ApiError::invalid_id("review request"))?;
    let row: Option<(String, String, Option<String>)> =
        sqlx::query_as("SELECT kind, state, reason_code FROM job WHERE public_id = $1")
            .bind(request_id)
            .fetch_optional(api_pool(&state)?)
            .await
            .map_err(|_| ApiError::internal("review request lookup failed"))?;
    let Some((kind, state, reason_code)) = row else {
        return Err(ApiError::not_found("review request"));
    };
    if kind != JobKind::ArtworkSearch.as_str() {
        return Err(ApiError::not_found("review request"));
    }
    let now_ms = i64::try_from(system_now_ms()).unwrap_or(i64::MAX);
    purge_expired(now_ms);
    let (status, items, diagnostics) = match state.as_str() {
        "queued" | "running" => ("pending".to_owned(), Vec::new(), Vec::new()),
        "succeeded" => match request_state(request_id, now_ms) {
            Some(result) => ("completed".to_owned(), result.items, result.diagnostics),
            None => (
                "expired".to_owned(),
                Vec::new(),
                vec!["review.unavailable".to_owned()],
            ),
        },
        "failed" | "cancelled" => (
            "failed".to_owned(),
            Vec::new(),
            vec![reason_code.unwrap_or_else(|| "review.job_failed".to_owned())],
        ),
        _ => (
            "failed".to_owned(),
            Vec::new(),
            vec!["review.job_unknown".to_owned()],
        ),
    };
    Ok(Json(AlternativesResponse {
        status,
        items,
        diagnostics,
    }))
}

/// Access the API pool for a lightweight job row lookup.
fn api_pool(state: &AppState) -> Result<&sqlx::PgPool, ApiError> {
    state
        .api()
        .map(|api| api.pool())
        .ok_or_else(|| ApiError::unavailable("native API is unavailable"))
}

/// `GET /api/v1/admin/artwork-alternatives/{candidate_id}/preview`
pub async fn preview(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(candidate_id): Path<String>,
) -> Result<Response, ApiError> {
    let _ = require_capability(&state, &authenticated, CAPABILITY).await?;
    let id = Uuid::parse_str(&candidate_id).map_err(|_| ApiError::invalid_id("alternative"))?;
    let now_ms = i64::try_from(system_now_ms()).unwrap_or(i64::MAX);
    purge_expired(now_ms);
    let stored = store()
        .lock()
        .ok()
        .and_then(|entries| entries.get(&id).cloned())
        .filter(|value| value.expires_at_ms > now_ms)
        .ok_or_else(|| ApiError::not_found("artwork alternative"))?;
    let variant = stored
        .prepared
        .variants
        .iter()
        .find(|variant| variant.size == 500)
        .or_else(|| stored.prepared.variants.last())
        .ok_or_else(|| ApiError::unavailable("preview derivative is unavailable"))?;
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/jpeg")
        .header(header::CACHE_CONTROL, "private, no-store")
        .body(Body::from(variant.bytes.clone()))
        .map_err(|_| ApiError::internal("preview response could not be built"))
}

/// `POST /api/v1/admin/artwork-alternatives/{candidate_id}/select`
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
pub async fn select(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(candidate_id): Path<String>,
    Json(body): Json<SelectAlternativeBody>,
) -> Result<Json<SelectedAlternativeDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let id = Uuid::parse_str(&candidate_id).map_err(|_| ApiError::invalid_id("alternative"))?;
    let now_ms = i64::try_from(system_now_ms()).unwrap_or(i64::MAX);
    purge_expired(now_ms);
    let stored = store()
        .lock()
        .ok()
        .and_then(|entries| entries.get(&id).cloned())
        .filter(|value| value.expires_at_ms > now_ms)
        .ok_or_else(|| ApiError::not_found("artwork alternative"))?;
    artwork_search::validate_owner_purpose(stored.owner_kind, stored.purpose)
        .map_err(ApiError::from_store)?;
    let settings = ArtworkRemoteSettings::from_env().map_err(|_| {
        ApiError::unprocessable(
            "invalid_configuration",
            "artwork provider configuration is invalid",
        )
    })?;
    if !interactive_ready(&settings, &stored.candidate.provider) {
        return Err(ApiError::conflict(
            "review_provider_unavailable",
            "the provider is no longer enabled for selection",
        ));
    }
    if !eligible_owner(api.pool(), stored.owner_kind, stored.owner_public_id)
        .await
        .map_err(ApiError::from_store)?
    {
        return Err(ApiError::not_found("artwork owner"));
    }
    if body.reason.is_some()
        && !matches!(
            body.reason.as_deref(),
            Some("incorrect" | "poor_quality" | "different_image")
        )
    {
        return Err(ApiError::unprocessable(
            "invalid_reason",
            "reason must be incorrect, poor_quality or different_image",
        ));
    }
    let exclusions = artwork_search::active_exclusions(
        api.pool(),
        stored.owner_kind,
        stored.owner_public_id,
        stored.purpose,
    )
    .await
    .map_err(ApiError::from_store)?;
    if matches_exclusion(
        &exclusions,
        &stored.prepared.digest,
        stored.prepared.visual_fingerprint.as_deref(),
    ) {
        return Err(ApiError::conflict(
            "artwork_alternative_excluded",
            "this image is excluded for this owner and purpose",
        ));
    }
    let mut replaced: Option<(String, Option<String>)> = None;
    let (role, expectation) = match body.intent.as_str() {
        "fill" => (ArtworkRole::Primary, PublicationExpectation::Missing),
        "replace" => {
            if let (Some(expected_id), Some(revision)) = (
                body.expected_additional_artwork_id.as_deref(),
                body.expected_additional_revision,
            ) {
                let expected = PublicId::<kind::Artwork>::parse(expected_id)
                    .map_err(|_| ApiError::invalid_id("artwork"))?;
                let current = current_additional_state(
                    api.pool(),
                    stored.owner_kind,
                    stored.owner_public_id,
                    stored.purpose,
                    expected.as_uuid(),
                    revision,
                )
                .await
                .map_err(ApiError::from_store)?;
                let Some((digest, fingerprint)) = current else {
                    return Err(ApiError::conflict(
                        "stale_artwork",
                        "the selected gallery image changed",
                    ));
                };
                if digest == stored.prepared.digest
                    || match (
                        fingerprint.as_deref(),
                        stored.prepared.visual_fingerprint.as_deref(),
                    ) {
                        (Some(left), Some(right)) => {
                            crate::artwork::visual_fingerprints_similar(left, right)
                        }
                        _ => false,
                    }
                {
                    return Err(ApiError::conflict(
                        "artwork_alternative_unchanged",
                        "the selected image is the current image",
                    ));
                }
                replaced = Some((digest, fingerprint));
                (
                    ArtworkRole::Additional,
                    PublicationExpectation::ReplaceAdditional {
                        public_id: expected,
                        revision,
                    },
                )
            } else if let (Some(expected_id), Some(revision)) =
                (body.expected_artwork_id.as_deref(), body.expected_revision)
            {
                let expected = PublicId::<kind::Artwork>::parse(expected_id)
                    .map_err(|_| ApiError::invalid_id("artwork"))?;
                let current = current_primary_state(
                    api.pool(),
                    stored.owner_kind,
                    stored.owner_public_id,
                    stored.purpose,
                )
                .await
                .map_err(ApiError::from_store)?;
                let Some((public_id, current_revision, digest, fingerprint)) = current else {
                    return Err(ApiError::conflict(
                        "stale_artwork",
                        "the current primary image changed",
                    ));
                };
                if public_id != expected.as_uuid() || current_revision != revision {
                    return Err(ApiError::conflict(
                        "stale_artwork",
                        "the current primary image changed",
                    ));
                }
                if digest == stored.prepared.digest
                    || match (
                        fingerprint.as_deref(),
                        stored.prepared.visual_fingerprint.as_deref(),
                    ) {
                        (Some(left), Some(right)) => {
                            crate::artwork::visual_fingerprints_similar(left, right)
                        }
                        _ => false,
                    }
                {
                    return Err(ApiError::conflict(
                        "artwork_alternative_unchanged",
                        "the selected image is the current image",
                    ));
                }
                replaced = Some((digest, fingerprint));
                (
                    ArtworkRole::Primary,
                    PublicationExpectation::ReplacePrimary {
                        public_id: expected,
                        revision,
                    },
                )
            } else {
                return Err(ApiError::unprocessable(
                    "expected_required",
                    "a replacement selection requires the expected image id and revision",
                ));
            }
        }
        _ => {
            return Err(ApiError::unprocessable(
                "invalid_intent",
                "intent must be fill or replace",
            ));
        }
    };
    let (role, expectation) =
        if stored.purpose == ArtworkPurpose::ArtistLogo && role == ArtworkRole::Primary {
            (
                ArtworkRole::Additional,
                PublicationExpectation::Unconditional,
            )
        } else {
            (role, expectation)
        };
    if role == ArtworkRole::Primary
        && body.intent == "fill"
        && let Some((_, _, digest, fingerprint)) = current_primary_state(
            api.pool(),
            stored.owner_kind,
            stored.owner_public_id,
            stored.purpose,
        )
        .await
        .map_err(ApiError::from_store)?
        && (digest == stored.prepared.digest
            || match (
                fingerprint.as_deref(),
                stored.prepared.visual_fingerprint.as_deref(),
            ) {
                (Some(left), Some(right)) => {
                    crate::artwork::visual_fingerprints_similar(left, right)
                }
                _ => false,
            })
    {
        return Err(ApiError::conflict(
            "artwork_alternative_unchanged",
            "the selected image is the current image",
        ));
    }
    if body.reason.as_deref() == Some("incorrect")
        && let Some((digest, fingerprint)) = replaced
    {
        artwork_search::add_exclusion(
            api.pool(),
            stored.owner_kind,
            stored.owner_public_id,
            stored.purpose,
            Some(&digest),
            fingerprint.as_deref(),
            "incorrect",
            None,
            "artwork-review",
        )
        .await
        .map_err(ApiError::from_store)?;
    }
    let Some((volume, volume_id)) = artwork_manager::writable_volume(api.pool())
        .await
        .map_err(ApiError::from_store)?
    else {
        return Err(ApiError::unavailable(
            "no writable storage volume is mounted",
        ));
    };
    let now = Timestamp::from_millis(system_now_ms());
    match crate::artwork::import_classified_with_fence(
        api.pool(),
        &volume,
        volume_id,
        stored.owner_kind,
        stored.owner_public_id,
        &stored.prepared,
        "provider",
        role,
        stored.purpose,
        expectation,
        Some(PublicationProvenance {
            provider: &stored.candidate.provider,
            entity_kind: Some(stored.candidate.entity_kind),
            external_id: Some(&stored.candidate.external_id),
            provider_image_id: stored.candidate.provider_image_id.as_deref(),
            source_reference: Some("review-selection"),
            attribution: stored.candidate.attribution.as_deref(),
            decision_evidence: Some(&stored.candidate.evidence),
            policy_version: "artwork-policy-v1",
            match_confidence: Some("operator-selected-review"),
        }),
        None,
        now,
        None,
        stored.identity_evidence.as_deref(),
    )
    .await
    {
        Ok(PublicationOutcome::Published(record)) => {
            if let Ok(mut entries) = store().lock() {
                entries.remove(&id);
            }
            let _ = crate::store::operations::audit(
                api.pool(),
                &format!("account:{}", authenticated.account_public()),
                "artwork.alternative.select",
                &record.public_id.to_hyphenated().clone(),
                &format!(
                    "owner={}:{} provider={} revision={}",
                    stored.owner_kind.as_str(),
                    stored.owner_public_id.hyphenated(),
                    stored.candidate.provider,
                    record.revision
                ),
            )
            .await;
            Ok(Json(SelectedAlternativeDto {
                id: record.public_id.to_hyphenated().clone(),
                revision: record.revision,
                outcome: "published".to_owned(),
            }))
        }
        Ok(PublicationOutcome::AlreadySatisfied) => Err(ApiError::conflict(
            "stale_artwork",
            "the owner already has the expected current image",
        )),
        Ok(PublicationOutcome::Stale { reason }) => {
            Err(ApiError::conflict("stale_artwork", reason))
        }
        Err(error) => Err(ApiError::internal(error.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::artwork_providers::ProviderMode;

    #[test]
    fn review_request_state_expires_and_is_purged() {
        let id = Uuid::nil();
        requests().lock().expect("review request store").insert(
            id,
            StoredRequest {
                items: Vec::new(),
                diagnostics: vec!["slow-provider:no_match".to_owned()],
                expires_at_ms: 1,
            },
        );
        assert!(request_state(id, 1_000).is_none());
        assert!(
            !requests()
                .lock()
                .expect("review request store")
                .contains_key(&id),
            "expired request state must be removed"
        );
    }

    #[test]
    fn interactive_provider_scope_accepts_automatic_and_review_modes() {
        let automatic = ArtworkRemoteSettings {
            providers: vec![("cover_art_archive".to_owned(), ProviderMode::Automatic)],
            daily_requests: 10,
            ..ArtworkRemoteSettings::default()
        };
        assert!(interactive_ready(&automatic, "cover_art_archive"));
        assert!(!interactive_ready(&automatic, "fanart"));

        let disabled = ArtworkRemoteSettings {
            providers: vec![("cover_art_archive".to_owned(), ProviderMode::Disabled)],
            ..ArtworkRemoteSettings::default()
        };
        assert!(!interactive_ready(&disabled, "cover_art_archive"));

        let review = ArtworkRemoteSettings {
            providers: vec![("brave".to_owned(), ProviderMode::ReviewRequired)],
            brave_key: Some(crate::artwork_providers::ProviderSecret::new("fixture-key")),
            brave_daily_requests: 10,
            ..ArtworkRemoteSettings::default()
        };
        assert!(interactive_ready(&review, "brave"));
    }
}
