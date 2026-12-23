//! Direct range streaming of the selected immutable asset.
//!
//! The database selects the Track's preferred asset and a published/verified
//! location. The process resolves that location through its registered volume
//! handle; there is no path from a request parameter to the filesystem and no
//! local fallback when a volume is missing. The strong `ETag` is the asset's
//! content digest, so a preferred-asset change yields a new validator rather than
//! splicing bytes from two revisions.
//!
//! Serving bytes never records a play. Only `POST /plays` does. An authenticated
//! native stream request does refresh the account/device's operational Now
//! Playing presence, because native clients have no separate now-playing
//! notification: the presence row is bounded operational state and is never a
//! listening fact. A client that manages its own occurrences sends
//! `X-Melodee-Presence: explicit` on native streams and the server leaves
//! presence alone.

use axum::body::Body;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

use super::{ApiError, Authenticated, ErrorDetail, ErrorResponse, path_id};
use crate::http::AppState;
use crate::store::now_playing::{self, NewPresence};
use crate::store::query;

/// Header value by which a client that tracks occurrences itself opts out of
/// stream-derived native presence.
const PRESENCE_HEADER: &str = "x-melodee-presence";

/// Inclusive byte range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteRange {
    /// First byte.
    pub start: u64,
    /// Last byte, inclusive.
    pub end: u64,
}

impl ByteRange {
    /// Number of bytes in the range.
    #[must_use]
    pub fn length(self) -> u64 {
        self.end.saturating_sub(self.start).saturating_add(1)
    }
}

/// Optional explicit immutable asset revision.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct StreamQuery {
    /// Asset public id selected by an already-started playback.
    pub asset: Option<String>,
}

/// `GET /api/v1/tracks/{track_id}/stream[?asset=<asset_id>]`
pub async fn stream(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
    Query(query): Query<StreamQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let api = api(&state)?;
    let id = path_id::<kind::Track>(&track_id, "track")?;
    let explicit_asset = query
        .asset
        .as_deref()
        .map(|raw| path_id::<kind::MediaAsset>(raw, "asset"))
        .transpose()?;
    let response = serve_track(
        api,
        id.as_uuid(),
        explicit_asset.map(melodee_domain::public_id::PublicId::as_uuid),
        headers.clone(),
    )
    .await?;
    if response.status().is_success() || response.status() == StatusCode::NOT_MODIFIED {
        let range = parse_content_range(response.headers());
        record_native_presence(&state, &authenticated, id.as_uuid(), &headers, range).await;
    }
    Ok(response)
}

/// Stable device key for a native API caller, surviving interactive session
/// rotation by preferring `family_id` over the ephemeral `session_id`.
pub(crate) fn native_device_key(authenticated: &Authenticated) -> Option<String> {
    if let Some(family) = authenticated.family_id {
        Some(format!(
            "native:family:{}",
            family.public_id().to_hyphenated()
        ))
    } else if let Some(session) = authenticated.session_id {
        Some(format!(
            "native:session:{}",
            session.public_id().to_hyphenated()
        ))
    } else {
        authenticated
            .automation_token
            .map(|token| format!("native:token:{}", token.to_hyphenated()))
    }
}

/// Parsed HTTP `Content-Range: bytes <start>-<end>/<total>` header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ByteRangeInfo {
    pub start: u64,
    pub end: u64,
    pub total: u64,
}

impl ByteRangeInfo {
    /// True for tiny 1-2 byte metadata/capability probes (e.g. `bytes 0-1/N`)
    /// that browsers and audio players issue before deciding whether to play.
    #[must_use]
    pub fn is_tiny_probe(self) -> bool {
        self.end >= self.start && (self.end - self.start) < 2 && self.total > 2
    }
}

pub(crate) fn parse_content_range(headers: &HeaderMap) -> Option<ByteRangeInfo> {
    let raw = headers.get(header::CONTENT_RANGE)?.to_str().ok()?.trim();
    let rest = raw.strip_prefix("bytes ")?;
    let (span, total_str) = rest.split_once('/')?;
    let (start_str, end_str) = span.split_once('-')?;
    let start = start_str.parse::<u64>().ok()?;
    let end = end_str.parse::<u64>().ok()?;
    let total = total_str.parse::<u64>().ok()?;
    if total == 0 || end < start || end >= total {
        return None;
    }
    Some(ByteRangeInfo { start, end, total })
}

/// Estimate playback position in milliseconds from a mid-stream byte range.
#[must_use]
pub(crate) fn estimate_position_ms(range: Option<ByteRangeInfo>, duration_ms: Option<i64>) -> i64 {
    let (Some(range), Some(duration)) = (range, duration_ms) else {
        return 0;
    };
    if range.start == 0 || range.total == 0 || duration <= 0 {
        return 0;
    }
    let ratio_ms =
        (u128::from(range.start) * u128::try_from(duration).unwrap_or(0)) / u128::from(range.total);
    i64::try_from(ratio_ms)
        .unwrap_or(duration)
        .clamp(0, duration)
}

/// Record playback presence from a stream response (`200`, `206`, or `304`)
/// across Native, `OpenSubsonic`, and Jellyfin stream paths.
///
/// Skips tiny 1-2 byte metadata probes and estimates `position_ms` from
/// `Content-Range` when resuming or seeking mid-track so range chunks do not
/// reset `position_ms` to 0 or artificially extend the Now Playing window.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn record_stream_presence(
    pool: &sqlx::PgPool,
    account: sqlx::types::Uuid,
    device_key: &str,
    device_label: Option<&str>,
    client_name: Option<&str>,
    protocol: &str,
    track: sqlx::types::Uuid,
    range: Option<ByteRangeInfo>,
) {
    if range.is_some_and(ByteRangeInfo::is_tiny_probe) {
        return;
    }
    let duration_ms: Option<i64> = if range.is_some_and(|r| r.start > 0) {
        sqlx::query_scalar(
            "SELECT m.duration_ms \
             FROM track t \
             LEFT JOIN media_asset m ON m.id = t.preferred_asset_id \
             WHERE t.public_id = $1",
        )
        .bind(track)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
        .flatten()
    } else {
        None
    };
    let position_ms = estimate_position_ms(range, duration_ms);
    let now_ms = super::system_now_ms();
    let started_ms = now_ms.saturating_sub(u64::try_from(position_ms).unwrap_or(0));
    let result = now_playing::set(
        pool,
        &NewPresence {
            account,
            device_key,
            device_label,
            client_name,
            protocol,
            track: PublicId::<kind::Track>::from_uuid(track),
            playback_id: None,
            played_ms: None,
            position_ms,
            started_at: Timestamp::from_millis(started_ms),
            last_seen_at: Timestamp::from_millis(now_ms),
            state: "playing",
        },
    )
    .await;
    if let Err(error) = result {
        tracing::warn!(%error, protocol, "stream playback presence was not recorded");
    }
}

/// Refresh native playback presence for an authenticated stream request.
///
/// A failure is logged and never fails playback: Now Playing is observational.
async fn record_native_presence(
    state: &AppState,
    authenticated: &Authenticated,
    track: sqlx::types::Uuid,
    headers: &HeaderMap,
    range: Option<ByteRangeInfo>,
) {
    if headers
        .get(PRESENCE_HEADER)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("explicit"))
    {
        return;
    }
    let Some(api) = state.api() else {
        return;
    };
    let Some(device_key) = native_device_key(authenticated) else {
        return;
    };
    let client_name: Option<String> = headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.chars().take(200).collect());
    record_stream_presence(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        &device_key,
        None,
        client_name.as_deref(),
        "native_api",
        track,
        range,
    )
    .await;
}

/// Serve one Track's preferred (or explicitly revised) asset bytes.
///
/// Shared by authenticated streaming and the bounded public-share endpoint; the
/// caller is responsible for authorization before bytes are served.
#[allow(clippy::too_many_lines)] // one linear HTTP/range flow, kept visible
pub async fn serve_track(
    api: &super::NativeApi,
    track: sqlx::types::Uuid,
    explicit_asset: Option<sqlx::types::Uuid>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let location = if let Some(asset) = explicit_asset {
        Some(
            query::playable_location_for_asset(api.pool(), track, asset)
                .await
                .map_err(ApiError::from_store)?
                .ok_or_else(|| ApiError::not_found("asset revision"))?,
        )
    } else {
        query::playable_location(api.pool(), track)
            .await
            .map_err(ApiError::from_store)?
    };
    let Some(location) = location else {
        let exists = query::track_key(api.pool(), track)
            .await
            .map_err(ApiError::from_store)?
            .is_some();
        if exists {
            return Err(ApiError::conflict(
                "track_not_playable",
                "the track has no published preferred asset",
            ));
        }
        return Err(ApiError::not_found("track"));
    };
    if location.volume_status == "missing" {
        return Err(ApiError::unavailable(
            "the storage volume holding this asset is missing",
        ));
    }
    let volume = api.volumes().get(location.volume_id).ok_or_else(|| {
        ApiError::unavailable("the storage volume is not mounted in this process")
    })?;
    // Open through the storage boundary, not a lexical path: every parent and
    // the final component are resolved with no-follow identity checks, and the
    // returned descriptor is the authoritative object for the rest of this
    // response. Size, range validation and bytes therefore all describe the
    // verified inode even if the path is swapped concurrently.
    let std_file = match volume.open_object(&location.relative_path) {
        Ok(file) => file,
        Err(crate::storage::StorageError::Io { source, .. })
            if source.kind() == std::io::ErrorKind::NotFound =>
        {
            return Err(ApiError::unavailable("the published object is not present"));
        }
        Err(error) => {
            tracing::error!(error = %error, "stream open through storage boundary failed");
            return Err(ApiError::internal("the asset could not be opened"));
        }
    };
    let metadata = match std_file.metadata() {
        Ok(metadata) => metadata,
        Err(error) => {
            tracing::error!(error = %error, "stream metadata failure");
            return Err(ApiError::internal("the asset could not be opened"));
        }
    };
    if !metadata.is_file() {
        return Err(ApiError::unavailable("the published object is not a file"));
    }
    let total = metadata.len();
    if total == 0 {
        return Err(ApiError::internal("the published object is empty"));
    }
    if i64::try_from(total).ok() != Some(location.byte_size) {
        tracing::error!(
            expected = location.byte_size,
            actual = total,
            "published object size differs from its recorded metadata"
        );
        return Err(ApiError::internal("the asset failed its integrity check"));
    }

    let etag = format!("\"sha256:{}\"", location.digest);
    if let Some(value) = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        && value
            .split(',')
            .any(|candidate| candidate.trim() == etag || candidate.trim() == "*")
    {
        let mut response = StatusCode::NOT_MODIFIED.into_response();
        if let Ok(value) = HeaderValue::from_str(&etag) {
            response.headers_mut().insert(header::ETAG, value);
        }
        response
            .headers_mut()
            .insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
        return Ok(response);
    }

    let if_range_matches = headers
        .get(header::IF_RANGE)
        .and_then(|value| value.to_str().ok())
        .is_none_or(|value| value.trim() == etag);
    let requested = if if_range_matches {
        match headers
            .get(header::RANGE)
            .and_then(|value| value.to_str().ok())
        {
            Some(value) => match parse_range(value, total) {
                Ok(range) => Some(range),
                Err(()) => return Ok(range_not_satisfiable(total)),
            },
            None => None,
        }
    } else {
        None
    };

    let (status, start, length, content_range) = match requested {
        Some(range) => (
            StatusCode::PARTIAL_CONTENT,
            range.start,
            range.length(),
            Some(format!("bytes {}-{}/{}", range.start, range.end, total)),
        ),
        None => (StatusCode::OK, 0, total, None),
    };

    // The verified descriptor opened above is converted to the async reader; the
    // path is never reopened, so a concurrent replacement cannot splice bytes.
    let mut file = tokio::fs::File::from_std(std_file);
    if start > 0
        && let Err(error) = file.seek(std::io::SeekFrom::Start(start)).await
    {
        tracing::error!(error = %error, "stream seek failure");
        return Err(ApiError::internal("the asset could not be positioned"));
    }

    let mut response = Response::new(Body::from_stream(ReaderStream::new(file.take(length))));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(content_type(&location.media_format)),
    );
    if let Ok(value) = HeaderValue::from_str(&length.to_string()) {
        headers.insert(header::CONTENT_LENGTH, value);
    }
    if let Ok(value) = HeaderValue::from_str(&etag) {
        headers.insert(header::ETAG, value);
    }
    if let Some(range) = content_range
        && let Ok(value) = HeaderValue::from_str(&range)
    {
        headers.insert(header::CONTENT_RANGE, value);
    }
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=0, must-revalidate"),
    );
    Ok(response)
}

fn content_type(format: &str) -> &'static str {
    match format {
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "ogg" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        _ => "audio/mpeg",
    }
}

fn range_not_satisfiable(total: u64) -> Response {
    let mut response = (
        StatusCode::RANGE_NOT_SATISFIABLE,
        axum::Json(ErrorResponse {
            error: ErrorDetail {
                code: "range_not_satisfiable",
                message: "the requested byte range is not satisfiable".to_owned(),
                fields: Vec::new(),
            },
        }),
    )
        .into_response();
    if let Ok(value) = HeaderValue::from_str(&format!("bytes */{total}")) {
        response.headers_mut().insert(header::CONTENT_RANGE, value);
    }
    response
        .headers_mut()
        .insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    response
}

/// Parse one RFC 7233 `bytes=` range against the current object length.
///
/// Multiple ranges and malformed/unsatisfiable ranges are rejected; the caller
/// returns 416 instead of guessing.
pub fn parse_range(value: &str, total: u64) -> Result<ByteRange, ()> {
    let spec = value.trim().strip_prefix("bytes=").ok_or(())?;
    if spec.contains(',') || total == 0 {
        return Err(());
    }
    let (start, end) = spec.split_once('-').ok_or(())?;
    if start.is_empty() {
        let suffix: u64 = end.trim().parse().map_err(|_| ())?;
        if suffix == 0 {
            return Err(());
        }
        let length = suffix.min(total);
        return Ok(ByteRange {
            start: total - length,
            end: total - 1,
        });
    }
    let start: u64 = start.trim().parse().map_err(|_| ())?;
    if start >= total {
        return Err(());
    }
    let end = if end.trim().is_empty() {
        total - 1
    } else {
        end.trim().parse::<u64>().map_err(|_| ())?.min(total - 1)
    };
    if end < start {
        return Err(());
    }
    Ok(ByteRange { start, end })
}

fn api(state: &AppState) -> Result<&std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_bounded_and_inclusive() {
        assert_eq!(
            parse_range("bytes=0-9", 100),
            Ok(ByteRange { start: 0, end: 9 })
        );
        assert_eq!(
            parse_range("bytes=90-", 100),
            Ok(ByteRange { start: 90, end: 99 })
        );
        assert_eq!(
            parse_range("bytes=-10", 100),
            Ok(ByteRange { start: 90, end: 99 })
        );
        assert_eq!(
            parse_range("bytes=-1000", 100),
            Ok(ByteRange { start: 0, end: 99 })
        );
        assert_eq!(
            parse_range("bytes=0-1000", 100),
            Ok(ByteRange { start: 0, end: 99 })
        );
        assert!(parse_range("bytes=100-", 100).is_err());
        assert!(parse_range("bytes=9-1", 100).is_err());
        assert!(parse_range("bytes=0-1,3-4", 100).is_err());
        assert!(parse_range("items=0-1", 100).is_err());
        assert!(parse_range("bytes=-0", 100).is_err());
    }

    #[test]
    fn content_range_parses_probes_and_estimates_position() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_RANGE,
            HeaderValue::from_static("bytes 0-1/8000000"),
        );
        let probe = parse_content_range(&headers).expect("probe range");
        assert!(probe.is_tiny_probe());

        headers.insert(
            header::CONTENT_RANGE,
            HeaderValue::from_static("bytes 4000000-7999999/8000000"),
        );
        let mid = parse_content_range(&headers).expect("mid range");
        assert!(!mid.is_tiny_probe());
        assert_eq!(estimate_position_ms(Some(mid), Some(240_000)), 120_000);
        assert_eq!(estimate_position_ms(Some(mid), None), 0);
        assert_eq!(estimate_position_ms(None, Some(240_000)), 0);
    }
}
