//! HTTP transport boundary.
//!
//! The router is built here and served by the binary. Tests exercise the same
//! router in-process through `tower::ServiceExt::oneshot`, so no test needs a
//! listening socket, a database or a media tool.
//!
//! `/healthz` is process liveness and never touches dependencies. `/readyz`
//! reports the PostgreSQL connection and a writable Storage Volume; it is never
//! used as a restart signal.

pub mod api;
pub mod health;

use std::sync::{Arc, OnceLock};
use std::time::Instant;

use axum::Router;
use axum::extract::Request;
use axum::http::HeaderValue;
use axum::middleware;
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::get;
use melodee_domain::public_id::{PublicId, kind};
use tracing::Instrument;

pub use api::{NativeApi, VolumeRegistry};

/// Process start time in Unix epoch milliseconds, captured once per process.
///
/// Uptime is derived from this stable value rather than a per-request duration,
/// so repeated liveness responses stay byte-identical and a client can compute
/// the elapsed time itself.
fn process_started_at_millis() -> i64 {
    static STARTED: OnceLock<i64> = OnceLock::new();
    *STARTED.get_or_init(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| {
                i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
            })
    })
}

/// Process identity reported by the liveness endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildInfo {
    service: &'static str,
    version: &'static str,
    started_at_millis: i64,
}

impl BuildInfo {
    /// Build identity compiled into this binary.
    #[must_use]
    pub fn current() -> Self {
        Self {
            service: env!("CARGO_PKG_NAME"),
            version: env!("CARGO_PKG_VERSION"),
            started_at_millis: process_started_at_millis(),
        }
    }

    /// Construct an explicit identity, used by contract tests.
    #[must_use]
    pub fn new(service: &'static str, version: &'static str) -> Self {
        Self {
            service,
            version,
            started_at_millis: process_started_at_millis(),
        }
    }

    /// When this process started, in Unix epoch milliseconds.
    #[must_use]
    pub fn started_at_millis(&self) -> i64 {
        self.started_at_millis
    }

    /// The service name.
    #[must_use]
    pub fn service(&self) -> &'static str {
        self.service
    }

    /// The server version. This is not the design baseline version.
    #[must_use]
    pub fn version(&self) -> &'static str {
        self.version
    }
}

impl Default for BuildInfo {
    fn default() -> Self {
        Self::current()
    }
}

/// Shared router state.
///
/// Deliberately minimal: the first real state (Catalog/query services, database
/// pool, storage registry) arrives with its own packet and its own bounds.
#[derive(Debug, Clone, Default)]
pub struct AppState {
    build: Arc<BuildInfo>,
    api: Option<Arc<NativeApi>>,
}

impl AppState {
    /// State describing this build.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// State with an explicit build identity.
    #[must_use]
    pub fn with_build(build: BuildInfo) -> Self {
        Self {
            build: Arc::new(build),
            api: None,
        }
    }

    /// State with the secured native API enabled.
    #[must_use]
    pub fn with_api(build: BuildInfo, api: Arc<NativeApi>) -> Self {
        Self {
            build: Arc::new(build),
            api: Some(api),
        }
    }

    /// Build identity exposed to handlers.
    #[must_use]
    pub fn build(&self) -> &BuildInfo {
        &self.build
    }

    /// Native API services, when configured.
    #[must_use]
    pub fn api(&self) -> Option<&Arc<NativeApi>> {
        self.api.as_ref()
    }

    /// Whether the native API is enabled.
    #[must_use]
    pub fn has_api(&self) -> bool {
        self.api.is_some()
    }
}

/// Build the application router with default state.
pub fn router() -> Router {
    router_with_state(AppState::new())
}

/// Apply conservative security headers to every API/health response.
async fn security_headers(request: Request, next: middleware::Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    for (name, value) in [
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("x-frame-options", "DENY"),
        (
            "content-security-policy",
            "default-src 'none'; frame-ancestors 'none'; base-uri 'none'",
        ),
    ] {
        if let Ok(value) = axum::http::HeaderValue::from_str(value) {
            headers.insert(name, value);
        }
    }
    response
}

/// Redact path-bearing credentials from the access log.
///
/// Public share URLs carry a 256-bit recipient token in the path; a log reader
/// must not be able to turn an access-log line into a working share link. Other
/// API paths do not carry secrets (one-time tokens are in request bodies).
fn redact_log_path(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("/api/v1/public/shares/") {
        let token = rest.split('/').next().unwrap_or_default();
        if !token.is_empty() {
            return format!("/api/v1/public/shares/<redacted>{}", &rest[token.len()..]);
        }
    }
    if let Some(rest) = path.strip_prefix("/api/v1/public/profiles/") {
        let identifier = rest.split('/').next().unwrap_or_default();
        if !identifier.is_empty() {
            return format!(
                "/api/v1/public/profiles/<redacted>{}",
                &rest[identifier.len()..]
            );
        }
    }
    path.to_owned()
}

/// Credential-safe access log.
///
/// Only the method, path (never the query string, which can carry one-time
/// tokens), response status and elapsed time are recorded. Headers, cookies and
/// bodies are never logged. Health probes are skipped to keep logs useful.
///
/// A request-scoped span carries the same correlation id that the API attaches
/// to the response, so handler logs emitted while serving the request can be
/// joined to the access line without logging headers or bodies. An inbound
/// `x-request-id` is reused when it is well-formed; otherwise one is minted here
/// and handed to the inner request-id layer.
pub async fn request_log(
    mut request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let path = redact_log_path(request.uri().path());
    if path == "/healthz" || path == "/readyz" {
        return next.run(request).await;
    }
    let method = request.method().clone();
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
    let request_id =
        supplied.unwrap_or_else(|| PublicId::<kind::Operation>::generate().to_hyphenated());
    if let Ok(value) = HeaderValue::from_str(&request_id) {
        request.headers_mut().insert("x-request-id", value);
    }
    let started = Instant::now();
    let span = tracing::info_span!(
        "http_request",
        %method,
        path = %path,
        request_id = %request_id
    );
    let response = next.run(request).instrument(span).await;
    let status = response.status().as_u16();
    let elapsed_ms = started.elapsed().as_millis();
    // The correlation id is attached by the API request-id layer (and echoed to
    // the edge); log the same value so an edge entry and its API entry can be
    // joined without logging headers, cookies or bodies.
    if status >= 500 {
        tracing::warn!(%method, path = %path, status, elapsed_ms, request_id = %request_id, "request failed");
    } else {
        tracing::info!(%method, path = %path, status, elapsed_ms, request_id = %request_id, "request");
    }
    response
}

/// Mark playlist evaluation and export responses private and non-cacheable.
///
/// The rule is independent of handler success/failure and of the authorization
/// outcome, so a cached protected result cannot outlive a revocation.
async fn playlist_private_cache(request: Request, next: Next) -> Response {
    let path = request.uri().path();
    let sensitive = path.starts_with("/api/v1/playlist-evaluations/")
        || path == "/api/v1/playlists/preview"
        || path == "/api/v1/playlists/definitions"
        || path.starts_with("/api/v1/playlists/definition-imports/")
        || path.starts_with("/api/v1/admin/dynamic-playlists")
        || (path.starts_with("/api/v1/playlists/")
            && (path.ends_with("/evaluations")
                || path.ends_with("/definition")
                || path.ends_with("/metadata")
                || path.ends_with("/active")
                || path.ends_with("/snapshot")));
    let mut response = next.run(request).await;
    if sensitive {
        response.headers_mut().insert(
            axum::http::header::CACHE_CONTROL,
            HeaderValue::from_static("private, no-store"),
        );
        response.headers_mut().insert(
            axum::http::header::PRAGMA,
            HeaderValue::from_static("no-cache"),
        );
    }
    response
}

/// Build the application router with explicit state.
pub fn router_with_state(state: AppState) -> Router {
    let mut router = Router::new()
        .route("/healthz", get(health::liveness))
        .route("/readyz", get(health::readiness))
        .route("/api/v1/openapi.json", get(api::openapi::openapi));
    if let Some(api) = state.api() {
        let api_routes = api::router(api.max_artwork_bytes())
            .layer(middleware::from_fn_with_state(
                state.clone(),
                api::require_auth,
            ))
            .layer(middleware::from_fn(api::request_id))
            .layer(middleware::from_fn(playlist_private_cache));
        router = router.merge(api_routes);
    }
    router
        .layer(middleware::from_fn(request_log))
        .layer(middleware::from_fn(security_headers))
        .with_state(state)
}

#[cfg(test)]
mod request_log_tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request as HttpRequest;
    use tower::ServiceExt;

    async fn echo_correlation_id(headers: axum::http::HeaderMap) -> String {
        headers
            .get("x-request-id")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned()
    }

    #[tokio::test]
    async fn request_log_mints_and_reuses_a_correlation_id() {
        let app = Router::new()
            .route("/correlation", get(echo_correlation_id))
            .layer(middleware::from_fn(request_log));

        let response = app
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .uri("/correlation")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let minted = axum::body::to_bytes(response.into_body(), 256)
            .await
            .expect("body");
        let minted = String::from_utf8(minted.to_vec()).expect("utf8");
        assert_eq!(minted.len(), 36, "a UUIDv7 correlation id is minted");
        assert_eq!(minted.matches('-').count(), 4);

        let response = app
            .oneshot(
                HttpRequest::builder()
                    .uri("/correlation")
                    .header("x-request-id", "edge-123")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let reused = axum::body::to_bytes(response.into_body(), 256)
            .await
            .expect("body");
        assert_eq!(
            String::from_utf8(reused.to_vec()).expect("utf8"),
            "edge-123",
            "the edge correlation id is handed to the inner API request-id layer"
        );
    }
}

#[cfg(test)]
mod log_redaction_tests {
    use super::redact_log_path;

    #[test]
    fn public_share_tokens_are_redacted_from_access_logs() {
        assert_eq!(
            redact_log_path("/api/v1/public/shares/abcdef0123456789"),
            "/api/v1/public/shares/<redacted>"
        );
        assert_eq!(
            redact_log_path("/api/v1/public/shares/abcdef0123456789/tracks/x/stream"),
            "/api/v1/public/shares/<redacted>/tracks/x/stream"
        );
        assert_eq!(
            redact_log_path("/api/v1/tracks/abc/stream"),
            "/api/v1/tracks/abc/stream"
        );
        assert_eq!(
            redact_log_path("/api/v1/public/shares/"),
            "/api/v1/public/shares/"
        );
    }

    #[test]
    fn public_profile_identifiers_are_redacted_from_access_logs() {
        assert_eq!(
            redact_log_path("/api/v1/public/profiles/0123456789abcdef0123456789abcdef"),
            "/api/v1/public/profiles/<redacted>"
        );
        assert_eq!(
            redact_log_path("/api/v1/public/profiles/maya%40example.com/avatar"),
            "/api/v1/public/profiles/<redacted>/avatar"
        );
        assert_eq!(
            redact_log_path("/api/v1/public/profiles/"),
            "/api/v1/public/profiles/"
        );
    }
}
