//! One-time challenges.
//!
//! Magic links, device codes, passkey registration/assertion challenges and
//! recovery codes all share one property: they are single-use and short-lived.
//! `consume` is the only transition from usable to used, and it happens before
//! any dependent effect, so a replayed request cannot proceed.

use crate::auth::token::{SessionToken, TokenDigest, TokenError};
use melodee_domain::reporting::Timestamp;

/// A stored one-time challenge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OneTimeChallenge {
    digest: TokenDigest,
    purpose: &'static str,
    expires_at: Timestamp,
    consumed_at: Option<Timestamp>,
}

/// Rejection reasons for consuming a challenge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChallengeError {
    /// The secret did not match this challenge.
    Mismatch,
    /// The challenge was already consumed.
    AlreadyConsumed {
        /// When it was first consumed.
        at: Timestamp,
    },
    /// The challenge passed its expiry.
    Expired,
}

impl core::fmt::Display for ChallengeError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Mismatch => formatter.write_str("the challenge secret does not match"),
            Self::AlreadyConsumed { .. } => {
                formatter.write_str("the challenge was already consumed")
            }
            Self::Expired => formatter.write_str("the challenge has expired"),
        }
    }
}

impl core::error::Error for ChallengeError {}

/// A newly issued challenge: the secret is returned once, the record is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuedChallenge {
    /// The secret to deliver to the client (magic link token, device code, …).
    pub secret: SessionToken,
    /// The stored record.
    pub challenge: OneTimeChallenge,
}

impl OneTimeChallenge {
    /// Issue a new challenge.
    ///
    /// # Errors
    /// Returns [`TokenError`] when entropy is unavailable.
    pub fn issue(
        purpose: &'static str,
        now: Timestamp,
        ttl_ms: u64,
    ) -> Result<IssuedChallenge, TokenError> {
        let secret = SessionToken::generate()?;
        let challenge = Self {
            digest: secret.digest(),
            purpose,
            expires_at: Timestamp::from_millis(now.as_millis().saturating_add(ttl_ms)),
            consumed_at: None,
        };
        Ok(IssuedChallenge { secret, challenge })
    }

    /// The challenge purpose label (audit only).
    #[must_use]
    pub fn purpose(&self) -> &'static str {
        self.purpose
    }

    /// When it expires.
    #[must_use]
    pub fn expires_at(&self) -> Timestamp {
        self.expires_at
    }

    /// When it was consumed, if it was.
    #[must_use]
    pub fn consumed_at(&self) -> Option<Timestamp> {
        self.consumed_at
    }

    /// Consume the challenge with a presented secret.
    ///
    /// Order matters: mismatch is checked before state so an attacker cannot probe
    /// whether a challenge exists, and a successful consume is recorded before the
    /// caller performs any effect.
    ///
    /// # Errors
    /// Returns [`ChallengeError`] for a mismatch, replay or expiry.
    pub fn consume(&mut self, presented: &str, now: Timestamp) -> Result<(), ChallengeError> {
        if !self.digest.ct_eq(TokenDigest::of(presented)) {
            return Err(ChallengeError::Mismatch);
        }
        if let Some(at) = self.consumed_at {
            return Err(ChallengeError::AlreadyConsumed { at });
        }
        if now > self.expires_at {
            return Err(ChallengeError::Expired);
        }
        self.consumed_at = Some(now);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn challenges_are_single_use() {
        let mut issued =
            OneTimeChallenge::issue("magic_link", Timestamp::from_millis(1_000), 60_000)
                .expect("issue");
        issued
            .challenge
            .consume(issued.secret.expose(), Timestamp::from_millis(2_000))
            .expect("first consume");
        assert_eq!(
            issued
                .challenge
                .consume(issued.secret.expose(), Timestamp::from_millis(3_000)),
            Err(ChallengeError::AlreadyConsumed {
                at: Timestamp::from_millis(2_000)
            })
        );
    }

    #[test]
    fn wrong_secret_and_expiry_are_rejected() {
        let mut issued =
            OneTimeChallenge::issue("device_code", Timestamp::from_millis(1_000), 60_000)
                .expect("issue");
        assert_eq!(
            issued
                .challenge
                .consume(&"a".repeat(64), Timestamp::from_millis(2_000)),
            Err(ChallengeError::Mismatch)
        );
        assert_eq!(
            issued
                .challenge
                .consume(issued.secret.expose(), Timestamp::from_millis(100_000)),
            Err(ChallengeError::Expired)
        );
        assert!(issued.challenge.consumed_at().is_none());
        assert_eq!(issued.challenge.purpose(), "device_code");
    }
}
