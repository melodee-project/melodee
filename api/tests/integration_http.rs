//! In-process HTTP integration suite.
//!
//! Scope: routing, method handling, state wiring and response framing of the
//! router built by `melodee_api::http`. Requests are executed with
//! `tower::ServiceExt::oneshot`, so this suite needs no listener, database,
//! media tool or network access and stays deterministic.
//!
//! Run with `make test-integration`. It is intentionally excluded from
//! `make test`, which runs unit tests only.

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, Response, StatusCode, header};
use melodee_api::http::{AppState, BuildInfo, router, router_with_state};
use tower::ServiceExt;

/// A fully buffered response, so assertions do not depend on streaming timing.
struct Captured {
    status: StatusCode,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Captured {
    fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).expect("response body must be valid JSON")
    }
}

async fn call(app: &Router, method: Method, path: &str) -> Captured {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .body(Body::empty())
        .expect("request must build");

    let response: Response<Body> = app
        .clone()
        .oneshot(request)
        .await
        .expect("router must not fail");

    let status = response.status();
    let headers = response.headers().clone();
    let body = to_bytes(response.into_body(), 64 * 1024)
        .await
        .expect("response body must be readable")
        .to_vec();

    Captured {
        status,
        headers,
        body,
    }
}

#[tokio::test]
async fn liveness_reports_process_can_serve() {
    let response = call(&router(), Method::GET, "/healthz").await;

    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.json()["status"], "ok");
}

#[tokio::test]
async fn liveness_is_served_as_json() {
    let response = call(&router(), Method::GET, "/healthz").await;

    let content_type = response
        .headers
        .get(header::CONTENT_TYPE)
        .expect("content-type must be set")
        .to_str()
        .expect("content-type must be ASCII");
    assert!(
        content_type.starts_with("application/json"),
        "{content_type}"
    );
}

#[tokio::test]
async fn head_liveness_is_accepted_without_a_body() {
    let response = call(&router(), Method::HEAD, "/healthz").await;

    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.body.len(), 0);
}

#[tokio::test]
async fn unsupported_method_is_rejected() {
    let response = call(&router(), Method::POST, "/healthz").await;

    assert_eq!(response.status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn unknown_route_is_not_found() {
    let response = call(&router(), Method::GET, "/catalog/artists").await;

    assert_eq!(response.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn handler_reports_configured_build_identity() {
    let state = AppState::with_build(BuildInfo::new("melodee-api-contract", "9.9.9-test"));
    let response = call(&router_with_state(state), Method::GET, "/healthz").await;

    let body = response.json();
    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(body["service"], "melodee-api-contract");
    assert_eq!(body["version"], "9.9.9-test");
}

#[tokio::test]
async fn repeated_liveness_requests_are_identical() {
    let app = router();
    let first = call(&app, Method::GET, "/healthz").await;
    let second = call(&app, Method::GET, "/healthz").await;

    assert_eq!(first.status, second.status);
    assert_eq!(first.body, second.body);
}

#[tokio::test]
async fn readiness_without_dependencies_is_service_unavailable() {
    let response = router()
        .oneshot(
            Request::builder()
                .uri("/readyz")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body = to_bytes(response.into_body(), 4096).await.expect("body");
    let value: serde_json::Value = serde_json::from_slice(&body).expect("json");
    assert_eq!(value["status"], "not_ready");
    assert_eq!(value["checks"]["database"], "not_configured");
    assert_eq!(value["checks"]["storage"], "missing");
}
