//! Secured native API v1 (S1-05).
//!
//! Scope: versioned browse/search/detail, direct range streaming of the selected
//! immutable asset, account-scoped favorites and the native play-event contract.
//! Production authentication qualification remains S3: this module consumes the
//! validated S0-06 session mechanics and never adds an unauthenticated bypass or
//! embeds a UI.
//!
//! Contract rules enforced here:
//!
//! * protected routes accept either an API-owned `HttpOnly` browser session cookie
//!   (mutations also require the matching CSRF token and same origin) or
//!   `Authorization: Bearer <opaque token>`; only the explicitly public routes
//!   under `/api/v1/auth/*`, `/api/v1/public/*`, `/api/v1/artworks/*` and
//!   `GET /api/v1/openapi.json` are unauthenticated;
//! * the authenticated account comes from the session, never from a parameter;
//! * list responses are bounded and keyset-paginated with an opaque public-id
//!   cursor;
//! * errors have a stable machine code, a bounded message and optional field
//!   details; every response carries an `X-Request-Id` correlation header;
//! * streaming never records a play; only `POST /plays` can.
//!
//! Read paths are in [`crate::store::query`]; the authentication boundary and
//! DTO serialization live here so adapters can reuse the same application
//! services later.

mod admin_accounts;
mod admin_catalog;
mod artist_merge;
mod artist_relationships;
pub(crate) mod artwork_alternatives;
mod artwork_search;
mod artworks;
mod auth_tokens;
mod bootstrap;
mod catalog;
mod catalog_repair;
mod charts;
mod community_sharing;
mod compat_credentials;
mod configuration;
mod contacts;
mod cookies;
mod corrections;
mod curation_reports;
mod curations;
mod deletion;
mod device;
mod doctor;
mod dynamic_playlists;
mod editing;
mod favorites;
mod google;
mod history;
mod identities;
mod listener;
mod logout;
mod logs;
mod magic_links;
mod mail_diagnostics;
mod merges;
mod mql;
mod musicbrainz;
mod notifications;
mod now_playing;
pub mod openapi;
mod operations;
mod owner_artworks;
mod passkeys;
mod pins;
mod playback_presence;
mod playlist_definitions;
mod playlist_evaluations;
mod playlist_import;
mod playlists;
mod plays;
mod portability;
mod profile;
mod providers;
mod provisioning;
mod public_profile;
mod quality;
mod recovery;
mod refresh;
mod release_merge;
mod reports;
mod session_issue;
mod sessions;
mod shares;
mod sidecar_inspector;
mod storage;
pub(crate) mod stream;

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::extract::{Extension, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::{PlaybackPolicy, Timestamp};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::auth::magic_link::MagicLinkDelivery;
use crate::auth::{AccountId, IssuedSession, automation, durable};
use crate::config::{GoogleSettings, WebauthnSettings};
use crate::storage::Volume;
use crate::store::StoreError;

use super::AppState;

/// Native API major version implemented by this module.
pub const API_VERSION: &str = "v1";

/// Credential presentations accepted for protected native routes. Keep this in
/// agreement with the `bearerAuth`/`cookieAuth` security schemes in the
/// published `OpenAPI` artifact and with [`super::require_auth`].
pub const AUTHENTICATION_METHODS: [&str; 2] = ["bearer", "cookie"];

/// Default page size (fallback when unconfigured).
pub const DEFAULT_PAGE_SIZE: u32 = 25;
/// Maximum page size (fallback when unconfigured).
pub const MAX_PAGE_SIZE: u32 = 100;
/// Maximum search query length in characters.
pub const MAX_SEARCH_CHARS: usize = 200;

static CONFIGURED_DEFAULT_PAGE_SIZE: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(DEFAULT_PAGE_SIZE);
static CONFIGURED_MAX_PAGE_SIZE: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(MAX_PAGE_SIZE);

/// Apply process-wide pagination limits validated at startup.
pub fn configure_pagination(default_size: u32, max_size: u32) {
    let clamped_max = max_size.clamp(1, crate::config::HARD_MAX_PAGE_SIZE);
    let clamped_default = default_size.clamp(1, clamped_max);
    CONFIGURED_MAX_PAGE_SIZE.store(clamped_max, std::sync::atomic::Ordering::Relaxed);
    CONFIGURED_DEFAULT_PAGE_SIZE.store(clamped_default, std::sync::atomic::Ordering::Relaxed);
}

/// Effective default page size for API list endpoints.
#[must_use]
pub fn default_page_size() -> u32 {
    CONFIGURED_DEFAULT_PAGE_SIZE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Effective maximum page size for API list endpoints.
#[must_use]
pub fn max_page_size() -> u32 {
    CONFIGURED_MAX_PAGE_SIZE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Verified storage volume handles available to the API.
///
/// The database stores the volume key and relative object path; the process owns
/// the mounted handles. A missing handle is an unavailable asset, never a local
/// fallback or an arbitrary filesystem path.
#[derive(Debug, Clone, Default)]
pub struct VolumeRegistry {
    volumes: BTreeMap<i64, Volume>,
}

impl VolumeRegistry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register one opened volume handle by its database key.
    pub fn register(&mut self, id: i64, volume: Volume) {
        self.volumes.insert(id, volume);
    }

    /// A registered handle, if any.
    #[must_use]
    pub fn get(&self, id: i64) -> Option<&Volume> {
        self.volumes.get(&id)
    }

    /// Every registered volume handle, in key order.
    pub fn handles(&self) -> impl Iterator<Item = (i64, &Volume)> {
        self.volumes.iter().map(|(id, volume)| (*id, volume))
    }

    /// A writable registered handle, preferring the first by key.
    #[must_use]
    pub fn writable(&self) -> Option<(i64, &Volume)> {
        self.volumes
            .iter()
            .find(|(_, volume)| volume.status().accepts_writes())
            .map(|(id, volume)| (*id, volume))
    }

    /// Whether at least one writable handle still proves its live identity.
    ///
    /// Startup status alone is not enough: a mount can disappear after the handle
    /// was opened. This performs blocking filesystem work; an async caller must
    /// run it on a blocking task with a bounded timeout.
    #[must_use]
    pub fn verified_writable(&self) -> bool {
        self.volumes
            .values()
            .filter(|volume| volume.status().accepts_writes())
            .any(|volume| volume.verify_identity().is_ok())
    }
}

/// Shared application services for the native API.
pub struct NativeApi {
    pool: PgPool,
    volumes: VolumeRegistry,
    policy: PlaybackPolicy,
    magic_link_delivery: Option<MagicLinkDelivery>,
    google: Option<GoogleSettings>,
    webauthn: Option<passkey_auth::Webauthn>,
    webauthn_rp_id: Option<String>,
    webauthn_origin: Option<String>,
    webauthn_allowed_aaguids: Vec<String>,
    provider_artwork_hosts: Vec<String>,
    max_artwork_bytes: usize,
    device_client_ids: Vec<String>,
    public_base_url: String,
    browser_return_url: Option<String>,
    trusted_proxies: Vec<crate::config::TrustedProxy>,
}

impl core::fmt::Debug for NativeApi {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("NativeApi")
            .field("volumes", &self.volumes)
            .field("policy", &self.policy)
            .field("magic_link_delivery", &self.magic_link_delivery.is_some())
            .field("google", &self.google.is_some())
            .field("webauthn", &self.webauthn.is_some())
            .field("webauthn_rp_id", &self.webauthn_rp_id)
            .field("webauthn_origin", &self.webauthn_origin)
            .field("webauthn_allowed_aaguids", &self.webauthn_allowed_aaguids)
            .field("provider_artwork_hosts", &self.provider_artwork_hosts)
            .field("max_artwork_bytes", &self.max_artwork_bytes)
            .field("device_client_ids", &self.device_client_ids)
            .field("public_base_url", &self.public_base_url)
            .field("browser_return_url", &self.browser_return_url)
            .field("trusted_proxies", &self.trusted_proxies)
            .finish_non_exhaustive()
    }
}

impl NativeApi {
    /// Build the API over a database pool and registered volumes.
    #[must_use]
    pub fn new(pool: PgPool, volumes: VolumeRegistry) -> Self {
        Self {
            pool,
            volumes,
            policy: PlaybackPolicy::reference(),
            magic_link_delivery: None,
            google: None,
            webauthn: None,
            webauthn_rp_id: None,
            webauthn_origin: None,
            webauthn_allowed_aaguids: Vec::new(),
            provider_artwork_hosts: Vec::new(),
            max_artwork_bytes: crate::artwork_providers::DEFAULT_ARTWORK_MAX_BYTES,
            device_client_ids: crate::config::DEFAULT_DEVICE_CLIENT_IDS
                .iter()
                .map(|id| (*id).to_owned())
                .collect(),
            public_base_url: "http://127.0.0.1:3080".to_owned(),
            browser_return_url: None,
            trusted_proxies: Vec::new(),
        }
    }

    /// Replace the playback policy (reference placeholder until V14).
    #[must_use]
    pub fn with_policy(mut self, policy: PlaybackPolicy) -> Self {
        self.policy = policy;
        self
    }

    /// The database pool.
    #[must_use]
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Registered storage handles.
    #[must_use]
    pub fn volumes(&self) -> &VolumeRegistry {
        &self.volumes
    }

    /// The active playback policy.
    #[must_use]
    pub fn policy(&self) -> PlaybackPolicy {
        self.policy
    }

    /// Attach the email delivery used by magic-link sign-in.
    ///
    /// This is the composition point for authentication mail: the delivery is
    /// wrapped so every attempt records bounded, redacted health in the same
    /// database (SEC-28), keeping the delivery trait unchanged.
    #[must_use]
    pub fn with_magic_link_delivery(mut self, delivery: MagicLinkDelivery) -> Self {
        self.magic_link_delivery = Some(crate::mail::instrument_delivery(
            self.pool.clone(),
            delivery,
        ));
        self
    }

    /// The configured magic-link delivery, if any.
    #[must_use]
    pub fn magic_link_delivery(&self) -> Option<&MagicLinkDelivery> {
        self.magic_link_delivery.as_ref()
    }

    /// Trust the listed reverse-proxy networks to supply a forwarding header.
    #[must_use]
    pub fn with_trusted_proxies(mut self, proxies: Vec<crate::config::TrustedProxy>) -> Self {
        self.trusted_proxies = proxies;
        self
    }

    /// Reverse proxies trusted to establish a client source.
    #[must_use]
    pub fn trusted_proxies(&self) -> &[crate::config::TrustedProxy] {
        &self.trusted_proxies
    }

    /// Attach Google ID-token configuration.
    #[must_use]
    pub fn with_google(mut self, google: GoogleSettings) -> Self {
        self.google = Some(google);
        self
    }

    /// The configured Google identity settings, if any.
    #[must_use]
    pub fn google(&self) -> Option<&GoogleSettings> {
        self.google.as_ref()
    }

    /// Attach WebAuthn relying-party configuration.
    #[must_use]
    pub fn with_webauthn(mut self, settings: &WebauthnSettings) -> Self {
        self.webauthn_rp_id = Some(settings.rp_id.clone());
        self.webauthn_origin = Some(settings.origin.clone());
        self.webauthn_allowed_aaguids
            .clone_from(&settings.allowed_aaguids);
        self.webauthn = Some(
            passkey_auth::Webauthn::new(&settings.rp_id, &settings.rp_name, &settings.origin)
                .require_user_verification(true)
                .require_user_handle(true),
        );
        self
    }

    /// The configured WebAuthn relying party, if any.
    #[must_use]
    pub fn webauthn(&self) -> Option<&passkey_auth::Webauthn> {
        self.webauthn.as_ref()
    }

    /// The configured WebAuthn expected origin, if any.
    #[must_use]
    pub fn webauthn_origin(&self) -> Option<&str> {
        self.webauthn_origin.as_deref()
    }

    /// The configured WebAuthn relying-party id, if any.
    #[must_use]
    pub fn webauthn_rp_id(&self) -> Option<&str> {
        self.webauthn_rp_id.as_deref()
    }

    /// Whether a registration AAGUID is allowed by the optional policy.
    #[must_use]
    pub fn webauthn_allows_aaguid(&self, aaguid: &str) -> bool {
        self.webauthn_allowed_aaguids.is_empty()
            || self
                .webauthn_allowed_aaguids
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(aaguid))
    }

    /// Attach the optional provider artwork host allowlist.
    #[must_use]
    pub fn with_provider_artwork_hosts(mut self, hosts: &[String]) -> Self {
        self.provider_artwork_hosts = hosts.to_vec();
        self
    }

    /// Hosts allowed for provider artwork fetching.
    #[must_use]
    pub fn provider_artwork_hosts(&self) -> &[String] {
        &self.provider_artwork_hosts
    }

    /// Set the maximum source image bytes accepted for artwork upload and fetch.
    #[must_use]
    pub fn with_max_artwork_bytes(mut self, max_artwork_bytes: usize) -> Self {
        self.max_artwork_bytes = max_artwork_bytes;
        self
    }

    /// Maximum source image bytes accepted for artwork upload and fetch.
    #[must_use]
    pub fn max_artwork_bytes(&self) -> usize {
        self.max_artwork_bytes
    }

    /// Attach the registered device-grant client ids, primary first.
    #[must_use]
    pub fn with_device_client_ids(mut self, client_ids: &[String]) -> Self {
        self.device_client_ids = client_ids.to_vec();
        self
    }

    /// Registered device-grant client ids, primary first.
    #[must_use]
    pub fn device_client_ids(&self) -> &[String] {
        &self.device_client_ids
    }

    /// Whether `client_id` is registered for the device authorization grant.
    #[must_use]
    pub fn is_device_client_registered(&self, client_id: &str) -> bool {
        self.device_client_ids
            .iter()
            .any(|registered| registered == client_id)
    }

    /// Attach the absolute public base URL.
    #[must_use]
    pub fn with_public_base_url(mut self, base: &str) -> Self {
        base.trim_end_matches('/')
            .clone_into(&mut self.public_base_url);
        self
    }

    /// Absolute public base URL for browser verification.
    #[must_use]
    pub fn public_base_url(&self) -> &str {
        &self.public_base_url
    }

    /// Attach the same-origin browser return URL for federated sign-in.
    #[must_use]
    pub fn with_browser_return_url(mut self, url: Option<&str>) -> Self {
        self.browser_return_url = url
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned);
        self
    }

    /// Same-origin browser return URL after federated sign-in, if configured.
    #[must_use]
    pub fn browser_return_url(&self) -> Option<&str> {
        self.browser_return_url.as_deref()
    }

    /// Register an additional opened volume handle.
    pub fn register_volume(&mut self, id: i64, volume: Volume) {
        self.volumes.register(id, volume);
    }

    /// Issue a session for an already-provisioned account.
    ///
    /// This is the same validated S0-06 mechanic the future auth flow uses; it is
    /// not an authentication bypass. Production enrollment/flows are S3.
    ///
    /// # Errors
    /// Returns [`AuthError`] when entropy is unavailable.
    pub async fn issue_session(
        &self,
        account: PublicId<kind::Account>,
        method: &'static str,
        rotation_ms: u64,
        absolute_ms: u64,
    ) -> Result<IssuedSession, durable::DurableAuthError> {
        durable::issue(
            &self.pool,
            AccountId::from_public(account),
            method,
            Timestamp::from_millis(system_now_ms()),
            rotation_ms,
            absolute_ms,
        )
        .await
    }
}

/// Open every active or locked volume recorded in the database.
///
/// A volume whose mount is absent is skipped with a warning: reads for its assets
/// return 503 rather than falling back to a local path, and unrelated volumes
/// keep serving. Volume identity is verified by [`Volume::open`].
///
/// # Errors
/// Returns [`StoreError`] when the volume list cannot be read.
pub async fn load_volumes(pool: &PgPool) -> Result<VolumeRegistry, StoreError> {
    use sqlx::Row;
    let rows = sqlx::query(
        "SELECT id, public_id, mount_path, owner_epoch, status FROM storage_volume \
         WHERE status IN ('active', 'locked') ORDER BY id",
    )
    .fetch_all(pool)
    .await?;
    let mut registry = VolumeRegistry::new();
    for row in rows {
        let id: i64 = row.try_get("id")?;
        let public_id: Uuid = row.try_get("public_id")?;
        let mount_path: String = row.try_get("mount_path")?;
        let owner_epoch: i64 = row.try_get("owner_epoch")?;
        let status: String = row.try_get("status")?;
        let Some(status) = crate::storage::VolumeStatus::parse(&status) else {
            tracing::warn!(
                volume_id = id,
                "unknown stored volume status; skipping mount"
            );
            continue;
        };
        let owner_epoch = u64::try_from(owner_epoch).unwrap_or(1);
        match Volume::open(
            &mount_path,
            PublicId::<kind::StorageVolume>::from_uuid(public_id),
            owner_epoch,
            status,
        ) {
            Ok(volume) => registry.register(id, volume),
            Err(error) => tracing::warn!(
                volume_id = id,
                reason = error.reason_code(),
                "storage volume is not mounted; its assets will be unavailable"
            ),
        }
    }
    Ok(registry)
}

/// The verified identity attached by the authentication middleware.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Authenticated {
    /// Session account identity (public).
    pub account: AccountId,
    /// Provisioned database key for that account.
    pub account_key: i64,
    /// Scopes when this request used a scoped automation credential; `None` for an
    /// interactive session.
    pub automation_scopes: Option<Vec<String>>,
    /// Public id of the automation credential used, when applicable.
    pub automation_token: Option<PublicId<kind::Session>>,
    /// When the account last proved authentication for the session family
    /// (step-up freshness); `None` for an automation credential. Rotation and
    /// refresh never advance it.
    pub session_authenticated_at: Option<Timestamp>,
    /// Current interactive session id; `None` for an automation credential.
    pub session_id: Option<crate::auth::SessionId>,
    /// Current interactive session family; `None` for an automation credential.
    pub family_id: Option<crate::auth::FamilyId>,
}

impl Authenticated {
    /// Account public id as a string for listener namespaces.
    #[must_use]
    pub fn account_public(&self) -> String {
        self.account.public_id().to_hyphenated()
    }
}

/// Require an administrative capability on the authenticated account.
///
/// The account comes only from the session; the capability comes from durable
/// grants. A missing grant is 403, not an authentication failure.
///
/// # Errors
/// Returns [`ApiError`] for a missing API, absent capability or database failure.
pub async fn require_capability(
    state: &AppState,
    authenticated: &Authenticated,
    capability: &str,
) -> Result<Arc<NativeApi>, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    match crate::store::operations::has_capability(
        api.pool(),
        authenticated.account_key,
        capability,
    )
    .await
    {
        Ok(true) => Ok(Arc::clone(api)),
        Ok(false) => Err(ApiError::forbidden(format!(
            "{capability} capability is required"
        ))),
        Err(error) => Err(ApiError::from_store(error)),
    }
}

/// Require a genuinely recent interactive authentication for a sensitive action.
///
/// Freshness is measured from the authentication that created the session family,
/// not from the latest rotation or refresh, so refreshing a credential never
/// creates a new step-up window. Automation credentials never satisfy step-up.
///
/// # Errors
/// Returns [`ApiError::reauthentication_required`] for stale sessions or
/// automation credentials.
pub fn require_recent(authenticated: &Authenticated) -> Result<(), ApiError> {
    const RECENT_MS: u64 = 5 * 60 * 1_000;
    let now = system_now_ms();
    match authenticated.session_authenticated_at {
        Some(authenticated_at) if now.saturating_sub(authenticated_at.as_millis()) <= RECENT_MS => {
            Ok(())
        }
        _ => Err(ApiError::reauthentication_required()),
    }
}

/// Normalized client source used by anonymous-admission budgets.
///
/// The value comes from the TCP peer address, never from a client-supplied
/// forwarding header. IPv4-mapped IPv6 addresses are reduced to IPv4, and IPv6
/// sources are grouped by their /64 prefix so a single host cannot rotate
/// addresses within its allocation to bypass a budget. When no peer address is
/// available (in-process tests), every request shares the `direct` source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientSource(pub String);

fn normalize_source(peer: std::net::SocketAddr) -> String {
    match peer.ip() {
        std::net::IpAddr::V4(address) => address.to_string(),
        std::net::IpAddr::V6(address) => {
            if let Some(mapped) = address.to_ipv4_mapped() {
                mapped.to_string()
            } else {
                let segments = address.segments();
                format!(
                    "{}/64",
                    std::net::Ipv6Addr::new(
                        segments[0],
                        segments[1],
                        segments[2],
                        segments[3],
                        0,
                        0,
                        0,
                        0
                    )
                )
            }
        }
    }
}

/// Apply an anonymous-authentication admission budget.
///
/// # Errors
/// Returns [`ApiError::rate_limited`] when either the per-source or global budget
/// is exhausted, and [`ApiError`] for database failure.
pub async fn require_admission(
    pool: &sqlx::PgPool,
    admission: crate::auth::budget::Admission,
    source: &ClientSource,
) -> Result<(), ApiError> {
    let now = Timestamp::from_millis(system_now_ms());
    match admission.admit(pool, &source.0, now).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(ApiError::rate_limited(
            "auth_requests_limited",
            "too many authentication requests; try again later",
        )),
        Err(error) => Err(ApiError::from_store(error)),
    }
}

/// Request correlation identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestId(pub String);

/// The versioned route table. The caller applies state and middleware.
#[allow(clippy::too_many_lines)] // the route table is intentionally explicit
pub fn router(max_artwork_bytes: usize) -> Router<AppState> {
    Router::new()
        .route("/api/v1/capabilities", get(capabilities))
        .route("/api/v1/artists", get(catalog::list_artists))
        .route("/api/v1/artists/{artist_id}", get(catalog::artist_detail))
        .route(
            "/api/v1/artists/{artist_id}/relationships",
            get(artist_relationships::list_verified),
        )
        .route("/api/v1/releases", get(catalog::list_releases))
        .route(
            "/api/v1/releases/{release_id}",
            get(catalog::release_detail),
        )
        .route("/api/v1/tracks", get(catalog::list_tracks))
        // Static routes must precede the parameterized Track route so a future
        // path shape cannot capture the literal segment.
        .route("/api/v1/tracks/random", get(catalog::random_tracks))
        .route("/api/v1/tracks/{track_id}", get(catalog::track_detail))
        .route(
            "/api/v1/tracks/{track_id}/favorite",
            get(favorites::state)
                .put(favorites::set)
                .delete(favorites::remove),
        )
        .route(
            "/api/v1/tracks/{track_id}/pin",
            get(pins::track_state)
                .put(pins::track_set)
                .delete(pins::track_remove),
        )
        .route("/api/v1/tracks/{track_id}/stream", get(stream::stream))
        .route("/api/v1/favorites", get(favorites::list))
        .route("/api/v1/favorites/artists", get(favorites::list_artists))
        .route("/api/v1/favorites/releases", get(favorites::list_releases))
        .route(
            "/api/v1/artists/{artist_id}/favorite",
            get(favorites::artist_state)
                .put(favorites::artist_set)
                .delete(favorites::artist_remove),
        )
        .route(
            "/api/v1/artists/{artist_id}/rating",
            put(listener::set_artist_rating).delete(listener::clear_artist_rating),
        )
        .route(
            "/api/v1/artists/{artist_id}/listener-state",
            get(listener::artist_state),
        )
        .route(
            "/api/v1/artists/{artist_id}/dislike",
            put(listener::set_artist_dislike).delete(listener::clear_artist_dislike),
        )
        .route(
            "/api/v1/artists/{artist_id}/pin",
            get(pins::artist_state)
                .put(pins::artist_set)
                .delete(pins::artist_remove),
        )
        .route(
            "/api/v1/releases/{release_id}/favorite",
            get(favorites::release_state)
                .put(favorites::release_set)
                .delete(favorites::release_remove),
        )
        .route(
            "/api/v1/releases/{release_id}/rating",
            put(listener::set_release_rating).delete(listener::clear_release_rating),
        )
        .route(
            "/api/v1/releases/{release_id}/listener-state",
            get(listener::release_state),
        )
        .route(
            "/api/v1/releases/{release_id}/dislike",
            put(listener::set_release_dislike).delete(listener::clear_release_dislike),
        )
        .route(
            "/api/v1/releases/{release_id}/pin",
            get(pins::release_state)
                .put(pins::release_set)
                .delete(pins::release_remove),
        )
        .route("/api/v1/ratings/artists", get(listener::rated_artists))
        .route("/api/v1/ratings/releases", get(listener::rated_releases))
        .route("/api/v1/ratings/tracks", get(listener::rated_tracks))
        .route("/api/v1/genres", get(listener::genres))
        .route(
            "/api/v1/tracks/{track_id}/listener-state",
            get(listener::track_state),
        )
        .route(
            "/api/v1/tracks/{track_id}/rating",
            put(listener::set_rating).delete(listener::clear_rating),
        )
        .route(
            "/api/v1/tracks/{track_id}/dislike",
            put(listener::set_dislike).delete(listener::clear_dislike),
        )
        .route("/api/v1/playback/autoplay", get(listener::autoplay))
        .route(
            "/api/v1/playback/presence",
            put(playback_presence::set).delete(playback_presence::clear),
        )
        .route(
            "/api/v1/auth/compatibility-credentials",
            get(compat_credentials::list).post(compat_credentials::create),
        )
        .route(
            "/api/v1/auth/compatibility-credentials/{credential_id}",
            axum::routing::delete(compat_credentials::revoke),
        )
        .route(
            "/rest/{operation}",
            get(crate::compat::subsonic::handle).post(crate::compat::subsonic::handle),
        )
        .route(
            "/System/Info/Public",
            get(crate::compat::jellyfin::system_info_public),
        )
        .route("/System/Info", get(crate::compat::jellyfin::system_info))
        .route("/Users/Public", get(crate::compat::jellyfin::users_public))
        .route(
            "/Users/AuthenticateByName",
            post(crate::compat::jellyfin::authenticate_by_name),
        )
        .route("/Users/Me", get(crate::compat::jellyfin::me))
        .route("/Users/{user_id}", get(crate::compat::jellyfin::get_user))
        .route(
            "/Users/{user_id}/Views",
            get(crate::compat::jellyfin::views),
        )
        .route(
            "/Users/{user_id}/FavoriteItems/{item_id}",
            post(crate::compat::jellyfin::add_favorite)
                .delete(crate::compat::jellyfin::remove_favorite),
        )
        .route(
            "/Users/{user_id}/Items/{item_id}/Rating",
            post(crate::compat::jellyfin::set_like),
        )
        .route("/Items", get(crate::compat::jellyfin::items))
        .route("/Items/{item_id}", get(crate::compat::jellyfin::item))
        .route(
            "/Items/{item_id}/Images/Primary",
            get(crate::compat::jellyfin::primary_image),
        )
        .route(
            "/Audio/{item_id}/stream",
            get(crate::compat::jellyfin::audio_stream),
        )
        .route(
            "/Audio/{item_id}/universal",
            get(crate::compat::jellyfin::audio_stream),
        )
        .route(
            "/Sessions/Playing",
            post(crate::compat::jellyfin::playback_started),
        )
        .route(
            "/Sessions/Playing/Stopped",
            post(crate::compat::jellyfin::playback_stopped),
        )
        .route(
            "/Playlists",
            get(crate::compat::jellyfin::playlists_list)
                .post(crate::compat::jellyfin::playlist_create),
        )
        .route(
            "/Playlists/{playlist_id}",
            get(crate::compat::jellyfin::playlist_detail)
                .delete(crate::compat::jellyfin::playlist_delete),
        )
        .route(
            "/Playlists/{playlist_id}/Items",
            post(crate::compat::jellyfin::playlist_add_items),
        )
        .route("/api/v1/notifications", get(notifications::inbox))
        .route(
            "/api/v1/notifications/{notification_id}/read",
            put(notifications::mark_read),
        )
        .route(
            "/api/v1/notifications/read-all",
            put(notifications::mark_all_read),
        )
        .route(
            "/api/v1/auth/notification-subscriptions",
            get(notifications::subscriptions).put(notifications::set_subscriptions),
        )
        .route("/api/v1/shares", get(shares::list).post(shares::create))
        .route(
            "/api/v1/shares/{share_id}",
            axum::routing::delete(shares::revoke),
        )
        .route("/api/v1/public/shares/{token}", get(shares::recipient_view))
        .route(
            "/api/v1/public/shares/{token}/tracks/{track_id}/stream",
            get(shares::recipient_stream),
        )
        .route(
            "/api/v1/public/profiles/{identifier}",
            get(public_profile::view),
        )
        .route(
            "/api/v1/public/profiles/{identifier}/avatar",
            get(public_profile::avatar),
        )
        .route("/api/v1/user-state/export", get(portability::export))
        .route(
            "/api/v1/user-state/import/preview",
            post(portability::preview).layer(axum::extract::DefaultBodyLimit::max(8 * 1024 * 1024)),
        )
        .route("/api/v1/user-state/imports", get(portability::list_plans))
        .route(
            "/api/v1/user-state/imports/{plan_id}",
            get(portability::plan_detail),
        )
        .route(
            "/api/v1/user-state/imports/{plan_id}/apply",
            post(portability::apply),
        )
        .route(
            "/api/v1/user-state/imports/{plan_id}/apply-job",
            post(portability::apply_job),
        )
        .route(
            "/api/v1/user-state/unresolved",
            get(portability::unresolved),
        )
        .route(
            "/api/v1/user-state/unresolved/{unresolved_id}/resolve",
            post(portability::resolve),
        )
        .route("/api/v1/charts", get(charts::list))
        .route("/api/v1/charts/{slug}", get(charts::detail))
        .route("/api/v1/history", get(history::history_page))
        .route("/api/v1/history/recent", get(history::recent))
        .route("/api/v1/stats/listening", get(history::listening_stats))
        .route("/api/v1/stats/catalog", get(history::catalog_stats))
        .route(
            "/api/v1/playlists",
            get(playlists::list).post(playlists::create),
        )
        .route("/api/v1/playlists/import", post(playlists::import))
        .route(
            "/api/v1/playlists/definitions",
            get(playlist_definitions::list_definitions)
                .post(playlist_definitions::create_definition),
        )
        .route(
            "/api/v1/playlists/preview",
            post(playlist_evaluations::preview_personal),
        )
        .route(
            "/api/v1/playlists/definition-imports/preview",
            post(playlist_import::preview_personal),
        )
        .route(
            "/api/v1/playlists/definition-imports/{plan_id}/apply",
            post(playlist_import::apply_personal),
        )
        .route(
            "/api/v1/playlists/{playlist_id}/metadata",
            get(playlist_definitions::get_metadata),
        )
        .route(
            "/api/v1/playlists/{playlist_id}/active",
            put(playlist_definitions::set_active),
        )
        .route(
            "/api/v1/playlists/{playlist_id}/definition",
            get(playlist_definitions::export_definition),
        )
        .route(
            "/api/v1/playlists/{playlist_id}/evaluations",
            post(playlist_evaluations::create_evaluation),
        )
        .route(
            "/api/v1/playlist-evaluations/{evaluation_id}",
            get(playlist_evaluations::get_evaluation)
                .delete(playlist_evaluations::delete_evaluation),
        )
        .route(
            "/api/v1/playlist-evaluations/{evaluation_id}/snapshot",
            get(playlist_evaluations::export_snapshot),
        )
        .route(
            "/api/v1/admin/dynamic-playlists",
            get(dynamic_playlists::admin_list).post(dynamic_playlists::admin_create),
        )
        .route(
            "/api/v1/admin/dynamic-playlists/preview",
            post(dynamic_playlists::admin_preview),
        )
        .route(
            "/api/v1/admin/dynamic-playlists/imports/preview",
            post(playlist_import::preview_catalog),
        )
        .route(
            "/api/v1/admin/dynamic-playlists/imports/{plan_id}/apply",
            post(playlist_import::apply_catalog),
        )
        .route(
            "/api/v1/admin/dynamic-playlists/{playlist_id}",
            get(dynamic_playlists::admin_get)
                .put(dynamic_playlists::admin_update)
                .delete(dynamic_playlists::admin_delete),
        )
        .route(
            "/api/v1/admin/dynamic-playlists/{playlist_id}/active",
            put(dynamic_playlists::admin_set_active),
        )
        .route(
            "/api/v1/admin/dynamic-playlists/{playlist_id}/definition",
            get(playlist_definitions::admin_export_definition),
        )
        .route(
            "/api/v1/listener/community-sharing",
            get(community_sharing::get_sharing).put(community_sharing::set_sharing),
        )
        .route(
            "/api/v1/playlists/{playlist_id}",
            get(playlists::detail)
                .put(playlists::update)
                .delete(playlists::retire),
        )
        .route(
            "/api/v1/playlists/{playlist_id}/entries",
            post(playlists::add_entry),
        )
        .route(
            "/api/v1/playlists/{playlist_id}/entries/{entry_id}",
            put(playlists::move_entry).delete(playlists::remove_entry),
        )
        .route(
            "/api/v1/playlists/{playlist_id}/order",
            put(playlists::reorder),
        )
        .route(
            "/api/v1/playlists/{playlist_id}/export",
            get(playlists::export),
        )
        .route("/api/v1/mql/fields", get(mql::fields))
        .route("/api/v1/mql/validate", post(mql::validate))
        .route("/api/v1/mql/execute", post(mql::execute))
        .route(
            "/api/v1/auth/preferences",
            get(listener::get_preferences).put(listener::set_preferences),
        )
        .route("/api/v1/search", get(catalog::search))
        .route("/api/v1/profile", get(profile::own))
        .route(
            "/api/v1/profile/settings",
            get(profile::settings).patch(profile::update_settings),
        )
        .route(
            "/api/v1/profile/avatar",
            get(profile::avatar)
                .post(profile::upload_avatar)
                .delete(profile::delete_avatar)
                .layer(axum::extract::DefaultBodyLimit::max(max_artwork_bytes)),
        )
        .route("/api/v1/plays", post(plays::record))
        .route("/api/v1/admin/curations", get(curations::list))
        .route(
            "/api/v1/admin/curations/{curation_id}",
            get(curations::detail).patch(curations::update_curation),
        )
        .route(
            "/api/v1/admin/curations/{curation_id}/entries",
            get(curations::entries),
        )
        .route(
            "/api/v1/admin/curations/{curation_id}/editions",
            get(curations::editions),
        )
        .route(
            "/api/v1/admin/curations/{curation_id}/editions/{edition_id}/activate",
            post(curations::activate_edition),
        )
        .route(
            "/api/v1/admin/curations/{curation_id}/entries/{entry_id}/split",
            post(curations::split_entry),
        )
        .route(
            "/api/v1/admin/curations/{curation_id}/archive",
            post(curations::archive),
        )
        .route(
            "/api/v1/admin/curations/{curation_id}/restore",
            post(curations::restore),
        )
        .route(
            "/api/v1/admin/curations/{curation_id}/export",
            get(curations::export),
        )
        .route(
            "/api/v1/admin/curation-sources",
            get(curations::list_sources).post(curations::create_source),
        )
        .route(
            "/api/v1/admin/curation-sources/{source_id}",
            get(curations::source_detail).patch(curations::update_source),
        )
        .route(
            "/api/v1/admin/curation-imports",
            get(curations::list_imports)
                .post(curations::create_import)
                .layer(axum::extract::DefaultBodyLimit::max(48 * 1024 * 1024)),
        )
        .route(
            "/api/v1/admin/curation-imports/{import_id}",
            get(curations::import_detail),
        )
        .route(
            "/api/v1/admin/curation-imports/{import_id}/apply",
            post(curations::apply_import),
        )
        .route(
            "/api/v1/admin/curation-imports/{import_id}/cancel",
            post(curations::cancel_import),
        )
        .route(
            "/api/v1/admin/curation-references/{reference_id}",
            get(curations::reference_detail),
        )
        .route(
            "/api/v1/admin/curation-references/{reference_id}/preference",
            put(curations::set_preference),
        )
        .route(
            "/api/v1/admin/curation-references/{reference_id}/merge",
            post(curations::merge_reference),
        )
        .route(
            "/api/v1/admin/curation-references/{reference_id}/split",
            post(curations::split_reference),
        )
        .route(
            "/api/v1/admin/curation-references/{reference_id}/reject-candidate",
            post(curations::reject_candidate),
        )
        .route(
            "/api/v1/admin/curation-references/{reference_id}/confirm-candidate",
            post(curations::confirm_candidate),
        )
        .route(
            "/api/v1/admin/curation-policies",
            get(curations::get_policy).put(curations::set_policy),
        )
        .route(
            "/api/v1/admin/curation-policies/preview",
            post(curations::preview_policy),
        )
        .route(
            "/api/v1/admin/reports/curations/overview",
            get(curation_reports::overview),
        )
        .route(
            "/api/v1/admin/reports/curations/completion",
            get(curation_reports::completion),
        )
        .route(
            "/api/v1/admin/reports/curations/appearances",
            get(curation_reports::appearances),
        )
        .route(
            "/api/v1/admin/reports/curations/missing-artists",
            get(curation_reports::missing_artists),
        )
        .route(
            "/api/v1/admin/reports/curations/by-artist",
            get(curation_reports::by_artist),
        )
        .route(
            "/api/v1/admin/reports/curations/decade-genre",
            get(curation_reports::decade_genre),
        )
        .route(
            "/api/v1/admin/reports/curations/overlap",
            get(curation_reports::overlap),
        )
        .route(
            "/api/v1/admin/reports/curations/sources",
            get(curation_reports::sources),
        )
        .route(
            "/api/v1/admin/reports/curations/progress",
            get(curation_reports::progress),
        )
        .route(
            "/api/v1/admin/reports/curations/acquisition-plan",
            post(curation_reports::acquisition_plan),
        )
        .route(
            "/api/v1/admin/reports/curations/views",
            get(curation_reports::list_views).post(curation_reports::create_view),
        )
        .route(
            "/api/v1/admin/reports/curations/views/{view_id}",
            delete(curation_reports::delete_view),
        )
        .route(
            "/api/v1/admin/curations/reconcile",
            post(curation_reports::reconcile),
        )
        .route(
            "/api/v1/admin/curations/recalculate",
            post(curation_reports::recalculate),
        )
        .route("/api/v1/admin/metrics", get(metrics))
        .route(
            "/api/v1/admin/configuration",
            get(configuration::configuration),
        )
        .route(
            "/api/v1/admin/configuration/purge-extensions",
            put(configuration::update_purge_extensions),
        )
        .route("/api/v1/admin/doctor", get(doctor::doctor))
        .route("/api/v1/admin/logs", get(logs::list))
        .route("/api/v1/admin/now-playing", get(now_playing::admin_list))
        .route("/api/v1/admin/accounts", get(admin_accounts::list))
        .route(
            "/api/v1/admin/accounts/{account_id}",
            get(admin_accounts::detail).put(admin_accounts::update_profile),
        )
        .route(
            "/api/v1/admin/accounts/{account_id}/profile",
            get(profile::admin),
        )
        .route(
            "/api/v1/admin/accounts/{account_id}/avatar",
            get(admin_accounts::avatar)
                .post(admin_accounts::upload_avatar)
                .delete(admin_accounts::delete_avatar)
                .layer(axum::extract::DefaultBodyLimit::max(max_artwork_bytes)),
        )
        .route(
            "/api/v1/admin/accounts/{account_id}/status",
            put(admin_accounts::set_status),
        )
        .route(
            "/api/v1/admin/accounts/{account_id}/capabilities/{capability}",
            put(admin_accounts::grant_capability).delete(admin_accounts::revoke_capability),
        )
        .route(
            "/api/v1/admin/accounts/{account_id}/sessions",
            axum::routing::delete(admin_accounts::revoke_sessions),
        )
        .route(
            "/api/v1/admin/accounts/invitations",
            get(provisioning::list_invitations).post(provisioning::create_invitation),
        )
        .route(
            "/api/v1/admin/accounts/invitations/{invitation_id}",
            axum::routing::delete(provisioning::cancel_invitation),
        )
        .route(
            "/api/v1/admin/accounts/{account_id}/invitations",
            post(provisioning::reissue_invitation),
        )
        .route("/api/v1/admin/editing/vocabulary", get(editing::vocabulary))
        .route("/api/v1/admin/job-controls", get(operations::list_controls))
        .route(
            "/api/v1/admin/job-controls/{kind}",
            put(operations::update_control),
        )
        .route(
            "/api/v1/admin/job-schedules",
            get(operations::list_schedules).post(operations::create_schedule),
        )
        .route(
            "/api/v1/admin/job-schedules/run-due",
            post(operations::run_due),
        )
        .route(
            "/api/v1/admin/job-schedules/{schedule_id}",
            put(operations::update_schedule).delete(operations::delete_schedule),
        )
        .route(
            "/api/v1/admin/jobs/ingest",
            post(operations::enqueue_ingest),
        )
        .route(
            "/api/v1/admin/jobs/normalize",
            post(operations::enqueue_normalize),
        )
        .route("/api/v1/admin/musicbrainz/status", get(musicbrainz::status))
        .route(
            "/api/v1/admin/musicbrainz/sync",
            post(musicbrainz::trigger_sync),
        )
        .route(
            "/api/v1/admin/musicbrainz/artists",
            get(musicbrainz::search_artists),
        )
        .route(
            "/api/v1/admin/musicbrainz/artists/{artist_mbid}/releases",
            get(musicbrainz::list_artist_releases),
        )
        .route(
            "/api/v1/admin/notifications",
            get(operations::list_notifications),
        )
        .route(
            "/api/v1/admin/notifications/test",
            post(operations::test_notification),
        )
        .route("/api/v1/admin/jobs", get(operations::list_jobs))
        .route("/api/v1/admin/jobs/{job_id}", get(operations::job_snapshot))
        .route(
            "/api/v1/admin/jobs/{job_id}/cancel",
            post(operations::cancel_job),
        )
        .route(
            "/api/v1/admin/jobs/{job_id}/retry",
            post(operations::retry_job),
        )
        .route(
            "/api/v1/admin/jobs/{job_id}/progress",
            put(operations::update_progress),
        )
        .route(
            "/api/v1/admin/jobs/{job_id}/events",
            get(operations::job_events),
        )
        .route("/api/v1/admin/reviews", get(admin_catalog::list_reviews))
        .route(
            "/api/v1/admin/reviews/{review_id}",
            get(admin_catalog::review_detail),
        )
        .route(
            "/api/v1/admin/reviews/bulk-delete",
            post(admin_catalog::bulk_delete_reviews),
        )
        .route(
            "/api/v1/admin/reviews/{review_id}/resolve",
            post(admin_catalog::resolve_review),
        )
        .route(
            "/api/v1/admin/tracks/{track_id}",
            put(editing::update_track).delete(deletion::delete_track),
        )
        .route(
            "/api/v1/admin/tracks/{track_id}/credits",
            put(editing::replace_track_credits),
        )
        .route(
            "/api/v1/admin/tracks/{track_id}/tags",
            get(editing::track_tags),
        )
        .route(
            "/api/v1/admin/tracks/{track_id}/tags/write",
            post(editing::write_track_tags),
        )
        .route(
            "/api/v1/admin/tracks/{track_id}/locks",
            get(admin_catalog::track_locks),
        )
        .route(
            "/api/v1/admin/tracks/{track_id}/locks/{field}",
            put(admin_catalog::set_track_lock).delete(admin_catalog::release_track_lock),
        )
        .route(
            "/api/v1/admin/tracks/{track_id}/asset-lock",
            put(admin_catalog::lock_track_asset).delete(admin_catalog::release_track_asset),
        )
        .route(
            "/api/v1/admin/tracks/{track_id}/preferred",
            post(admin_catalog::set_preferred_asset),
        )
        .route(
            "/api/v1/admin/releases/{release_id}",
            put(editing::update_release).delete(deletion::delete_release),
        )
        .route(
            "/api/v1/admin/releases/{release_id}/musicbrainz",
            post(musicbrainz::link_release),
        )
        .route(
            "/api/v1/admin/releases/{release_id}/aliases",
            get(admin_catalog::list_release_aliases).post(admin_catalog::create_release_alias),
        )
        .route(
            "/api/v1/admin/releases/{release_id}/aliases/{alias_id}",
            patch(admin_catalog::update_release_alias).delete(admin_catalog::delete_release_alias),
        )
        .route(
            "/api/v1/admin/releases/{release_id}/locks",
            get(admin_catalog::release_locks),
        )
        .route(
            "/api/v1/admin/releases/{release_id}/locks/{field}",
            put(admin_catalog::set_release_lock).delete(admin_catalog::release_release_lock),
        )
        .route(
            "/api/v1/admin/artists/{artist_id}",
            put(editing::update_artist).delete(deletion::delete_artist),
        )
        .route(
            "/api/v1/admin/artists/{artist_id}/locks",
            get(admin_catalog::artist_locks),
        )
        .route(
            "/api/v1/admin/artists/{artist_id}/locks/{field}",
            put(admin_catalog::set_artist_lock).delete(admin_catalog::release_artist_lock),
        )
        .route(
            "/api/v1/admin/artists/{artist_id}/aliases",
            post(admin_catalog::create_alias),
        )
        .route(
            "/api/v1/admin/artists/{artist_id}/merge/preview",
            post(artist_merge::preview),
        )
        .route(
            "/api/v1/admin/artists/{artist_id}/merge",
            post(artist_merge::merge),
        )
        .route("/api/v1/admin/artist-merges", get(artist_merge::list))
        .route(
            "/api/v1/admin/artist-merges/{merge_id}",
            get(artist_merge::report),
        )
        .route(
            "/api/v1/admin/releases/{release_id}/merge/preview",
            post(release_merge::preview),
        )
        .route(
            "/api/v1/admin/releases/{release_id}/merge",
            post(release_merge::merge),
        )
        .route(
            "/api/v1/admin/releases/{release_id}/feature-repair",
            post(catalog_repair::repair_release_features),
        )
        .route(
            "/api/v1/admin/release-merges",
            get(release_merge::list_reports),
        )
        .route(
            "/api/v1/admin/release-merges/{merge_id}",
            get(release_merge::report),
        )
        .route(
            "/api/v1/admin/artists/{artist_id}/relationships",
            get(artist_relationships::admin_list).post(artist_relationships::admin_create),
        )
        .route(
            "/api/v1/admin/artist-relationships/{relationship_id}",
            patch(artist_relationships::admin_update).delete(artist_relationships::admin_delete),
        )
        .route(
            "/api/v1/admin/match-decisions",
            post(admin_catalog::record_decision),
        )
        .route(
            "/api/v1/admin/tracks/{track_id}/merge",
            post(admin_catalog::merge_track),
        )
        .route("/api/v1/admin/merges", get(merges::list))
        .route("/api/v1/admin/merges/{merge_id}", get(merges::detail))
        .route(
            "/api/v1/admin/merges/{merge_id}/split",
            post(admin_catalog::split_merge),
        )
        .route(
            "/api/v1/admin/releases/{release_id}/classification",
            put(admin_catalog::set_classification),
        )
        .route("/api/v1/admin/storage/volumes", get(storage::list_volumes))
        .route("/api/v1/admin/storage/assets", get(storage::list_assets))
        .route(
            "/api/v1/admin/storage/assets/{asset_id}",
            get(storage::asset_detail),
        )
        .route(
            "/api/v1/admin/ingest/sidecar-inspector",
            get(sidecar_inspector::get_manifest),
        )
        .route(
            "/api/v1/admin/ingest/sidecar-inspector/parse",
            post(sidecar_inspector::inspect_sidecar).layer(axum::extract::DefaultBodyLimit::max(
                sidecar_inspector::body_limit(),
            )),
        )
        .route(
            "/api/v1/admin/storage/inbound",
            get(storage::browse_inbound),
        )
        .route(
            "/api/v1/admin/storage/inbound/reviews",
            get(storage::browse_inbound_reviews),
        )
        .route(
            "/api/v1/admin/storage/inbound/actions",
            post(storage::inbound_action),
        )
        .route(
            "/api/v1/admin/storage/volumes/{volume_id}",
            get(storage::volume_detail).put(storage::update_volume),
        )
        .route(
            "/api/v1/admin/storage/assets/{asset_id}/move",
            post(storage::move_asset),
        )
        .route(
            "/api/v1/admin/storage/assets/{asset_id}/move-jobs",
            post(storage::enqueue_move),
        )
        .route(
            "/api/v1/admin/storage/assets/{asset_id}/quarantine",
            post(storage::quarantine_asset),
        )
        .route(
            "/api/v1/admin/storage/assets/{asset_id}/release-quarantine",
            post(storage::release_quarantine),
        )
        .route(
            "/api/v1/admin/tracks/{track_id}/genres",
            put(listener::admin_set_genres),
        )
        .route(
            "/api/v1/admin/tracks/{track_id}/quality",
            get(quality::track_quality),
        )
        .route("/api/v1/admin/quality/reassess", post(quality::reassess))
        .route(
            "/api/v1/admin/quality/calibration",
            get(quality::calibration),
        )
        .route(
            "/api/v1/admin/legacy/track-fields",
            get(quality::legacy_track_fields),
        )
        .route(
            "/api/v1/admin/legacy/preview",
            post(quality::legacy_preview)
                .layer(axum::extract::DefaultBodyLimit::max(8 * 1024 * 1024)),
        )
        .route(
            "/api/v1/admin/legacy/reconcile",
            post(quality::legacy_reconcile)
                .layer(axum::extract::DefaultBodyLimit::max(8 * 1024 * 1024)),
        )
        .route("/api/v1/admin/providers/circuits", get(providers::list))
        .route(
            "/api/v1/admin/providers/circuits/{host}",
            axum::routing::delete(providers::reset),
        )
        .route(
            "/api/v1/admin/reports/curation-missing",
            get(curations::missing_report),
        )
        .route(
            "/api/v1/admin/reports/acclaim",
            get(curation_reports::acclaim),
        )
        .route(
            "/api/v1/admin/reports/acclaim/{reference_id}",
            get(curation_reports::explain),
        )
        .route(
            "/api/v1/admin/releases/{release_id}/curations",
            get(curation_reports::release_cards),
        )
        .route(
            "/api/v1/admin/artists/{artist_id}/curations",
            get(curation_reports::artist_cards),
        )
        .route(
            "/api/v1/admin/curation-references/{reference_id}/curations",
            get(curation_reports::reference_cards),
        )
        .route("/api/v1/admin/reports/catalog", get(reports::catalog))
        .route("/api/v1/admin/reports/highlights", get(reports::highlights))
        .route(
            "/api/v1/admin/reports/completeness",
            get(reports::completeness),
        )
        .route(
            "/api/v1/admin/reports/releases/missing-artwork",
            get(reports::missing_release_artwork),
        )
        .route(
            "/api/v1/admin/reports/artists/missing-artwork",
            get(reports::missing_artist_artwork),
        )
        .route("/api/v1/admin/reports/storage", get(reports::storage))
        .route("/api/v1/admin/reports/providers", get(reports::providers))
        .route("/api/v1/admin/reports/jobs", get(reports::jobs))
        .route("/api/v1/admin/reports/quality", get(reports::quality))
        .route(
            "/api/v1/admin/reports/snapshots",
            get(reports::list_snapshots).post(reports::capture_snapshot),
        )
        .route(
            "/api/v1/admin/reports/snapshots/{snapshot_id}",
            get(reports::get_snapshot),
        )
        .route("/api/v1/admin/reports/ingestion", get(reports::ingestion))
        .route(
            "/api/v1/auth/automation-tokens",
            get(auth_tokens::list).post(auth_tokens::issue),
        )
        .route(
            "/api/v1/auth/automation-tokens/self",
            axum::routing::delete(auth_tokens::self_revoke),
        )
        .route(
            "/api/v1/auth/automation-tokens/{token_id}",
            axum::routing::delete(auth_tokens::revoke),
        )
        .route("/api/v1/auth/device/code", post(device::code))
        .route("/api/v1/auth/device/approval", get(device::approval))
        .route("/api/v1/auth/device/approve", post(device::approve))
        .route("/api/v1/auth/device/deny", post(device::deny))
        .route("/api/v1/auth/device/token", post(device::token))
        .route("/api/v1/auth/magic-links", post(magic_links::request))
        .route(
            "/api/v1/auth/magic-links/confirm",
            post(magic_links::confirm),
        )
        .route(
            "/api/v1/auth/contacts",
            get(contacts::list).post(contacts::enroll),
        )
        .route("/api/v1/auth/contacts/verify", post(contacts::verify))
        .route(
            "/api/v1/auth/contacts/{contact_id}",
            axum::routing::delete(contacts::retire),
        )
        .route(
            "/api/v1/admin/auth/mail-diagnostics",
            get(mail_diagnostics::get),
        )
        .route("/api/v1/auth/capabilities", get(bootstrap::capabilities))
        .route("/api/v1/auth/principal", get(principal))
        .route("/api/v1/auth/bootstrap", post(bootstrap::complete))
        .route(
            "/api/v1/auth/invitations/accept",
            post(provisioning::accept_invitation),
        )
        .route("/api/v1/auth/refresh", post(refresh::refresh))
        .route("/api/v1/auth/logout", post(logout::logout))
        .route(
            "/api/v1/auth/sessions",
            get(sessions::list).delete(sessions::revoke_others),
        )
        .route(
            "/api/v1/auth/sessions/{session_id}",
            axum::routing::delete(sessions::revoke),
        )
        .route(
            "/api/v1/admin/artwork-searches",
            get(artwork_search::list).post(artwork_search::submit),
        )
        .route(
            "/api/v1/admin/artwork-alternatives",
            post(artwork_alternatives::search),
        )
        .route(
            "/api/v1/admin/artwork-alternatives/{request_id}",
            get(artwork_alternatives::status),
        )
        .route(
            "/api/v1/admin/artwork-alternatives/{candidate_id}/preview",
            get(artwork_alternatives::preview),
        )
        .route(
            "/api/v1/admin/artwork-alternatives/{candidate_id}/select",
            post(artwork_alternatives::select),
        )
        .route(
            "/api/v1/admin/artwork-searches/preview",
            post(artwork_search::preview),
        )
        .route(
            "/api/v1/admin/artwork-searches/nightly-preview",
            get(artwork_search::nightly_preview),
        )
        .route(
            "/api/v1/admin/artwork-searches/nightly-run",
            post(artwork_search::nightly_run),
        )
        .route(
            "/api/v1/admin/artwork-searches/{search_id}",
            get(artwork_search::detail),
        )
        .route(
            "/api/v1/admin/artwork-searches/{search_id}/cancel",
            post(artwork_search::cancel),
        )
        .route(
            "/api/v1/admin/artwork-providers",
            get(artwork_search::providers),
        )
        .route(
            "/api/v1/admin/artists/{artist_id}/artwork-summary",
            get(artwork_search::artist_summary),
        )
        .route(
            "/api/v1/admin/artworks/{owner_kind}/{owner_id}/lock",
            post(artwork_search::lock).delete(artwork_search::unlock),
        )
        .route(
            "/api/v1/admin/artworks/{owner_kind}/{owner_id}/identity",
            get(artwork_search::identity),
        )
        .route(
            "/api/v1/admin/artworks/{owner_kind}/{owner_id}/restore",
            post(artwork_search::restore),
        )
        .route(
            "/api/v1/admin/artworks/{owner_kind}/{owner_id}/exclusions",
            get(artwork_search::list_exclusions),
        )
        .route(
            "/api/v1/admin/artworks/{owner_kind}/{owner_id}/exclusions/{exclusion_id}",
            axum::routing::delete(artwork_search::revoke_exclusion),
        )
        .route("/api/v1/admin/artworks", get(owner_artworks::list))
        .route(
            "/api/v1/admin/artworks/{artwork_id}",
            get(owner_artworks::detail),
        )
        .route("/api/v1/admin/artworks/prune", post(artworks::prune))
        .route(
            "/api/v1/admin/artworks/prune-cache",
            post(artworks::prune_cache),
        )
        .route("/api/v1/admin/corrections/export", get(corrections::export))
        .route(
            "/api/v1/admin/corrections/import",
            post(corrections::import),
        )
        .route(
            "/api/v1/admin/artworks/{owner_kind}/{owner_id}",
            post(artworks::upload).layer(axum::extract::DefaultBodyLimit::max(max_artwork_bytes)),
        )
        .route(
            "/api/v1/admin/artworks/{owner_kind}/{owner_id}/fetch",
            post(artworks::fetch),
        )
        .route(
            "/api/v1/artworks/{artwork_id}/{revision}/{size}",
            get(artworks::variant),
        )
        .route(
            "/api/v1/artworks/{owner_kind}/{owner_id}",
            get(artworks::owner_variant),
        )
        .route("/api/v1/auth/identities", get(identities::list))
        .route(
            "/api/v1/auth/identities/{identity_id}",
            axum::routing::delete(identities::unlink),
        )
        .route("/api/v1/auth/passkeys", get(passkeys::list))
        .route(
            "/api/v1/auth/passkeys/register/start",
            post(passkeys::register_start),
        )
        .route(
            "/api/v1/auth/passkeys/authenticate/start",
            post(passkeys::authenticate_start),
        )
        .route(
            "/api/v1/auth/passkeys/register/finish",
            post(passkeys::register_finish),
        )
        .route(
            "/api/v1/auth/passkeys/authenticate/finish",
            post(passkeys::authenticate_finish),
        )
        .route(
            "/api/v1/auth/passkeys/sign-in/start",
            get(passkeys::sign_in_start),
        )
        .route(
            "/api/v1/auth/passkeys/sign-in/finish",
            post(passkeys::sign_in_finish),
        )
        .route(
            "/api/v1/auth/passkeys/step-up/start",
            post(passkeys::step_up_start),
        )
        .route(
            "/api/v1/auth/passkeys/step-up/finish",
            post(passkeys::step_up_finish),
        )
        .route(
            "/api/v1/auth/passkeys/{passkey_id}",
            put(passkeys::update).delete(passkeys::revoke),
        )
        .route("/api/v1/auth/google/start", get(google::start))
        .route(
            "/api/v1/auth/google/sign-in/start",
            get(google::start_sign_in),
        )
        .route(
            "/api/v1/auth/google/sign-in/callback",
            get(google::callback_sign_in),
        )
        .route(
            "/api/v1/auth/google/sign-in/nonce",
            post(google::sign_in_nonce),
        )
        .route(
            "/api/v1/auth/google/sign-in/token",
            post(google::sign_in_token),
        )
        .route("/api/v1/auth/google/callback", get(google::callback))
        .route("/api/v1/auth/google/nonce", post(google::nonce))
        .route("/api/v1/auth/google/link", post(google::link))
        .route("/api/v1/auth/recovery", post(recovery::request))
        .route("/api/v1/auth/recovery/confirm", post(recovery::confirm))
}

/// Attach a correlation id and echo it on the response.
pub async fn request_id(mut request: Request, next: Next) -> Response {
    let supplied = request
        .headers()
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .filter(|value| {
            !value.is_empty()
                && value.len() <= 128
                && value.bytes().all(|byte| byte.is_ascii_graphic())
        })
        .map(ToOwned::to_owned);
    let id = supplied.unwrap_or_else(|| PublicId::<kind::Operation>::generate().to_hyphenated());
    request.extensions_mut().insert(RequestId(id.clone()));
    let mut response = next.run(request).await;
    if let Ok(value) = HeaderValue::from_str(&id) {
        response.headers_mut().insert("x-request-id", value);
    }
    response
}

/// Resolve the client source, trusting forwarding headers only from a configured
/// proxy peer.
///
/// A caller-supplied `X-Forwarded-For` is ignored unless the immediate TCP peer
/// is inside the configured trusted-proxy networks. When trusted, the rightmost
/// hop that is not itself a trusted proxy is the closest observable client;
/// malformed values fall back to the peer address (fail closed) rather than
/// granting an attacker-chosen bucket.
fn client_source(request: &Request, trusted: Option<&[crate::config::TrustedProxy]>) -> String {
    let Some(peer) = request
        .extensions()
        .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
        .map(|peer| peer.0)
    else {
        return "direct".to_owned();
    };
    let trusted = trusted.unwrap_or(&[]);
    if !trusted.iter().any(|network| network.contains(peer.ip())) {
        return normalize_source(peer);
    }
    let hops = request
        .headers()
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .map_or_else(Vec::new, |value| {
            value
                .split(',')
                .filter_map(|hop| hop.trim().parse::<std::net::IpAddr>().ok())
                .collect::<Vec<_>>()
        });
    let candidate = hops
        .iter()
        .rev()
        .copied()
        .find(|address| !trusted.iter().any(|network| network.contains(*address)));
    candidate.map_or_else(
        || normalize_source(peer),
        |address| normalize_source(std::net::SocketAddr::new(address, 0)),
    )
}

/// Require a valid, active bearer session for every native API route.
#[allow(clippy::too_many_lines)] // transport auth has explicit public/middleware branches
pub async fn require_auth(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    let source = client_source(&request, state.api().map(|api| api.trusted_proxies()));
    request.extensions_mut().insert(ClientSource(source));
    // The compatibility adapters perform their own protocol authentication.
    let path = request.uri().path();
    if path.starts_with("/rest/")
        || path.starts_with("/System/")
        || path.starts_with("/Users/")
        || path == "/Items"
        || path.starts_with("/Items/")
        || path.starts_with("/Audio/")
        || path.starts_with("/Sessions/")
        || path == "/Playlists"
        || path.starts_with("/Playlists/")
    {
        return next.run(request).await;
    }
    if request.method() == axum::http::Method::GET
        && (request.uri().path() == "/api/v1/openapi.json"
            || request.uri().path().starts_with("/api/v1/public/")
            || matches!(
                request.uri().path(),
                "/api/v1/auth/google/callback"
                    | "/api/v1/auth/google/sign-in/start"
                    | "/api/v1/auth/google/sign-in/callback"
                    | "/api/v1/auth/passkeys/sign-in/start"
                    | "/api/v1/auth/capabilities"
            ))
    {
        return next.run(request).await;
    }
    if request.method() == axum::http::Method::POST
        && matches!(
            request.uri().path(),
            "/api/v1/auth/magic-links"
                | "/api/v1/auth/magic-links/confirm"
                | "/api/v1/auth/contacts/verify"
                | "/api/v1/auth/recovery"
                | "/api/v1/auth/recovery/confirm"
                | "/api/v1/auth/passkeys/sign-in/finish"
                | "/api/v1/auth/device/code"
                | "/api/v1/auth/device/token"
                | "/api/v1/auth/bootstrap"
                | "/api/v1/auth/google/sign-in/nonce"
                | "/api/v1/auth/google/sign-in/token"
                | "/api/v1/auth/refresh"
                | "/api/v1/auth/invitations/accept"
        )
    {
        return next.run(request).await;
    }
    let Some(api) = state.api() else {
        return ApiError::unavailable("native API is not configured").into_response();
    };
    let bearer = bearer_token(request.headers());
    let cookie_session = cookies::cookie(request.headers(), cookies::SESSION_COOKIE);
    if bearer.is_none() && cookie_session.is_some() {
        let safe_method = matches!(request.method().as_str(), "GET" | "HEAD" | "OPTIONS");
        if !safe_method
            && (!cookies::csrf_matches(request.headers())
                || !cookies::same_origin(request.headers(), api.public_base_url()))
        {
            return ApiError::forbidden(
                "cookie-authenticated mutations require a matching CSRF token and same origin",
            )
            .into_response();
        }
    }
    // Artwork delivery is public for catalog artwork but may carry credentials
    // to authorize owner-private playlist artwork. Without credentials the
    // handler decides; with credentials authentication is strict.
    if bearer.is_none()
        && cookie_session.is_none()
        && request.method() == axum::http::Method::GET
        && request.uri().path().starts_with("/api/v1/artworks/")
    {
        return next.run(request).await;
    }
    let Some(token) = bearer.or(cookie_session.as_deref()) else {
        return ApiError::unauthenticated("a bearer token or session cookie is required")
            .into_response();
    };
    let now = Timestamp::from_millis(system_now_ms());
    let (
        account,
        account_key,
        automation_scopes,
        automation_token,
        session_authenticated_at,
        session_id,
        family_id,
    ) = match durable::authenticate(api.pool(), token, now).await {
        Ok(session) => {
            let account_key = match crate::store::query::account_key(
                api.pool(),
                session.account.public_id().as_uuid(),
            )
            .await
            {
                Ok(Some(account_key)) => account_key,
                Ok(None) => {
                    return ApiError::unauthenticated("the session account is not provisioned")
                        .into_response();
                }
                Err(error) => return ApiError::from_store(error).into_response(),
            };
            (
                session.account,
                account_key,
                None,
                None,
                Some(session.authenticated_at),
                Some(session.id),
                Some(session.family),
            )
        }
        Err(durable::DurableAuthError::Auth(crate::auth::AuthError::UnknownToken)) => {
            match automation::authenticate(api.pool(), token, now).await {
                Ok(auth) => (
                    auth.account,
                    auth.account_key,
                    Some(auth.scopes),
                    Some(auth.public_id),
                    None,
                    None,
                    None,
                ),
                Err(automation::AutomationError::Unauthorized) => {
                    return ApiError::unauthenticated("unknown bearer credential").into_response();
                }
                Err(automation::AutomationError::Store(error)) => {
                    tracing::error!(reason = error.reason_code(), "automation store failure");
                    return ApiError::unavailable("authentication is temporarily unavailable")
                        .into_response();
                }
                Err(error) => {
                    return ApiError::unauthenticated(error.to_string()).into_response();
                }
            }
        }
        Err(error) => return auth_failure(&error),
    };
    if requires_recent_auth(request.method().as_str(), path) {
        const RECENT_MS: u64 = 5 * 60 * 1_000;
        let now_ms = system_now_ms();
        let recent = session_authenticated_at.is_some_and(|authenticated_at| {
            now_ms.saturating_sub(authenticated_at.as_millis()) <= RECENT_MS
        });
        if !recent {
            return ApiError::reauthentication_required().into_response();
        }
    }
    let curation_route = curation_handler_policy(request.uri().path());
    if let Some(scopes) = &automation_scopes {
        if matches!(
            request.uri().path(),
            "/api/v1/auth/automation-tokens/self" | "/api/v1/auth/principal"
        ) {
            request.extensions_mut().insert(Authenticated {
                account,
                account_key,
                automation_scopes,
                automation_token,
                session_authenticated_at,
                session_id,
                family_id,
            });
            return next.run(request).await;
        }
        if curation_route {
            let required_scopes =
                curation_required_scopes(request.method().as_str(), request.uri().path());
            if !scopes
                .iter()
                .any(|scope| required_scopes.contains(&scope.as_str()))
            {
                return ApiError::forbidden(format!(
                    "automation scope {} is required",
                    required_scopes.join(" or ")
                ))
                .into_response();
            }
        } else {
            let Some(required) =
                automation_scope_for(request.method().as_str(), request.uri().path())
            else {
                return ApiError::forbidden(
                    "this credential type is not permitted for the requested route",
                )
                .into_response();
            };
            if !scopes.iter().any(|scope| scope == required) {
                return ApiError::forbidden(format!("scope {required} is required"))
                    .into_response();
            }
        }
    }
    // Scope classification is checked before the account capability so an
    // automation credential missing both is reported as a scope denial; an
    // interactive session or a token with the scope but no grant is reported as a
    // capability denial.
    if curation_route {
        let capabilities =
            curation_required_capabilities(request.method().as_str(), request.uri().path());
        let mut allowed = false;
        for capability in capabilities {
            match crate::store::operations::has_capability(api.pool(), account_key, capability)
                .await
            {
                Ok(true) => {
                    allowed = true;
                    break;
                }
                Ok(false) => {}
                Err(error) => return ApiError::from_store(error).into_response(),
            }
        }
        if !allowed {
            return ApiError::forbidden(format!(
                "{} capability is required",
                capabilities.join(" or ")
            ))
            .into_response();
        }
    } else if let Some(capability) = admin_capability_for(path) {
        match crate::store::operations::has_capability(api.pool(), account_key, capability).await {
            Ok(true) => {}
            Ok(false) => {
                return ApiError::forbidden(format!("{capability} capability is required"))
                    .into_response();
            }
            Err(error) => return ApiError::from_store(error).into_response(),
        }
    }
    request.extensions_mut().insert(Authenticated {
        account,
        account_key,
        automation_scopes,
        automation_token,
        session_authenticated_at,
        session_id,
        family_id,
    });
    next.run(request).await
}

fn auth_failure(error: &durable::DurableAuthError) -> Response {
    match error {
        durable::DurableAuthError::Store(store) => {
            tracing::error!(reason = store.reason_code(), "authentication store failure");
            ApiError::unavailable("authentication is temporarily unavailable").into_response()
        }
        durable::DurableAuthError::Auth(auth) => {
            let message = match auth {
                crate::auth::AuthError::Malformed(_) | crate::auth::AuthError::UnknownToken => {
                    "unknown or malformed bearer token"
                }
                crate::auth::AuthError::Revoked | crate::auth::AuthError::ReplayDetected => {
                    "the session is no longer valid"
                }
                crate::auth::AuthError::RotationExpired | crate::auth::AuthError::Expired => {
                    "the session has expired"
                }
            };
            ApiError::unauthenticated(message).into_response()
        }
    }
}

/// Curation routes enforce the capability/scope matrix inside their handlers:
/// reads accept `admin_reports` or `admin_catalog`, writes require
/// `admin_catalog`, and automation scopes may be one of the documented
/// alternatives. The generic middleware classification remains the inventory
/// value but does not pre-empt that handler policy.
#[must_use]
pub fn curation_handler_policy(path: &str) -> bool {
    path.starts_with("/api/v1/admin/curations")
        || path.starts_with("/api/v1/admin/curation-")
        || path.starts_with("/api/v1/admin/reports/curation")
        || path.starts_with("/api/v1/admin/reports/acclaim")
        || (path.starts_with("/api/v1/admin/releases/") && path.ends_with("/curations"))
        || (path.starts_with("/api/v1/admin/artists/") && path.ends_with("/curations"))
}

/// Automation scopes accepted for a Curation route. Report reads require
/// `reporting.read`; other reads accept either catalog or reporting read;
/// preview simulations are reads; mutations require catalog write.
#[must_use]
pub fn curation_required_scopes(method: &str, path: &str) -> &'static [&'static str] {
    if path.starts_with("/api/v1/admin/reports/curations/views") && method != "GET" {
        &["catalog.admin.write"]
    } else if method == "POST"
        && (path.ends_with("/curations/reconcile") || path.ends_with("/curations/recalculate"))
    {
        &["catalog.admin.write", "operations.write"]
    } else if path.starts_with("/api/v1/admin/reports/") {
        &["reporting.read"]
    } else if method == "GET" || (method == "POST" && path.ends_with("/preview")) {
        &["catalog.admin.read", "reporting.read"]
    } else {
        &["catalog.admin.write"]
    }
}

/// Interactive capabilities accepted for a Curation route. Reads accept
/// either administrative reports or catalog access; writes require catalog
/// administration.
#[must_use]
pub fn curation_required_capabilities(method: &str, path: &str) -> &'static [&'static str] {
    if path.starts_with("/api/v1/admin/reports/curations/views") && method != "GET" {
        &["admin_catalog"]
    } else if method == "POST"
        && (path.ends_with("/curations/reconcile") || path.ends_with("/curations/recalculate"))
    {
        &["admin_catalog", "admin_jobs"]
    } else if path.starts_with("/api/v1/admin/reports/")
        || method == "GET"
        || (method == "POST" && path.ends_with("/preview"))
    {
        &["admin_reports", "admin_catalog"]
    } else {
        &["admin_catalog"]
    }
}

/// The automation scope an operation requires, or `None` (deny by default).
///
/// This is the single runtime route policy: every administrative operation in
/// the published contract must have an entry, and the contract test proves the
/// inventory and this table cannot drift apart.
#[allow(clippy::too_many_lines)] // one explicit deny-by-default route classification
#[must_use]
pub fn automation_scope_for(method: &str, path: &str) -> Option<&'static str> {
    if path.starts_with("/api/v1/auth/") {
        return None;
    }
    if curation_handler_policy(path) {
        if path.starts_with("/api/v1/admin/reports/curations/views") && method != "GET" {
            return Some("catalog.admin.write");
        }
        if path.starts_with("/api/v1/admin/reports/") {
            return Some("reporting.read");
        }
        return Some(
            if method == "GET" || (method == "POST" && path.ends_with("/preview")) {
                "catalog.admin.read"
            } else {
                "catalog.admin.write"
            },
        );
    }
    if path.starts_with("/api/v1/artworks/") {
        // Artwork delivery is public; a device credential may still read it with
        // its catalog scope. Private playlist artwork stays owner-authorized in
        // the handler from the same credential.
        return (method == "GET").then_some("catalog.read");
    }
    if path == "/api/v1/admin/now-playing" {
        return (method == "GET").then_some("reporting.read");
    }
    if path.starts_with("/api/v1/admin/reports/") {
        // Snapshot creation and other report mutations are interactive-only:
        // operations administration must not imply report-store authority.
        return (method == "GET").then_some("reporting.read");
    }
    if path == "/api/v1/admin/configuration/purge-extensions" {
        return (method == "PUT").then_some("operations.write");
    }
    if path == "/api/v1/admin/configuration"
        || path == "/api/v1/admin/doctor"
        || path == "/api/v1/admin/logs"
    {
        return (method == "GET").then_some("operations.read");
    }
    if path == "/api/v1/admin/musicbrainz/status" {
        return (method == "GET").then_some("operations.read");
    }
    if path == "/api/v1/admin/musicbrainz/sync" {
        return (method == "POST").then_some("operations.write");
    }
    if path == "/api/v1/admin/musicbrainz/artists"
        || path.starts_with("/api/v1/admin/musicbrainz/artists/")
    {
        return (method == "GET").then_some("catalog.admin.read");
    }
    if path == "/api/v1/admin/providers/circuits"
        || path.starts_with("/api/v1/admin/providers/circuits/")
    {
        return match method {
            "GET" => Some("providers.read"),
            "DELETE" => Some("providers.write"),
            _ => None,
        };
    }
    if path == "/api/v1/admin/jobs"
        || path.starts_with("/api/v1/admin/notifications")
        || path.starts_with("/api/v1/admin/job-controls")
        || path.starts_with("/api/v1/admin/job-schedules")
        || path.starts_with("/api/v1/admin/jobs/")
    {
        return match method {
            "GET" => Some("operations.read"),
            "POST" | "PUT" | "DELETE" => Some("operations.write"),
            _ => None,
        };
    }
    if path == "/api/v1/admin/auth/mail-diagnostics" {
        // Account/authentication diagnostics are interactive-only. No automation
        // scope delegates the admin_accounts capability.
        return None;
    }
    if path == "/api/v1/admin/metrics" {
        return (method == "GET").then_some("operations.read");
    }
    if path.starts_with("/api/v1/admin/accounts")
        || path.starts_with("/api/v1/admin/storage/")
        || path.starts_with("/api/v1/admin/ingest/sidecar-inspector")
    {
        // Account and storage administration are interactive-only. Job
        // administration (operations scopes) must not imply either capability.
        // The sidecar inspector is a storage-capability diagnostic and follows
        // the same interactive boundary.
        return None;
    }
    if path == "/api/v1/admin/reviews/bulk-delete" {
        // Queue-driven catalog deletion is interactive-only; no automation scope
        // delegates the destructive action.
        return None;
    }
    if path.starts_with("/api/v1/admin/artwork-searches")
        || path.starts_with("/api/v1/admin/artwork-alternatives")
        || path == "/api/v1/admin/artwork-providers"
    {
        return match method {
            "GET" => Some("catalog.admin.read"),
            "POST" | "PUT" | "PATCH" | "DELETE" => Some("catalog.admin.write"),
            _ => None,
        };
    }
    if path == "/api/v1/admin/artworks"
        || path.starts_with("/api/v1/admin/artworks/")
        || path.starts_with("/api/v1/admin/corrections/")
        || path.starts_with("/api/v1/admin/reviews")
        || path.starts_with("/api/v1/admin/tracks/")
        || path.starts_with("/api/v1/admin/releases/")
        || path.starts_with("/api/v1/admin/artists/")
        || path.starts_with("/api/v1/admin/artist-relationships/")
        || path.starts_with("/api/v1/admin/artist-merges")
        || path.starts_with("/api/v1/admin/release-merges")
        || path.starts_with("/api/v1/admin/match-decisions")
        || path == "/api/v1/admin/merges"
        || path.starts_with("/api/v1/admin/merges/")
        || path.starts_with("/api/v1/admin/editing")
        || path.starts_with("/api/v1/admin/legacy/")
        || path.starts_with("/api/v1/admin/quality/")
    {
        return match method {
            "GET" => Some("catalog.admin.read"),
            "POST" | "PUT" | "PATCH" | "DELETE" => Some("catalog.admin.write"),
            _ => None,
        };
    }
    if path == "/api/v1/admin/dynamic-playlists"
        || path.starts_with("/api/v1/admin/dynamic-playlists/")
    {
        // Draft preview and the admin definition read are semantic reads; import
        // preview prepares an import and therefore needs the write scope.
        let read = method == "GET"
            || (method == "POST" && path == "/api/v1/admin/dynamic-playlists/preview");
        return Some(if read {
            "catalog.admin.read"
        } else {
            "catalog.admin.write"
        });
    }
    if path == "/api/v1/playlists/preview"
        || (path.starts_with("/api/v1/playlists/") && path.ends_with("/evaluations"))
    {
        // Draft evaluation and saved evaluation construction are semantic reads.
        return (method == "POST").then_some("listener.read");
    }
    if path.starts_with("/api/v1/playlist-evaluations/") {
        return matches!(method, "GET" | "DELETE").then_some("listener.read");
    }
    if path == "/api/v1/playlists/definitions" {
        return match method {
            "GET" => Some("listener.read"),
            "POST" => Some("listener.write"),
            _ => None,
        };
    }
    if path == "/api/v1/playlists/definition-imports/preview" {
        return (method == "POST").then_some("listener.write");
    }
    if path.starts_with("/api/v1/playlists/definition-imports/") {
        return (method == "POST").then_some("listener.write");
    }
    if path == "/api/v1/listener/community-sharing" {
        return match method {
            "GET" => Some("listener.read"),
            "PUT" => Some("listener.write"),
            _ => None,
        };
    }
    if (path.starts_with("/api/v1/artists/") || path.starts_with("/api/v1/releases/"))
        && (path.ends_with("/favorite")
            || path.ends_with("/rating")
            || path.ends_with("/listener-state")
            || path.ends_with("/dislike")
            || path.ends_with("/pin"))
    {
        return match method {
            "GET" => Some("listener.read"),
            "PUT" | "DELETE" => Some(if path.ends_with("/favorite") {
                "catalog.favorite.write"
            } else {
                "listener.write"
            }),
            _ => None,
        };
    }
    if path == "/api/v1/favorites/artists"
        || path == "/api/v1/favorites/releases"
        || path.starts_with("/api/v1/ratings/")
    {
        return (method == "GET").then_some("listener.read");
    }
    if path == "/api/v1/profile/avatar" {
        // A device credential may read the authenticated account's own avatar;
        // the account is taken from the credential, never from a parameter.
        return (method == "GET").then_some("listener.read");
    }
    if path.starts_with("/api/v1/tracks/")
        && (path.ends_with("/listener-state")
            || path.ends_with("/rating")
            || path.ends_with("/dislike")
            || path.ends_with("/pin"))
    {
        return match method {
            "GET" => Some("listener.read"),
            "PUT" | "DELETE" => Some("listener.write"),
            _ => None,
        };
    }
    if path == "/api/v1/stats/listening"
        || path == "/api/v1/stats/catalog"
        || path == "/api/v1/playback/autoplay"
        || path == "/api/v1/tracks/random"
        || path == "/api/v1/genres"
    {
        return (method == "GET").then_some("listener.read");
    }
    if path == "/api/v1/playback/presence" {
        return matches!(method, "PUT" | "DELETE").then_some("listener.write");
    }
    if path == "/api/v1/mql/fields"
        || path == "/api/v1/mql/validate"
        || path == "/api/v1/mql/execute"
    {
        // MQL is a read-only query surface; validation and execution never
        // mutate listener state.
        return matches!(method, "GET" | "POST").then_some("listener.read");
    }
    // Listener-owned state (playlists, history, notifications, shares, import
    // and export) is reachable by device-grant credentials with the listener
    // scopes; the account boundary is still applied by each handler.
    if path == "/api/v1/playlists"
        || path.starts_with("/api/v1/playlists/")
        || path.starts_with("/api/v1/mql/")
        || path == "/api/v1/charts"
        || path.starts_with("/api/v1/charts/")
        || path == "/api/v1/history"
        || path.starts_with("/api/v1/history/")
        || path == "/api/v1/notifications"
        || path.starts_with("/api/v1/notifications/")
        || path == "/api/v1/shares"
        || path.starts_with("/api/v1/shares/")
        || path == "/api/v1/user-state/export"
        || path.starts_with("/api/v1/user-state/")
    {
        return match method {
            "GET" => Some("listener.read"),
            "POST" | "PUT" | "DELETE" => Some("listener.write"),
            _ => None,
        };
    }
    match method {
        "GET"
            if path == "/api/v1/capabilities"
                || path == "/api/v1/artists"
                || path.starts_with("/api/v1/artists/")
                || path == "/api/v1/releases"
                || path.starts_with("/api/v1/releases/")
                || path == "/api/v1/tracks"
                || path.starts_with("/api/v1/tracks/")
                || path == "/api/v1/favorites"
                || path == "/api/v1/search" =>
        {
            Some("catalog.read")
        }
        "PUT" | "DELETE" if path.starts_with("/api/v1/tracks/") && path.ends_with("/favorite") => {
            Some("catalog.favorite.write")
        }
        "POST" if path == "/api/v1/plays" => Some("playback.report"),
        _ => None,
    }
}

/// Account capability required to enter an administrative route family.
///
/// Enforcement happens in the authentication middleware, before request-body
/// extraction, so an unauthorized caller cannot distinguish a valid body from an
/// invalid one. Handlers keep their own checks as defense in depth.
#[must_use]
pub fn admin_capability_for(path: &str) -> Option<&'static str> {
    if path.starts_with("/api/v1/admin/accounts") {
        return Some("admin_accounts");
    }
    if path.starts_with("/api/v1/admin/storage/") {
        return Some("admin_storage");
    }
    if path.starts_with("/api/v1/admin/ingest/sidecar-inspector") {
        return Some("admin_storage");
    }
    if path.starts_with("/api/v1/admin/jobs")
        || path.starts_with("/api/v1/admin/job-controls")
        || path.starts_with("/api/v1/admin/job-schedules")
        || path.starts_with("/api/v1/admin/notifications")
        || path == "/api/v1/admin/metrics"
        || path == "/api/v1/admin/configuration"
        || path == "/api/v1/admin/configuration/purge-extensions"
        || path == "/api/v1/admin/doctor"
        || path == "/api/v1/admin/logs"
    {
        return Some("admin_jobs");
    }
    if path == "/api/v1/admin/now-playing" || path.starts_with("/api/v1/admin/reports/") {
        return Some("admin_reports");
    }
    if curation_handler_policy(path) {
        return Some("admin_catalog");
    }
    if path == "/api/v1/admin/musicbrainz/sync" {
        return Some("admin_jobs");
    }
    if path == "/api/v1/admin/musicbrainz/status"
        || path == "/api/v1/admin/musicbrainz/artists"
        || path.starts_with("/api/v1/admin/musicbrainz/artists/")
    {
        return Some("admin_catalog");
    }
    if path.starts_with("/api/v1/admin/providers/") {
        return Some("admin_providers");
    }
    if path == "/api/v1/admin/dynamic-playlists"
        || path.starts_with("/api/v1/admin/dynamic-playlists/")
    {
        return Some("admin_catalog");
    }
    if path.starts_with("/api/v1/admin/auth/") {
        return Some("admin_accounts");
    }
    if path.starts_with("/api/v1/admin/artwork-searches")
        || path.starts_with("/api/v1/admin/artwork-alternatives")
        || path == "/api/v1/admin/artwork-providers"
    {
        return Some("admin_catalog");
    }
    if path.starts_with("/api/v1/admin/artworks")
        || path.starts_with("/api/v1/admin/corrections/")
        || path.starts_with("/api/v1/admin/reviews")
        || path.starts_with("/api/v1/admin/tracks/")
        || path.starts_with("/api/v1/admin/releases/")
        || path.starts_with("/api/v1/admin/artists/")
        || path.starts_with("/api/v1/admin/artist-relationships/")
        || path.starts_with("/api/v1/admin/artist-merges")
        || path.starts_with("/api/v1/admin/release-merges")
        || path.starts_with("/api/v1/admin/match-decisions")
        || path == "/api/v1/admin/merges"
        || path.starts_with("/api/v1/admin/merges/")
        || path.starts_with("/api/v1/admin/editing")
        || path.starts_with("/api/v1/admin/legacy/")
        || path.starts_with("/api/v1/admin/quality/")
    {
        return Some("admin_catalog");
    }
    None
}

/// Destructive/sensitive operations that require a recent interactive proof.
///
/// Per ADR-0102, recent-authentication step-up applies to account and
/// storage-administration mutations (alongside handler-level checks on
/// self-service security endpoints); catalog curation, merge, review, lock,
/// alias and artwork mutations rely on the governing capability instead.
///
/// Automation credentials never satisfy this requirement. The middleware check
/// runs before body extraction, so it is independent of whether a supplied body
/// would validate.
#[must_use]
pub fn requires_recent_auth(method: &str, path: &str) -> bool {
    if method == "GET" || method == "HEAD" {
        return false;
    }
    path.starts_with("/api/v1/admin/accounts") || path.starts_with("/api/v1/admin/storage/")
}

/// Administrative operations explicitly classified as interactive-only.
///
/// These routes still require the account capability, but no automation scope
/// delegates that authority. The behavioral inventory test requires every
/// published administrative operation to be either scope-classified by
/// [`automation_scope_for`] or named here; a new unclassified route fails.
#[must_use]
pub fn interactive_only_admin(method: &str, path: &str) -> bool {
    if path.starts_with("/api/v1/admin/accounts")
        || path.starts_with("/api/v1/admin/storage/")
        || path.starts_with("/api/v1/admin/ingest/sidecar-inspector")
    {
        return true;
    }
    if path == "/api/v1/admin/reviews/bulk-delete" {
        return true;
    }
    if path == "/api/v1/admin/auth/mail-diagnostics" {
        return true;
    }
    path.starts_with("/api/v1/admin/reports/") && method != "GET" && !curation_handler_policy(path)
}

pub(crate) fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let mut parts = value.splitn(2, char::is_whitespace);
    let scheme = parts.next()?;
    let token = parts.next()?.trim();
    if !scheme.eq_ignore_ascii_case("bearer") || token.is_empty() {
        return None;
    }
    Some(token)
}

pub(crate) fn system_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}

/// One stable error field detail.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FieldError {
    /// Field name or resource scope.
    pub field: String,
    /// Stable field code.
    pub code: String,
    /// Bounded human message.
    pub message: String,
}

/// Machine-readable error payload.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ErrorDetail {
    /// Stable machine code.
    pub code: &'static str,
    /// Bounded human detail.
    pub message: String,
    /// Field-level details, when applicable.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<FieldError>,
}

/// Error envelope.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ErrorResponse {
    /// The error.
    pub error: ErrorDetail,
}

/// A typed API error that serializes to the stable envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: String,
    fields: Vec<FieldError>,
    retry_after_seconds: Option<u64>,
}

impl ApiError {
    /// 400 invalid request.
    #[must_use]
    pub fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            code,
            message: message.into(),
            fields: Vec::new(),
            retry_after_seconds: None,
        }
    }

    /// 401 unauthenticated.
    #[must_use]
    pub fn unauthenticated(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            code: "unauthenticated",
            message: message.into(),
            fields: Vec::new(),
            retry_after_seconds: None,
        }
    }

    /// 429 rate limited.
    #[must_use]
    pub fn rate_limited(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::TOO_MANY_REQUESTS,
            code,
            message: message.into(),
            fields: Vec::new(),
            retry_after_seconds: Some(60),
        }
    }

    /// 403 fresh authentication required.
    #[must_use]
    pub fn reauthentication_required() -> Self {
        Self {
            status: StatusCode::FORBIDDEN,
            code: "reauthentication_required",
            message: "sign in again to perform this sensitive action".to_owned(),
            fields: Vec::new(),
            retry_after_seconds: None,
        }
    }

    /// 403 forbidden.
    #[must_use]
    pub fn forbidden(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::FORBIDDEN,
            code: "forbidden",
            message: message.into(),
            fields: Vec::new(),
            retry_after_seconds: None,
        }
    }

    /// 400 invalid MQL with source positions in the field details.
    #[must_use]
    pub fn mql(errors: Vec<crate::mql::MqlError>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            code: "invalid_mql",
            message: format!("the MQL query is not valid ({} error(s))", errors.len()),
            fields: errors
                .into_iter()
                .map(|error| FieldError {
                    field: format!("bytes {}..{}", error.start, error.end),
                    code: error.code.to_owned(),
                    message: error.message,
                })
                .collect(),
            retry_after_seconds: None,
        }
    }

    /// 404 not found.
    #[must_use]
    pub fn not_found(what: &'static str) -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            code: "not_found",
            message: format!("{what} not found"),
            fields: Vec::new(),
            retry_after_seconds: None,
        }
    }

    /// An explicit status with a stable code.
    #[must_use]
    pub fn with_status(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
            fields: Vec::new(),
            retry_after_seconds: None,
        }
    }

    /// 409 conflict.
    #[must_use]
    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::CONFLICT,
            code,
            message: message.into(),
            fields: Vec::new(),
            retry_after_seconds: None,
        }
    }

    /// 422 semantically invalid input.
    #[must_use]
    pub fn unprocessable(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code,
            message: message.into(),
            fields: Vec::new(),
            retry_after_seconds: None,
        }
    }

    /// 503 unavailable dependency with a stable machine code.
    #[must_use]
    pub fn unavailable_code(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::SERVICE_UNAVAILABLE,
            code,
            message: message.into(),
            fields: Vec::new(),
            retry_after_seconds: None,
        }
    }

    /// 503 unavailable dependency.
    #[must_use]
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::SERVICE_UNAVAILABLE,
            code: "unavailable",
            message: message.into(),
            fields: Vec::new(),
            retry_after_seconds: None,
        }
    }

    /// 500 internal failure.
    #[must_use]
    pub fn internal(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            code: "internal",
            message: message.into(),
            fields: Vec::new(),
            retry_after_seconds: None,
        }
    }

    /// Invalid public identifier in the path.
    #[must_use]
    pub fn invalid_id(what: &'static str) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            code: "invalid_id",
            message: format!("{what} id is not a valid public identifier"),
            fields: Vec::new(),
            retry_after_seconds: None,
        }
    }

    /// Map a storage/database store error without leaking internals.
    #[must_use]
    pub fn from_store(error: StoreError) -> Self {
        match error {
            StoreError::NotFound => Self::not_found("resource"),
            StoreError::LastAdministrator => Self::conflict(
                "last_account_administrator",
                "the change would leave no usable account administrator",
            ),
            StoreError::InvalidInput(detail) => Self::unprocessable("invalid_input", detail),
            StoreError::AccountExists { display_name } => Self::conflict(
                "account_exists",
                format!("an active account already uses the name {display_name:?}"),
            ),
            StoreError::RevisionConflict { scope } => Self::conflict(
                "revision_conflict",
                format!("{scope} was changed by another request; refresh and retry"),
            ),
            StoreError::InvalidState { entity, state } => Self::conflict(
                "invalid_state",
                format!("the {entity} is {state} and cannot perform this operation"),
            ),
            StoreError::LockConflict { scope } => {
                Self::conflict("lock_conflict", format!("an active lock protects {scope}"))
            }
            StoreError::MergeNotEligible { reason } => Self::conflict("merge_not_eligible", reason),
            StoreError::ReservedArtistProtected => Self::conflict(
                "reserved_artist",
                "the reserved system Artist cannot be deleted",
            ),
            StoreError::ArtistHasReleases { releases } => Self::conflict(
                "artist_has_releases",
                format!(
                    "the Artist still owns {releases} Release(s); enable deleteReleases to delete them"
                ),
            ),
            StoreError::MembershipPositionTaken { .. } => Self::conflict(
                "membership_position_taken",
                "another Track occupies this membership position",
            ),
            StoreError::AliasAlreadyExists | StoreError::ReleaseAliasAlreadyExists => {
                Self::conflict(
                    "alias_already_exists",
                    "that alias already exists in this scope",
                )
            }
            other => {
                tracing::error!(reason = other.reason_code(), "native API store failure");
                Self::internal("the request could not be completed")
            }
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut response = (
            self.status,
            Json(ErrorResponse {
                error: ErrorDetail {
                    code: self.code,
                    message: self.message,
                    fields: self.fields,
                },
            }),
        )
            .into_response();
        if let Some(seconds) = self.retry_after_seconds
            && let Ok(value) = axum::http::HeaderValue::from_str(&seconds.to_string())
        {
            response
                .headers_mut()
                .insert(axum::http::header::RETRY_AFTER, value);
        }
        response
    }
}

/// Parsed pagination input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    /// Bounded page size.
    pub limit: i64,
    /// Public-id cursor of the previous page's last item.
    pub after: Option<Uuid>,
}

/// Common list query.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct PageQuery {
    /// Requested page size.
    pub limit: Option<u32>,
    /// Opaque public-id cursor.
    pub cursor: Option<String>,
    /// Optional bounded view filter; the Artist discography uses `missing`.
    pub artwork: Option<String>,
}

impl PageQuery {
    /// Validate and parse the page request.
    ///
    /// # Errors
    /// Returns a 400 error for a zero/excess limit or a malformed cursor.
    pub fn parse(&self) -> Result<Page, ApiError> {
        let max_size = max_page_size();
        let limit = self.limit.unwrap_or_else(default_page_size);
        if !(1..=max_size).contains(&limit) {
            return Err(ApiError::bad_request(
                "invalid_page",
                format!("limit must be between 1 and {max_size}"),
            ));
        }
        let after = self
            .cursor
            .as_deref()
            .map(Uuid::parse_str)
            .transpose()
            .map_err(|_| ApiError::bad_request("invalid_cursor", "cursor is not a valid id"))?;
        Ok(Page {
            limit: i64::from(limit),
            after,
        })
    }
}

/// A bounded list response with an optional next cursor.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ListResponse<T> {
    /// Page items.
    pub items: Vec<T>,
    /// Cursor for the next page, when the page was full.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

impl<T> ListResponse<T> {
    /// Build a page from items, using the last public id when the page is full.
    #[must_use]
    pub fn paginate(items: Vec<T>, limit: i64, last_id: impl Fn(&T) -> String) -> Self {
        let next_cursor = (i64::try_from(items.len()).unwrap_or(i64::MAX) >= limit)
            .then(|| items.last().map(last_id))
            .flatten();
        Self { items, next_cursor }
    }
}

/// Parse a typed public identifier from a path segment.
pub fn path_id<K: melodee_domain::public_id::EntityKind>(
    raw: &str,
    what: &'static str,
) -> Result<PublicId<K>, ApiError> {
    PublicId::<K>::parse(raw).map_err(|_| ApiError::invalid_id(what))
}

/// Capabilities response (no secrets, no internal paths).
#[allow(clippy::struct_excessive_bools)] // contract feature discovery is boolean
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    /// Native API major version.
    pub api_version: &'static str,
    /// Server software version (not the design baseline).
    pub server_version: &'static str,
    /// Authentication mechanisms accepted for protected routes. `bearer` is an
    /// opaque interactive or scoped automation token in the `Authorization`
    /// header for native clients; `cookie` is the API-owned `HttpOnly` browser
    /// session cookie, whose mutations also require the CSRF header. Public
    /// routes are unauthenticated and are not listed here.
    pub authentication: Vec<&'static str>,
    /// Default page size.
    pub default_page_size: u32,
    /// Maximum page size.
    pub max_page_size: u32,
    /// Maximum source image bytes accepted for artwork upload and fetch.
    pub max_artwork_bytes: usize,
    /// Whether direct byte ranges are supported.
    pub range_streaming: bool,
    /// Strong streaming validator scheme.
    pub stream_validator: &'static str,
    /// Track display context (`artistId`, `artistName`, `releaseId`,
    /// `releaseTitle`, `releaseYear`) is present on Track list responses.
    pub track_context: bool,
    /// The random Track mix accepts the listener-state filter parameters.
    pub mix_filters: bool,
    /// Community rating mix filters evaluate consenting, active accounts only.
    pub community_ratings: bool,
    /// `GET /api/v1/favorites/releases` is available.
    pub favorites_releases: bool,
    /// `GET /api/v1/profile/avatar` is available for the authenticated account.
    pub account_avatar: bool,
    /// A playlist list may opt in to bounded dynamic count fields.
    pub playlist_list_counts: bool,
    /// Seeded random Track requests accept stable seed/cursor pagination.
    pub seeded_random_paging: bool,
    /// Explicit native PUT/DELETE playback presence and stream opt-out exist.
    pub native_playback_presence: bool,
    /// Playback policy revision.
    pub play_policy_revision: u16,
    /// Minimum reported playback duration under the current policy.
    pub play_minimum_played_ms: u64,
    /// Minimum played fraction in basis points.
    pub play_minimum_fraction_basis_points: u32,
    /// Dynamic playlist feature availability. This describes the published
    /// feature shape, never account authority.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dynamic_playlists: Option<DynamicPlaylistCapabilities>,
}

/// Dynamic playlist feature discovery.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DynamicPlaylistCapabilities {
    /// Native definition document schema.
    pub definition_schema_version: &'static str,
    /// Evaluated snapshot document schema.
    pub snapshot_schema_version: &'static str,
    /// Fixed result-order allowlist.
    pub supported_orders: Vec<&'static str>,
    /// Maximum whole-evaluation cap.
    pub max_tracks: u32,
    /// Maximum evaluation page size.
    pub max_page_size: u32,
    /// Fixed session lifetime in seconds.
    pub evaluation_ttl_seconds: u32,
}

/// The signed-in principal and its effective authority.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PrincipalDto {
    /// Account public id.
    pub account_id: String,
    /// Display name.
    pub display_name: String,
    /// Account status.
    pub status: String,
    /// Administrative capabilities the account currently holds. Server
    /// enforcement uses the same grants; clients use them only to choose what to
    /// present.
    pub capabilities: Vec<String>,
    /// Scopes of the automation credential in use, if any. `null` for an
    /// interactive session.
    pub automation_scopes: Option<Vec<String>>,
    /// When the account last proved authentication for this session family.
    pub authenticated_at_millis: Option<u64>,
    /// Current custom avatar revision, or `null` when the account has none.
    pub avatar_revision: Option<i32>,
}

/// `GET /api/v1/auth/principal` — effective authority for the current principal.
///
/// One authenticated call replaces the previous practice of probing several
/// administrative resource endpoints to infer access. It returns no secrets and
/// no other account's data.
async fn principal(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<PrincipalDto>, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT display_name, status FROM account WHERE id = $1")
            .bind(authenticated.account_key)
            .fetch_optional(api.pool())
            .await
            .map_err(|error| ApiError::from_store(StoreError::Database(error)))?;
    let Some((display_name, status)) = row else {
        return Err(ApiError::unauthenticated("the account is not available"));
    };
    let mut capabilities: Vec<String> = sqlx::query_scalar(
        "SELECT capability FROM account_capability \
         WHERE account_id = $1 AND revoked_at IS NULL ORDER BY capability",
    )
    .bind(authenticated.account_key)
    .fetch_all(api.pool())
    .await
    .map_err(|error| ApiError::from_store(StoreError::Database(error)))?;
    if let Some(scopes) = &authenticated.automation_scopes {
        // Effective authority is the intersection of the account's grants and
        // the credential's delegated scopes. A limited token issued by a highly
        // privileged account must not advertise the account's full authority.
        capabilities.retain(|capability| {
            scopes.iter().any(|scope| {
                crate::auth::automation::required_capability(scope) == Some(capability.as_str())
            })
        });
    }
    let avatar_revision: Option<i32> = sqlx::query_scalar(
        "SELECT revision FROM artwork \
         WHERE owner_kind = 'account' AND owner_public_id = $1 AND retired_at IS NULL LIMIT 1",
    )
    .bind(authenticated.account.public_id().as_uuid())
    .fetch_optional(api.pool())
    .await
    .map_err(|error| ApiError::from_store(StoreError::Database(error)))?;
    Ok(Json(PrincipalDto {
        account_id: authenticated.account_public(),
        display_name,
        status,
        capabilities,
        automation_scopes: authenticated.automation_scopes.clone(),
        authenticated_at_millis: authenticated
            .session_authenticated_at
            .map(melodee_domain::reporting::Timestamp::as_millis),
        avatar_revision,
    }))
}

/// `GET /api/v1/admin/metrics` — bounded Prometheus text exposition.
///
/// Automation credentials need both the `operations.read` scope and the
/// `admin_jobs` account capability; interactive sessions need the capability.
/// Values are process/build/readiness facts only; no catalog, account or
/// listener data is exposed.
async fn metrics(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Response, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    // Both authorities are required: the credential must carry the operations
    // scope and the account must still hold the administrative capability. An
    // automation credential never exceeds the account that issued it.
    if let Some(scopes) = &authenticated.automation_scopes
        && !scopes.iter().any(|scope| scope == "operations.read")
    {
        return Err(ApiError::forbidden("scope operations.read is required"));
    }
    require_capability(&state, &authenticated, "admin_jobs").await?;
    let database_ready = sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(api.pool())
        .await
        .is_ok();
    let storage_writable = api.volumes().writable().is_some();
    let body = format!(
        "# HELP melodee_up Process liveness.\n# TYPE melodee_up gauge\nmelodee_up 1\n\
         # HELP melodee_build_info Build identity.\n# TYPE melodee_build_info gauge\n\
         melodee_build_info{{version=\"{}\"}} 1\n\
         # HELP melodee_db_ready PostgreSQL answers a trivial query.\n# TYPE melodee_db_ready gauge\n\
         melodee_db_ready {}\n\
         # HELP melodee_storage_writable A writable Storage Volume is mounted.\n\
         # TYPE melodee_storage_writable gauge\nmelodee_storage_writable {}\n",
        state.build().version(),
        u8::from(database_ready),
        u8::from(storage_writable),
    );
    let mut response = (StatusCode::OK, body).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"),
    );
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

async fn capabilities(State(state): State<AppState>) -> Result<Json<Capabilities>, ApiError> {
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?;
    let policy = api.policy();
    Ok(Json(Capabilities {
        api_version: API_VERSION,
        server_version: state.build().version(),
        authentication: AUTHENTICATION_METHODS.to_vec(),
        default_page_size: default_page_size(),
        max_page_size: max_page_size(),
        max_artwork_bytes: api.max_artwork_bytes(),
        range_streaming: true,
        stream_validator: "sha256",
        track_context: true,
        mix_filters: true,
        community_ratings: true,
        favorites_releases: true,
        account_avatar: true,
        playlist_list_counts: true,
        seeded_random_paging: true,
        native_playback_presence: true,
        play_policy_revision: policy.revision,
        play_minimum_played_ms: policy.minimum_played_ms,
        play_minimum_fraction_basis_points: policy.minimum_fraction_basis_points,
        dynamic_playlists: Some(DynamicPlaylistCapabilities {
            definition_schema_version: "melodee-dynamic-playlist/1",
            snapshot_schema_version: "melodee-playlist-snapshot/1",
            supported_orders: vec![
                "title_asc",
                "title_desc",
                "random",
                "play_count_desc",
                "last_played_desc",
                "rating_desc",
            ],
            max_tracks: 1_000,
            max_page_size: max_page_size(),
            evaluation_ttl_seconds: 900,
        }),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forwarding_headers_are_trusted_only_from_configured_proxies() {
        use axum::body::Body;
        use axum::extract::ConnectInfo;
        use std::net::SocketAddr;

        let mut request = Request::builder()
            .uri("/api/v1/auth/google/sign-in/nonce")
            .header("x-forwarded-for", "198.51.100.7, 10.0.0.2")
            .body(Body::empty())
            .expect("request");
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::from(([10, 0, 0, 1], 1234))));

        // No configured proxy: the peer is authoritative and the spoofed header
        // is ignored.
        assert_eq!(client_source(&request, Some(&[])), "10.0.0.1");
        assert_eq!(client_source(&request, None), "10.0.0.1");

        // The peer is a trusted proxy: the rightmost non-proxy hop is the client.
        let trusted = [crate::config::TrustedProxy::parse("10.0.0.0/8").expect("cidr")];
        assert_eq!(
            client_source(&request, Some(&trusted)),
            "198.51.100.7",
            "trusted proxy chain resolves the originating client"
        );
    }

    #[test]
    fn advertised_authentication_matches_the_transport() {
        // The public capability document must advertise the cookie-backed browser
        // session as well as bearer credentials; otherwise consumers conclude that
        // only native bearer calls are supported.
        assert!(AUTHENTICATION_METHODS.contains(&"bearer"));
        assert!(AUTHENTICATION_METHODS.contains(&"cookie"));
        assert_eq!(AUTHENTICATION_METHODS.len(), 2);
    }

    #[test]
    fn page_size_is_bounded() {
        assert!(
            PageQuery {
                limit: Some(0),
                cursor: None,
                artwork: None
            }
            .parse()
            .is_err()
        );
        assert!(
            PageQuery {
                limit: Some(MAX_PAGE_SIZE + 1),
                cursor: None,
                artwork: None
            }
            .parse()
            .is_err()
        );
        assert!(
            PageQuery {
                limit: Some(10),
                cursor: None,
                artwork: None
            }
            .parse()
            .is_ok()
        );
        assert!(
            PageQuery {
                limit: Some(10),
                cursor: Some("bad".to_owned()),
                artwork: None
            }
            .parse()
            .is_err()
        );
    }

    #[test]
    fn bearer_scheme_is_case_insensitive_and_bounded() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("Bearer abc"),
        );
        assert_eq!(bearer_token(&headers), Some("abc"));
        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("bearer abc"),
        );
        assert_eq!(bearer_token(&headers), Some("abc"));
        headers.insert(header::AUTHORIZATION, HeaderValue::from_static("Basic abc"));
        assert_eq!(bearer_token(&headers), None);
    }

    #[test]
    fn pagination_emits_a_cursor_only_for_a_full_page() {
        let page = ListResponse::paginate(vec!["a", "b"], 2, |value| (*value).to_owned());
        assert_eq!(page.next_cursor.as_deref(), Some("b"));
        let short = ListResponse::paginate(vec!["a"], 2, |value| (*value).to_owned());
        assert_eq!(short.next_cursor, None);
    }
}

#[cfg(test)]
mod recent_auth_tests {
    use super::requires_recent_auth;

    #[test]
    fn read_only_merge_previews_do_not_require_step_up() {
        assert!(!requires_recent_auth(
            "POST",
            "/api/v1/admin/artists/00000000-0000-0000-0000-000000000001/merge/preview"
        ));
        assert!(!requires_recent_auth(
            "POST",
            "/api/v1/admin/releases/00000000-0000-0000-0000-000000000001/merge/preview"
        ));
    }

    #[test]
    fn catalog_curation_and_merge_writes_do_not_require_step_up() {
        assert!(!requires_recent_auth(
            "POST",
            "/api/v1/admin/artists/00000000-0000-0000-0000-000000000001/merge"
        ));
        assert!(!requires_recent_auth(
            "POST",
            "/api/v1/admin/releases/00000000-0000-0000-0000-000000000001/merge"
        ));
        assert!(!requires_recent_auth(
            "POST",
            "/api/v1/admin/releases/00000000-0000-0000-0000-000000000001/feature-repair"
        ));
        assert!(!requires_recent_auth(
            "POST",
            "/api/v1/admin/reviews/bulk-delete"
        ));
    }

    #[test]
    fn account_and_storage_admin_writes_still_require_step_up() {
        assert!(requires_recent_auth(
            "POST",
            "/api/v1/admin/accounts/invite"
        ));
        assert!(requires_recent_auth(
            "POST",
            "/api/v1/admin/storage/volumes"
        ));
        assert!(!requires_recent_auth("GET", "/api/v1/admin/accounts"));
        assert!(!requires_recent_auth(
            "GET",
            "/api/v1/admin/storage/volumes"
        ));
    }
}

#[cfg(test)]
mod sidecar_inspector_routing_tests {
    use super::{admin_capability_for, automation_scope_for, interactive_only_admin};

    #[test]
    fn inspector_requires_storage_and_stays_interactive() {
        for path in [
            "/api/v1/admin/ingest/sidecar-inspector",
            "/api/v1/admin/ingest/sidecar-inspector/parse",
        ] {
            assert_eq!(admin_capability_for(path), Some("admin_storage"));
            assert_eq!(automation_scope_for("GET", path), None);
            assert_eq!(automation_scope_for("POST", path), None);
            assert!(interactive_only_admin("GET", path));
            assert!(interactive_only_admin("POST", path));
        }
    }
}
