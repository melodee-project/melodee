//! Bounded provider artwork acquisition with an explicit host allowlist.
//!
//! No provider URL is fetched unless its host is configured. Redirects are
//! disabled, only HTTPS (or loopback HTTP for controlled tests) is accepted,
//! and the response is bounded. Fetched bytes still pass the normal artwork
//! validation/derivative pipeline before publication.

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

/// Fetch an allowlisted provider image into bounded memory.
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
    if parsed.username() != "" || parsed.password().is_some() {
        return Err(ProviderArtworkError::Invalid("credentials are not allowed"));
    }
    let host = parsed
        .host_str()
        .ok_or(ProviderArtworkError::Invalid("missing host"))?
        .to_ascii_lowercase();
    if !allowed_hosts.iter().any(|allowed| allowed == &host) {
        return Err(ProviderArtworkError::Invalid("host is not allowlisted"));
    }
    let scheme = parsed.scheme();
    if scheme != "https" && !(scheme == "http" && loopback(&host)) {
        return Err(ProviderArtworkError::Invalid(
            "only HTTPS (or loopback HTTP) is accepted",
        ));
    }
    let port = parsed
        .port_or_known_default()
        .ok_or(ProviderArtworkError::Invalid("missing port"))?;
    let resolved: Vec<std::net::SocketAddr> = tokio::net::lookup_host((host.as_str(), port))
        .await
        .map_err(|error| ProviderArtworkError::Fetch(error.to_string()))?
        .collect();
    if resolved.is_empty() {
        return Err(ProviderArtworkError::Fetch(
            "provider host did not resolve".to_owned(),
        ));
    }
    for address in &resolved {
        if !loopback(&host) && !public_address(address.ip()) {
            return Err(ProviderArtworkError::Invalid(
                "provider host resolves to a non-public address",
            ));
        }
    }
    let mut builder = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("melodee-artwork/1");
    if host.parse::<std::net::IpAddr>().is_err()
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
