//! Sessions, rotation and replay detection.
//!
//! The store is an in-process model of the durable contract. S3 will persist the
//! same fields; the semantics must not change:
//!
//! * only token digests are stored;
//! * every session belongs to a family; rotation creates a new session in the same
//!   family and marks the old one `Rotated`;
//! * presenting a rotated/revoked token is replay: the family is revoked, so a
//!   stolen refresh token cannot outlive detection;
//! * concurrent rotation of one token has exactly one winner.

use crate::auth::token::{SessionToken, TokenDigest, TokenError};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use std::collections::{BTreeMap, BTreeSet};

/// A Melodee account. Login methods attach to it; it is never an email address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AccountId(PublicId<kind::Account>);

/// A device session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionId(PublicId<kind::Session>);

/// A rotation family, revoked as a unit on replay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FamilyId(PublicId<kind::Session>);

impl AccountId {
    /// Generate a new account identifier.
    #[must_use]
    pub fn generate() -> Self {
        Self(PublicId::generate())
    }

    /// Wrap an existing account public identifier.
    #[must_use]
    pub fn from_public(public_id: PublicId<kind::Account>) -> Self {
        Self(public_id)
    }

    /// The account public identifier (never an email address).
    #[must_use]
    pub fn public_id(self) -> PublicId<kind::Account> {
        self.0
    }
}

impl SessionId {
    /// Generate a new session identifier.
    #[must_use]
    pub fn generate() -> Self {
        Self(PublicId::generate())
    }

    /// Wrap an existing public identifier.
    #[must_use]
    pub fn from_public(public_id: PublicId<kind::Session>) -> Self {
        Self(public_id)
    }

    /// The public identifier.
    #[must_use]
    pub fn public_id(self) -> PublicId<kind::Session> {
        self.0
    }
}

impl FamilyId {
    /// Generate a new family identifier.
    #[must_use]
    pub fn generate() -> Self {
        Self(PublicId::generate())
    }

    /// Wrap an existing public identifier.
    #[must_use]
    pub fn from_public(public_id: PublicId<kind::Session>) -> Self {
        Self(public_id)
    }

    /// The public identifier.
    #[must_use]
    pub fn public_id(self) -> PublicId<kind::Session> {
        self.0
    }
}

/// Lifecycle state of a session record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    /// The token may authenticate and rotate.
    Active,
    /// Replaced by a newer session in the same family.
    Rotated {
        /// When rotation happened.
        at: Timestamp,
    },
    /// Explicitly revoked (logout, device removal, family replay).
    Revoked {
        /// When revocation happened.
        at: Timestamp,
    },
}

/// A stored session record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    /// Session identifier.
    pub id: SessionId,
    /// Owning account.
    pub account: AccountId,
    /// Rotation family.
    pub family: FamilyId,
    /// Stored digest of the bearer token.
    pub digest: TokenDigest,
    /// Issue instant of this token in the family.
    pub issued_at: Timestamp,
    /// When the account last proved authentication for this family. Rotation and
    /// refresh never advance it, so a rotated credential is not fresh proof.
    pub authenticated_at: Timestamp,
    /// Rotation deadline for this token.
    pub rotate_at: Timestamp,
    /// Absolute family deadline; rotation never extends it.
    pub absolute_expiry: Timestamp,
    /// Current state.
    pub state: SessionState,
    /// Generation within the family (0 for the first).
    pub generation: u32,
    /// Login method label for audit (`magic_link`, `passkey`, …). Never a secret.
    pub method: &'static str,
}

/// A newly issued token and its session record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuedSession {
    /// The bearer token, returned to the client once.
    pub token: SessionToken,
    /// The stored record.
    pub session: Session,
}

/// Authentication failure reasons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// The presented token is not a valid token value.
    Malformed(TokenError),
    /// No session matches the token.
    UnknownToken,
    /// The session or family is revoked.
    Revoked,
    /// The rotation deadline passed.
    RotationExpired,
    /// The absolute family lifetime passed.
    Expired,
    /// A rotated token was presented again; the family has been revoked.
    ReplayDetected,
}

impl core::fmt::Display for AuthError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Malformed(error) => write!(formatter, "malformed token: {error}"),
            Self::UnknownToken => formatter.write_str("unknown session token"),
            Self::Revoked => formatter.write_str("the session or family is revoked"),
            Self::RotationExpired => formatter.write_str("the token is due for rotation"),
            Self::Expired => formatter.write_str("the session has expired"),
            Self::ReplayDetected => {
                formatter.write_str("a rotated token was replayed; the family is revoked")
            }
        }
    }
}

impl core::error::Error for AuthError {}

/// In-process session store modeling the durable contract.
#[derive(Debug, Default)]
pub struct SessionStore {
    sessions: BTreeMap<SessionId, Session>,
    by_digest: BTreeMap<TokenDigest, SessionId>,
    revoked_families: BTreeSet<FamilyId>,
}

impl SessionStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Issue the first session of a new family.
    ///
    /// # Errors
    /// Returns [`AuthError::Malformed`] when entropy is unavailable.
    pub fn issue(
        &mut self,
        account: AccountId,
        method: &'static str,
        now: Timestamp,
        rotation_ms: u64,
        absolute_ms: u64,
    ) -> Result<IssuedSession, AuthError> {
        let token = SessionToken::generate().map_err(AuthError::Malformed)?;
        let family = FamilyId::generate();
        let session = Session {
            id: SessionId::generate(),
            account,
            family,
            digest: token.digest(),
            issued_at: now,
            authenticated_at: now,
            rotate_at: add_ms(now, rotation_ms),
            absolute_expiry: add_ms(now, absolute_ms),
            state: SessionState::Active,
            generation: 0,
            method,
        };
        self.insert(session.clone());
        Ok(IssuedSession { token, session })
    }

    fn insert(&mut self, session: Session) {
        self.by_digest.insert(session.digest, session.id);
        self.sessions.insert(session.id, session);
    }

    fn lookup(&self, token: &str) -> Result<SessionId, AuthError> {
        let digest = TokenDigest::of(token);
        self.by_digest
            .get(&digest)
            .copied()
            .ok_or(AuthError::UnknownToken)
    }

    /// Authenticate a bearer token at `now`.
    ///
    /// A rotated token is treated as replay evidence and revokes the family; an
    /// unknown token is simply rejected.
    ///
    /// # Errors
    /// Returns [`AuthError`] for unknown, revoked, expired, due and replayed
    /// tokens.
    pub fn authenticate(&mut self, token: &str, now: Timestamp) -> Result<Session, AuthError> {
        let session_id = self.lookup(token)?;
        let session = self
            .sessions
            .get(&session_id)
            .cloned()
            .ok_or(AuthError::UnknownToken)?;
        if self.revoked_families.contains(&session.family) {
            return Err(AuthError::Revoked);
        }
        match session.state {
            SessionState::Revoked { .. } => return Err(AuthError::Revoked),
            SessionState::Rotated { .. } => {
                self.revoke_family(session.family, now);
                return Err(AuthError::ReplayDetected);
            }
            SessionState::Active => {}
        }
        if now > session.absolute_expiry {
            return Err(AuthError::Expired);
        }
        if now > session.rotate_at {
            return Err(AuthError::RotationExpired);
        }
        Ok(session)
    }

    /// Rotate an active token, returning the replacement.
    ///
    /// The old session becomes `Rotated` before the new one is inserted, so two
    /// concurrent rotations cannot both succeed: the second sees a rotated token
    /// and revokes the family.
    ///
    /// # Errors
    /// Returns [`AuthError`] when the token is unknown, replayed, revoked or
    /// expired.
    pub fn rotate(
        &mut self,
        token: &str,
        now: Timestamp,
        rotation_ms: u64,
    ) -> Result<IssuedSession, AuthError> {
        let session_id = self.lookup(token)?;
        let current = self
            .sessions
            .get(&session_id)
            .cloned()
            .ok_or(AuthError::UnknownToken)?;
        if self.revoked_families.contains(&current.family) {
            return Err(AuthError::Revoked);
        }
        match current.state {
            SessionState::Rotated { .. } | SessionState::Revoked { .. } => {
                self.revoke_family(current.family, now);
                return Err(AuthError::ReplayDetected);
            }
            SessionState::Active => {}
        }
        if now > current.absolute_expiry {
            return Err(AuthError::Expired);
        }
        if now > current.rotate_at {
            return Err(AuthError::RotationExpired);
        }

        let replacement_token = SessionToken::generate().map_err(AuthError::Malformed)?;
        let replacement = Session {
            id: SessionId::generate(),
            account: current.account,
            family: current.family,
            digest: replacement_token.digest(),
            issued_at: now,
            authenticated_at: current.authenticated_at,
            rotate_at: add_ms(now, rotation_ms),
            absolute_expiry: current.absolute_expiry,
            state: SessionState::Active,
            generation: current.generation.saturating_add(1),
            method: current.method,
        };
        if let Some(stored) = self.sessions.get_mut(&session_id) {
            stored.state = SessionState::Rotated { at: now };
        }
        self.insert(replacement.clone());
        Ok(IssuedSession {
            token: replacement_token,
            session: replacement,
        })
    }

    /// Revoke one session explicitly.
    ///
    /// # Errors
    /// Returns [`AuthError::UnknownToken`] when the token does not exist.
    pub fn revoke(&mut self, token: &str, now: Timestamp) -> Result<(), AuthError> {
        let session_id = self.lookup(token)?;
        let family = self
            .sessions
            .get(&session_id)
            .map(|session| session.family)
            .ok_or(AuthError::UnknownToken)?;
        self.revoke_family(family, now);
        Ok(())
    }

    /// Revoke every session in a family.
    pub fn revoke_family(&mut self, family: FamilyId, now: Timestamp) {
        self.revoked_families.insert(family);
        for session in self.sessions.values_mut() {
            if session.family == family {
                session.state = SessionState::Revoked { at: now };
            }
        }
    }

    /// Whether a family has been revoked.
    #[must_use]
    pub fn is_family_revoked(&self, family: FamilyId) -> bool {
        self.revoked_families.contains(&family)
    }

    /// Number of stored session records (including rotated/revoked).
    #[must_use]
    pub fn len(&self) -> usize {
        self.sessions.len()
    }

    /// Whether no sessions are stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }
}

fn add_ms(at: Timestamp, delta: u64) -> Timestamp {
    Timestamp::from_millis(at.as_millis().saturating_add(delta))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: u64) -> Timestamp {
        Timestamp::from_millis(ms)
    }

    fn store_with_session() -> (SessionStore, IssuedSession) {
        let mut store = SessionStore::new();
        let issued = store
            .issue(
                AccountId::generate(),
                "magic_link",
                at(1_000),
                60_000,
                600_000,
            )
            .expect("issue");
        (store, issued)
    }

    #[test]
    fn issued_token_authenticates_and_is_not_stored_raw() {
        let (mut store, issued) = store_with_session();
        let session = store
            .authenticate(issued.token.expose(), at(2_000))
            .expect("authenticate");
        assert_eq!(session.account, issued.session.account);
        assert_eq!(session.generation, 0);
        assert_ne!(session.digest.to_hex(), issued.token.expose());
    }

    #[test]
    fn rotation_changes_the_token_and_preserves_the_family() {
        let (mut store, issued) = store_with_session();
        let rotated = store
            .rotate(issued.token.expose(), at(2_000), 60_000)
            .expect("rotate");
        assert_ne!(rotated.token.expose(), issued.token.expose());
        assert_eq!(rotated.session.family, issued.session.family);
        assert_eq!(rotated.session.generation, 1);
        assert!(
            store
                .authenticate(rotated.token.expose(), at(3_000))
                .is_ok()
        );
    }

    #[test]
    fn replaying_a_rotated_token_revokes_the_family() {
        let (mut store, issued) = store_with_session();
        let rotated = store
            .rotate(issued.token.expose(), at(2_000), 60_000)
            .expect("rotate");
        assert_eq!(
            store.authenticate(issued.token.expose(), at(3_000)),
            Err(AuthError::ReplayDetected)
        );
        assert!(store.is_family_revoked(rotated.session.family));
        assert_eq!(
            store.authenticate(rotated.token.expose(), at(3_000)),
            Err(AuthError::Revoked)
        );
    }

    #[test]
    fn concurrent_refresh_has_exactly_one_winner() {
        let (mut store, issued) = store_with_session();
        let first = store
            .rotate(issued.token.expose(), at(2_000), 60_000)
            .expect("first rotation wins");
        // The second worker presents the same (now rotated) token.
        assert_eq!(
            store.rotate(issued.token.expose(), at(2_001), 60_000),
            Err(AuthError::ReplayDetected)
        );
        // Replay detection revokes the winner as well: a stolen token must not
        // keep a usable session alive.
        assert_eq!(
            store.authenticate(first.token.expose(), at(2_002)),
            Err(AuthError::Revoked)
        );
    }

    #[test]
    fn rotation_does_not_extend_the_absolute_lifetime() {
        let mut store = SessionStore::new();
        let issued = store
            .issue(AccountId::generate(), "passkey", at(1_000), 60_000, 100_000)
            .expect("issue");
        let rotated = store
            .rotate(issued.token.expose(), at(50_000), 60_000)
            .expect("rotate");
        assert_eq!(
            rotated.session.absolute_expiry,
            Timestamp::from_millis(101_000)
        );
        assert_eq!(
            store.authenticate(rotated.token.expose(), at(150_000)),
            Err(AuthError::Expired)
        );
    }

    #[test]
    fn expired_and_unknown_tokens_are_rejected() {
        let (mut store, issued) = store_with_session();
        assert_eq!(
            store.authenticate(issued.token.expose(), at(700_000)),
            Err(AuthError::Expired)
        );
        assert_eq!(
            store.authenticate(&"a".repeat(64), at(2_000)),
            Err(AuthError::UnknownToken)
        );
    }

    #[test]
    fn explicit_revocation_invalidates_the_token() {
        let (mut store, issued) = store_with_session();
        store
            .revoke(issued.token.expose(), at(2_000))
            .expect("revoke");
        assert_eq!(
            store.authenticate(issued.token.expose(), at(3_000)),
            Err(AuthError::Revoked)
        );
        assert_eq!(store.len(), 1);
    }
}
