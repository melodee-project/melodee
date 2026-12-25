//! Handwritten typed client for the pinned native API v1 surface used by C3.
//!
//! The OpenAPI artifact is authoritative; every path, parameter and required
//! response field below is taken from it. Unknown response fields are ignored
//! per the upstream compatibility policy, while missing required fields are a
//! contract error. The client never follows redirects, never disables TLS
//! verification and never sends a bearer token to a non-loopback HTTP origin.

use crate::{
    api::is_loopback,
    contract::{self, ContractVersion},
    error::{CliError, Result},
    io::read_limit,
    token::Token,
};
use reqwest::{
    Url,
    blocking::{Client, Response},
    header,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::time::Duration;

const JSON_LIMIT: u64 = 8 * 1024 * 1024;
const ADMIN_JSON_LIMIT: u64 = 64 * 1024 * 1024;
const ERROR_LIMIT: u64 = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Liveness {
    pub status: String,
    pub service: String,
    pub version: String,
}

impl Liveness {
    pub fn validate(&self) -> Result<()> {
        if self.status != "ok"
            || self.service != "melodee-api"
            || self.version.trim().is_empty()
            || self.version.chars().any(char::is_control)
        {
            return Err(CliError::contract(
                "unexpected liveness status, service or version",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub api_version: String,
    pub server_version: String,
    #[serde(default)]
    pub authentication: Vec<String>,
    pub max_page_size: u32,
    #[serde(default)]
    pub max_artwork_bytes: Option<u64>,
    pub range_streaming: bool,
    pub stream_validator: String,
    pub play_policy_revision: u64,
    pub play_minimum_played_ms: u64,
    pub play_minimum_fraction_basis_points: u32,
}

impl Capabilities {
    fn validate(&self) -> Result<u32> {
        let major = contract::parse_api_major(&self.api_version).ok_or_else(|| {
            CliError::contract("server capabilities returned an unparseable apiVersion")
        })?;
        if major != contract::API_MAJOR {
            return Err(CliError::contract(format!(
                "server API major {major} is incompatible with this client's major {}",
                contract::API_MAJOR
            )));
        }
        if self.max_page_size == 0 || self.max_page_size > 10_000 {
            return Err(CliError::contract(
                "server capabilities returned an invalid maxPageSize",
            ));
        }
        if self.max_artwork_bytes.is_some_and(|value| value == 0) {
            return Err(CliError::contract(
                "server capabilities returned an invalid maxArtworkBytes",
            ));
        }
        if self.server_version.chars().any(char::is_control) {
            return Err(CliError::contract(
                "server capabilities returned a control character",
            ));
        }
        Ok(self.max_page_size)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct OpenApiInfo {
    pub version: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OpenApiDocument {
    pub openapi: String,
    pub info: OpenApiInfo,
    #[serde(rename = "x-melodee-api-major", deserialize_with = "deserialize_major")]
    pub api_major: u32,
}

/// The published artifact encodes the major marker as a string (`"1"`), while a
/// future artifact may use an integer. Accept the published forms only.
fn deserialize_major<'de, D>(deserializer: D) -> std::result::Result<u32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Major {
        Number(u32),
        Text(String),
    }
    match Major::deserialize(deserializer)? {
        Major::Number(value) => Ok(value),
        Major::Text(value) => contract::parse_api_major(&value)
            .ok_or_else(|| serde::de::Error::custom("invalid API major marker")),
    }
}

#[derive(Debug, Clone)]
pub struct OpenApiProbe {
    pub document: OpenApiDocument,
    pub header_version: Option<String>,
    pub etag: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Artist {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub classification: String,
    pub original_year: i64,
    pub revision: i64,
    pub main_artist: Artist,
}

/// Track reference inside a Release membership (contract `TrackRef`).
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MembershipTrack {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Membership {
    pub id: String,
    pub disc_number: i64,
    pub position: i64,
    pub is_addition: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_title: Option<String>,
    pub track: MembershipTrack,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseDetail {
    #[serde(flatten)]
    pub release: Release,
    pub tracks: Vec<Membership>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub duration_ms: Option<i64>,
    pub favorite: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PreferredAsset {
    pub id: String,
    pub format: String,
    pub digest: String,
    pub playable: bool,
    pub stream_url: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackDetail {
    #[serde(flatten)]
    pub track: Track,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred_asset: Option<PreferredAsset>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    pub items: Vec<T>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct SearchResults {
    pub artists: Vec<Artist>,
    pub releases: Vec<Release>,
    pub tracks: Vec<Track>,
    /// Per-type continuation cursors; absent from older servers.
    #[serde(default)]
    pub next_cursors: SearchCursors,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchCursors {
    pub artists: Option<String>,
    pub releases: Option<String>,
    pub tracks: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Favorite {
    pub track_id: String,
    pub favorite: bool,
}

/// Started device authorization grant. The device code is a polling secret and
/// has no `Debug` implementation.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceStart {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

/// One issued device credential. The access token has no `Debug` output.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceToken {
    pub access_token: String,
    pub token_type: String,
    pub expires_in: u64,
    pub scopes: Vec<String>,
}

impl DeviceToken {
    pub fn token(&self) -> Result<Token> {
        Token::parse(&self.access_token)
    }
}

/// Native interactive session issued by magic-link confirmation or bootstrap.
/// The bearer has no `Debug` output.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeSession {
    pub token: String,
    pub token_type: String,
    pub expires_at_millis: u64,
    pub rotate_at_millis: u64,
    pub session_expires_at_millis: u64,
    pub account_id: String,
}

impl NativeSession {
    pub fn validate(&self) -> Result<crate::token::Token> {
        let token = crate::token::Token::parse(&self.token)?;
        if !self.token_type.eq_ignore_ascii_case("bearer") {
            return Err(CliError::contract(
                "native session response is not a Bearer credential",
            ));
        }
        if !is_uuid(&self.account_id)
            || self.expires_at_millis == 0
            || self.rotate_at_millis == 0
            || self.session_expires_at_millis <= self.rotate_at_millis
        {
            return Err(CliError::contract(
                "native session response has invalid account or deadline fields",
            ));
        }
        Ok(token)
    }
}

/// Native single-use refresh result. The previous credential is consumed.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeRefresh {
    pub access_token: String,
    pub token_type: String,
    pub expires_at_millis: u64,
    pub rotate_at_millis: u64,
    pub session_expires_at_millis: u64,
    #[serde(default)]
    pub account_id: Option<String>,
}

impl NativeRefresh {
    pub fn validate(&self) -> Result<crate::token::Token> {
        let token = crate::token::Token::parse(&self.access_token)?;
        if !self.token_type.eq_ignore_ascii_case("bearer")
            || self.expires_at_millis == 0
            || self.rotate_at_millis == 0
            || self.session_expires_at_millis <= self.rotate_at_millis
        {
            return Err(CliError::contract(
                "native refresh response has invalid fields",
            ));
        }
        if let Some(account_id) = &self.account_id
            && !is_uuid(account_id)
        {
            return Err(CliError::contract(
                "native refresh response has an invalid account id",
            ));
        }
        Ok(token)
    }
}

/// Poll outcome from the device token endpoint.
pub enum DevicePoll {
    Pending,
    SlowDown,
    Denied,
    Expired,
    Token(DeviceToken),
}

#[derive(Debug, Deserialize)]
struct ErrorEnvelope {
    error: ErrorBody,
}

#[derive(Debug, Deserialize)]
struct ErrorBody {
    code: String,
    message: String,
}

/// A connected client over one base URL and optional credential.
pub struct ApiClient {
    base: Url,
    token: Option<Token>,
    http: Client,
}

impl ApiClient {
    pub fn new(base: Url, token: Option<Token>, timeout_secs: u64) -> Result<Self> {
        if token.is_some() && base.scheme() == "http" && !is_loopback(&base) {
            return Err(CliError::config(
                "authenticated operations require HTTPS for non-loopback servers",
            ));
        }
        let http = crate::tls::client(timeout_secs).map_err(CliError::transport)?;
        Ok(Self { base, token, http })
    }

    fn endpoint(&self, path: &str) -> Result<Url> {
        self.base
            .join(path)
            .map_err(|_| CliError::config("cannot construct API URL"))
    }

    fn endpoint_id(&self, prefix: &str, id: &str) -> Result<Url> {
        validate_id(id)?;
        let mut url = self.endpoint(prefix)?;
        url.path_segments_mut()
            .map_err(|_| CliError::config("cannot construct API path"))?
            .push(id);
        Ok(url)
    }

    fn favorite_url(&self, id: &str) -> Result<Url> {
        validate_id(id)?;
        let mut url = self.endpoint("api/v1/tracks")?;
        {
            let mut segments = url
                .path_segments_mut()
                .map_err(|_| CliError::config("cannot construct API path"))?;
            segments.push(id);
            segments.push("favorite");
        }
        Ok(url)
    }

    fn send(&self, method: reqwest::Method, url: Url, auth: bool) -> Result<Response> {
        self.send_body(method, url, auth, None)
    }

    fn send_body(
        &self,
        method: reqwest::Method,
        url: Url,
        auth: bool,
        body: Option<&Value>,
    ) -> Result<Response> {
        if auth && self.token.is_none() {
            return Err(CliError::config(format!(
                "this command requires an authentication credential; run `melodee auth login`, set {}, or pass --token-file",
                crate::token::TOKEN_ENV
            )));
        }
        let mut request = self
            .http
            .request(method, url)
            .header(header::ACCEPT, "application/json");
        if auth {
            let token = self.token.as_ref().expect("checked above");
            request = request.bearer_auth(token.expose());
        }
        if let Some(body) = body {
            let payload = serde_json::to_vec(body)
                .map_err(|_| CliError::contract("cannot serialize the request body"))?;
            request = request
                .header(header::CONTENT_TYPE, "application/json")
                .body(payload);
        }
        request.send().map_err(|_| {
            CliError::transport("API request failed (check URL, TLS, connectivity and timeout)")
        })
    }

    fn json<T: DeserializeOwned>(&self, url: Url, auth: bool) -> Result<T> {
        let response = self.send(reqwest::Method::GET, url, auth)?;
        let bytes = self.success_body(response)?;
        serde_json::from_slice(&bytes)
            .map_err(|_| CliError::contract("response does not match the pinned API contract"))
    }

    fn json_mutation<T: DeserializeOwned>(&self, method: reqwest::Method, url: Url) -> Result<T> {
        let response = self.send(method, url, true)?;
        let bytes = self.success_body(response)?;
        serde_json::from_slice(&bytes)
            .map_err(|_| CliError::contract("response does not match the pinned API contract"))
    }

    /// Execute an administrative JSON request, preserving the server error
    /// contract and retaining a larger bound for aggregate reports.
    pub(crate) fn admin_request(
        &self,
        method: &str,
        path: &str,
        query: &[(String, String)],
        body: Option<&Value>,
    ) -> Result<Value> {
        self.admin_request_headers(method, path, query, body, &[])
    }

    /// Execute an administrative JSON request with explicit request headers
    /// (for example `Idempotency-Key`). Header values are supplied by the
    /// command layer and never logged.
    pub(crate) fn admin_request_headers(
        &self,
        method: &str,
        path: &str,
        query: &[(String, String)],
        body: Option<&Value>,
        headers: &[(&str, &str)],
    ) -> Result<Value> {
        let response =
            self.admin_response_headers(method, path, query, body, "application/json", headers)?;
        let status = response.status();
        if status == reqwest::StatusCode::NO_CONTENT {
            return Ok(Value::Null);
        }
        let content_type = content_type(&response);
        let request_id = request_id(&response);
        let bytes = read_limit(response, ADMIN_JSON_LIMIT)
            .map_err(|_| CliError::contract("administrative response exceeds the client limit"))?;
        if bytes.is_empty() {
            return Ok(Value::Null);
        }
        if !content_type {
            return Err(CliError::contract(format!(
                "administrative response is not application/json (HTTP {})",
                status.as_u16()
            )));
        }
        serde_json::from_slice(&bytes).map_err(|_| {
            let _ = (status, request_id);
            CliError::contract("administrative response does not match the published contract")
        })
    }

    /// Fetch a bounded binary administrative response (for example a transient
    /// review-only artwork preview).
    pub(crate) fn admin_binary(&self, path: &str, accept: &str) -> Result<Vec<u8>> {
        let response = self.admin_response_headers("GET", path, &[], None, accept, &[])?;
        let frames = read_limit(response, 10 * 1024 * 1024)
            .map_err(|_| CliError::contract("binary response exceeds the client limit"))?;
        if frames.is_empty() {
            return Err(CliError::contract("binary response was empty"));
        }
        Ok(frames)
    }

    /// Execute a request with explicit headers whose success body is empty
    /// (`204`) or ignored.
    pub(crate) fn admin_response_headers(
        &self,
        method: &str,
        path: &str,
        query: &[(String, String)],
        body: Option<&Value>,
        accept: &str,
        headers: &[(&str, &str)],
    ) -> Result<Response> {
        let method = reqwest::Method::from_bytes(method.as_bytes())
            .map_err(|_| CliError::config("invalid HTTP method"))?;
        let mut url = self.endpoint(path)?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let mut request = self
            .http
            .request(method, url)
            .header(header::ACCEPT, accept);
        for (name, value) in headers {
            let name = reqwest::header::HeaderName::from_bytes(name.as_bytes())
                .map_err(|_| CliError::config("invalid request header name"))?;
            let value = reqwest::header::HeaderValue::from_str(value)
                .map_err(|_| CliError::config("invalid request header value"))?;
            request = request.header(name, value);
        }
        if let Some(token) = self.token.as_ref() {
            request = request.bearer_auth(token.expose());
        }
        if let Some(body) = body {
            let payload = serde_json::to_vec(body)
                .map_err(|_| CliError::contract("cannot serialize the request body"))?;
            request = request
                .header(header::CONTENT_TYPE, "application/json")
                .body(payload);
        }
        let response = request.send().map_err(|_| {
            CliError::transport("API request failed (check URL, TLS, connectivity and timeout)")
        })?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let request_id = request_id(&response);
            let bytes = read_limit(response, ERROR_LIMIT)
                .map_err(|_| CliError::contract("administrative error exceeds the client limit"))?;
            return Err(server_error(status, &bytes, request_id));
        }
        Ok(response)
    }

    /// Open a streaming response (report CSV or SSE). The normal client timeout
    /// is deliberately not applied to a long-lived event stream; callers still
    /// get connect/send errors and bound their own consumption.
    pub(crate) fn admin_stream(
        &self,
        path: &str,
        query: &[(String, String)],
        accept: &str,
    ) -> Result<Response> {
        let mut url = self.endpoint(path)?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let token = self.token.as_ref().ok_or_else(|| {
            CliError::config("streaming operation requires an authentication credential")
        })?;
        let response = self
            .http
            .get(url)
            .header(header::ACCEPT, accept)
            .bearer_auth(token.expose())
            .timeout(Duration::from_secs(24 * 60 * 60))
            .send()
            .map_err(|_| CliError::transport("streaming request failed"))?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let request_id = request_id(&response);
            let bytes = read_limit(response, ERROR_LIMIT)
                .map_err(|_| CliError::contract("stream error exceeds the client limit"))?;
            return Err(server_error(status, &bytes, request_id));
        }
        Ok(response)
    }

    /// Open a streaming response on a public, unauthenticated route. It is used
    /// only for recipient share views and streamed public Track bytes.
    pub(crate) fn public_stream(
        &self,
        path: &str,
        query: &[(String, String)],
        accept: &str,
    ) -> Result<Response> {
        let mut url = self.endpoint(path)?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let response = self
            .http
            .get(url)
            .header(header::ACCEPT, accept)
            .timeout(Duration::from_secs(24 * 60 * 60))
            .send()
            .map_err(|_| CliError::transport("public stream request failed"))?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let request_id = request_id(&response);
            let bytes = read_limit(response, ERROR_LIMIT)
                .map_err(|_| CliError::contract("public stream error exceeds the client limit"))?;
            return Err(server_error(status, &bytes, request_id));
        }
        Ok(response)
    }

    /// Upload a bounded raw body (used by admin artwork upload).
    pub(crate) fn admin_upload(
        &self,
        path: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<Value> {
        let url = self.endpoint(path)?;
        let token = self.token.as_ref().ok_or_else(|| {
            CliError::config("artwork upload requires an authentication credential")
        })?;
        let response = self
            .http
            .post(url)
            .header(header::ACCEPT, "application/json")
            .header(header::CONTENT_TYPE, content_type)
            .bearer_auth(token.expose())
            .body(bytes)
            .send()
            .map_err(|_| CliError::transport("artwork upload failed"))?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let request_id = request_id(&response);
            let bytes = read_limit(response, ERROR_LIMIT)
                .map_err(|_| CliError::contract("artwork error exceeds the client limit"))?;
            return Err(server_error(status, &bytes, request_id));
        }
        let bytes = read_limit(response, ADMIN_JSON_LIMIT)
            .map_err(|_| CliError::contract("artwork response exceeds the client limit"))?;
        serde_json::from_slice(&bytes)
            .map_err(|_| CliError::contract("artwork response does not match the contract"))
    }

    /// Upload one bounded multipart file field (used by admin sidecar inspection).
    pub(crate) fn admin_upload_multipart(
        &self,
        path: &str,
        field: &str,
        filename: &str,
        bytes: Vec<u8>,
    ) -> Result<Value> {
        let url = self.endpoint(path)?;
        let token = self.token.as_ref().ok_or_else(|| {
            CliError::config("sidecar inspection requires an authentication credential")
        })?;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let boundary = format!("----melodee-{:x}-{nanos:x}", std::process::id());
        let mut body = Vec::with_capacity(bytes.len() + 512);
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!(
                "Content-Disposition: form-data; name=\"{field}\"; filename=\"{filename}\"\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(b"Content-Type: application/octet-stream\r\n\r\n");
        body.extend_from_slice(&bytes);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        let response = self
            .http
            .post(url)
            .header(header::ACCEPT, "application/json")
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .bearer_auth(token.expose())
            .body(body)
            .send()
            .map_err(|_| CliError::transport("sidecar inspection upload failed"))?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let request_id = request_id(&response);
            let bytes = read_limit(response, ERROR_LIMIT).map_err(|_| {
                CliError::contract("sidecar inspection error exceeds the client limit")
            })?;
            return Err(server_error(status, &bytes, request_id));
        }
        let bytes = read_limit(response, ADMIN_JSON_LIMIT).map_err(|_| {
            CliError::contract("sidecar inspection response exceeds the client limit")
        })?;
        serde_json::from_slice(&bytes).map_err(|_| {
            CliError::contract("sidecar inspection response does not match the contract")
        })
    }

    pub(crate) fn artwork_request(
        &self,
        path: &str,
        accept: &str,
        if_none_match: Option<&str>,
    ) -> Result<Response> {
        let url = self.endpoint(path)?;
        let mut request = self.http.get(url).header(header::ACCEPT, accept);
        if let Some(validator) = if_none_match {
            request = request.header(header::IF_NONE_MATCH, validator);
        }
        let response = request
            .send()
            .map_err(|_| CliError::transport("artwork request failed"))?;
        let status = response.status();
        if status == reqwest::StatusCode::OK || status == reqwest::StatusCode::NOT_MODIFIED {
            return Ok(response);
        }
        let status = status.as_u16();
        let request_id = request_id(&response);
        let bytes = read_limit(response, ERROR_LIMIT)
            .map_err(|_| CliError::contract("artwork error exceeds the client limit"))?;
        Err(server_error(status, &bytes, request_id))
    }

    /// Request one immutable public artwork variant. The operation is
    /// unauthenticated, returns `image/jpeg`, and may answer `304` for a
    /// matching `If-None-Match` validator.
    pub(crate) fn artwork_variant(
        &self,
        path: &str,
        if_none_match: Option<&str>,
    ) -> Result<Response> {
        self.artwork_request(path, "image/jpeg", if_none_match)
    }

    fn success_body(&self, response: Response) -> Result<Vec<u8>> {
        let status = response.status();
        let request_id = request_id(&response);
        let content_type = content_type(&response);
        let limit = if status.is_success() {
            JSON_LIMIT
        } else {
            ERROR_LIMIT
        };
        let bytes = read_limit(response, limit)
            .map_err(|_| CliError::contract("server response exceeds the bounded client limit"))?;
        if !status.is_success() {
            return Err(server_error(status.as_u16(), &bytes, request_id));
        }
        if !content_type {
            return Err(CliError::contract(
                "server response is not application/json",
            ));
        }
        Ok(bytes)
    }

    pub fn liveness(&self) -> Result<Liveness> {
        let url = self.endpoint("healthz")?;
        let live: Liveness = self.json(url, false)?;
        live.validate()?;
        Ok(live)
    }

    pub fn openapi(&self) -> Result<OpenApiProbe> {
        let url = self.endpoint(contract::OPENAPI_PATH)?;
        let response = self.send(reqwest::Method::GET, url, false)?;
        let status = response.status();
        let request_id = request_id(&response);
        let version_header = response
            .headers()
            .get("x-melodee-api-version")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let etag = response
            .headers()
            .get(header::ETAG)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let content_type_ok = content_type(&response);
        let bytes = read_limit(response, JSON_LIMIT)
            .map_err(|_| CliError::contract("OpenAPI response exceeds the client limit"))?;
        if !status.is_success() {
            return Err(server_error(status.as_u16(), &bytes, request_id));
        }
        if !content_type_ok {
            return Err(CliError::contract(
                "OpenAPI response is not application/json",
            ));
        }
        let document: OpenApiDocument = serde_json::from_slice(&bytes)
            .map_err(|_| CliError::contract("server OpenAPI document is malformed"))?;
        if document.openapi != "3.1.0" {
            return Err(CliError::contract(format!(
                "unsupported OpenAPI version {}",
                document.openapi
            )));
        }
        let version = ContractVersion::parse(&document.info.version).ok_or_else(|| {
            CliError::contract("server OpenAPI info.version is not MAJOR.MINOR.PATCH")
        })?;
        contract::ensure_compatible(&version).map_err(CliError::contract)?;
        if document.api_major != version.major {
            return Err(CliError::contract(
                "OpenAPI major marker disagrees with info.version",
            ));
        }
        if let Some(header_version) = &version_header
            && header_version != &document.info.version
        {
            return Err(CliError::contract(
                "X-Melodee-API-Version disagrees with OpenAPI info.version",
            ));
        }
        Ok(OpenApiProbe {
            document,
            header_version: version_header,
            etag,
        })
    }

    /// Retrieve the effective principal, capabilities and delegated scopes
    /// for the currently authenticated session or automation token.
    pub fn principal(&self) -> Result<Value> {
        let url = self.endpoint("api/v1/auth/principal")?;
        self.json(url, true)
    }

    pub fn capabilities(&self) -> Result<Capabilities> {
        let url = self.endpoint(contract::CAPABILITIES_PATH)?;
        let capabilities: Capabilities = self.json(url, true)?;
        capabilities.validate()?;
        Ok(capabilities)
    }

    /// Authenticate and verify the server major before a catalog operation.
    pub fn connect(&self) -> Result<Capabilities> {
        self.capabilities()
    }

    pub fn search(
        &self,
        query: &str,
        kind: Option<&str>,
        cursor: Option<&str>,
        limit: Option<u32>,
        max: u32,
    ) -> Result<SearchResults> {
        let limit = validate_limit(limit, max)?;
        let mut url = self.endpoint("api/v1/search")?;
        url.query_pairs_mut()
            .append_pair("q", query)
            .append_pair("limit", &limit.to_string());
        if let Some(kind) = kind {
            url.query_pairs_mut().append_pair("type", kind);
        }
        if let Some(cursor) = cursor {
            url.query_pairs_mut().append_pair("cursor", cursor);
        }
        self.json(url, true)
    }

    pub fn artists(
        &self,
        limit: Option<u32>,
        cursor: Option<&str>,
        max: u32,
    ) -> Result<Page<Artist>> {
        let url = page_url(self.endpoint("api/v1/artists")?, limit, cursor, max)?;
        self.json(url, true)
    }

    /// Show one Artist with aliases and a bounded Release page.
    pub fn artist_detail(
        &self,
        id: &str,
        limit: Option<u32>,
        cursor: Option<&str>,
        max: u32,
    ) -> Result<Value> {
        let url = self.endpoint_id("api/v1/artists", id)?;
        self.json(page_url(url, limit, cursor, max)?, true)
    }

    pub fn releases(
        &self,
        limit: Option<u32>,
        cursor: Option<&str>,
        max: u32,
    ) -> Result<Page<Release>> {
        let url = page_url(self.endpoint("api/v1/releases")?, limit, cursor, max)?;
        self.json(url, true)
    }

    pub fn tracks(
        &self,
        limit: Option<u32>,
        cursor: Option<&str>,
        max: u32,
    ) -> Result<Page<Track>> {
        let url = page_url(self.endpoint("api/v1/tracks")?, limit, cursor, max)?;
        self.json(url, true)
    }

    pub fn release(&self, id: &str) -> Result<ReleaseDetail> {
        let url = self.endpoint_id("api/v1/releases", id)?;
        self.json(url, true)
    }

    pub fn track(&self, id: &str) -> Result<TrackDetail> {
        let url = self.endpoint_id("api/v1/tracks", id)?;
        self.json(url, true)
    }

    pub fn favorite(&self, id: &str) -> Result<Favorite> {
        let url = self.favorite_url(id)?;
        self.json(url, true)
    }

    pub fn list_favorites(
        &self,
        limit: Option<u32>,
        cursor: Option<&str>,
        max: u32,
    ) -> Result<Page<Track>> {
        let url = page_url(self.endpoint("api/v1/favorites")?, limit, cursor, max)?;
        self.json(url, true)
    }

    pub fn start_device(&self, client_id: &str, scopes: &[String]) -> Result<DeviceStart> {
        let url = self.endpoint("api/v1/auth/device/code")?;
        let body = serde_json::json!({"clientId": client_id, "scopes": scopes});
        let response = self.send_body(reqwest::Method::POST, url, false, Some(&body))?;
        let bytes = self.success_body(response)?;
        let started: DeviceStart = serde_json::from_slice(&bytes)
            .map_err(|_| CliError::contract("device authorization response is malformed"))?;
        if started.device_code.is_empty()
            || started.user_code.is_empty()
            || started.verification_uri.chars().any(char::is_control)
            || started.expires_in == 0
            || started.interval == 0
        {
            return Err(CliError::contract(
                "device authorization response has invalid fields",
            ));
        }
        Ok(started)
    }

    pub fn poll_device(&self, client_id: &str, device_code: &str) -> Result<DevicePoll> {
        let url = self.endpoint("api/v1/auth/device/token")?;
        let body = serde_json::json!({"clientId": client_id, "deviceCode": device_code});
        let response = self.send_body(reqwest::Method::POST, url, false, Some(&body))?;
        let status = response.status();
        let request_id = request_id(&response);
        let content_type_ok = content_type(&response);
        let limit = if status.is_success() {
            JSON_LIMIT
        } else {
            ERROR_LIMIT
        };
        let bytes = read_limit(response, limit)
            .map_err(|_| CliError::contract("device response exceeds the client limit"))?;
        if !status.is_success() {
            let error = server_error(status.as_u16(), &bytes, request_id);
            return match error.server_code.as_deref() {
                Some("authorization_pending") => Ok(DevicePoll::Pending),
                Some("slow_down") => Ok(DevicePoll::SlowDown),
                Some("access_denied") => Ok(DevicePoll::Denied),
                Some("expired_token") => Ok(DevicePoll::Expired),
                _ => Err(error),
            };
        }
        if !content_type_ok {
            return Err(CliError::contract(
                "device token response is not application/json",
            ));
        }
        let token: DeviceToken = serde_json::from_slice(&bytes)
            .map_err(|_| CliError::contract("device token response is malformed"))?;
        if !token.token_type.eq_ignore_ascii_case("bearer")
            || token.expires_in == 0
            || token.scopes.is_empty()
        {
            return Err(CliError::contract(
                "device token response has invalid fields",
            ));
        }
        token.token()?;
        Ok(DevicePoll::Token(token))
    }

    pub fn revoke_self(&self) -> Result<()> {
        let url = self.endpoint("api/v1/auth/automation-tokens/self")?;
        let response = self.send(reqwest::Method::DELETE, url, true)?;
        let status = response.status();
        let request_id = request_id(&response);
        let bytes = read_limit(response, ERROR_LIMIT)
            .map_err(|_| CliError::contract("revocation response exceeds the client limit"))?;
        if status == reqwest::StatusCode::NO_CONTENT {
            return Ok(());
        }
        Err(server_error(status.as_u16(), &bytes, request_id))
    }

    /// Request a magic link. The response is deliberately generic; the raw link
    /// is delivered by the server's configured email channel and never returned.
    pub fn request_magic_link(&self, email: &str) -> Result<Value> {
        let url = self.endpoint("api/v1/auth/magic-links")?;
        let response = self.send_body(
            reqwest::Method::POST,
            url,
            false,
            Some(&serde_json::json!({"email": email})),
        )?;
        let bytes = self.success_body(response)?;
        serde_json::from_slice(&bytes)
            .map_err(|_| CliError::contract("magic-link response is malformed"))
    }

    /// Confirm a one-time magic-link token as a native client. The request
    /// deliberately sends no browser `Origin`/`Sec-Fetch-*` headers, so the API
    /// returns the native bearer session instead of cookies.
    pub fn confirm_magic_link(&self, token: &str, binding: Option<&str>) -> Result<NativeSession> {
        let url = self.endpoint("api/v1/auth/magic-links/confirm")?;
        let mut body = serde_json::json!({"token": token});
        if let Some(binding) = binding {
            body["binding"] = serde_json::json!(binding);
        }
        let response = self.send_body(reqwest::Method::POST, url, false, Some(&body))?;
        let bytes = self.success_body(response)?;
        let session: NativeSession = serde_json::from_slice(&bytes)
            .map_err(|_| CliError::contract("magic-link confirmation is malformed"))?;
        session.validate()?;
        Ok(session)
    }

    /// Accept a one-time account invitation and return the issued native session.
    pub fn accept_invitation(&self, token: &str) -> Result<NativeSession> {
        let url = self.endpoint("api/v1/auth/invitations/accept")?;
        let response = self.send_body(
            reqwest::Method::POST,
            url,
            false,
            Some(&serde_json::json!({"token": token})),
        )?;
        let bytes = self.success_body(response)?;
        let session: NativeSession = serde_json::from_slice(&bytes)
            .map_err(|_| CliError::contract("invitation acceptance is malformed"))?;
        session.validate()?;
        Ok(session)
    }

    /// Rotate a native interactive session credential. The presented credential
    /// is consumed; a replay is an authentication failure.
    pub fn refresh_session(&self, token: &Token) -> Result<NativeRefresh> {
        let url = self.endpoint("api/v1/auth/refresh")?;
        let response = self.send_body(
            reqwest::Method::POST,
            url,
            false,
            Some(&serde_json::json!({"refreshToken": token.expose()})),
        )?;
        let status = response.status();
        let bytes = self.success_body(response)?;
        if !status.is_success() {
            return Err(CliError::contract("session refresh failed"));
        }
        let refreshed: NativeRefresh = serde_json::from_slice(&bytes)
            .map_err(|_| CliError::contract("session refresh response is malformed"))?;
        refreshed.validate()?;
        Ok(refreshed)
    }

    /// End an interactive session through the published logout route.
    pub fn logout_session(&self) -> Result<()> {
        let url = self.endpoint("api/v1/auth/logout")?;
        let response = self.send(reqwest::Method::POST, url, true)?;
        let status = response.status();
        let request_id = request_id(&response);
        let bytes = read_limit(response, ERROR_LIMIT)
            .map_err(|_| CliError::contract("logout response exceeds the client limit"))?;
        if status.is_success() || status == reqwest::StatusCode::NO_CONTENT {
            return Ok(());
        }
        Err(server_error(status.as_u16(), &bytes, request_id))
    }

    /// Unauthenticated authentication-capability discovery.
    pub fn auth_capabilities(&self) -> Result<Value> {
        let url = self.endpoint("api/v1/auth/capabilities")?;
        self.json(url, false)
    }

    pub fn set_favorite(&self, id: &str, favorite: bool) -> Result<Favorite> {
        let method = if favorite {
            reqwest::Method::PUT
        } else {
            reqwest::Method::DELETE
        };
        self.json_mutation(method, self.favorite_url(id)?)
    }
}

fn is_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (index, byte) in bytes.iter().enumerate() {
        let hyphen = matches!(index, 8 | 13 | 18 | 23);
        if hyphen {
            if *byte != b'-' {
                return false;
            }
        } else if !byte.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

pub(crate) fn validate_id(id: &str) -> Result<()> {
    if !is_uuid(id) {
        return Err(CliError::input(
            "identifier must be a canonical UUID public identifier",
        ));
    }
    Ok(())
}

fn validate_limit(limit: Option<u32>, max: u32) -> Result<u32> {
    let limit = limit.unwrap_or(25);
    if limit == 0 || limit > max {
        return Err(CliError::input(format!(
            "limit must be between 1 and {max}"
        )));
    }
    Ok(limit)
}

fn page_url(mut url: Url, limit: Option<u32>, cursor: Option<&str>, max: u32) -> Result<Url> {
    let limit = validate_limit(limit, max)?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("limit", &limit.to_string());
        if let Some(cursor) = cursor {
            if cursor.is_empty() || cursor.len() > 512 || cursor.chars().any(char::is_control) {
                return Err(CliError::input(
                    "cursor must be 1–512 characters without control characters",
                ));
            }
            query.append_pair("cursor", cursor);
        }
    }
    Ok(url)
}

fn request_id(response: &Response) -> Option<String> {
    response
        .headers()
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .filter(|value| !value.is_empty() && value.len() <= 128)
        .map(str::to_owned)
}

fn content_type(response: &Response) -> bool {
    response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value
                .split(';')
                .next()
                .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("application/json"))
        })
}

fn server_error(status: u16, body: &[u8], request_id: Option<String>) -> CliError {
    if let Ok(ErrorEnvelope { error }) = serde_json::from_slice::<ErrorEnvelope>(body) {
        let message = bounded_message(&error.message);
        return CliError::server(status, error.code, message, request_id);
    }
    CliError::server(
        status,
        format!("http_{status}"),
        format!("server returned HTTP {status}"),
        request_id,
    )
}

fn bounded_message(value: &str) -> String {
    let mut out = String::new();
    for character in value.chars().take(1024) {
        if character.is_control() {
            out.push(' ');
        } else {
            out.push(character);
        }
    }
    if value.chars().count() > 1024 {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn additive_fields_are_ignored_and_missing_required_fields_fail() {
        let track: Track = serde_json::from_str(
            r#"{"id":"t","title":"T","favorite":true,"unknownAdditive":"future"}"#,
        )
        .unwrap();
        assert_eq!(track.id, "t");
        assert!(track.favorite);
        assert!(
            serde_json::from_str::<Track>(r#"{"id":"t","title":"T"}"#).is_err(),
            "missing required favorite must fail"
        );
    }

    #[test]
    fn membership_uses_track_ref_and_ignores_additive_fields() {
        let membership: Membership = serde_json::from_str(
            r#"{"id":"m","discNumber":1,"position":2,"isAddition":true,"displayTitle":"X","futureAdditive":true,"track":{"id":"t","title":"T","futureTrackField":true}}"#,
        )
        .unwrap();
        assert_eq!(membership.track.id, "t");
        assert_eq!(membership.track.title, "T");
        assert_eq!(membership.display_title.as_deref(), Some("X"));
    }

    #[test]
    fn public_identifiers_are_uuid_shaped_and_never_internal_keys() {
        assert!(is_uuid("01a2293f-630d-772f-b62f-858e702aa2fc"));
        assert!(is_uuid("01A2293F-630D-772F-B62F-858E702AA2FC"));
        assert!(!is_uuid("1"));
        assert!(!is_uuid("01a2293f630d772fb62f858e702aa2fc"));
        assert!(!is_uuid("01a2293f-630d-772f-b62f-858e702aa2fz"));
        assert!(validate_id("01a2293f-630d-772f-b62f-858e702aa2fc").is_ok());
        assert!(validate_id("../a?b#c").is_err());
        assert!(validate_id("42").is_err());
    }

    #[test]
    fn release_detail_flattens_the_release_and_keeps_membership_order() {
        let detail: ReleaseDetail = serde_json::from_str(
            r#"{"id":"r","title":"R","kind":"real","classification":"studio","originalYear":2001,"revision":1,"mainArtist":{"id":"a","name":"A"},"tracks":[{"id":"m1","discNumber":1,"position":1,"isAddition":false,"track":{"id":"t","title":"One"}},{"id":"m2","discNumber":1,"position":2,"isAddition":false,"track":{"id":"t","title":"One"}}]}"#,
        )
        .unwrap();
        assert_eq!(detail.release.id, "r");
        assert_eq!(detail.tracks.len(), 2);
        assert_eq!(detail.tracks[0].track.title, detail.tracks[1].track.title);
    }

    #[test]
    fn limits_and_cursors_are_bounded() {
        assert_eq!(validate_limit(None, 100).unwrap(), 25);
        assert_eq!(validate_limit(Some(100), 100).unwrap(), 100);
        assert!(validate_limit(Some(0), 100).is_err());
        assert!(validate_limit(Some(101), 100).is_err());
        let base = Url::parse("http://127.0.0.1:1/").unwrap();
        assert!(page_url(base.clone(), Some(10), Some("abc"), 100).is_ok());
        assert!(page_url(base.clone(), Some(10), Some(""), 100).is_err());
        assert!(page_url(base, Some(10), Some(&"x".repeat(513)), 100).is_err());
    }

    #[test]
    fn server_errors_preserve_code_status_and_correlation_id() {
        let error = server_error(
            403,
            br#"{"error":{"code":"forbidden","message":"scope denied"}}"#,
            Some("req-1".to_owned()),
        );
        assert_eq!(error.code, "AUTH_ERROR");
        assert_eq!(error.exit, 6);
        assert_eq!(error.server_code.as_deref(), Some("forbidden"));
        assert_eq!(error.http_status, Some(403));
        assert_eq!(error.request_id.as_deref(), Some("req-1"));
    }

    #[test]
    fn capabilities_reject_wrong_major_and_invalid_page_bound() {
        let capabilities = Capabilities {
            api_version: "v2".to_owned(),
            server_version: "1".to_owned(),
            authentication: vec!["bearer".to_owned()],
            max_page_size: 100,
            max_artwork_bytes: Some(52_428_800),
            range_streaming: true,
            stream_validator: "sha256".to_owned(),
            play_policy_revision: 1,
            play_minimum_played_ms: 1,
            play_minimum_fraction_basis_points: 1,
        };
        assert!(capabilities.validate().is_err());
        let mut valid = capabilities.clone();
        valid.api_version = "v1".to_owned();
        assert!(valid.validate().is_ok());
        valid.max_page_size = 0;
        assert!(valid.validate().is_err());
    }
}

#[cfg(test)]
mod url_encoding_tests {
    use super::*;

    #[test]
    fn opaque_identifiers_and_queries_are_percent_encoded() {
        let base = Url::parse("http://127.0.0.1:1/").unwrap();
        let mut url = base.join("api/v1/tracks").unwrap();
        url.path_segments_mut().unwrap().push("../a?b#c");
        assert_eq!(
            url.as_str(),
            "http://127.0.0.1:1/api/v1/tracks/..%2Fa%3Fb%23c"
        );
        let mut search = base.join("api/v1/search").unwrap();
        search
            .query_pairs_mut()
            .append_pair("q", "This is \"SPECIAL\" & 夜の道?");
        assert_eq!(
            search.as_str(),
            "http://127.0.0.1:1/api/v1/search?q=This+is+%22SPECIAL%22+%26+%E5%A4%9C%E3%81%AE%E9%81%93%3F"
        );
    }
}
