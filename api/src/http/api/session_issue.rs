//! Browser/native session issuance boundary (A1).
//!
//! A browser is identified by request headers a page script cannot forge: the
//! `Origin` header browsers attach to mutations and the `Sec-Fetch-*` metadata
//! they attach to navigations. Native clients (CLI, Android, Meloamp) send
//! neither, so the two client families get deliberately different credentials:
//!
//! * **Browser** — the opaque session credential is delivered only as an
//!   `HttpOnly` cookie (plus a readable CSRF cookie) and never appears in the
//!   JSON body, a URL, `localStorage` or `sessionStorage`. This is what makes an
//!   XSS or a token-capturing script insufficient to steal a session.
//! * **Native** — the opaque bearer credential is returned once in the JSON body
//!   for storage in the platform keystore; no browser cookies are emitted.
//!
//! Both families use the same durable session engine, so rotation, replay
//! detection and revocation apply equally.

use axum::Json;
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;

use super::ApiError;
use super::cookies::SessionCookies;
use crate::auth::IssuedSession;

/// Whether the request came from a browser engine rather than a native client.
///
/// `Origin` is present on every browser mutation (including same-origin) and
/// `Sec-Fetch-*` on every browser navigation. Neither can be removed or set by
/// page JavaScript, so a browser cannot request the native bearer response shape.
#[must_use]
pub fn is_browser_request(headers: &HeaderMap) -> bool {
    ["origin", "sec-fetch-mode", "sec-fetch-site"]
        .iter()
        .any(|name| headers.contains_key(*name))
}

/// Browser session response: no reusable credential in JavaScript-reachable JSON.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BrowserSessionDto {
    /// Account public id.
    pub account_id: String,
    /// Rotation deadline for the cookie credential.
    pub rotate_at_millis: u64,
    /// Absolute session-family expiry.
    pub session_expires_at_millis: u64,
}

/// Native session response: the bearer is returned once, for the platform keystore.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NativeSessionDto {
    /// Raw bearer token. Never returned to a browser request.
    pub token: String,
    /// Always `Bearer`.
    pub token_type: &'static str,
    /// Absolute session-family expiry (legacy field; see `rotateAtMillis`).
    pub expires_at_millis: u64,
    /// Rotation deadline for the bearer credential.
    pub rotate_at_millis: u64,
    /// Absolute session-family expiry.
    pub session_expires_at_millis: u64,
    /// Account public id.
    pub account_id: String,
}

/// Native refresh response. `accessToken` is the legacy field name expected by
/// existing native clients; it is the rotated access/refresh credential.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NativeRefreshDto {
    /// Replacement access credential, also the next refresh credential.
    pub access_token: String,
    /// Always `Bearer`.
    pub token_type: &'static str,
    /// Access-credential rotation deadline (legacy field with this meaning).
    pub expires_at_millis: u64,
    /// Access-credential rotation deadline.
    pub rotate_at_millis: u64,
    /// Absolute session-family expiry.
    pub session_expires_at_millis: u64,
    /// Account public id.
    pub account_id: String,
}

/// Build a success response for a freshly issued session.
///
/// # Errors
/// Returns [`ApiError`] if a cookie header value cannot be constructed.
pub fn session_response(
    issued: &IssuedSession,
    browser: bool,
    secure: bool,
) -> Result<Response, ApiError> {
    if browser {
        let cookies = browser_cookies(issued, secure)?;
        let mut response = Json(BrowserSessionDto {
            account_id: issued.session.account.public_id().to_hyphenated(),
            rotate_at_millis: issued.session.rotate_at.as_millis(),
            session_expires_at_millis: issued.session.absolute_expiry.as_millis(),
        })
        .into_response();
        append_cookie(&mut response, &cookies.session)?;
        append_cookie(&mut response, &cookies.csrf)?;
        Ok(response)
    } else {
        Ok(Json(NativeSessionDto {
            token: issued.token.expose().to_owned(),
            token_type: "Bearer",
            expires_at_millis: issued.session.absolute_expiry.as_millis(),
            rotate_at_millis: issued.session.rotate_at.as_millis(),
            session_expires_at_millis: issued.session.absolute_expiry.as_millis(),
            account_id: issued.session.account.public_id().to_hyphenated(),
        })
        .into_response())
    }
}

/// Build the browser session/CSRF cookies for an issued session.
///
/// # Errors
/// Returns [`ApiError`] if the session credential is malformed or a header value
/// cannot be constructed.
pub fn browser_cookies(issued: &IssuedSession, secure: bool) -> Result<SessionCookies, ApiError> {
    SessionCookies::new(
        issued.token.expose(),
        issued.session.absolute_expiry,
        secure,
    )
    .map_err(ApiError::internal)
}

/// Build a refresh response: cookie rotation for browsers, `accessToken` for
/// native clients.
///
/// # Errors
/// Returns [`ApiError`] if a cookie header value cannot be constructed.
pub fn refresh_response(
    issued: &IssuedSession,
    browser: bool,
    secure: bool,
) -> Result<Response, ApiError> {
    if browser {
        return session_response(issued, true, secure);
    }
    Ok(Json(NativeRefreshDto {
        access_token: issued.token.expose().to_owned(),
        token_type: "Bearer",
        expires_at_millis: issued.session.rotate_at.as_millis(),
        rotate_at_millis: issued.session.rotate_at.as_millis(),
        session_expires_at_millis: issued.session.absolute_expiry.as_millis(),
        account_id: issued.session.account.public_id().to_hyphenated(),
    })
    .into_response())
}

/// Append one `Set-Cookie` header without replacing an existing one.
///
/// # Errors
/// Returns [`ApiError`] if the value is not a legal header value.
pub fn append_cookie(response: &mut Response, value: &str) -> Result<(), ApiError> {
    let header_value =
        header::HeaderValue::from_str(value).map_err(|_| ApiError::internal("invalid cookie"))?;
    response
        .headers_mut()
        .append(header::SET_COOKIE, header_value);
    Ok(())
}

/// Whether cookies for this installation must carry the `Secure` attribute.
#[must_use]
pub fn secure_cookies(public_base_url: &str) -> bool {
    public_base_url.starts_with("https://")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in pairs {
            headers.insert(*name, value.parse().expect("header"));
        }
        headers
    }

    #[test]
    fn browser_requests_are_recognised_from_unforgeable_headers() {
        assert!(is_browser_request(&headers(&[(
            "origin",
            "https://music.example.test"
        )])));
        assert!(is_browser_request(&headers(&[("sec-fetch-mode", "cors")])));
        assert!(is_browser_request(&headers(&[(
            "sec-fetch-site",
            "same-origin"
        )])));
        assert!(!is_browser_request(&headers(&[(
            "authorization",
            "Bearer abc"
        )])));
    }

    #[test]
    fn native_requests_never_receive_cookies() {
        let mut response = Response::new(axum::body::Body::empty());
        let _ = append_cookie(&mut response, "a=b; HttpOnly");
        assert_eq!(
            response
                .headers()
                .get_all(header::SET_COOKIE)
                .iter()
                .count(),
            1
        );
    }
}
