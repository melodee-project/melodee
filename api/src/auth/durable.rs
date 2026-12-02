//! Durable authentication session persistence (S3-01 / V06).
//!
//! This is the production-shaped store for the S0-06 mechanics: only token
//! digests are stored, families are the revocation unit, a replayed rotated token
//! revokes the family, and concurrent rotation has exactly one winner because the
//! row is locked and the state transition is committed before the replacement is
//! returned.
//!
//! Provider enrollment (Google/passkeys/magic-link delivery) and the independent
//! security review remain S3-01/S3-02/S3-05 work; this module implements the
//! session engine those flows will call.

use melodee_domain::public_id::PublicId;
use melodee_domain::reporting::Timestamp;
use sqlx::types::Uuid;
use sqlx::{PgPool, Postgres, Transaction};

use super::AuthError;
use super::session::{AccountId, FamilyId, IssuedSession, Session, SessionId, SessionState};
use super::token::{SessionToken, TokenDigest};
use crate::store::StoreError;

/// Combined durable-auth failure.
#[derive(Debug)]
pub enum DurableAuthError {
    /// Database failure.
    Store(StoreError),
    /// Authentication state failure.
    Auth(AuthError),
}

impl DurableAuthError {
    /// Stable log-safe reason code.
    #[must_use]
    pub fn reason_code(&self) -> &'static str {
        match self {
            Self::Store(error) => error.reason_code(),
            Self::Auth(error) => match error {
                AuthError::UnknownToken => "auth.unknown_token",
                AuthError::Revoked => "auth.revoked",
                AuthError::RotationExpired => "auth.rotation_expired",
                AuthError::Expired => "auth.expired",
                AuthError::ReplayDetected => "auth.replay_detected",
                AuthError::Malformed(_) => "auth.malformed_token",
            },
        }
    }
}

impl core::fmt::Display for DurableAuthError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Store(error) => write!(formatter, "{error}"),
            Self::Auth(error) => write!(formatter, "{error}"),
        }
    }
}

impl core::error::Error for DurableAuthError {}

impl From<StoreError> for DurableAuthError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<AuthError> for DurableAuthError {
    fn from(error: AuthError) -> Self {
        Self::Auth(error)
    }
}

impl From<sqlx::Error> for DurableAuthError {
    fn from(error: sqlx::Error) -> Self {
        Self::Store(StoreError::Database(error))
    }
}

type RawSession = (
    Uuid,
    Uuid,
    Uuid,
    String,
    i32,
    String,
    i64,
    i64,
    i64,
    i64,
    i64,
    String,
    bool,
    String,
);

fn method_static(value: &str) -> &'static str {
    match value {
        "magic_link" => "magic_link",
        "passkey" => "passkey",
        "google" => "google",
        "device_code" => "device_code",
        "bootstrap" => "bootstrap",
        "recovery" => "recovery",
        "refresh" => "refresh",
        "test" => "test",
        _ => "unknown",
    }
}

fn millis(at: Timestamp) -> i64 {
    i64::try_from(at.as_millis()).unwrap_or(i64::MAX)
}

fn build_session(row: RawSession) -> Result<Session, DurableAuthError> {
    let (
        public_id,
        family_public,
        account_public,
        digest_value,
        generation,
        state,
        issued_at,
        rotate_at,
        absolute_expiry,
        state_changed_at,
        authenticated_at,
        method,
        family_revoked,
        account_status,
    ) = row;
    let state = match state.as_str() {
        "active" => SessionState::Active,
        "rotated" => SessionState::Rotated {
            at: Timestamp::from_millis(u64::try_from(state_changed_at).unwrap_or(0)),
        },
        "revoked" => SessionState::Revoked {
            at: Timestamp::from_millis(u64::try_from(state_changed_at).unwrap_or(0)),
        },
        other => {
            return Err(DurableAuthError::Store(StoreError::InvalidInput(format!(
                "unknown session state {other:?}"
            ))));
        }
    };
    if family_revoked && matches!(state, SessionState::Active) {
        return Err(DurableAuthError::Auth(AuthError::Revoked));
    }
    if account_status == "disabled" {
        return Err(DurableAuthError::Auth(AuthError::Revoked));
    }
    let session = Session {
        id: SessionId::from_public(PublicId::from_uuid(public_id)),
        account: AccountId::from_public(PublicId::from_uuid(account_public)),
        family: FamilyId::from_public(PublicId::from_uuid(family_public)),
        digest: TokenDigest::from_hex(&digest_value).unwrap_or_else(|| TokenDigest::of("")),
        issued_at: Timestamp::from_millis(u64::try_from(issued_at).unwrap_or(0)),
        authenticated_at: Timestamp::from_millis(u64::try_from(authenticated_at).unwrap_or(0)),
        rotate_at: Timestamp::from_millis(u64::try_from(rotate_at).unwrap_or(0)),
        absolute_expiry: Timestamp::from_millis(u64::try_from(absolute_expiry).unwrap_or(0)),
        state,
        generation: u32::try_from(generation).unwrap_or(0),
        method: method_static(&method),
    };
    let _ = generation;
    Ok(session)
}

const AUTHENTICATE_SQL: &str = "SELECT s.public_id, f.public_id, a.public_id, s.token_digest, \
     s.generation, s.state, \
     (EXTRACT(EPOCH FROM s.issued_at) * 1000)::bigint, \
     (EXTRACT(EPOCH FROM s.rotate_at) * 1000)::bigint, \
     (EXTRACT(EPOCH FROM s.absolute_expiry) * 1000)::bigint, \
     (EXTRACT(EPOCH FROM s.state_changed_at) * 1000)::bigint, \
     (EXTRACT(EPOCH FROM COALESCE(f.reauthenticated_at, f.created_at)) * 1000)::bigint, \
     s.method, f.revoked_at IS NOT NULL, a.status \
     FROM auth_session s \
     JOIN auth_session_family f ON f.id = s.family_id \
     JOIN account a ON a.id = s.account_id \
     WHERE s.token_digest = $1";

const ROTATE_SQL: &str = "SELECT s.public_id, f.public_id, a.public_id, s.token_digest, \
     s.generation, s.state, \
     (EXTRACT(EPOCH FROM s.issued_at) * 1000)::bigint, \
     (EXTRACT(EPOCH FROM s.rotate_at) * 1000)::bigint, \
     (EXTRACT(EPOCH FROM s.absolute_expiry) * 1000)::bigint, \
     (EXTRACT(EPOCH FROM s.state_changed_at) * 1000)::bigint, \
     (EXTRACT(EPOCH FROM COALESCE(f.reauthenticated_at, f.created_at)) * 1000)::bigint, \
     s.method, f.revoked_at IS NOT NULL, a.status \
     FROM auth_session s \
     JOIN auth_session_family f ON f.id = s.family_id \
     JOIN account a ON a.id = s.account_id \
     WHERE s.token_digest = $1 FOR UPDATE OF s";

/// Issue a new session family for an existing account.
///
/// # Errors
/// Returns [`DurableAuthError`] for unknown accounts, entropy or database failure.
pub async fn issue(
    pool: &PgPool,
    account: AccountId,
    method: &'static str,
    now: Timestamp,
    rotation_ms: u64,
    absolute_ms: u64,
) -> Result<IssuedSession, DurableAuthError> {
    let mut tx = pool.begin().await?;
    let issued = issue_in_tx(&mut tx, account, method, now, rotation_ms, absolute_ms).await?;
    tx.commit().await?;
    Ok(issued)
}

/// Issue a session inside an existing transaction.
///
/// The active-account check, rotation/absolute timestamps and both session rows
/// are written through `tx`. A caller that consumes a one-time credential in the
/// same transaction therefore rolls back consumption if issuance fails, and a
/// disabled account can never consume a credential it cannot use.
///
/// # Errors
/// Returns [`DurableAuthError::Auth`] for an unknown or disabled account and
/// [`DurableAuthError::Store`] for database failure.
pub async fn issue_in_tx(
    tx: &mut sqlx::PgConnection,
    account: AccountId,
    method: &'static str,
    now: Timestamp,
    rotation_ms: u64,
    absolute_ms: u64,
) -> Result<IssuedSession, DurableAuthError> {
    let account_key: Option<(i64,)> = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
        .bind(account.public_id().as_uuid())
        .fetch_optional(&mut *tx)
        .await?;
    let (account_key,) = account_key.ok_or(DurableAuthError::Auth(AuthError::UnknownToken))?;
    let status: (String,) = sqlx::query_as("SELECT status FROM account WHERE id = $1")
        .bind(account_key)
        .fetch_one(&mut *tx)
        .await?;
    if status.0 != "active" {
        return Err(DurableAuthError::Auth(AuthError::Revoked));
    }
    let token = SessionToken::generate().map_err(AuthError::Malformed)?;
    let token_digest = token.digest();
    let family = FamilyId::generate();
    let session_id = SessionId::generate();
    let issued_at = millis(now);
    let rotate_at = millis(Timestamp::from_millis(
        now.as_millis().saturating_add(rotation_ms),
    ));
    let absolute_expiry = millis(Timestamp::from_millis(
        now.as_millis().saturating_add(absolute_ms),
    ));
    let (family_id,): (i64,) = sqlx::query_as(
        "INSERT INTO auth_session_family \
         (public_id, account_id, method, created_at, absolute_expiry) \
         VALUES ($1, $2, $3, to_timestamp($4::bigint / 1000.0), \
                 to_timestamp($5::bigint / 1000.0)) RETURNING id",
    )
    .bind(family.public_id().as_uuid())
    .bind(account_key)
    .bind(method)
    .bind(issued_at)
    .bind(absolute_expiry)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO auth_session \
         (public_id, family_id, account_id, token_digest, generation, state, \
          issued_at, rotate_at, absolute_expiry, state_changed_at, method) \
         VALUES ($1, $2, $3, $4, 0, 'active', to_timestamp($5::bigint / 1000.0), \
                 to_timestamp($6::bigint / 1000.0), to_timestamp($7::bigint / 1000.0), \
                 to_timestamp($5::bigint / 1000.0), $8)",
    )
    .bind(session_id.public_id().as_uuid())
    .bind(family_id)
    .bind(account_key)
    .bind(token.digest().to_hex())
    .bind(issued_at)
    .bind(rotate_at)
    .bind(absolute_expiry)
    .bind(method)
    .execute(&mut *tx)
    .await?;
    Ok(IssuedSession {
        token,
        session: Session {
            id: session_id,
            account,
            family,
            digest: token_digest,
            issued_at: now,
            authenticated_at: now,
            rotate_at: Timestamp::from_millis(u64::try_from(rotate_at).unwrap_or(0)),
            absolute_expiry: Timestamp::from_millis(u64::try_from(absolute_expiry).unwrap_or(0)),
            state: SessionState::Active,
            generation: 0,
            method,
        },
    })
}

/// Authenticate a bearer token.
///
/// A rotated token is replay evidence: the family is revoked atomically and
/// [`AuthError::ReplayDetected`] is returned.
///
/// # Errors
/// Returns [`DurableAuthError`] for unknown/revoked/expired/replayed tokens or
/// database failure.
pub async fn authenticate(
    pool: &PgPool,
    token: &str,
    now: Timestamp,
) -> Result<Session, DurableAuthError> {
    let digest = TokenDigest::of(token).to_hex();
    let mut tx = pool.begin().await?;
    let row: Option<RawSession> = sqlx::query_as(AUTHENTICATE_SQL)
        .bind(&digest)
        .fetch_optional(&mut *tx)
        .await?;
    let Some(row) = row else {
        return Err(DurableAuthError::Auth(AuthError::UnknownToken));
    };
    let session = build_session(row)?;
    if matches!(session.state, SessionState::Rotated { .. }) {
        revoke_family_tx(&mut tx, session.family, now, true).await?;
        tx.commit().await?;
        return Err(DurableAuthError::Auth(AuthError::ReplayDetected));
    }
    tx.commit().await?;
    if matches!(session.state, SessionState::Revoked { .. }) {
        return Err(DurableAuthError::Auth(AuthError::Revoked));
    }
    if now > session.absolute_expiry {
        return Err(DurableAuthError::Auth(AuthError::Expired));
    }
    if now > session.rotate_at {
        return Err(DurableAuthError::Auth(AuthError::RotationExpired));
    }
    Ok(session)
}

/// Rotate an active token, returning the replacement.
///
/// # Errors
/// Returns [`DurableAuthError`] for unknown/revoked/expired/replayed tokens,
/// entropy or database failure.
pub async fn rotate(
    pool: &PgPool,
    token: &str,
    now: Timestamp,
    rotation_ms: u64,
) -> Result<IssuedSession, DurableAuthError> {
    let digest = TokenDigest::of(token).to_hex();
    let mut tx = pool.begin().await?;
    let row: Option<RawSession> = sqlx::query_as(ROTATE_SQL)
        .bind(&digest)
        .fetch_optional(&mut *tx)
        .await?;
    let Some(row) = row else {
        return Err(DurableAuthError::Auth(AuthError::UnknownToken));
    };
    let current = build_session(row)?;
    if matches!(
        current.state,
        SessionState::Rotated { .. } | SessionState::Revoked { .. }
    ) {
        revoke_family_tx(&mut tx, current.family, now, true).await?;
        tx.commit().await?;
        return Err(DurableAuthError::Auth(AuthError::ReplayDetected));
    }
    if now > current.absolute_expiry {
        return Err(DurableAuthError::Auth(AuthError::Expired));
    }
    // Access-token validity ends at `rotate_at`, but the same opaque credential
    // remains a refresh credential until the family absolute expiry. Presenting
    // it to the refresh endpoint after access expiry is permitted; presenting it
    // to a normal authenticated route is not.
    let replacement_token = SessionToken::generate().map_err(AuthError::Malformed)?;
    let replacement_id = SessionId::generate();
    let issued = millis(now);
    let rotate_at = millis(Timestamp::from_millis(
        now.as_millis().saturating_add(rotation_ms),
    ));
    sqlx::query(
        "UPDATE auth_session SET state = 'rotated', state_changed_at = to_timestamp($2::bigint / 1000.0) \
         WHERE token_digest = $1 AND state = 'active'",
    )
    .bind(&digest)
    .bind(issued)
    .execute(&mut *tx)
    .await?;
    let account_key: (i64,) = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
        .bind(current.account.public_id().as_uuid())
        .fetch_one(&mut *tx)
        .await?;
    let family_key: (i64,) =
        sqlx::query_as("SELECT id FROM auth_session_family WHERE public_id = $1")
            .bind(current.family.public_id().as_uuid())
            .fetch_one(&mut *tx)
            .await?;
    sqlx::query(
        "INSERT INTO auth_session \
         (public_id, family_id, account_id, token_digest, generation, state, issued_at, \
          rotate_at, absolute_expiry, state_changed_at, method) \
         VALUES ($1, $2, $3, $4, $5, 'active', to_timestamp($6::bigint / 1000.0), \
                 to_timestamp($7::bigint / 1000.0), to_timestamp($8::bigint / 1000.0), \
                 to_timestamp($6::bigint / 1000.0), $9)",
    )
    .bind(replacement_id.public_id().as_uuid())
    .bind(family_key.0)
    .bind(account_key.0)
    .bind(replacement_token.digest().to_hex())
    .bind(i64::from(current.generation) + 1)
    .bind(issued)
    .bind(rotate_at)
    .bind(millis(current.absolute_expiry))
    .bind(current.method)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(IssuedSession {
        token: replacement_token.clone(),
        session: Session {
            id: replacement_id,
            account: current.account,
            family: current.family,
            digest: replacement_token.digest(),
            issued_at: now,
            authenticated_at: current.authenticated_at,
            rotate_at: Timestamp::from_millis(u64::try_from(rotate_at).unwrap_or(0)),
            absolute_expiry: current.absolute_expiry,
            state: SessionState::Active,
            generation: current.generation.saturating_add(1),
            method: current.method,
        },
    })
}

/// Revoke the whole family owning a presented token.
///
/// # Errors
/// Returns [`DurableAuthError`] for unknown tokens or database failure.
pub async fn revoke(pool: &PgPool, token: &str, now: Timestamp) -> Result<(), DurableAuthError> {
    let digest = TokenDigest::of(token).to_hex();
    let row: Option<(Uuid,)> = sqlx::query_as(
        "SELECT f.public_id FROM auth_session s \
         JOIN auth_session_family f ON f.id = s.family_id WHERE s.token_digest = $1",
    )
    .bind(digest)
    .fetch_optional(pool)
    .await?;
    let Some((family,)) = row else {
        return Err(DurableAuthError::Auth(AuthError::UnknownToken));
    };
    revoke_family(
        pool,
        FamilyId::from_public(PublicId::from_uuid(family)),
        now,
    )
    .await
}

/// Revoke every session in a family.
///
/// # Errors
/// Returns [`DurableAuthError`] for database failure.
pub async fn revoke_family(
    pool: &PgPool,
    family: FamilyId,
    now: Timestamp,
) -> Result<(), DurableAuthError> {
    let mut tx = pool.begin().await?;
    revoke_family_tx(&mut tx, family, now, false).await?;
    tx.commit().await?;
    Ok(())
}

async fn revoke_family_tx(
    tx: &mut Transaction<'_, Postgres>,
    family: FamilyId,
    now: Timestamp,
    replay: bool,
) -> Result<(), DurableAuthError> {
    let at = millis(now);
    let updated = sqlx::query(
        "UPDATE auth_session_family SET revoked_at = COALESCE(revoked_at, to_timestamp($2::bigint / 1000.0)), \
                replay_detected_at = CASE WHEN $3 THEN COALESCE(replay_detected_at, to_timestamp($2::bigint / 1000.0)) \
                                          ELSE replay_detected_at END \
         WHERE public_id = $1",
    )
    .bind(family.public_id().as_uuid())
    .bind(at)
    .bind(replay)
    .execute(&mut **tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(DurableAuthError::Auth(AuthError::UnknownToken));
    }
    sqlx::query(
        "UPDATE auth_session s SET state = 'revoked', \
                state_changed_at = to_timestamp($2::bigint / 1000.0) \
         FROM auth_session_family f \
         WHERE f.id = s.family_id AND f.public_id = $1 AND s.state <> 'revoked'",
    )
    .bind(family.public_id().as_uuid())
    .bind(at)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Record a successful re-authentication of an existing interactive session.
///
/// Passkey step-up verifies a WebAuthn assertion for the account that owns the
/// current session; a verified assertion refreshes the step-up window without
/// issuing a new bearer. The rotation deadline moves forward with the freshness
/// window but never beyond the family absolute expiry.
///
/// # Errors
/// Returns [`DurableAuthError::Auth`] when the session is not active and
/// [`DurableAuthError::Store`] for database failure.
pub async fn reauthenticate(
    pool: &PgPool,
    session: SessionId,
    now: Timestamp,
    rotation_ms: u64,
) -> Result<(), DurableAuthError> {
    let at = millis(now);
    let rotate_at = at.saturating_add(i64::try_from(rotation_ms).unwrap_or(i64::MAX));
    let mut tx = pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE auth_session s SET issued_at = to_timestamp($2::bigint / 1000.0), \
                rotate_at = LEAST(to_timestamp($3::bigint / 1000.0), s.absolute_expiry) \
         WHERE s.public_id = $1 AND s.state = 'active' \
           AND s.absolute_expiry > to_timestamp($2::bigint / 1000.0)",
    )
    .bind(session.public_id().as_uuid())
    .bind(at)
    .bind(rotate_at)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() != 1 {
        return Err(DurableAuthError::Auth(AuthError::Revoked));
    }
    // A genuine step-up is the only operation that advances authentication
    // freshness; rotation and refresh never do.
    sqlx::query(
        "UPDATE auth_session_family f SET reauthenticated_at = to_timestamp($2::bigint / 1000.0) \
         FROM auth_session s WHERE s.family_id = f.id AND s.public_id = $1 \
           AND (f.reauthenticated_at IS NULL \
                OR f.reauthenticated_at < to_timestamp($2::bigint / 1000.0))",
    )
    .bind(session.public_id().as_uuid())
    .bind(at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}
