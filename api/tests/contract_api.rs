//! Native API contract suite for the endpoints implemented so far.
//!
//! Scope: the serialized shape of `/healthz`. The body is deserialized into a
//! struct with `deny_unknown_fields`, so adding, renaming or removing a field is
//! reported as a contract change instead of passing silently. The versioned
//! `OpenAPI` description and the client contract trials of requirement APP-06 are
//! not implemented yet; this suite is deliberately narrower than that gate.
//!
//! Run with `make test-contract`.

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use melodee_api::http::router;
use serde::Deserialize;
use tower::ServiceExt;

/// Expected liveness contract. Field names are part of the contract.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LivenessContract {
    status: String,
    service: String,
    version: String,
    #[serde(rename = "startedAtMillis")]
    started_at_millis: i64,
}

async fn fetch_liveness() -> (StatusCode, String, Vec<u8>) {
    let response = router()
        .oneshot(
            Request::builder()
                .uri("/healthz")
                .body(Body::empty())
                .expect("request must build"),
        )
        .await
        .expect("router must not fail");

    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .map_or_else(String::new, |value| {
            value.to_str().unwrap_or_default().to_owned()
        });
    let body = to_bytes(response.into_body(), 64 * 1024)
        .await
        .expect("body must be readable")
        .to_vec();

    (status, content_type, body)
}

#[tokio::test]
async fn liveness_body_matches_declared_contract() {
    let (status, content_type, body) = fetch_liveness().await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type, "application/json");
    // Security headers are applied by the base router.
    let response = router()
        .oneshot(
            Request::builder()
                .uri("/healthz")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("router");
    for name in [
        "x-content-type-options",
        "referrer-policy",
        "x-frame-options",
        "content-security-policy",
    ] {
        assert!(response.headers().get(name).is_some(), "missing {name}");
    }

    let decoded: LivenessContract =
        serde_json::from_slice(&body).expect("body must match the declared contract");

    assert_eq!(decoded.status, "ok");
    assert_eq!(decoded.service, env!("CARGO_PKG_NAME"));
    assert_eq!(decoded.version, env!("CARGO_PKG_VERSION"));
    assert!(
        decoded.started_at_millis > 0,
        "process start time is required"
    );
}

#[tokio::test]
async fn liveness_body_is_a_json_object_not_an_array_or_string() {
    let (_, _, body) = fetch_liveness().await;
    let value: serde_json::Value = serde_json::from_slice(&body).expect("body must be JSON");

    assert!(value.is_object(), "liveness body must be a JSON object");
    let object = value.as_object().expect("checked above");
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["service", "startedAtMillis", "status", "version"]);
}

#[tokio::test]
async fn liveness_body_carries_no_whitespace_padding() {
    // A compact body is cheaper for probes and makes byte comparison in clients
    // meaningful; pretty-printing would silently change that contract.
    let (_, _, body) = fetch_liveness().await;
    let text = String::from_utf8(body).expect("body must be UTF-8");

    assert!(!text.contains('\n'), "{text}");
    assert_eq!(text.trim(), text);
}

#[tokio::test]
async fn published_openapi_artifact_is_served_and_versioned() {
    let response = router()
        .oneshot(
            Request::builder()
                .uri("/api/v1/openapi.json")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("router");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get("x-melodee-api-version")
            .and_then(|value| value.to_str().ok()),
        Some(env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(
        response
            .headers()
            .get("etag")
            .and_then(|value| value.to_str().ok()),
        Some(concat!("\"openapi-", env!("CARGO_PKG_VERSION"), "\""))
    );
    let body = to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .expect("body");
    let served: serde_json::Value = serde_json::from_slice(&body).expect("OpenAPI JSON");
    let artifact: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    assert_eq!(
        served, artifact,
        "served contract must equal the checked-in artifact"
    );
    assert_eq!(served["openapi"], "3.1.0");
    assert_eq!(served["info"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(served["x-melodee-api-major"], "1");
    for path in [
        "/api/v1/capabilities",
        "/api/v1/search",
        "/api/v1/tracks",
        "/api/v1/tracks/{track_id}/stream",
        "/api/v1/auth/automation-tokens",
    ] {
        assert!(served["paths"].get(path).is_some(), "missing {path}");
    }
    assert!(served["components"]["securitySchemes"]["bearerAuth"].is_object());
    assert_eq!(
        served["components"]["schemas"]["Membership"]["properties"]["track"]["$ref"],
        "#/components/schemas/TrackRef"
    );
    let track_ref = &served["components"]["schemas"]["TrackRef"];
    assert_eq!(track_ref["required"], serde_json::json!(["id", "title"]));
    assert!(track_ref["properties"].get("favorite").is_none());
    assert_eq!(track_ref["properties"]["id"]["format"], "uuid");
}

fn fill_path_parameters(path: &str) -> String {
    const UUID: &str = "00000000-0000-4000-8000-000000000000";
    path.split('/')
        .map(|segment| {
            let Some(name) = segment
                .strip_prefix('{')
                .and_then(|value| value.strip_suffix('}'))
            else {
                return segment.to_owned();
            };
            let value = match name {
                "kind" => "cleanup",
                "token" => "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "field" => "title",
                "owner_kind" => "release",
                "size" => "100",
                "revision" => "1",
                "owner_id" | "asset_id" | "track_id" | "release_id" | "artist_id" | "review_id"
                | "merge_id" | "schedule_id" | "job_id" | "snapshot_id" | "volume_id"
                | "token_id" | "session_id" | "identity_id" | "passkey_id" | "artwork_id" => UUID,
                _ => "x",
            };
            value.to_owned()
        })
        .collect::<Vec<_>>()
        .join("/")
}

#[tokio::test]
async fn every_published_operation_is_mounted_in_the_router() {
    use std::sync::Arc;

    use melodee_api::http::{AppState, BuildInfo, NativeApi, VolumeRegistry, router_with_state};
    use sqlx::postgres::PgPoolOptions;

    let document: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    // A lazy pool is enough: unauthenticated requests never query the database.
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(std::time::Duration::from_millis(20))
        .connect_lazy("postgres://melodee@127.0.0.1/melodee")
        .expect("lazy pool");
    let api = Arc::new(NativeApi::new(pool, VolumeRegistry::new()));
    let state = AppState::with_api(BuildInfo::new("melodee-api", "contract"), api);
    let app = router_with_state(state);
    let methods = ["get", "post", "put", "delete", "patch"];
    for (path, item) in document["paths"].as_object().expect("paths") {
        for method in methods {
            if item.get(method).is_none() {
                continue;
            }
            let uri = fill_path_parameters(path);
            let request = Request::builder()
                .method(method.to_ascii_uppercase().as_str())
                .uri(&uri)
                .body(Body::empty())
                .expect("request");
            let response = app.clone().oneshot(request).await.expect("router");
            // Public token/identifier routes deliberately answer one 404 for an
            // unknown value, which is indistinguishable from an unmounted route;
            // mounting is still proven by the absence of 405 and by the public
            // route tests.
            if !path.starts_with("/api/v1/public/shares/")
                && !path.starts_with("/api/v1/public/profiles/")
            {
                assert_ne!(
                    response.status(),
                    StatusCode::NOT_FOUND,
                    "published operation is not mounted: {method} {uri}"
                );
            }
            assert_ne!(
                response.status(),
                StatusCode::METHOD_NOT_ALLOWED,
                "published method is not mounted: {method} {uri}"
            );
        }
    }
}

#[test]
fn every_mounted_native_operation_is_published() {
    // The reverse of `every_published_operation_is_mounted_in_the_router`: a
    // route added to the transport without a published operation is contract
    // drift and must fail here. The route table is intentionally explicit, so a
    // source scan is deterministic and does not need router introspection.
    let source = std::fs::read_to_string("src/http/api/mod.rs").expect("api router source");
    let start = source
        .find("pub fn router(max_artwork_bytes: usize) -> Router<AppState> {")
        .expect("router");
    let end = source[start..]
        .find("/// Attach a correlation id and echo it on the response.")
        .map(|offset| start + offset)
        .expect("router end");
    let table = &source[start..end];
    let mut mounted: Vec<String> = Vec::new();
    let mut rest = table;
    while let Some(index) = rest.find("\"/api/v1/") {
        let after = &rest[index + 1..];
        let Some(close) = after.find('"') else {
            break;
        };
        let path = &after[..close];
        if !mounted.iter().any(|existing| existing == path) {
            mounted.push(path.to_owned());
        }
        rest = &after[close..];
    }
    assert!(!mounted.is_empty(), "route table scan found no routes");
    let document: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    let published: Vec<&str> = document["paths"]
        .as_object()
        .expect("paths")
        .keys()
        .map(String::as_str)
        .filter(|path| path.starts_with("/api/v1/"))
        // Served by the transport root before the API route table is merged.
        .filter(|path| *path != "/api/v1/openapi.json")
        .collect();
    let mut unpublished: Vec<&str> = mounted
        .iter()
        .map(String::as_str)
        .filter(|path| !published.contains(path))
        .collect();
    let mut unmounted: Vec<&str> = published
        .iter()
        .copied()
        .filter(|path| !mounted.iter().any(|route| route == path))
        .collect();
    unpublished.sort_unstable();
    unmounted.sort_unstable();
    assert!(
        unpublished.is_empty(),
        "mounted routes missing from the published contract: {unpublished:?}"
    );
    assert!(
        unmounted.is_empty(),
        "published paths missing from the mounted router: {unmounted:?}"
    );
}

#[test]
fn automation_scope_enum_matches_runtime_scope_registry() {
    let document: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    let published: Vec<&str> = document["components"]["schemas"]["AutomationScope"]["enum"]
        .as_array()
        .expect("enum")
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect();
    assert_eq!(
        published,
        melodee_api::auth::automation::SCOPES.to_vec(),
        "OpenAPI and runtime scope registries must not drift"
    );
}

#[test]
fn administrative_inventory_is_complete_and_scope_classified() {
    let document: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    let inventory: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string("design/evidence/implementation/admin-operation-inventory.json")
            .expect("inventory"),
    )
    .expect("inventory JSON");
    let mut ids = std::collections::BTreeSet::new();
    let mut admin = Vec::new();
    for (path, item) in document["paths"].as_object().expect("paths") {
        for (method, operation) in item.as_object().expect("operations") {
            if !matches!(method.as_str(), "get" | "post" | "put" | "delete" | "patch") {
                continue;
            }
            let id = operation["operationId"].as_str().expect("operation id");
            assert!(ids.insert(id.to_owned()), "duplicate operationId {id}");
            if path.starts_with("/api/v1/admin/") {
                admin.push((path, method, operation));
            }
        }
    }
    let admin_count = admin.len();
    assert!(
        admin_count >= 76,
        "administrative operations must not shrink without an explicit contract change: {admin_count}"
    );
    assert_eq!(inventory["totalAdminOperations"], admin_count);
    assert_eq!(inventory["byScope"]["operations.write"], 13);
    assert_eq!(inventory["byScope"]["operations.read"], 11);
    assert_eq!(inventory["byScope"]["interactive-only"], 32);
    assert_eq!(inventory["byScope"]["reporting.read"], 13);
    assert_eq!(inventory["byScope"]["providers.read"], 1);
    assert_eq!(inventory["byScope"]["providers.write"], 1);
    for (path, method, operation) in admin {
        assert!(
            operation.get("security").is_some(),
            "{method} {path} must declare security"
        );
        let responses = operation["responses"].as_object().expect("responses");
        assert!(
            responses.contains_key("401") && responses.contains_key("403"),
            "{method} {path} must declare 401/403"
        );
    }
    assert_eq!(
        document["paths"]["/api/v1/admin/accounts/{account_id}/status"]["put"]["operationId"],
        "setAdminAccountStatus"
    );

    // The runtime route policy and the reviewed inventory are one contract:
    // adding or reclassifying an administrative operation on only one side
    // fails here instead of silently diverging.
    for row in inventory["operations"].as_array().expect("operations") {
        let method = row["method"].as_str().expect("method");
        let path = row["path"].as_str().expect("path");
        let scope = row["scope"].as_str().expect("scope");
        if scope == "interactive-only" {
            assert_eq!(
                melodee_api::http::api::automation_scope_for(method, path),
                None,
                "interactive-only operation is delegated to automation: {method} {path}"
            );
            assert!(
                melodee_api::http::api::interactive_only_admin(method, path),
                "inventory says interactive-only but the runtime does not: {method} {path}"
            );
        } else {
            assert_eq!(
                melodee_api::http::api::automation_scope_for(method, path),
                Some(scope),
                "runtime scope differs from the inventory for {method} {path}"
            );
        }
    }
    assert_eq!(
        melodee_api::http::api::automation_scope_for("GET", "/api/v1/admin/unclassified"),
        None,
        "unclassified administrative routes stay denied by default"
    );
    assert_eq!(
        document["paths"]["/api/v1/admin/jobs/ingest"]["post"]["operationId"],
        "enqueueIngest"
    );
    assert_eq!(
        document["paths"]["/api/v1/admin/jobs/normalize"]["post"]["operationId"],
        "enqueueNormalize"
    );
    let inventory_ids: Vec<&str> = inventory["operations"]
        .as_array()
        .expect("inventory operations")
        .iter()
        .map(|row| row["operationId"].as_str().expect("inventory id"))
        .collect();
    assert_eq!(inventory_ids.len(), admin_count);
    for id in inventory_ids {
        assert!(
            ids.contains(id),
            "inventory operation {id} is not published"
        );
    }
}
