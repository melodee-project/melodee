//! Browser session cookies and CSRF double-submit protection.

use axum::http::{HeaderMap, header};
use melodee_domain::reporting::Timestamp;

/// Session cookie name.
pub const SESSION_COOKIE: &str = "melodee_session";
/// CSRF cookie name (readable by the Auth UI).
pub const CSRF_COOKIE: &str = "melodee_csrf";
/// CSRF header name.
pub const CSRF_HEADER: &str = "x-csrf-token";

/// Browser cookies to emit after a successful interactive sign-in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionCookies {
    /// Session bearer, `HttpOnly`.
    pub session: String,
    /// CSRF token, readable by the same-origin UI.
    pub csrf: String,
}

impl SessionCookies {
    /// Build cookies for a session token and expiry.
    ///
    /// # Errors
    /// Returns an error string if a header value cannot be constructed.
    pub fn new(token: &str, absolute_expiry: Timestamp, secure: bool) -> Result<Self, String> {
        let csrf = crate::auth::SessionToken::generate()
            .map_err(|error| error.to_string())?
            .expose()
            .to_owned();
        let max_age = absolute_expiry
            .as_millis()
            .saturating_sub(super::system_now_ms())
            / 1_000;
        let secure_flag = if secure { "; Secure" } else { "" };
        let session = format!(
            "{SESSION_COOKIE}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={max_age}{secure_flag}"
        );
        let csrf_cookie =
            format!("{CSRF_COOKIE}={csrf}; SameSite=Lax; Path=/; Max-Age={max_age}{secure_flag}");
        Ok(Self {
            session,
            csrf: csrf_cookie,
        })
    }
}

/// Extract a cookie value by name.
#[must_use]
pub fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    raw.split(';').find_map(|part| {
        let (cookie_name, value) = part.trim().split_once('=')?;
        (cookie_name == name).then(|| value.to_owned())
    })
}

/// Validate the CSRF header against the CSRF cookie.
#[must_use]
pub fn csrf_matches(headers: &HeaderMap) -> bool {
    let Some(cookie) = cookie(headers, CSRF_COOKIE) else {
        return false;
    };
    let Some(header) = headers
        .get(CSRF_HEADER)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    if cookie.len() != header.len() {
        return false;
    }
    let mut difference = 0_u8;
    for (left, right) in cookie.bytes().zip(header.bytes()) {
        difference |= left ^ right;
    }
    difference == 0
}

/// Derive the origin (`scheme://host[:port]`) of an absolute base URL.
#[must_use]
pub fn origin_of(base: &str) -> Option<String> {
    let (scheme, rest) = base.split_once("://")?;
    let authority = rest.split('/').next()?;
    (!authority.is_empty()).then(|| format!("{scheme}://{authority}"))
}

/// Require a same-origin browser request for cookie-authenticated mutations.
#[must_use]
pub fn same_origin(headers: &HeaderMap, public_base: &str) -> bool {
    let Some(origin) = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    origin_of(public_base).is_some_and(|expected| origin.eq_ignore_ascii_case(&expected))
}

/// A `Max-Age=0` cookie that removes a one-time flow cookie at `path`.
#[must_use]
pub fn expired_cookie(name: &str, path: &str, secure: bool) -> String {
    let secure_flag = if secure { "; Secure" } else { "" };
    format!("{name}=; HttpOnly; SameSite=Lax; Path={path}; Max-Age=0{secure_flag}")
}

/// Cookies that clear the browser session (Max-Age=0).
#[must_use]
pub fn clear_cookies(secure: bool) -> [String; 2] {
    let secure_flag = if secure { "; Secure" } else { "" };
    [
        format!("{SESSION_COOKIE}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0{secure_flag}"),
        format!("{CSRF_COOKIE}=; SameSite=Lax; Path=/; Max-Age=0{secure_flag}"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_cookies_are_httponly_and_optionally_secure() {
        let now = Timestamp::from_millis(super::super::system_now_ms());
        let cookies = SessionCookies::new(
            "session-value",
            Timestamp::from_millis(now.as_millis().saturating_add(60_000)),
            true,
        )
        .expect("cookies");
        assert!(cookies.session.contains("HttpOnly"));
        assert!(cookies.session.contains("Secure"));
        assert!(cookies.session.contains("SameSite=Lax"));
        assert!(!cookies.csrf.contains("HttpOnly"));
        assert!(cookies.csrf.contains("Secure"));
        assert!(cookies.session.starts_with("melodee_session=session-value"));
    }

    #[test]
    fn origin_and_csrf_checks_are_exact() {
        assert_eq!(
            origin_of("https://music.example.test/app"),
            Some("https://music.example.test".to_owned())
        );
        let mut headers = HeaderMap::new();
        headers.insert(
            header::ORIGIN,
            "https://music.example.test".parse().expect("origin"),
        );
        assert!(same_origin(&headers, "https://music.example.test/app"));
        headers.insert(
            header::ORIGIN,
            "https://evil.example".parse().expect("origin"),
        );
        assert!(!same_origin(&headers, "https://music.example.test/app"));
    }

    #[test]
    fn csrf_requires_matching_cookie_and_header() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            "melodee_csrf=abc123; other=x".parse().expect("cookie"),
        );
        headers.insert(CSRF_HEADER, "abc123".parse().expect("csrf"));
        assert!(csrf_matches(&headers));
        headers.insert(CSRF_HEADER, "abc124".parse().expect("csrf"));
        assert!(!csrf_matches(&headers));
    }
}
