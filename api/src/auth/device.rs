//! Headless device authorization grant (S3-03).
//!
//! A client requests a device/user code, the user approves it from an
//! authenticated recent session, and the polling client receives one scoped
//! automation credential. Codes are stored as digests and consumed once.

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sha2::{Digest, Sha256};
use sqlx::types::Uuid;
use sqlx::{PgPool, Postgres, Transaction};

use super::session::AccountId;
use super::token::SessionToken;
use crate::store::StoreError;

/// Supported device-grant scopes.
pub const SCOPES: [&str; 12] = crate::auth::automation::SCOPES;
/// Default polling interval.
pub const DEFAULT_INTERVAL_SECONDS: u32 = 5;

/// Device grant failure.
#[derive(Debug)]
pub enum DeviceError {
    /// Database failure.
    Store(StoreError),
    /// Invalid client/scope/code input.
    Invalid(String),
    /// Unknown or expired code.
    NotFound,
    /// Code is already consumed/denied.
    Unavailable,
    /// Approval attempt budget exhausted.
    RateLimited,
    /// The account may not delegate the requested scope.
    Forbidden(String),
}

impl DeviceError {
    /// Stable reason code.
    #[must_use]
    pub fn reason_code(&self) -> &'static str {
        match self {
            Self::Store(error) => error.reason_code(),
            Self::Invalid(_) => "auth.device.invalid",
            Self::NotFound => "auth.device.not_found",
            Self::Unavailable => "auth.device.unavailable",
            Self::RateLimited => "auth.device.rate_limited",
            Self::Forbidden(_) => "auth.device.forbidden",
        }
    }
}

impl core::fmt::Display for DeviceError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Store(error) => write!(formatter, "{error}"),
            Self::Invalid(detail) => write!(formatter, "device authorization: {detail}"),
            Self::NotFound => formatter.write_str("device authorization code not found"),
            Self::Unavailable => formatter.write_str("device authorization code is unavailable"),
            Self::RateLimited => formatter.write_str("device approval attempts are rate limited"),
            Self::Forbidden(detail) => write!(formatter, "device scope is not delegable: {detail}"),
        }
    }
}

impl core::error::Error for DeviceError {}

impl From<StoreError> for DeviceError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<sqlx::Error> for DeviceError {
    fn from(error: sqlx::Error) -> Self {
        Self::Store(StoreError::Database(error))
    }
}

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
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

/// Published user-code alphabet: 32 unambiguous symbols (no I, O, 0 or 1).
pub const USER_CODE_ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
/// Number of random symbols in a user code (rendered as two groups of four).
pub const USER_CODE_SYMBOLS: usize = 8;

/// Encode deterministic entropy as a user code.
///
/// 256 is an exact multiple of 32, so reducing each random byte modulo the
/// alphabet length is unbiased for uniformly random input.
fn encode_user_code(random: [u8; USER_CODE_SYMBOLS]) -> String {
    let mut code = String::with_capacity(USER_CODE_SYMBOLS + 1);
    for (index, byte) in random.iter().enumerate() {
        if index == USER_CODE_SYMBOLS / 2 {
            code.push('-');
        }
        code.push(char::from(
            USER_CODE_ALPHABET[usize::from(*byte) % USER_CODE_ALPHABET.len()],
        ));
    }
    code
}

fn user_code() -> Result<String, DeviceError> {
    let mut random = [0u8; USER_CODE_SYMBOLS];
    getrandom::fill(&mut random)
        .map_err(|error| DeviceError::Invalid(format!("entropy unavailable: {error}")))?;
    Ok(encode_user_code(random))
}

/// Normalize a user code for digest lookup.
#[must_use]
pub fn normalize_user_code(value: &str) -> String {
    value
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|character| character.to_ascii_uppercase())
        .collect()
}

/// Started device grant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartedDevice {
    /// Opaque polling code (returned once).
    pub device_code: String,
    /// Human-entered code (returned once).
    pub user_code: String,
    /// Expiry in seconds.
    pub expires_in: u64,
    /// Polling interval in seconds.
    pub interval: u32,
}

type DeviceRow = (i64, String, Option<Uuid>, i32, Option<i64>);

/// Poll outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Poll {
    /// User has not approved yet.
    Pending,
    /// Client polled faster than the interval.
    SlowDown,
    /// User denied.
    Denied,
    /// Code expired/consumed.
    Expired,
    /// Approved; caller may issue one credential for this account/scopes.
    Approved {
        /// Account.
        account: AccountId,
        /// Requested scopes.
        scopes: Vec<String>,
    },
}

fn validate_scopes(scopes: &[String]) -> Result<Vec<String>, DeviceError> {
    let mut unique = Vec::new();
    for scope in scopes {
        if !SCOPES.contains(&scope.as_str()) {
            return Err(DeviceError::Invalid(format!("unsupported scope {scope}")));
        }
        if !unique.contains(scope) {
            unique.push(scope.clone());
        }
    }
    if unique.is_empty() {
        return Err(DeviceError::Invalid(
            "at least one scope is required".to_owned(),
        ));
    }
    Ok(unique)
}

/// Start a device grant.
///
/// # Errors
/// Returns [`DeviceError`] for invalid scopes/generation or database failure.
pub async fn start(
    pool: &PgPool,
    client_id: &str,
    scopes: &[String],
    now: Timestamp,
    ttl_ms: u64,
) -> Result<StartedDevice, DeviceError> {
    let scopes = validate_scopes(scopes)?;
    let device =
        SessionToken::generate().map_err(|error| DeviceError::Invalid(error.to_string()))?;
    let user = user_code()?;
    let expires = Timestamp::from_millis(now.as_millis().saturating_add(ttl_ms));
    let mut tx = pool.begin().await?;
    let (id,): (i64,) = sqlx::query_as(
        "INSERT INTO auth_device_code \
         (public_id, device_code_digest, user_code_digest, client_id, created_at, expires_at, \
          interval_seconds) \
         VALUES ($1, $2, $3, $4, to_timestamp($5::bigint / 1000.0), \
                 to_timestamp($6::bigint / 1000.0), $7) RETURNING id",
    )
    .bind(PublicId::<kind::Session>::generate().as_uuid())
    .bind(sha256_hex(device.expose().as_bytes()))
    .bind(sha256_hex(normalize_user_code(&user).as_bytes()))
    .bind(client_id)
    .bind(millis(now))
    .bind(millis(expires))
    .bind(i32::try_from(DEFAULT_INTERVAL_SECONDS).unwrap_or(5))
    .fetch_one(&mut *tx)
    .await?;
    for scope in &scopes {
        sqlx::query("INSERT INTO auth_device_scope (device_id, scope) VALUES ($1, $2)")
            .bind(id)
            .bind(scope)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(StartedDevice {
        device_code: device.expose().to_owned(),
        user_code: user,
        expires_in: ttl_ms / 1_000,
        interval: DEFAULT_INTERVAL_SECONDS,
    })
}

/// Reserve one approval/denial attempt for an account.
///
/// # Errors
/// Returns [`DeviceError::RateLimited`] when the 15-minute budget is exhausted
/// and [`DeviceError`] for database failure.
pub async fn reserve_attempt(
    pool: &PgPool,
    account: AccountId,
    now: Timestamp,
) -> Result<(), DeviceError> {
    let mut tx = pool.begin().await?;
    // Serialize the whole check-and-insert budget update per account. Without
    // this lock, concurrent requests each observe count < limit and together
    // exceed it under READ COMMITTED.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(account.public_id().to_hyphenated())
        .execute(&mut *tx)
        .await?;
    let row: Option<(i64,)> = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
        .bind(account.public_id().as_uuid())
        .fetch_optional(&mut *tx)
        .await?;
    let (account_key,) = row.ok_or(DeviceError::NotFound)?;
    let recent: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth_device_attempt          WHERE account_id = $1 AND attempted_at > to_timestamp($2::bigint / 1000.0) - interval '15 minutes'",
    )
    .bind(account_key)
    .bind(millis(now))
    .fetch_one(&mut *tx)
    .await?;
    if recent >= 10 {
        return Err(DeviceError::RateLimited);
    }
    sqlx::query(
        "INSERT INTO auth_device_attempt (account_id, attempted_at)          VALUES ($1, to_timestamp($2::bigint / 1000.0))",
    )
    .bind(account_key)
    .bind(millis(now))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Approve a device grant for the authenticated account.
///
/// # Errors
/// Returns [`DeviceError::NotFound`] for unknown/expired codes and database
/// failure.
pub async fn approve(
    pool: &PgPool,
    user_code: &str,
    client_id: Option<&str>,
    expected_scopes: Option<&[String]>,
    account: AccountId,
    now: Timestamp,
) -> Result<Vec<String>, DeviceError> {
    reserve_attempt(pool, account, now).await?;
    let account_row: Option<(i64, String)> =
        sqlx::query_as("SELECT id, status FROM account WHERE public_id = $1")
            .bind(account.public_id().as_uuid())
            .fetch_optional(pool)
            .await?;
    let (account_key, status) = account_row.ok_or(DeviceError::NotFound)?;
    if status != "active" {
        return Err(DeviceError::Unavailable);
    }
    let digest = sha256_hex(normalize_user_code(user_code).as_bytes());
    // Read the grant the user is reviewing. Scopes are fixed when the grant is
    // created; the approval is bound to the reviewed client and exact scope set,
    // so changing either after review invalidates the approval.
    let row: Option<(i64, String)> = sqlx::query_as(
        "SELECT id, client_id FROM auth_device_code \
         WHERE user_code_digest = $1 AND status = 'pending' \
           AND expires_at > to_timestamp($2::bigint / 1000.0)",
    )
    .bind(&digest)
    .bind(millis(now))
    .fetch_optional(pool)
    .await?;
    let Some((id, stored_client)) = row else {
        return Err(DeviceError::NotFound);
    };
    if let Some(client_id) = client_id
        && stored_client != client_id
    {
        return Err(DeviceError::Invalid(
            "the reviewed client does not match this grant".to_owned(),
        ));
    }
    let scopes: Vec<(String,)> =
        sqlx::query_as("SELECT scope FROM auth_device_scope WHERE device_id = $1 ORDER BY scope")
            .bind(id)
            .fetch_all(pool)
            .await?;
    let scopes: Vec<String> = scopes.into_iter().map(|(scope,)| scope).collect();
    // A legacy approver body may name only the user code. The stored grant is
    // still the reviewed consent: when the caller supplies the client/scopes they
    // must match exactly, and omission never broadens what is approved.
    if let Some(expected) = expected_scopes {
        let mut reviewed = validate_scopes(expected)?;
        reviewed.sort_unstable();
        if reviewed != scopes {
            return Err(DeviceError::Invalid(
                "the reviewed scopes do not match this grant".to_owned(),
            ));
        }
    }
    for scope in &scopes {
        let Some(capability) = crate::auth::automation::required_capability(scope) else {
            continue;
        };
        match crate::store::operations::has_capability(pool, account_key, capability).await {
            Ok(true) => {}
            Ok(false) => {
                return Err(DeviceError::Forbidden(format!(
                    "scope {scope} requires the {capability} capability"
                )));
            }
            Err(error) => return Err(DeviceError::from(error)),
        }
    }
    let updated = sqlx::query(
        "UPDATE auth_device_code SET status = 'approved', account_id = $2, \
                approved_at = to_timestamp($3::bigint / 1000.0) \
         WHERE id = $1 AND status = 'pending' \
           AND ($4::text IS NULL OR client_id = $4)",
    )
    .bind(id)
    .bind(account_key)
    .bind(millis(now))
    .bind(client_id)
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(DeviceError::Unavailable);
    }
    Ok(scopes)
}

/// Poll a device grant. Approved grants are consumed atomically.
///
/// # Errors
/// Returns [`DeviceError`] for malformed codes or database failure.
pub async fn poll(pool: &PgPool, device_code: &str, now: Timestamp) -> Result<Poll, DeviceError> {
    let mut tx = pool.begin().await?;
    let outcome = poll_in_tx(&mut tx, device_code, now).await?;
    tx.commit().await?;
    Ok(outcome)
}

/// Poll a device grant inside an existing transaction.
///
/// An approved grant is consumed by the caller's transaction so issuance and
/// consumption commit or roll back together. Pending polls still update their
/// bounded interval.
///
/// # Errors
/// Returns [`DeviceError`] for malformed codes or database failure.
pub async fn poll_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    device_code: &str,
    now: Timestamp,
) -> Result<Poll, DeviceError> {
    let token = SessionToken::parse(device_code)
        .map_err(|_| DeviceError::Invalid("device code must be 64 hex".to_owned()))?;
    let digest = sha256_hex(token.expose().as_bytes());
    let row: Option<DeviceRow> = sqlx::query_as(
        "SELECT id, status, (SELECT a.public_id FROM account a WHERE a.id = d.account_id), \
                interval_seconds, \
                CAST(EXTRACT(EPOCH FROM last_polled_at) * 1000 AS BIGINT) \
         FROM auth_device_code d WHERE device_code_digest = $1",
    )
    .bind(&digest)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((id, status, account, interval, last_polled)) = row else {
        return Ok(Poll::Expired);
    };
    let expired: bool = sqlx::query_scalar(
        "SELECT expires_at <= to_timestamp($2::bigint / 1000.0) FROM auth_device_code WHERE id = $1",
    )
    .bind(id)
    .bind(millis(now))
    .fetch_one(&mut **tx)
    .await?;
    if expired || status == "consumed" || status == "expired" {
        return Ok(Poll::Expired);
    }
    if status == "denied" {
        return Ok(Poll::Denied);
    }
    if status == "approved" {
        return consume_approved_in_tx(tx, device_code, now).await;
    }
    if let Some(last) = last_polled {
        let elapsed = now
            .as_millis()
            .saturating_sub(u64::try_from(last).unwrap_or(0));
        if elapsed < u64::try_from(interval).unwrap_or(5) * 1_000 {
            return Ok(Poll::SlowDown);
        }
    }
    sqlx::query(
        "UPDATE auth_device_code SET last_polled_at = to_timestamp($2::bigint / 1000.0) \
         WHERE id = $1",
    )
    .bind(id)
    .bind(millis(now))
    .execute(&mut **tx)
    .await?;
    let _ = account;
    Ok(Poll::Pending)
}

/// Consume an approved device grant inside an existing transaction.
///
/// The code row is marked consumed only when it is approved, unexpired and owned
/// by an active account. Callers issue the scoped credential in the same
/// transaction, so a failed issuance rolls the approval back instead of
/// restoring a grant that may already have committed.
///
/// # Errors
/// Returns [`DeviceError`] for malformed codes, an unusable approval or database
/// failure.
pub async fn consume_approved_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    device_code: &str,
    now: Timestamp,
) -> Result<Poll, DeviceError> {
    let token = SessionToken::parse(device_code)
        .map_err(|_| DeviceError::Invalid("device code must be 64 hex".to_owned()))?;
    let digest = sha256_hex(token.expose().as_bytes());
    let row: Option<(i64, String, bool, Option<Uuid>, bool)> = sqlx::query_as(
        "SELECT d.id, d.status, d.expires_at <= to_timestamp($2::bigint / 1000.0), \
                (SELECT a.public_id FROM account a WHERE a.id = d.account_id), \
                EXISTS (SELECT 1 FROM account a \
                        WHERE a.id = d.account_id AND a.status = 'active') \
         FROM auth_device_code d WHERE d.device_code_digest = $1 \
         FOR UPDATE OF d",
    )
    .bind(&digest)
    .bind(millis(now))
    .fetch_optional(&mut **tx)
    .await?;
    let Some((id, status, expired, account, account_active)) = row else {
        return Ok(Poll::Expired);
    };
    if expired || status == "consumed" || status == "expired" {
        return Ok(Poll::Expired);
    }
    if status == "denied" {
        return Ok(Poll::Denied);
    }
    if status != "approved" {
        return Ok(Poll::Pending);
    }
    if !account_active {
        // The approval exists but cannot become a usable grant. Failing before
        // the consumption update leaves the code retryable if the account is
        // restored, without reviving anything already revoked.
        return Err(DeviceError::Unavailable);
    }
    let account = account.ok_or(DeviceError::Unavailable)?;
    let updated = sqlx::query(
        "UPDATE auth_device_code SET status = 'consumed', \
                consumed_at = to_timestamp($2::bigint / 1000.0) \
         WHERE id = $1 AND status = 'approved'",
    )
    .bind(id)
    .bind(millis(now))
    .execute(&mut **tx)
    .await?;
    if updated.rows_affected() != 1 {
        return Ok(Poll::Expired);
    }
    let scopes: Vec<(String,)> =
        sqlx::query_as("SELECT scope FROM auth_device_scope WHERE device_id = $1 ORDER BY scope")
            .bind(id)
            .fetch_all(&mut **tx)
            .await?;
    Ok(Poll::Approved {
        account: AccountId::from_public(PublicId::from_uuid(account)),
        scopes: scopes.into_iter().map(|(scope,)| scope).collect(),
    })
}

/// Deny a pending device grant from an authenticated recent session.
///
/// # Errors
/// Returns [`DeviceError::NotFound`] for unknown/expired codes and database
/// failure.
pub async fn deny(
    pool: &PgPool,
    user_code: &str,
    account: AccountId,
    now: Timestamp,
) -> Result<(), DeviceError> {
    reserve_attempt(pool, account, now).await?;
    let updated = sqlx::query(
        "UPDATE auth_device_code SET status = 'denied'          WHERE user_code_digest = $1 AND status = 'pending'            AND expires_at > to_timestamp($2::bigint / 1000.0)",
    )
    .bind(sha256_hex(normalize_user_code(user_code).as_bytes()))
    .bind(millis(now))
    .execute(pool)
    .await?;
    if updated.rows_affected() == 1 {
        Ok(())
    } else {
        Err(DeviceError::NotFound)
    }
}

/// Delete expired device codes and their scopes after retention.
///
/// # Errors
/// Returns [`DeviceError`] for database failure.
pub async fn cleanup(
    pool: &PgPool,
    now: Timestamp,
    retention_days: i64,
) -> Result<u64, DeviceError> {
    let deleted = sqlx::query(
        "DELETE FROM auth_device_code          WHERE expires_at < to_timestamp($1::bigint / 1000.0) - make_interval(days => $2)",
    )
    .bind(millis(now))
    .bind(i32::try_from(retention_days).unwrap_or(i32::MAX))
    .execute(pool)
    .await?
    .rows_affected();
    sqlx::query(
        "DELETE FROM auth_device_attempt          WHERE attempted_at < to_timestamp($1::bigint / 1000.0) - interval '1 day'",
    )
    .bind(millis(now))
    .execute(pool)
    .await?;
    Ok(deleted)
}

/// Details shown to the approving user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalInfo {
    /// Registered client id.
    pub client_id: String,
    /// Requested scopes.
    pub scopes: Vec<String>,
    /// Expiry epoch milliseconds.
    pub expires_at_ms: i64,
}

/// Describe a pending device grant for display before consent.
///
/// # Errors
/// Returns [`DeviceError`] for database failure.
pub async fn describe(
    pool: &PgPool,
    user_code: &str,
    now: Timestamp,
) -> Result<Option<ApprovalInfo>, DeviceError> {
    let row: Option<(i64, String, i64)> = sqlx::query_as(
        "SELECT id, client_id, (EXTRACT(EPOCH FROM expires_at) * 1000)::bigint \
         FROM auth_device_code WHERE user_code_digest = $1 AND status = 'pending' \
           AND expires_at > to_timestamp($2::bigint / 1000.0)",
    )
    .bind(sha256_hex(normalize_user_code(user_code).as_bytes()))
    .bind(millis(now))
    .fetch_optional(pool)
    .await?;
    let Some((id, client_id, expires_at_ms)) = row else {
        return Ok(None);
    };
    let scopes: Vec<(String,)> =
        sqlx::query_as("SELECT scope FROM auth_device_scope WHERE device_id = $1 ORDER BY scope")
            .bind(id)
            .fetch_all(pool)
            .await?;
    Ok(Some(ApprovalInfo {
        client_id,
        scopes: scopes.into_iter().map(|(scope,)| scope).collect(),
        expires_at_ms,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_code_encoding_covers_the_published_alphabet() {
        // The full byte range maps onto every symbol exactly once per 32 values,
        // so the alphabet is the complete code space.
        let mut reachable = [false; USER_CODE_ALPHABET.len()];
        for byte in 0..=255u8 {
            reachable[usize::from(byte) % USER_CODE_ALPHABET.len()] = true;
        }
        assert!(reachable.iter().all(|value| *value));

        // Deterministic mapping: no randomness is involved in rendering.
        assert_eq!(encode_user_code([0, 1, 2, 3, 4, 5, 6, 7]), "ABCD-EFGH");
        assert_eq!(
            encode_user_code([24, 25, 26, 27, 28, 29, 30, 31]),
            "2345-6789"
        );

        // Formatting and normalization preserve exactly the selected code space.
        let mut observed = [false; USER_CODE_ALPHABET.len()];
        for base in 0..4u8 {
            let mut random = [0u8; USER_CODE_SYMBOLS];
            for (offset, slot) in random.iter_mut().enumerate() {
                *slot = base * 8 + u8::try_from(offset).unwrap_or(0);
            }
            let code = encode_user_code(random);
            assert_eq!(code.len(), USER_CODE_SYMBOLS + 1);
            for symbol in code.chars().filter(|symbol| *symbol != '-') {
                let index = USER_CODE_ALPHABET
                    .iter()
                    .position(|byte| char::from(*byte) == symbol)
                    .expect("symbol is in the alphabet");
                observed[index] = true;
            }
        }
        assert!(observed.iter().all(|value| *value));
        assert_eq!(normalize_user_code("abcd-efgh"), "ABCDEFGH");
    }
}
