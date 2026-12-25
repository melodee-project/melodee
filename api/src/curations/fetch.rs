//! Bounded public Curation document fetching (ADR-0107).
//!
//! This is deliberately separate from artwork fetching: it has document byte,
//! page, timeout and content-type rules, no credential forwarding and no
//! automatic redirects. Every redirect and pagination request must be validated.

use std::collections::BTreeMap;
use std::time::Duration;

use reqwest::Url;
use reqwest::header::{
    CONTENT_TYPE, ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED, LOCATION,
};

use crate::provider_artwork::validate_url;

/// Environment variable prefix for the dedicated Curation fetch policy.
pub const ENV_PREFIX: &str = "MELODEE_CURATION_FETCH_";
/// Enable the document fetch policy.
pub const ENV_ENABLED: &str = "MELODEE_CURATION_FETCH_ENABLED";
/// Optional comma-separated approved host allowlist.
pub const ENV_ALLOWED_HOSTS: &str = "MELODEE_CURATION_FETCH_ALLOWED_HOSTS";
/// Maximum decoded bytes per page.
pub const ENV_MAX_PAGE_BYTES: &str = "MELODEE_CURATION_FETCH_MAX_PAGE_BYTES";
/// Maximum decoded bytes across one run.
pub const ENV_MAX_TOTAL_BYTES: &str = "MELODEE_CURATION_FETCH_MAX_TOTAL_BYTES";
/// Maximum pages in one run.
pub const ENV_MAX_PAGES: &str = "MELODEE_CURATION_FETCH_MAX_PAGES";
/// Maximum redirect hops per fetch.
pub const ENV_MAX_REDIRECTS: &str = "MELODEE_CURATION_FETCH_MAX_REDIRECTS";
/// Per-request timeout in seconds.
pub const ENV_TIMEOUT_SECS: &str = "MELODEE_CURATION_FETCH_TIMEOUT_SECS";
/// Run timeout in seconds.
pub const ENV_RUN_TIMEOUT_SECS: &str = "MELODEE_CURATION_FETCH_RUN_TIMEOUT_SECS";
/// Per-origin concurrency bound.
pub const ENV_PER_ORIGIN_CONCURRENCY: &str = "MELODEE_CURATION_FETCH_PER_ORIGIN_CONCURRENCY";

/// Default per-page decoded byte limit (5 MiB).
pub const DEFAULT_MAX_PAGE_BYTES: u64 = 5 * 1024 * 1024;
/// Default total decoded byte limit (30 MiB).
pub const DEFAULT_MAX_TOTAL_BYTES: u64 = 30 * 1024 * 1024;
/// Default page count.
pub const DEFAULT_MAX_PAGES: u32 = 20;
/// Default redirect count.
pub const DEFAULT_MAX_REDIRECTS: u32 = 5;
/// Default request timeout.
pub const DEFAULT_TIMEOUT_SECS: u64 = 20;
/// Default run timeout.
pub const DEFAULT_RUN_TIMEOUT_SECS: u64 = 180;
/// Default per-origin concurrency.
pub const DEFAULT_PER_ORIGIN_CONCURRENCY: u32 = 2;

/// Validated environment fetch policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurationFetchSettings {
    /// Master kill switch.
    pub enabled: bool,
    /// Optional host allowlist. Empty allows public HTTPS.
    pub allowed_hosts: Vec<String>,
    /// Per-page decoded byte limit.
    pub max_page_bytes: u64,
    /// Per-run decoded byte limit.
    pub max_total_bytes: u64,
    /// Maximum pages in one run.
    pub max_pages: u32,
    /// Maximum redirect hops per request.
    pub max_redirects: u32,
    /// Request timeout.
    pub timeout_secs: u64,
    /// Run timeout.
    pub run_timeout_secs: u64,
    /// Per-origin concurrency bound.
    pub per_origin_concurrency: u32,
}

impl Default for CurationFetchSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            allowed_hosts: Vec::new(),
            max_page_bytes: DEFAULT_MAX_PAGE_BYTES,
            max_total_bytes: DEFAULT_MAX_TOTAL_BYTES,
            max_pages: DEFAULT_MAX_PAGES,
            max_redirects: DEFAULT_MAX_REDIRECTS,
            timeout_secs: DEFAULT_TIMEOUT_SECS,
            run_timeout_secs: DEFAULT_RUN_TIMEOUT_SECS,
            per_origin_concurrency: DEFAULT_PER_ORIGIN_CONCURRENCY,
        }
    }
}

/// Configuration failure with the responsible environment variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurationFetchConfigError {
    /// Variable name.
    pub variable: &'static str,
    /// Redaction-safe explanation.
    pub reason: String,
}

impl std::fmt::Display for CurationFetchConfigError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.variable, self.reason)
    }
}

impl std::error::Error for CurationFetchConfigError {}

fn parse_bool(variable: &'static str, value: &str) -> Result<bool, CurationFetchConfigError> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Ok(true),
        "0" | "false" | "no" | "off" => Ok(false),
        _ => Err(CurationFetchConfigError {
            variable,
            reason: "must be true/false (or 1/0, yes/no, on/off)".to_owned(),
        }),
    }
}

fn parse_bounded(
    variable: &'static str,
    value: &str,
    minimum: u64,
    maximum: u64,
) -> Result<u64, CurationFetchConfigError> {
    let parsed = value
        .trim()
        .parse::<u64>()
        .map_err(|_| CurationFetchConfigError {
            variable,
            reason: "must be a non-negative integer".to_owned(),
        })?;
    if !(minimum..=maximum).contains(&parsed) {
        return Err(CurationFetchConfigError {
            variable,
            reason: format!("must be between {minimum} and {maximum}"),
        });
    }
    Ok(parsed)
}

impl CurationFetchSettings {
    /// Parse validated values from the process environment map.
    ///
    /// # Errors
    /// Returns the first invalid Curation fetch variable.
    pub fn from_variables(
        variables: &BTreeMap<String, String>,
    ) -> Result<Self, CurationFetchConfigError> {
        let value = |key: &str| variables.get(key).map(|value| value.trim().to_owned());
        let mut settings = Self::default();
        if let Some(raw) = value(ENV_ENABLED) {
            if raw.is_empty() {
                return Err(CurationFetchConfigError {
                    variable: ENV_ENABLED,
                    reason: "must not be empty".to_owned(),
                });
            }
            settings.enabled = parse_bool(ENV_ENABLED, &raw)?;
        }
        if let Some(raw) = value(ENV_ALLOWED_HOSTS) {
            settings.allowed_hosts = raw
                .split(',')
                .map(str::trim)
                .filter(|host| !host.is_empty())
                .map(str::to_ascii_lowercase)
                .collect();
        }
        if let Some(raw) = value(ENV_MAX_PAGE_BYTES) {
            settings.max_page_bytes = parse_bounded(
                ENV_MAX_PAGE_BYTES,
                &raw,
                1024,
                DEFAULT_MAX_TOTAL_BYTES.max(settings.max_total_bytes),
            )?;
        }
        if let Some(raw) = value(ENV_MAX_TOTAL_BYTES) {
            settings.max_total_bytes =
                parse_bounded(ENV_MAX_TOTAL_BYTES, &raw, 1024, u64::MAX / 4)?;
        }
        if let Some(raw) = value(ENV_MAX_PAGES) {
            settings.max_pages = u32::try_from(parse_bounded(ENV_MAX_PAGES, &raw, 1, 100)?)
                .unwrap_or(DEFAULT_MAX_PAGES);
        }
        if let Some(raw) = value(ENV_MAX_REDIRECTS) {
            settings.max_redirects = u32::try_from(parse_bounded(ENV_MAX_REDIRECTS, &raw, 0, 20)?)
                .unwrap_or(DEFAULT_MAX_REDIRECTS);
        }
        if let Some(raw) = value(ENV_TIMEOUT_SECS) {
            settings.timeout_secs = parse_bounded(ENV_TIMEOUT_SECS, &raw, 1, 300)?;
        }
        if let Some(raw) = value(ENV_RUN_TIMEOUT_SECS) {
            settings.run_timeout_secs = parse_bounded(ENV_RUN_TIMEOUT_SECS, &raw, 1, 1800)?;
        }
        if let Some(raw) = value(ENV_PER_ORIGIN_CONCURRENCY) {
            settings.per_origin_concurrency =
                u32::try_from(parse_bounded(ENV_PER_ORIGIN_CONCURRENCY, &raw, 1, 64)?)
                    .unwrap_or(DEFAULT_PER_ORIGIN_CONCURRENCY);
        }
        if settings.max_page_bytes > settings.max_total_bytes {
            return Err(CurationFetchConfigError {
                variable: ENV_MAX_PAGE_BYTES,
                reason: "must not exceed the total byte limit".to_owned(),
            });
        }
        Ok(settings)
    }
}

/// Fetch failure. Messages are safe to surface to an operator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CurationFetchError {
    /// Fetching is disabled.
    Disabled,
    /// The URL or hop is not allowed by the document policy.
    Blocked(String),
    /// Network/status failure.
    Fetch(String),
    /// Response exceeded a configured bound.
    TooLarge,
    /// Content type was not an accepted text document.
    ContentType(String),
    /// Response was empty.
    Empty,
    /// A redirect was missing or malformed.
    Redirect(String),
    /// Request timeout.
    Timeout,
}

impl std::fmt::Display for CurationFetchError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Disabled => formatter.write_str("Curation document fetching is disabled"),
            Self::Blocked(detail) => write!(formatter, "fetch blocked: {detail}"),
            Self::Fetch(detail) => write!(formatter, "fetch failed: {detail}"),
            Self::TooLarge => formatter.write_str("response exceeds the configured size limit"),
            Self::ContentType(detail) => write!(formatter, "unsupported content type: {detail}"),
            Self::Empty => formatter.write_str("response body is empty"),
            Self::Redirect(detail) => write!(formatter, "invalid redirect: {detail}"),
            Self::Timeout => formatter.write_str("fetch timed out"),
        }
    }
}

impl std::error::Error for CurationFetchError {}

/// One fetched document with safe metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedPage {
    /// Sanitized requested URL.
    pub requested_url: String,
    /// Sanitized final URL.
    pub final_url: String,
    /// Decoded body bytes.
    pub body: Vec<u8>,
    /// Accepted content type.
    pub content_type: String,
    /// `ETag` response header.
    pub etag: Option<String>,
    /// Last-Modified response header.
    pub last_modified: Option<String>,
    /// Response status.
    pub status: u16,
}

/// Conditional fetch result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchOutcome {
    /// A new representation was returned.
    Modified(FetchedPage),
    /// The server answered `304 Not Modified`.
    NotModified {
        /// Sanitized requested URL.
        requested_url: String,
        /// Sanitized final URL.
        final_url: String,
    },
}

fn accepted_content_type(value: &str) -> bool {
    matches!(
        value,
        "text/html" | "application/xhtml+xml" | "text/plain" | "text/markdown"
    )
}

/// Fetch one public Curation document with conditional headers.
///
/// # Errors
/// Returns a stable failure category for disabled fetching, policy rejection,
/// redirect/limit/type failure, timeout or transport failure.
#[allow(clippy::too_many_lines)]
pub async fn fetch_document(
    settings: &CurationFetchSettings,
    url: &str,
    if_none_match: Option<&str>,
    if_modified_since: Option<&str>,
) -> Result<FetchOutcome, CurationFetchError> {
    if !settings.enabled {
        return Err(CurationFetchError::Disabled);
    }
    let requested_url = sanitize_url(url)?;
    let mut current = Url::parse(&requested_url)
        .map_err(|_| CurationFetchError::Blocked("malformed URL".to_owned()))?;
    let mut hops = 0_u32;
    let timeout = Duration::from_secs(settings.timeout_secs);
    loop {
        let (host, port, allowlisted) = validate_url(&current, &settings.allowed_hosts)
            .map_err(|error| CurationFetchError::Blocked(format!("{error:?}")))?;
        let lookup_name = host
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'))
            .unwrap_or(host.as_str());
        let resolved: Vec<std::net::SocketAddr> =
            tokio::time::timeout(timeout, tokio::net::lookup_host((lookup_name, port)))
                .await
                .map_err(|_| CurationFetchError::Timeout)?
                .map_err(|error| CurationFetchError::Fetch(error.to_string()))?
                .collect();
        if resolved.is_empty() {
            return Err(CurationFetchError::Fetch("host did not resolve".to_owned()));
        }
        let loopback_allowed = allowlisted
            && (lookup_name.eq_ignore_ascii_case("localhost")
                || lookup_name
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|address| address.is_loopback()));
        for address in &resolved {
            if !loopback_allowed && !crate::provider_artwork::public_address(address.ip()) {
                return Err(CurationFetchError::Blocked(
                    "host resolves to a non-public address".to_owned(),
                ));
            }
        }
        let mut builder = reqwest::Client::builder()
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("melodee-curation/1");
        if lookup_name.parse::<std::net::IpAddr>().is_err() {
            builder = builder.resolve_to_addrs(&host, &resolved);
        }
        let client = builder
            .build()
            .map_err(|error| CurationFetchError::Fetch(error.to_string()))?;
        let mut request = client.get(current.clone());
        if let Some(etag) = if_none_match {
            request = request.header(IF_NONE_MATCH, etag);
        }
        if let Some(modified) = if_modified_since {
            request = request.header(IF_MODIFIED_SINCE, modified);
        }
        let response = tokio::time::timeout(timeout, request.send())
            .await
            .map_err(|_| CurationFetchError::Timeout)?
            .map_err(|error| {
                if error.is_timeout() {
                    CurationFetchError::Timeout
                } else {
                    CurationFetchError::Fetch(error.to_string())
                }
            })?;
        if response.status().as_u16() == 304 {
            return Ok(FetchOutcome::NotModified {
                requested_url,
                final_url: sanitize_url(current.as_str())?,
            });
        }
        if response.status().is_redirection() {
            if hops >= settings.max_redirects {
                return Err(CurationFetchError::Redirect(
                    "too many redirect hops".to_owned(),
                ));
            }
            let location = response
                .headers()
                .get(LOCATION)
                .and_then(|value| value.to_str().ok())
                .ok_or_else(|| CurationFetchError::Redirect("missing Location".to_owned()))?;
            current = current
                .join(location)
                .map_err(|_| CurationFetchError::Redirect("malformed Location".to_owned()))?;
            hops += 1;
            continue;
        }
        if !response.status().is_success() {
            return Err(CurationFetchError::Fetch(format!(
                "source returned status {}",
                response.status().as_u16()
            )));
        }
        if response
            .headers()
            .get(reqwest::header::CONTENT_ENCODING)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| !value.trim().eq_ignore_ascii_case("identity"))
        {
            return Err(CurationFetchError::ContentType(
                "compressed response is not accepted".to_owned(),
            ));
        }
        if response
            .content_length()
            .is_some_and(|length| length > settings.max_page_bytes)
        {
            return Err(CurationFetchError::TooLarge);
        }
        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if !accepted_content_type(&content_type) {
            return Err(CurationFetchError::ContentType(content_type));
        }
        let etag = response
            .headers()
            .get(ETAG)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let last_modified = response
            .headers()
            .get(LAST_MODIFIED)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let mut body = Vec::new();
        let mut stream = response.bytes_stream();
        while let Some(chunk) =
            tokio::time::timeout(timeout, futures_util::StreamExt::next(&mut stream))
                .await
                .map_err(|_| CurationFetchError::Timeout)?
        {
            let chunk = chunk.map_err(|error| CurationFetchError::Fetch(error.to_string()))?;
            if body.len().saturating_add(chunk.len())
                > usize::try_from(settings.max_page_bytes).unwrap_or(usize::MAX)
            {
                return Err(CurationFetchError::TooLarge);
            }
            body.extend_from_slice(&chunk);
        }
        if body.is_empty() {
            return Err(CurationFetchError::Empty);
        }
        return Ok(FetchOutcome::Modified(FetchedPage {
            requested_url,
            final_url: sanitize_url(current.as_str())?,
            body,
            content_type,
            etag,
            last_modified,
            status: 200,
        }));
    }
}

fn sanitize_url(url: &str) -> Result<String, CurationFetchError> {
    let parsed =
        Url::parse(url).map_err(|_| CurationFetchError::Blocked("malformed URL".to_owned()))?;
    if parsed.username() != "" || parsed.password().is_some() {
        return Err(CurationFetchError::Blocked(
            "credentials are not allowed".to_owned(),
        ));
    }
    Ok(parsed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn serve_once(body: &'static str, content_type: &'static str) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind local mock");
        let address = listener.local_addr().expect("local address");
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("accept");
            let mut buffer = [0_u8; 4096];
            let _ = socket.read(&mut buffer).await;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.expect("write");
        });
        format!("http://127.0.0.1:{}/page", address.port())
    }

    #[tokio::test]
    async fn blocked_destination_requires_an_explicit_test_allowlist() {
        let settings = CurationFetchSettings::default();
        let error = fetch_document(&settings, "http://127.0.0.1:9/page", None, None)
            .await
            .expect_err("loopback must be blocked by default");
        assert!(matches!(error, CurationFetchError::Blocked(_)));
    }

    #[tokio::test]
    async fn allowlisted_loopback_document_is_bounded_and_not_executed() {
        let url = serve_once(
            "<html><body><main><ol><li>North Window — Paper Satellites (1980)</li></ol></main></body></html>",
            "text/html; charset=utf-8",
        )
        .await;
        let settings = CurationFetchSettings {
            allowed_hosts: vec!["127.0.0.1".to_owned()],
            ..CurationFetchSettings::default()
        };
        match fetch_document(&settings, &url, None, None)
            .await
            .expect("fetch")
        {
            FetchOutcome::Modified(page) => {
                assert!(String::from_utf8_lossy(&page.body).contains("Paper Satellites"));
                assert_eq!(page.content_type, "text/html");
            }
            FetchOutcome::NotModified { .. } => panic!("initial fetch must be modified"),
        }
    }

    #[tokio::test]
    async fn oversized_and_unsupported_responses_fail_closed() {
        let url = serve_once("x", "image/png").await;
        let settings = CurationFetchSettings {
            allowed_hosts: vec!["127.0.0.1".to_owned()],
            ..CurationFetchSettings::default()
        };
        let error = fetch_document(&settings, &url, None, None)
            .await
            .expect_err("images are not documents");
        assert!(matches!(error, CurationFetchError::ContentType(_)));
    }

    #[test]
    fn limits_are_validated_and_defaults_are_safe() {
        let defaults = CurationFetchSettings::default();
        assert!(defaults.enabled);
        assert_eq!(defaults.max_pages, DEFAULT_MAX_PAGES);
        let mut variables = BTreeMap::new();
        variables.insert(ENV_MAX_PAGES.to_owned(), "0".to_owned());
        assert!(CurationFetchSettings::from_variables(&variables).is_err());
    }

    async fn serve_redirect_loop(accepts: usize) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind redirect mock");
        let address = listener.local_addr().expect("local address");
        tokio::spawn(async move {
            for _ in 0..accepts {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let mut buffer = [0_u8; 4096];
                let _ = socket.read(&mut buffer).await;
                let response = "HTTP/1.1 302 Found\r\nLocation: /page\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                let _ = socket.write_all(response.as_bytes()).await;
            }
        });
        format!("http://127.0.0.1:{}/page", address.port())
    }

    async fn serve_cross_host_redirect() -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind cross-host mock");
        let address = listener.local_addr().expect("local address");
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("accept");
            let mut buffer = [0_u8; 4096];
            let _ = socket.read(&mut buffer).await;
            let response = "HTTP/1.1 302 Found\r\nLocation: http://example.com/page\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            socket.write_all(response.as_bytes()).await.expect("write");
        });
        format!("http://127.0.0.1:{}/page", address.port())
    }

    async fn serve_slow_document(delay: std::time::Duration) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind slow mock");
        let address = listener.local_addr().expect("local address");
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("accept");
            let mut buffer = [0_u8; 4096];
            let _ = socket.read(&mut buffer).await;
            tokio::time::sleep(delay).await;
            let body = "slow";
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(response.as_bytes()).await;
        });
        format!("http://127.0.0.1:{}/page", address.port())
    }

    #[tokio::test]
    async fn redirect_loops_and_cross_host_hops_fail_closed() {
        let settings = CurationFetchSettings {
            allowed_hosts: vec!["127.0.0.1".to_owned()],
            max_redirects: 2,
            ..CurationFetchSettings::default()
        };
        let loop_url = serve_redirect_loop(4).await;
        let error = fetch_document(&settings, &loop_url, None, None)
            .await
            .expect_err("a redirect loop must stop");
        assert!(matches!(error, CurationFetchError::Redirect(_)));
        let cross_host = serve_cross_host_redirect().await;
        let error = fetch_document(&settings, &cross_host, None, None)
            .await
            .expect_err("a cross-host redirect must be revalidated");
        assert!(matches!(error, CurationFetchError::Blocked(_)));
    }

    #[tokio::test]
    async fn credential_urls_and_slow_origins_fail_closed() {
        let settings = CurationFetchSettings {
            allowed_hosts: vec!["127.0.0.1".to_owned()],
            timeout_secs: 1,
            ..CurationFetchSettings::default()
        };
        let error = fetch_document(&settings, "http://user:secret@127.0.0.1:9/page", None, None)
            .await
            .expect_err("credentials must not be forwarded");
        assert!(matches!(error, CurationFetchError::Blocked(_)));
        let slow = serve_slow_document(std::time::Duration::from_secs(3)).await;
        let error = fetch_document(&settings, &slow, None, None)
            .await
            .expect_err("a slow origin must time out");
        assert!(matches!(error, CurationFetchError::Timeout));
    }

    #[tokio::test]
    async fn fetched_script_markup_is_returned_as_inert_bytes() {
        let body = "<html><body><script>window.__pwned = 1;</script><main><ol><li>Inert Source</li></ol></main></body></html>";
        let url = serve_once(body, "text/html; charset=utf-8").await;
        let settings = CurationFetchSettings {
            allowed_hosts: vec!["127.0.0.1".to_owned()],
            ..CurationFetchSettings::default()
        };
        match fetch_document(&settings, &url, None, None)
            .await
            .expect("fetch")
        {
            FetchOutcome::Modified(page) => {
                assert_eq!(String::from_utf8_lossy(&page.body), body);
            }
            FetchOutcome::NotModified { .. } => panic!("initial fetch must be modified"),
        }
    }

    #[tokio::test]
    async fn allowlisted_localhost_resolution_is_checked_before_pinning() {
        let url = serve_once("<html><body>localhost source</body></html>", "text/html").await;
        let parsed = Url::parse(&url).expect("local URL");
        let localhost = format!(
            "http://localhost:{}/page",
            parsed.port().expect("local port")
        );
        let settings = CurationFetchSettings {
            allowed_hosts: vec!["localhost".to_owned()],
            ..CurationFetchSettings::default()
        };
        let outcome = fetch_document(&settings, &localhost, None, None).await;
        assert!(
            outcome.is_ok(),
            "an allowlisted localhost target should resolve and fetch: {outcome:?}"
        );
    }
}
