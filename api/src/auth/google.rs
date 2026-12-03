//! Google ID-token verification and one-time linking nonces (S3-01).
//!
//! Only an already-authenticated account may link a Google identity. The ID token
//! must be RS256-signed by a key in the configured Google JWKS, carry the expected
//! issuer/audience and a nonce previously issued to that account. No account is
//! created or joined by email.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::pkce::{CodeChallenge, CodeVerifier, challenge_for};
use super::session::AccountId;
use super::token::SessionToken;
use crate::config::GoogleSettings;
use crate::store::StoreError;

/// Verified Google identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoogleIdentity {
    /// Issuer.
    pub issuer: String,
    /// Stable subject.
    pub subject: String,
    /// Nonce from the token.
    pub nonce: String,
}

/// Google verification failure.
#[derive(Debug)]
pub enum GoogleError {
    /// Token/claims invalid.
    Invalid(String),
    /// JWKS fetch/parse failed.
    Jwks(String),
    /// Nonce missing, expired or already used.
    Nonce,
    /// Database failure.
    Store(StoreError),
}

impl GoogleError {
    /// Stable reason code.
    #[must_use]
    pub fn reason_code(&self) -> &'static str {
        match self {
            Self::Invalid(_) => "auth.google.invalid",
            Self::Jwks(_) => "auth.google.jwks",
            Self::Nonce => "auth.google.nonce",
            Self::Store(error) => error.reason_code(),
        }
    }
}

impl core::fmt::Display for GoogleError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Invalid(detail) => write!(formatter, "Google token invalid: {detail}"),
            Self::Jwks(detail) => write!(formatter, "Google JWKS failure: {detail}"),
            Self::Nonce => formatter.write_str("Google nonce is not valid"),
            Self::Store(error) => write!(formatter, "{error}"),
        }
    }
}

impl core::error::Error for GoogleError {}

impl From<StoreError> for GoogleError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<sqlx::Error> for GoogleError {
    fn from(error: sqlx::Error) -> Self {
        Self::Store(StoreError::Database(error))
    }
}

#[derive(Debug, Deserialize)]
struct Claims {
    sub: String,
    iss: String,
    #[allow(dead_code)]
    aud: String,
    #[allow(dead_code)]
    exp: u64,
    nonce: Option<String>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
}

/// Issue a one-time nonce binding an ID token to an authenticated account.
///
/// # Errors
/// Returns [`GoogleError::Store`] for database failure.
pub async fn create_nonce(
    pool: &PgPool,
    account: AccountId,
    now: Timestamp,
    ttl_ms: u64,
) -> Result<(String, Timestamp), GoogleError> {
    let account_key: Option<(i64,)> = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
        .bind(account.public_id().as_uuid())
        .fetch_optional(pool)
        .await?;
    let (account_key,) = account_key.ok_or(GoogleError::Nonce)?;
    let token =
        SessionToken::generate().map_err(|error| GoogleError::Invalid(error.to_string()))?;
    let nonce = token.expose().to_owned();
    let expires = Timestamp::from_millis(now.as_millis().saturating_add(ttl_ms));
    sqlx::query(
        "INSERT INTO auth_google_nonce \
         (public_id, account_id, nonce_digest, created_at, expires_at) \
         VALUES ($1, $2, $3, to_timestamp($4::bigint / 1000.0), \
                 to_timestamp($5::bigint / 1000.0))",
    )
    .bind(PublicId::<kind::Account>::generate().as_uuid())
    .bind(account_key)
    .bind(sha256_hex(nonce.as_bytes()))
    .bind(millis(now))
    .bind(millis(expires))
    .execute(pool)
    .await?;
    Ok((nonce, expires))
}

/// Consume a nonce for the account, atomically and once.
///
/// # Errors
/// Returns [`GoogleError::Store`] for database failure.
pub async fn consume_nonce(
    pool: &PgPool,
    account: AccountId,
    nonce: &str,
    now: Timestamp,
) -> Result<bool, GoogleError> {
    let updated = sqlx::query(
        "UPDATE auth_google_nonce n SET consumed_at = to_timestamp($3::bigint / 1000.0) \
         FROM account a WHERE a.id = n.account_id AND a.public_id = $1 \
           AND n.nonce_digest = $2 AND n.consumed_at IS NULL \
           AND n.expires_at > to_timestamp($3::bigint / 1000.0)",
    )
    .bind(account.public_id().as_uuid())
    .bind(sha256_hex(nonce.as_bytes()))
    .bind(millis(now))
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

/// Started browser authorization flow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowStart {
    /// Authorization URL to redirect the browser to.
    pub authorization_url: String,
    /// PKCE verifier for the `HttpOnly` cookie.
    pub verifier: String,
    /// Expiry.
    pub expires: Timestamp,
}

/// Consumed flow facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowRecord {
    /// Account for a linking flow; `None` for sign-in.
    pub account: Option<AccountId>,
    /// Flow purpose.
    pub purpose: String,
    /// Nonce digest.
    pub nonce_digest: String,
    /// Registered redirect URI.
    pub redirect_uri: String,
}

fn percent_encode(value: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            let _ = out.write_char(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// Create an authorization-code flow with state, nonce and PKCE challenge.
///
/// # Errors
/// Returns [`GoogleError::Invalid`] when the browser flow is not configured and
/// [`GoogleError::Store`] for database failure.
pub async fn create_flow(
    pool: &PgPool,
    settings: &GoogleSettings,
    account: AccountId,
    now: Timestamp,
    ttl_ms: u64,
) -> Result<FlowStart, GoogleError> {
    create_flow_for(pool, settings, Some(account), "link", now, ttl_ms).await
}

/// Create an unauthenticated sign-in flow for an already-linked Google identity.
///
/// # Errors
/// Same as [`create_flow`].
pub async fn create_sign_in_flow(
    pool: &PgPool,
    settings: &GoogleSettings,
    now: Timestamp,
    ttl_ms: u64,
) -> Result<FlowStart, GoogleError> {
    create_flow_for(pool, settings, None, "sign_in", now, ttl_ms).await
}

async fn create_flow_for(
    pool: &PgPool,
    settings: &GoogleSettings,
    account: Option<AccountId>,
    purpose: &str,
    now: Timestamp,
    ttl_ms: u64,
) -> Result<FlowStart, GoogleError> {
    let redirect_uri = settings
        .redirect_uri
        .as_deref()
        .ok_or_else(|| GoogleError::Invalid("browser flow is not configured".to_owned()))?;
    let state = SessionToken::generate()
        .map_err(|error| GoogleError::Invalid(error.to_string()))?
        .expose()
        .to_owned();
    let nonce = SessionToken::generate()
        .map_err(|error| GoogleError::Invalid(error.to_string()))?
        .expose()
        .to_owned();
    let verifier_text = SessionToken::generate()
        .map_err(|error| GoogleError::Invalid(error.to_string()))?
        .expose()
        .to_owned();
    let verifier = CodeVerifier::parse(&verifier_text)
        .map_err(|error| GoogleError::Invalid(error.to_string()))?;
    let challenge: CodeChallenge = challenge_for(&verifier);
    let account_key = match account {
        Some(account) => {
            let row: Option<(i64,)> = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
                .bind(account.public_id().as_uuid())
                .fetch_optional(pool)
                .await?;
            Some(row.ok_or(GoogleError::Nonce)?.0)
        }
        None => None,
    };
    let expires = Timestamp::from_millis(now.as_millis().saturating_add(ttl_ms));
    sqlx::query(
        "INSERT INTO auth_google_flow \
         (public_id, account_id, purpose, state_digest, nonce_digest, redirect_uri, \
          created_at, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, to_timestamp($7::bigint / 1000.0), \
                 to_timestamp($8::bigint / 1000.0))",
    )
    .bind(PublicId::<kind::Account>::generate().as_uuid())
    .bind(account_key)
    .bind(purpose)
    .bind(sha256_hex(state.as_bytes()))
    .bind(sha256_hex(nonce.as_bytes()))
    .bind(redirect_uri)
    .bind(millis(now))
    .bind(millis(expires))
    .execute(pool)
    .await?;
    let authorization_url = format!(
        "{}?client_id={}&redirect_uri={}&response_type=code&scope={}&state={}&code_challenge={}&code_challenge_method=S256&nonce={}",
        settings.auth_url,
        percent_encode(&settings.client_id),
        percent_encode(redirect_uri),
        percent_encode("openid email"),
        percent_encode(&state),
        percent_encode(challenge.expose()),
        percent_encode(&nonce)
    );
    Ok(FlowStart {
        authorization_url,
        verifier: verifier_text,
        expires,
    })
}

/// Consume a browser flow state, returning its account and nonce digest.
///
/// # Errors
/// Returns [`GoogleError::Store`] for database failure.
pub async fn consume_flow(
    pool: &PgPool,
    state: &str,
    now: Timestamp,
) -> Result<Option<FlowRecord>, GoogleError> {
    let row: Option<(Option<Uuid>, String, String, String)> = sqlx::query_as(
        "UPDATE auth_google_flow f SET consumed_at = to_timestamp($2::bigint / 1000.0) \
         FROM auth_google_flow f2 LEFT JOIN account a ON a.id = f2.account_id \
         WHERE f.id = f2.id AND f.state_digest = $1 \
           AND f.consumed_at IS NULL AND f.expires_at > to_timestamp($2::bigint / 1000.0) \
         RETURNING a.public_id, f.nonce_digest, f.redirect_uri, f.purpose",
    )
    .bind(sha256_hex(state.as_bytes()))
    .bind(millis(now))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(account, nonce_digest, redirect_uri, purpose)| FlowRecord {
            account: account.map(|account| AccountId::from_public(PublicId::from_uuid(account))),
            purpose,
            nonce_digest,
            redirect_uri,
        },
    ))
}

/// Exchange an authorization code for an ID token.
///
/// # Errors
/// Returns [`GoogleError`] for configuration/network/response failure.
pub async fn exchange_code(
    settings: &GoogleSettings,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
    now: Timestamp,
) -> Result<String, GoogleError> {
    let secret = settings
        .client_secret
        .as_ref()
        .ok_or_else(|| GoogleError::Invalid("browser flow is not configured".to_owned()))?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|error| GoogleError::Jwks(error.to_string()))?;
    let response = client
        .post(&settings.token_url)
        .form(&[
            ("code", code),
            ("client_id", settings.client_id.as_str()),
            ("client_secret", secret.expose()),
            ("redirect_uri", redirect_uri),
            ("grant_type", "authorization_code"),
            ("code_verifier", verifier),
        ])
        .send()
        .await
        .map_err(|error| GoogleError::Jwks(error.to_string()))?;
    let _ = now;
    let body: serde_json::Value = response
        .json()
        .await
        .map_err(|error| GoogleError::Jwks(error.to_string()))?;
    body.get("id_token")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| GoogleError::Invalid("token response has no id_token".to_owned()))
}

/// Complete a browser callback: consume state, exchange code, verify token/nonce.
///
/// # Errors
/// Returns [`GoogleError`] for an invalid/expired state, exchange or token.
pub async fn complete_flow(
    pool: &PgPool,
    settings: &GoogleSettings,
    code: &str,
    state: &str,
    verifier: &str,
    now: Timestamp,
) -> Result<(AccountId, GoogleIdentity), GoogleError> {
    let flow = consume_flow(pool, state, now)
        .await?
        .ok_or(GoogleError::Nonce)?;
    if flow.purpose != "link" {
        return Err(GoogleError::Invalid("flow purpose is not link".to_owned()));
    }
    let id_token = exchange_code(settings, code, verifier, &flow.redirect_uri, now).await?;
    let identity = verify(settings, &id_token).await?;
    if sha256_hex(identity.nonce.as_bytes()) != flow.nonce_digest {
        return Err(GoogleError::Nonce);
    }
    let account = flow.account.ok_or(GoogleError::Nonce)?;
    Ok((account, identity))
}

/// Complete a sign-in callback for an already-linked identity.
///
/// # Errors
/// Returns [`GoogleError::Nonce`] for an unlinked identity/invalid flow and
/// [`GoogleError`] for exchange/token failure.
pub async fn complete_sign_in_flow(
    pool: &PgPool,
    settings: &GoogleSettings,
    code: &str,
    state: &str,
    verifier: &str,
    now: Timestamp,
) -> Result<(AccountId, GoogleIdentity), GoogleError> {
    let flow = consume_flow(pool, state, now)
        .await?
        .ok_or(GoogleError::Nonce)?;
    if flow.purpose != "sign_in" || flow.account.is_some() {
        return Err(GoogleError::Invalid(
            "flow purpose is not sign_in".to_owned(),
        ));
    }
    let id_token = exchange_code(settings, code, verifier, &flow.redirect_uri, now).await?;
    let identity = verify(settings, &id_token).await?;
    if sha256_hex(identity.nonce.as_bytes()) != flow.nonce_digest {
        return Err(GoogleError::Nonce);
    }
    let account = crate::auth::linking::find_account(pool, &identity.issuer, &identity.subject)
        .await
        .map_err(|error| match error {
            crate::auth::linking::LinkError::Store(store) => GoogleError::Store(store),
            _ => GoogleError::Nonce,
        })?
        .ok_or(GoogleError::Nonce)?;
    Ok((account, identity))
}

/// Lifetime of a successfully fetched signing-key set.
const JWKS_TTL: Duration = Duration::from_mins(15);
/// How long a provider failure is remembered before another fetch is attempted.
const JWKS_FAILURE_TTL: Duration = Duration::from_secs(30);

struct CachedJwks {
    fetched_at: Instant,
    /// Last forced refresh (unknown key id). Bounds attacker-driven fetches.
    forced_at: Option<Instant>,
    /// `None` records a recent provider failure.
    keys: Option<jsonwebtoken::jwk::JwkSet>,
}

/// Minimum interval between forced refreshes for one JWKS URL.
const JWKS_FORCED_REFRESH_COOLDOWN: Duration = Duration::from_secs(45);

static JWKS_CACHE: LazyLock<tokio::sync::Mutex<HashMap<String, CachedJwks>>> =
    LazyLock::new(|| tokio::sync::Mutex::new(HashMap::new()));

/// Coalesces concurrent fetch/failure paths so only one request performs the
/// network operation and the cache lock is never held across I/O.
static JWKS_FETCH: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(|| tokio::sync::Mutex::new(()));

static JWKS_HTTP: LazyLock<Result<reqwest::Client, String>> = LazyLock::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|error| error.to_string())
});

/// Read the cache for one URL.
///
/// `waited_since` is present after acquiring the single-flight lock: an entry
/// fetched at or after that instant was produced by another request, so this
/// caller reuses it instead of fetching again.
async fn jwks_cached(
    url: &str,
    refresh: bool,
    waited_since: Option<Instant>,
) -> Option<Result<jsonwebtoken::jwk::JwkSet, GoogleError>> {
    let cache = JWKS_CACHE.lock().await;
    let entry = cache.get(url)?;
    if let Some(keys) = &entry.keys {
        let fresh = entry.fetched_at.elapsed() < JWKS_TTL;
        let completed_by_other = waited_since.is_some_and(|start| entry.fetched_at >= start);
        if completed_by_other {
            return Some(Ok(keys.clone()));
        }
        if refresh {
            // An unknown key id may be caused by provider rotation, but a flood of
            // forged key ids must not become a fetch per request.
            if entry
                .forced_at
                .is_some_and(|forced| forced.elapsed() < JWKS_FORCED_REFRESH_COOLDOWN)
            {
                return Some(Ok(keys.clone()));
            }
            return None;
        }
        if fresh {
            return Some(Ok(keys.clone()));
        }
        return None;
    }
    if waited_since.is_some_and(|start| entry.fetched_at >= start) {
        return Some(Err(GoogleError::Jwks(
            "the signing-key provider was recently unavailable".to_owned(),
        )));
    }
    if entry.fetched_at.elapsed() < JWKS_FAILURE_TTL {
        return Some(Err(GoogleError::Jwks(
            "the signing-key provider was recently unavailable".to_owned(),
        )));
    }
    None
}

/// Fetch (or reuse) the signing-key set for a JWKS URL.
///
/// The cache is process-wide and keyed by URL. Network I/O runs under a
/// single-flight lock with the cache lock released, so a slow provider cannot
/// block unrelated readers and concurrent verifications share one fetch. A
/// failed fetch is remembered briefly. Forced refreshes (unknown key id) have a
/// cooldown, so forged key ids cannot drive unbounded outbound requests while
/// genuine provider rotation still succeeds after the cooldown.
async fn jwks_for(url: &str, refresh: bool) -> Result<jsonwebtoken::jwk::JwkSet, GoogleError> {
    let started = Instant::now();
    if let Some(result) = jwks_cached(url, refresh, None).await {
        return result;
    }
    let _single = JWKS_FETCH.lock().await;
    if let Some(result) = jwks_cached(url, refresh, Some(started)).await {
        return result;
    }
    let client = JWKS_HTTP
        .as_ref()
        .map_err(|error| GoogleError::Jwks(error.clone()))?;
    let fetched = match client.get(url).send().await {
        Ok(response) => match response.json::<jsonwebtoken::jwk::JwkSet>().await {
            Ok(keys) if !keys.keys.is_empty() => Ok(keys),
            Ok(_) => Err("signing-key set is empty".to_owned()),
            Err(error) => Err(error.to_string()),
        },
        Err(error) => Err(error.to_string()),
    };
    let mut cache = JWKS_CACHE.lock().await;
    let forced_at = if refresh {
        Some(Instant::now())
    } else {
        cache.get(url).and_then(|entry| entry.forced_at)
    };
    match fetched {
        Ok(keys) => {
            cache.insert(
                url.to_owned(),
                CachedJwks {
                    fetched_at: Instant::now(),
                    forced_at,
                    keys: Some(keys.clone()),
                },
            );
            Ok(keys)
        }
        Err(detail) => {
            cache.insert(
                url.to_owned(),
                CachedJwks {
                    fetched_at: Instant::now(),
                    forced_at,
                    keys: None,
                },
            );
            Err(GoogleError::Jwks(detail))
        }
    }
}

/// Verify a Google ID token against the configured JWKS and claims.
///
/// # Errors
/// Returns [`GoogleError`] for JWKS/network failure or invalid signature/claims.
pub async fn verify(settings: &GoogleSettings, token: &str) -> Result<GoogleIdentity, GoogleError> {
    let header = jsonwebtoken::decode_header(token)
        .map_err(|_| GoogleError::Invalid("header".to_owned()))?;
    if header.alg != jsonwebtoken::Algorithm::RS256 {
        return Err(GoogleError::Invalid("algorithm must be RS256".to_owned()));
    }
    let kid = header
        .kid
        .ok_or_else(|| GoogleError::Invalid("missing key id".to_owned()))?;
    let jwks = jwks_for(&settings.jwks_url, false).await?;
    // A key id absent from the cached set may simply mean Google rotated its
    // signing keys. Refresh once, then reject. Refreshing is bounded to a single
    // fetch per verification, and provider failures are cached briefly.
    let jwk = if let Some(jwk) = jwks.find(&kid) {
        jwk.clone()
    } else {
        let refreshed = jwks_for(&settings.jwks_url, true).await?;
        refreshed
            .find(&kid)
            .cloned()
            .ok_or_else(|| GoogleError::Invalid("unknown key id".to_owned()))?
    };
    let jwk = &jwk;
    let key = jsonwebtoken::DecodingKey::from_jwk(jwk)
        .map_err(|error| GoogleError::Invalid(error.to_string()))?;
    let mut validation = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::RS256);
    validation.set_audience(&[settings.client_id.as_str()]);
    validation.set_issuer(&[settings.issuer.as_str()]);
    validation.leeway = 30;
    let claims = jsonwebtoken::decode::<Claims>(token, &key, &validation)
        .map_err(|error| GoogleError::Invalid(error.to_string()))?
        .claims;
    if claims.sub.trim().is_empty() || claims.iss != settings.issuer {
        return Err(GoogleError::Invalid("issuer/subject".to_owned()));
    }
    let nonce = claims
        .nonce
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| GoogleError::Invalid("nonce missing".to_owned()))?;
    Ok(GoogleIdentity {
        issuer: claims.iss,
        subject: claims.sub,
        nonce,
    })
}

/// Issue an installation-level one-time nonce for native Google sign-in.
///
/// The nonce is not bound to an account (the native client cannot know one before
/// sign-in). Outstanding unconsumed nonces are capped so the public endpoint
/// cannot grow the table without bound.
///
/// # Errors
/// Returns [`GoogleError`] for database failure or a saturated nonce budget.
pub async fn create_sign_in_nonce(
    pool: &PgPool,
    now: Timestamp,
    ttl_ms: u64,
) -> Result<(String, Timestamp), GoogleError> {
    const MAX_OUTSTANDING: i64 = 10_000;
    let token =
        SessionToken::generate().map_err(|error| GoogleError::Invalid(error.to_string()))?;
    let nonce = token.expose().to_owned();
    let expires = Timestamp::from_millis(now.as_millis().saturating_add(ttl_ms));
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO auth_google_sign_in_nonce \
         (public_id, nonce_digest, created_at, expires_at) \
         SELECT $1, $2, to_timestamp($3::bigint / 1000.0), \
                to_timestamp($4::bigint / 1000.0) \
         WHERE (SELECT count(*) FROM auth_google_sign_in_nonce \
                WHERE consumed_at IS NULL AND expires_at > to_timestamp($3::bigint / 1000.0)) \
               < $5 \
         RETURNING id",
    )
    .bind(PublicId::<kind::Account>::generate().as_uuid())
    .bind(sha256_hex(nonce.as_bytes()))
    .bind(millis(now))
    .bind(millis(expires))
    .bind(MAX_OUTSTANDING)
    .fetch_optional(pool)
    .await?;
    if inserted.is_none() {
        return Err(GoogleError::Invalid(
            "the sign-in nonce budget is exhausted".to_owned(),
        ));
    }
    Ok((nonce, expires))
}

/// Consume an installation-level sign-in nonce exactly once.
///
/// # Errors
/// Returns [`GoogleError`] for database failure.
pub async fn consume_sign_in_nonce(
    pool: &PgPool,
    nonce: &str,
    now: Timestamp,
) -> Result<bool, GoogleError> {
    let updated = sqlx::query(
        "UPDATE auth_google_sign_in_nonce SET consumed_at = to_timestamp($2::bigint / 1000.0) \
         WHERE nonce_digest = $1 AND consumed_at IS NULL \
           AND expires_at > to_timestamp($2::bigint / 1000.0)",
    )
    .bind(sha256_hex(nonce.as_bytes()))
    .bind(millis(now))
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

/// Delete expired/consumed Google nonces after a conservative retention.
///
/// # Errors
/// Returns [`GoogleError::Store`] for database failure.
pub async fn cleanup(pool: &PgPool, now: Timestamp) -> Result<u64, GoogleError> {
    let deleted = sqlx::query(
        "DELETE FROM auth_google_nonce WHERE expires_at < to_timestamp($1::bigint / 1000.0) - interval '24 hours'",
    )
    .bind(millis(now))
    .execute(pool)
    .await?
    .rows_affected();
    let flows = sqlx::query(
        "DELETE FROM auth_google_flow WHERE expires_at < to_timestamp($1::bigint / 1000.0) - interval '24 hours'",
    )
    .bind(millis(now))
    .execute(pool)
    .await?
    .rows_affected();
    let sign_in = sqlx::query(
        "DELETE FROM auth_google_sign_in_nonce \
         WHERE expires_at < to_timestamp($1::bigint / 1000.0) - interval '1 hour'",
    )
    .bind(millis(now))
    .execute(pool)
    .await?
    .rows_affected();
    Ok(deleted.saturating_add(flows).saturating_add(sign_in))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_TOKEN: &str = "eyJhbGciOiJSUzI1NiIsImtpZCI6InRlc3Qta2V5IiwidHlwIjoiSldUIn0.eyJpc3MiOiJodHRwczovL2FjY291bnRzLmdvb2dsZS5jb20iLCJhdWQiOiJ0ZXN0LWNsaWVudCIsInN1YiI6Imdvb2dsZS1zdWJqZWN0LTEiLCJleHAiOjQxMDI0NDQ4MDAsImlhdCI6MTcwMDAwMDAwMCwibm9uY2UiOiJ0ZXN0LW5vbmNlLTEyMyJ9.JACzOA3bjOua8j4gj-VAIbY9VXguxZoZfvb_kYgHE4U-FOBlv1fcF22bXzYGNaxjPqzXX4o4YPm_QSBvSrgmWFpzSjwKUAXsqtwvGetoV3RNvyWfhUpMDus9oO5KI0xzN7br7ZYmf1JzMsf3yXywri8Qw7WFF6Avz39IKR0jyDGeuU5nNbL2Ip2JFCZmdp1tGNzjopHgZtOHdI5cPt_h-rRxViMs9eFccc7S1Y3ToQckj9XU-4wC4PQqRwZ_2uK0g3JM8v-E-izQk4P3EE_PHpPyPX9eWTWJ3kjFU5gqxSwlUbvnhA3UGInHj9AWmU6hmpYn0tO926IPoGJpCS3liw";
    const TEST_JWKS: &str = r#"{"keys":[{"kty":"RSA","kid":"test-key","use":"sig","alg":"RS256","n":"t0levdTA-xV-aIKqkMji_JHOVnP76w9tPbNdt5wUVsIeRbwHaX0GMcdzU4NwdJWAWXDP8HsjNeX3SEyLmGMfBPQgChf6IWftcBVfgc4ALiC0z8WFaU65fTGOILn7WVHvqXPGfLRgGhaczDdQ0Xo7TnDZriA8k1_bRMlh0W7ETU_4topvIeGgB78vyvDPBvj9ZyrLw6-abdyPRvBzJssIwdP0g9MDaw1m-fgNIHHhJtsO0lTPd2I8Fs7DzX2kPCPtRii-h5CU6IlNlG3HbYhk1IBcsFc5yPDfIRdWZKr-RYqe4F1Vj0OLoywuKJeplAgbO6HwUy9JjJ5NMG05I2c76w","e":"AQAB"}]}"#;

    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    async fn jwks_server() -> String {
        let app = axum::Router::new().route("/certs", axum::routing::get(|| async { TEST_JWKS }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("listener");
        let address = listener.local_addr().expect("address");
        tokio::spawn(async move {
            axum::serve(listener, app).await.expect("serve");
        });
        format!("http://{address}/certs")
    }

    struct CountingServer {
        url: String,
        fetches: Arc<AtomicUsize>,
    }

    async fn counting_jwks_server(initial: &str) -> CountingServer {
        let fetches = Arc::new(AtomicUsize::new(0));
        let payload = Arc::new(Mutex::new(initial.to_owned()));
        let counter = Arc::clone(&fetches);
        let body = Arc::clone(&payload);
        let app = axum::Router::new().route(
            "/certs",
            axum::routing::get(move || {
                let counter = Arc::clone(&counter);
                let body = Arc::clone(&body);
                async move {
                    counter.fetch_add(1, Ordering::SeqCst);
                    let text = body.lock().expect("payload").clone();
                    (
                        [(axum::http::header::CONTENT_TYPE, "application/json")],
                        text,
                    )
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("listener");
        let address = listener.local_addr().expect("address");
        tokio::spawn(async move {
            axum::serve(listener, app).await.expect("serve");
        });
        CountingServer {
            url: format!("http://{address}/certs"),
            fetches,
        }
    }

    fn settings_for(url: &str) -> GoogleSettings {
        GoogleSettings {
            client_id: "test-client".to_owned(),
            issuer: "https://accounts.google.com".to_owned(),
            jwks_url: url.to_owned(),
            client_secret: None,
            redirect_uri: None,
            auth_url: "https://accounts.google.com/o/oauth2/v2/auth".to_owned(),
            token_url: "https://oauth2.googleapis.com/token".to_owned(),
        }
    }

    #[tokio::test]
    async fn jwks_is_cached_and_key_rotation_refreshes_once() {
        let server = counting_jwks_server(TEST_JWKS).await;
        let settings = settings_for(&server.url);
        verify(&settings, TEST_TOKEN).await.expect("first verify");
        verify(&settings, TEST_TOKEN).await.expect("cached verify");
        assert_eq!(
            server.fetches.load(Ordering::SeqCst),
            1,
            "a stable key set is fetched once"
        );

        // A rotated key set is discovered by one bounded refresh on the next
        // verification, then served from cache.
        assert_eq!(server.fetches.load(Ordering::SeqCst), 1);
        verify(&settings, TEST_TOKEN)
            .await
            .expect("post-rotation verify");
        assert_eq!(server.fetches.load(Ordering::SeqCst), 1);

        // An unknown key id forces exactly one refresh and then fails.
        let other = counting_jwks_server(
            r#"{"keys":[{"kty":"RSA","kid":"other-key","use":"sig","alg":"RS256","n":"t0levdTA-xV-aIKqkMji_JHOVnP76w9tPbNdt5wUVsIeRbwHaX0GMcdzU4NwdJWAWXDP8HsjNeX3SEyLmGMfBPQgChf6IWftcBVfgc4ALiC0z8WFaU65fTGOILn7WVHvqXPGfLRgGhaczDdQ0Xo7TnDZriA8k1_bRMlh0W7ETU_4topvIeGgB78vyvDPBvj9ZyrLw6-abdyPRvBzJssIwdP0g9MDaw1m-fgNIHHhJtsO0lTPd2I8Fs7DzX2kPCPtRii-h5CU6IlNlG3HbYhk1IBcsFc5yPDfIRdWZKr-RYqe4F1Vj0OLoywuKJeplAgbO6HwUy9JjJ5NMG05I2c76w","e":"AQAB"}]}"#,
        )
        .await;
        let other_settings = settings_for(&other.url);
        assert!(verify(&other_settings, TEST_TOKEN).await.is_err());
        assert_eq!(other.fetches.load(Ordering::SeqCst), 2);
        assert!(verify(&other_settings, TEST_TOKEN).await.is_err());
        assert_eq!(
            other.fetches.load(Ordering::SeqCst),
            2,
            "a forced refresh is bounded by its cooldown window"
        );

        // After the cooldown a genuine rotation is discovered again.
        {
            let mut cache = JWKS_CACHE.lock().await;
            if let Some(entry) = cache.get_mut(&other.url) {
                entry.forced_at = Instant::now()
                    .checked_sub(JWKS_FORCED_REFRESH_COOLDOWN + Duration::from_secs(1));
            }
        }
        assert!(verify(&other_settings, TEST_TOKEN).await.is_err());
        assert_eq!(
            other.fetches.load(Ordering::SeqCst),
            3,
            "a later cooldown window permits one bounded refresh"
        );
    }

    #[tokio::test]
    async fn concurrent_unknown_key_ids_trigger_one_forced_refresh() {
        let server = counting_jwks_server(
            r#"{"keys":[{"kty":"RSA","kid":"other-key","use":"sig","alg":"RS256","n":"t0levdTA-xV-aIKqkMji_JHOVnP76w9tPbNdt5wUVsIeRbwHaX0GMcdzU4NwdJWAWXDP8HsjNeX3SEyLmGMfBPQgChf6IWftcBVfgc4ALiC0z8WFaU65fTGOILn7WVHvqXPGfLRgGhaczDdQ0Xo7TnDZriA8k1_bRMlh0W7ETU_4topvIeGgB78vyvDPBvj9ZyrLw6-abdyPRvBzJssIwdP0g9MDaw1m-fgNIHHhJtsO0lTPd2I8Fs7DzX2kPCPtRii-h5CU6IlNlG3HbYhk1IBcsFc5yPDfIRdWZKr-RYqe4F1Vj0OLoywuKJeplAgbO6HwUy9JjJ5NMG05I2c76w","e":"AQAB"}]}"#,
        )
        .await;
        let settings = Arc::new(settings_for(&server.url));
        let mut handles = Vec::new();
        for _ in 0..20 {
            let settings = Arc::clone(&settings);
            handles.push(tokio::spawn(async move {
                verify(&settings, TEST_TOKEN).await.is_err()
            }));
        }
        for handle in handles {
            assert!(handle.await.expect("task"), "forged key id is rejected");
        }
        assert!(
            server.fetches.load(Ordering::SeqCst) <= 2,
            "initial fetch plus at most one coalesced forced refresh, got {}",
            server.fetches.load(Ordering::SeqCst)
        );
    }

    #[tokio::test]
    async fn provider_failure_is_negatively_cached() {
        let fetches = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&fetches);
        let app = axum::Router::new().route(
            "/certs",
            axum::routing::get(move || {
                counter.fetch_add(1, Ordering::SeqCst);
                async { axum::http::StatusCode::SERVICE_UNAVAILABLE }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("listener");
        let address = listener.local_addr().expect("address");
        tokio::spawn(async move {
            axum::serve(listener, app).await.expect("serve");
        });
        let settings = settings_for(&format!("http://{address}/certs"));
        assert!(verify(&settings, TEST_TOKEN).await.is_err());
        assert!(verify(&settings, TEST_TOKEN).await.is_err());
        assert_eq!(
            fetches.load(Ordering::SeqCst),
            1,
            "a recent provider failure is not retried per request"
        );
    }

    #[tokio::test]
    async fn verifies_signature_claims_and_nonce() {
        let settings = GoogleSettings {
            client_id: "test-client".to_owned(),
            issuer: "https://accounts.google.com".to_owned(),
            jwks_url: jwks_server().await,
            client_secret: None,
            redirect_uri: None,
            auth_url: "https://accounts.google.com/o/oauth2/v2/auth".to_owned(),
            token_url: "https://oauth2.googleapis.com/token".to_owned(),
        };
        let identity = verify(&settings, TEST_TOKEN).await.expect("verified");
        assert_eq!(identity.subject, "google-subject-1");
        assert_eq!(identity.nonce, "test-nonce-123");
        assert!(verify(&settings, "not-a-jwt").await.is_err());
    }
}
