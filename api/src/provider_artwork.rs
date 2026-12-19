//! Bounded artwork acquisition from a user-supplied image URL.
//!
//! Public HTTPS hosts are accepted by default. A configured host allowlist
//! restricts fetches to those hosts; an explicitly allowlisted loopback host is
//! also how controlled tests use loopback HTTP. Redirects are disabled,
//! credentials in URLs are rejected, private/loopback destinations are refused
//! unless explicitly allowlisted for tests, and the response is bounded. Fetched
//! bytes still pass the normal artwork validation/derivative pipeline before
//! publication.

use reqwest::Url;

/// Maximum accepted provider image size (10 MiB, matching upload).
pub const MAX_BYTES: usize = 10 * 1024 * 1024;

/// Provider fetch failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderArtworkError {
    /// URL/host/scheme is not allowed.
    Invalid(&'static str),
    /// Network/status/body failure.
    Fetch(String),
    /// Image is too large.
    TooLarge,
    /// Unsupported content type.
    ContentType,
}

impl ProviderArtworkError {
    /// Stable reason code.
    #[must_use]
    pub fn reason_code(&self) -> &'static str {
        match self {
            Self::Invalid(_) => "artwork.provider.invalid",
            Self::Fetch(_) => "artwork.provider.fetch",
            Self::TooLarge => "artwork.provider.too_large",
            Self::ContentType => "artwork.provider.content_type",
        }
    }
}

impl core::fmt::Display for ProviderArtworkError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Invalid(detail) => {
                write!(formatter, "provider artwork URL is not allowed: {detail}")
            }
            Self::Fetch(detail) => write!(formatter, "provider artwork fetch failed: {detail}"),
            Self::TooLarge => formatter.write_str("provider artwork exceeds the size limit"),
            Self::ContentType => formatter.write_str("provider artwork is not JPEG or PNG"),
        }
    }
}

impl core::error::Error for ProviderArtworkError {}

fn loopback(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "::1" | "[::1]" | "localhost")
}

fn public_v4(address: std::net::Ipv4Addr) -> bool {
    let octets = address.octets();
    !(address.is_private()
        || address.is_loopback()
        || address.is_link_local()
        || address.is_broadcast()
        || address.is_unspecified()
        || address.is_multicast()
        // "This network", carrier-grade NAT, IETF protocol assignments,
        // benchmarking and reserved space are not public destinations.
        || octets[0] == 0
        || (octets[0] == 100 && (64..=127).contains(&octets[1]))
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 0)
        || (octets[0] == 198 && matches!(octets[1], 18 | 19))
        || octets[0] >= 240)
}

#[allow(clippy::cast_possible_truncation)] // low byte of a segment is intentional
fn public_v6(address: std::net::Ipv6Addr) -> bool {
    // IPv4-mapped, NAT64 and 6to4 addresses can reach IPv4 destinations; judge
    // the embedded address rather than the wrapper.
    if let Some(mapped) = address.to_ipv4_mapped() {
        return public_v4(mapped);
    }
    let segments = address.segments();
    if segments[0] == 0x0064 && segments[1] == 0xff9b && segments[2..6] == [0, 0, 0, 0] {
        let embedded = std::net::Ipv4Addr::new(
            (segments[6] >> 8) as u8,
            segments[6] as u8,
            (segments[7] >> 8) as u8,
            segments[7] as u8,
        );
        return public_v4(embedded);
    }
    if segments[0] == 0x2002 {
        let embedded = std::net::Ipv4Addr::new(
            (segments[1] >> 8) as u8,
            segments[1] as u8,
            (segments[2] >> 8) as u8,
            segments[2] as u8,
        );
        return public_v4(embedded);
    }
    !(address.is_loopback()
        || address.is_unspecified()
        || address.is_multicast()
        || (segments[0] & 0xfe00) == 0xfc00
        || (segments[0] & 0xffc0) == 0xfe80)
}

fn public_address(address: std::net::IpAddr) -> bool {
    match address {
        std::net::IpAddr::V4(address) => public_v4(address),
        std::net::IpAddr::V6(address) => public_v6(address),
    }
}

fn retry_delay(response: &reqwest::Response, attempt: u32) -> std::time::Duration {
    let from_header = response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .map_or(0, |seconds| seconds.min(2) * 1_000);
    let fallback = 100 * (1_u64 << attempt);
    std::time::Duration::from_millis(from_header.max(fallback).min(2_000))
}

/// Extract the normalized host for circuit tracking.
///
/// # Errors
/// Returns [`ProviderArtworkError::Invalid`] for malformed/missing hosts.
pub fn host_of(url: &str) -> Result<String, ProviderArtworkError> {
    Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_ascii_lowercase))
        .ok_or(ProviderArtworkError::Invalid("missing host"))
}

/// Validate the URL and apply the optional host allowlist.
///
/// With an empty allowlist any HTTPS host is admitted here and then checked by
/// resolution/public-address policy; with a non-empty allowlist only listed
/// hosts are admitted. Loopback HTTP is available only for an explicitly
/// allowlisted loopback host so controlled tests can use a local server without
/// opening the production path to local services.
fn validate_url(
    parsed: &Url,
    allowed_hosts: &[String],
) -> Result<(String, u16, bool), ProviderArtworkError> {
    if parsed.username() != "" || parsed.password().is_some() {
        return Err(ProviderArtworkError::Invalid("credentials are not allowed"));
    }
    let host = parsed
        .host_str()
        .ok_or(ProviderArtworkError::Invalid("missing host"))?
        .to_ascii_lowercase();
    let allowlisted = allowed_hosts
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(&host));
    if !allowed_hosts.is_empty() && !allowlisted {
        return Err(ProviderArtworkError::Invalid("host is not allowlisted"));
    }
    let scheme = parsed.scheme();
    if scheme != "https" && !(scheme == "http" && allowlisted && loopback(&host)) {
        let detail = if scheme == "http" && loopback(&host) {
            "loopback HTTP requires an explicitly allowlisted host"
        } else {
            "only HTTPS (or explicitly allowlisted loopback HTTP) is accepted"
        };
        return Err(ProviderArtworkError::Invalid(detail));
    }
    let literal_host = host
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(&host);
    if let Ok(address) = literal_host.parse::<std::net::IpAddr>()
        && !(allowlisted && loopback(&host))
        && !public_address(address)
    {
        return Err(ProviderArtworkError::Invalid(
            "provider host resolves to a non-public address",
        ));
    }
    let port = parsed
        .port_or_known_default()
        .ok_or(ProviderArtworkError::Invalid("missing port"))?;
    Ok((host, port, allowlisted))
}

/// Fetch an artwork image into bounded memory.
///
/// A public HTTPS URL is accepted without configuration. When `allowed_hosts`
/// is non-empty, only those hosts are accepted; an explicitly allowlisted
/// loopback host may use loopback HTTP for controlled tests.
///
/// # Errors
/// Returns [`ProviderArtworkError`] for disallowed URLs, transport/status
/// failure, unsupported content or an oversized body.
#[allow(clippy::too_many_lines)] // URL/address/body policy sequence is explicit
pub async fn fetch(
    url: &str,
    allowed_hosts: &[String],
) -> Result<(Vec<u8>, String), ProviderArtworkError> {
    let parsed = Url::parse(url).map_err(|_| ProviderArtworkError::Invalid("malformed URL"))?;
    let (host, port, allowlisted) = validate_url(&parsed, allowed_hosts)?;
    let lookup_name = host
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(host.as_str());
    let resolved: Vec<std::net::SocketAddr> = tokio::net::lookup_host((lookup_name, port))
        .await
        .map_err(|error| ProviderArtworkError::Fetch(error.to_string()))?
        .collect();
    if resolved.is_empty() {
        return Err(ProviderArtworkError::Fetch(
            "provider host did not resolve".to_owned(),
        ));
    }
    let loopback_allowed = allowlisted && loopback(&host);
    for address in &resolved {
        if !loopback_allowed && !public_address(address.ip()) {
            return Err(ProviderArtworkError::Invalid(
                "provider host resolves to a non-public address",
            ));
        }
    }
    let mut builder = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("melodee-artwork/1");
    if lookup_name.parse::<std::net::IpAddr>().is_err()
        && let Some(first) = resolved.first()
    {
        builder = builder.resolve(&host, *first);
    }
    let client = builder
        .build()
        .map_err(|error| ProviderArtworkError::Fetch(error.to_string()))?;
    let mut attempt = 0_u32;
    let mut response = loop {
        let result = client.get(parsed.clone()).send().await;
        match result {
            Ok(response)
                if response.status().is_success()
                    || !matches!(response.status().as_u16(), 429 | 500..=599) =>
            {
                break response;
            }
            Ok(response) if attempt < 2 => {
                let delay = retry_delay(&response, attempt);
                attempt += 1;
                tokio::time::sleep(delay).await;
            }
            Ok(response) => {
                return Err(ProviderArtworkError::Fetch(format!(
                    "provider returned status {}",
                    response.status()
                )));
            }
            Err(error) if attempt < 2 => {
                attempt += 1;
                tokio::time::sleep(std::time::Duration::from_millis(100 * u64::from(attempt)))
                    .await;
                let _ = error;
            }
            Err(error) => {
                return Err(ProviderArtworkError::Fetch(error.to_string()));
            }
        }
    };
    if !response.status().is_success() {
        return Err(ProviderArtworkError::Fetch(format!(
            "provider returned status {}",
            response.status()
        )));
    }
    if response
        .content_length()
        .is_some_and(|length| usize::try_from(length).map_or(true, |length| length > MAX_BYTES))
    {
        return Err(ProviderArtworkError::TooLarge);
    }
    let media_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !matches!(media_type.as_str(), "image/jpeg" | "image/png") {
        return Err(ProviderArtworkError::ContentType);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| ProviderArtworkError::Fetch(error.to_string()))?
    {
        if bytes.len().saturating_add(chunk.len()) > MAX_BYTES {
            return Err(ProviderArtworkError::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    if bytes.is_empty() {
        return Err(ProviderArtworkError::Fetch("empty body".to_owned()));
    }
    Ok((bytes, media_type))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn transient_provider_failure_is_retried_with_a_bound() {
        let attempts = Arc::new(AtomicUsize::new(0));
        let state = attempts.clone();
        let app = axum::Router::new().route(
            "/cover",
            axum::routing::get(move || {
                let state = state.clone();
                async move {
                    let attempt = state.fetch_add(1, Ordering::SeqCst);
                    if attempt == 0 {
                        (
                            axum::http::StatusCode::SERVICE_UNAVAILABLE,
                            [("retry-after", "0")],
                            Vec::new(),
                        )
                    } else {
                        (
                            axum::http::StatusCode::OK,
                            [("content-type", "image/png")],
                            b"image".to_vec(),
                        )
                    }
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("listener");
        let address = listener.local_addr().expect("address");
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let (bytes, media_type) = fetch(
            &format!("http://{address}/cover"),
            &["127.0.0.1".to_owned()],
        )
        .await
        .expect("retry succeeds");
        assert_eq!(bytes, b"image");
        assert_eq!(media_type, "image/png");
        assert_eq!(attempts.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn public_https_urls_work_without_an_allowlist_and_private_targets_stay_blocked() {
        let public = Url::parse("https://imgs.search.brave.com/example/cover.jpg").expect("URL");
        let (host, port, allowlisted) =
            validate_url(&public, &[]).expect("public HTTPS URL needs no allowlist");
        assert_eq!(host, "imgs.search.brave.com");
        assert_eq!(port, 443);
        assert!(!allowlisted);

        let restricted = vec!["coverartarchive.org".to_owned()];
        assert!(validate_url(&public, &restricted).is_err());
        let listed = Url::parse("https://coverartarchive.org/release/front.jpg").expect("URL");
        assert!(validate_url(&listed, &restricted).is_ok());

        for url in [
            "https://user:secret@imgs.search.brave.com/cover.jpg",
            "http://imgs.search.brave.com/cover.jpg",
            "http://127.0.0.1:8080/cover.png",
            "https://127.0.0.1/cover.png",
            "https://10.0.0.1/cover.png",
            "https://[::1]/cover.png",
        ] {
            let parsed = Url::parse(url).expect("URL");
            assert!(validate_url(&parsed, &[]).is_err(), "{url}");
        }

        let loopback = Url::parse("http://127.0.0.1:8080/cover.png").expect("URL");
        assert!(
            validate_url(&loopback, &["127.0.0.1".to_owned()]).is_ok(),
            "explicit loopback test host remains the only HTTP exception"
        );
    }
}

#[cfg(test)]
mod address_tests {
    use super::public_address;

    #[test]
    fn private_and_special_addresses_are_rejected() {
        for address in [
            "127.0.0.1",
            "10.0.0.1",
            "192.168.1.5",
            "169.254.1.1",
            "0.0.0.0",
            "::1",
            "fc00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "64:ff9b::7f00:1",
            "2002:7f00:1::",
            "100.64.0.1",
            "198.18.0.1",
            "192.0.0.1",
            "240.0.0.1",
        ] {
            assert!(
                !public_address(address.parse().expect("address")),
                "{address}"
            );
        }
        assert!(public_address("1.1.1.1".parse().expect("public")));
        assert!(public_address(
            "::ffff:8.8.8.8".parse().expect("mapped public")
        ));
        assert!(public_address(
            "2606:4700:4700::1111".parse().expect("public")
        ));
    }
}
