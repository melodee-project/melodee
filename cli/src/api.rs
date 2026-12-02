//! One real endpoint only: API-owned S0 liveness contract. Not OpenAPI negotiation.
use crate::{
    error::{CliError, Result},
    io::read_limit,
};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::net::IpAddr;

/// Whether a parsed server URL names a loopback host.
pub fn is_loopback(url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default();
    host.eq_ignore_ascii_case("localhost")
        || host
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

pub fn base_url(value: &str, allow_http: bool) -> Result<Url> {
    if value.len() > 2048 || value.chars().any(char::is_control) {
        return Err(CliError::config("invalid server URL"));
    }
    let mut url = Url::parse(value).map_err(|_| CliError::config("invalid server URL"))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(CliError::config(
            "server must be an HTTP(S) base URL without credentials, query or fragment",
        ));
    }
    if url.scheme() == "http" && !is_loopback(&url) && !allow_http {
        return Err(CliError::config(
            "non-loopback HTTP requires explicit --allow-http; prefer HTTPS",
        ));
    }
    if !url.path().ends_with('/') {
        // Join on a directory URL to preserve explicitly configured proxy path prefixes.
        let path = format!("{}/", url.path());
        url.set_path(&path);
    }
    Ok(url)
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Liveness {
    pub status: String,
    pub service: String,
    pub version: String,
}

pub fn health(base: &Url, timeout_secs: u64) -> Result<Liveness> {
    let url = base
        .join("healthz")
        .map_err(|_| CliError::config("cannot construct liveness URL"))?;
    let client = crate::tls::client(timeout_secs).map_err(CliError::transport)?;
    let response = client
        .get(url)
        .header("Accept", "application/json")
        .send()
        .map_err(|_| {
            CliError::transport("liveness request failed (check URL, TLS and connectivity)")
        })?;
    if response.status() != reqwest::StatusCode::OK {
        return Err(CliError::new(
            "HTTP_STATUS",
            6,
            format!("liveness returned HTTP {}", response.status().as_u16()),
        ));
    }
    let json_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(';')
                .next()
                .is_some_and(|s| s.trim().eq_ignore_ascii_case("application/json"))
        });
    if !json_type {
        return Err(CliError::contract(
            "liveness response must be application/json",
        ));
    }
    let body = read_limit(response, 64 * 1024).map_err(|_| {
        CliError::contract("liveness response could not be read within its 64 KiB limit")
    })?;
    let value: Liveness = serde_json::from_slice(&body).map_err(|_| {
        CliError::contract("liveness response does not match the verified contract")
    })?;
    if value.status != "ok"
        || value.service != "melodee-api"
        || value.version.trim().is_empty()
        || value.version.chars().any(char::is_control)
    {
        return Err(CliError::contract(
            "unexpected liveness status, service or version",
        ));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_and_preserves_base_path() {
        let url = base_url("https://example.test/melodee", false).unwrap();
        assert_eq!(
            url.join("healthz").unwrap().as_str(),
            "https://example.test/melodee/healthz"
        );
        assert!(base_url("http://127.0.0.1:3000", false).is_ok());
        assert!(base_url("http://[::1]:3000", false).is_ok());
        assert!(base_url("http://nas.local:3000", false).is_err());
        assert!(base_url("http://nas.local:3000", true).is_ok());
        for url in [
            "https://user:secret@example.test",
            "https://example.test?a=b",
            "https://example.test/#x",
            "file:///tmp/x",
        ] {
            assert!(base_url(url, true).is_err());
        }
    }
}
