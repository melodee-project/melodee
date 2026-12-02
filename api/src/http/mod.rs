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

use std::sync::Arc;

use axum::Router;
use axum::extract::Request;
use axum::middleware;
use axum::response::Response;
use axum::routing::get;

pub use api::{NativeApi, VolumeRegistry};

/// Process identity reported by the liveness endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildInfo {
    service: &'static str,
    version: &'static str,
}

impl BuildInfo {
    /// Build identity compiled into this binary.
    #[must_use]
    pub fn current() -> Self {
        Self {
            service: env!("CARGO_PKG_NAME"),
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    /// Construct an explicit identity, used by contract tests.
    #[must_use]
    pub fn new(service: &'static str, version: &'static str) -> Self {
        Self { service, version }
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

/// Credential-safe access log.
///
/// Only the method, path (never the query string, which can carry one-time
/// tokens), response status and elapsed time are recorded. Headers, cookies and
/// bodies are never logged. Health probes are skipped to keep logs useful.
pub async fn request_log(
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let path = request.uri().path().to_owned();
    if path == "/healthz" || path == "/readyz" {
        return next.run(request).await;
    }
    let method = request.method().clone();
    let started = std::time::Instant::now();
    let response = next.run(request).await;
    let status = response.status().as_u16();
    let elapsed_ms = started.elapsed().as_millis();
    if status >= 500 {
        tracing::warn!(%method, path = %path, status, elapsed_ms, "request failed");
    } else {
        tracing::info!(%method, path = %path, status, elapsed_ms, "request");
    }
    response
}

/// Build the application router with explicit state.
pub fn router_with_state(state: AppState) -> Router {
    let mut router = Router::new()
        .route("/healthz", get(health::liveness))
        .route("/readyz", get(health::readiness))
        .route("/api/v1/openapi.json", get(api::openapi::openapi));
    if state.has_api() {
        let api_routes = api::router()
            .layer(middleware::from_fn_with_state(
                state.clone(),
                api::require_auth,
            ))
            .layer(middleware::from_fn(api::request_id));
        router = router.merge(api_routes);
    }
    router
        .layer(middleware::from_fn(request_log))
        .layer(middleware::from_fn(security_headers))
        .with_state(state)
}
