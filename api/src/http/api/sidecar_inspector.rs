//! Read-only administrative sidecar inspection.
//!
//! One uploaded file is decoded and parsed in request memory with the same
//! bounded parsers used by inbound discovery. Nothing is stored, enqueued,
//! logged as content or applied to the catalog (ADR-0099).

use axum::Json;
use axum::extract::multipart::{Multipart, MultipartError, MultipartRejection};
use axum::extract::{Extension, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;

use super::{ApiError, Authenticated, require_capability};
use crate::http::AppState;
use crate::ingest::sidecar_inspection::{InspectionInputError, inspect, manifest};

const CAPABILITY: &str = "admin_storage";
/// Multipart framing plus one bounded sidecar. The per-field reader still
/// enforces the sidecar byte limit exactly.
const MULTIPART_OVERHEAD_BYTES: usize = 64 * 1024;

/// Supported formats and limits. The UI uses this rather than keeping a second
/// list of parsers and bounds.
///
/// # Errors
/// Returns an authorization or availability error from the capability check.
pub async fn get_manifest(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<impl IntoResponse, ApiError> {
    require_capability(&state, &authenticated, CAPABILITY).await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(manifest())))
}

/// Inspect exactly one uploaded sidecar. The filename is read from the multipart
/// part, never from a URL, so it does not enter normal proxy request logs.
///
/// # Errors
/// Returns `400` for invalid multipart framing or a filename, `413` above the
/// sidecar limit and `415` for an unsupported format. Malformed file content is
/// a successful inspection with diagnostics.
pub async fn inspect_sidecar(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Result<impl IntoResponse, ApiError> {
    // Check authority before polling any part of the untrusted body.
    require_capability(&state, &authenticated, CAPABILITY).await?;
    let mut multipart = multipart.map_err(|_| {
        ApiError::bad_request(
            "invalid_multipart",
            "send one multipart form containing a single file field named file",
        )
    })?;
    let (filename, bytes) = read_single_upload(&mut multipart).await?;

    let report = inspect(&filename, &bytes).map_err(|error| match error {
        InspectionInputError::InvalidName => ApiError::bad_request(
            "invalid_filename",
            "the filename must be a basename without a path or control characters",
        ),
        InspectionInputError::UnsupportedType => ApiError::with_status(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported_sidecar",
            "the file extension is not a supported sidecar format",
        ),
        InspectionInputError::TooLarge => too_large(),
    })?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(report)))
}

fn multipart_error(error: &MultipartError) -> ApiError {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        return too_large();
    }
    ApiError::bad_request("invalid_multipart", "the multipart body could not be read")
}

async fn read_single_upload(multipart: &mut Multipart) -> Result<(String, Vec<u8>), ApiError> {
    let mut selected: Option<(String, Vec<u8>)> = None;
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|error| multipart_error(&error))?
    {
        let field_name = field.name().unwrap_or_default().to_owned();
        if field_name != "file" || selected.is_some() {
            return Err(ApiError::bad_request(
                "invalid_multipart",
                "send exactly one file field named file and no other fields",
            ));
        }
        let filename = field.file_name().unwrap_or_default().to_owned();
        if filename.is_empty() {
            return Err(ApiError::bad_request(
                "invalid_filename",
                "the file field must include a filename",
            ));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = field
            .chunk()
            .await
            .map_err(|error| multipart_error(&error))?
        {
            if bytes.len().checked_add(chunk.len()).is_none_or(|length| {
                crate::ingest::sidecar_inspection::exceeds_sidecar_limit(length)
            }) {
                return Err(too_large());
            }
            bytes.extend_from_slice(&chunk);
        }
        selected = Some((filename, bytes));
    }
    selected.ok_or_else(|| {
        ApiError::bad_request(
            "invalid_multipart",
            "send exactly one file field named file",
        )
    })
}

fn too_large() -> ApiError {
    ApiError::with_status(
        StatusCode::PAYLOAD_TOO_LARGE,
        "file_too_large",
        format!(
            "the sidecar limit is {} bytes",
            crate::ingest::source::MAX_SIDECAR_BYTES
        ),
    )
}

/// Route-local body cap for the upload.
#[must_use]
pub fn body_limit() -> usize {
    usize::try_from(crate::ingest::source::MAX_SIDECAR_BYTES)
        .unwrap_or(usize::MAX)
        .saturating_add(MULTIPART_OVERHEAD_BYTES)
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::extract::FromRequest;
    use axum::http::Request;

    use super::*;

    const BOUNDARY: &str = "melodee-sidecar-test-boundary";

    fn request(parts: &[(&str, Option<&str>, &[u8])]) -> Request<Body> {
        let mut body = Vec::new();
        for (name, filename, content) in parts {
            body.extend_from_slice(format!("--{BOUNDARY}\r\n").as_bytes());
            body.extend_from_slice(
                format!("Content-Disposition: form-data; name=\"{name}\"").as_bytes(),
            );
            if let Some(filename) = filename {
                body.extend_from_slice(format!("; filename=\"{filename}\"").as_bytes());
            }
            body.extend_from_slice(b"\r\nContent-Type: application/octet-stream\r\n\r\n");
            body.extend_from_slice(content);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
        Request::builder()
            .method("POST")
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(body))
            .expect("request")
    }

    async fn multipart(request: Request<Body>) -> Multipart {
        Multipart::from_request(request, &())
            .await
            .expect("multipart request")
    }

    #[tokio::test]
    async fn reads_one_named_file_without_a_path() {
        let mut multipart =
            multipart(request(&[("file", Some("album.cue"), b"TITLE Example")])).await;
        let (name, bytes) = read_single_upload(&mut multipart).await.expect("upload");
        assert_eq!(name, "album.cue");
        assert_eq!(bytes, b"TITLE Example");
    }

    #[tokio::test]
    async fn refuses_more_than_one_part() {
        let mut multipart = multipart(request(&[
            ("file", Some("album.cue"), b"TITLE Example"),
            ("other", None, b"extra"),
        ]))
        .await;
        let error = read_single_upload(&mut multipart)
            .await
            .expect_err("two parts");
        assert_eq!(error.into_response().status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn refuses_a_file_above_the_sidecar_limit() {
        let oversized = vec![
            b'x';
            usize::try_from(crate::ingest::source::MAX_SIDECAR_BYTES)
                .expect("sidecar limit fits this target")
                + 1
        ];
        let mut multipart = multipart(request(&[(
            "file",
            Some("album.txt"),
            oversized.as_slice(),
        )]))
        .await;
        let error = read_single_upload(&mut multipart)
            .await
            .expect_err("oversized");
        assert_eq!(
            error.into_response().status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
    }
}
