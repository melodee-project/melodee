//! Published native API contract (`OpenAPI` 3.1).

use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};

/// Embedded, versioned contract artifact.
pub const OPENAPI_JSON: &str = include_str!("../../../openapi/v1/openapi.json");
/// Contract version served in headers.
///
/// The checked-in artifact's `info.version` is authoritative for the published
/// contract; [`OPENAPI_VERSION`] is derived from the package release version and
/// the `version` precheck fails if the two drift. Both are `1.0.0` from the first
/// official release baseline onward.
pub const OPENAPI_VERSION: &str = env!("CARGO_PKG_VERSION");

/// `GET /api/v1/openapi.json`
pub async fn openapi() -> Response {
    let mut response = (StatusCode::OK, OPENAPI_JSON).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("application/json"),
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("public, max-age=300"),
    );
    if let Ok(etag) = header::HeaderValue::from_str(&format!("\"openapi-{OPENAPI_VERSION}\"")) {
        response.headers_mut().insert(header::ETAG, etag);
    }
    if let Ok(value) = header::HeaderValue::from_str(OPENAPI_VERSION) {
        response
            .headers_mut()
            .insert("x-melodee-api-version", value);
    }
    response
}
