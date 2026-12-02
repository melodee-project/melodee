//! Authentication spike (S0-06 / V06–V07).
//!
//! Scope: the security mechanics that can be proven in-process without provider
//! credentials, real browsers or real clients.
//!
//! * Opaque 256-bit session tokens, stored only as SHA-256 digests.
//! * A session family with rotation; replay of an already-rotated token revokes
//!   the whole family (refresh-token reuse detection), and concurrent refresh has
//!   exactly one winner.
//! * One-time challenges (magic link / device code / passkey challenge) consumed
//!   atomically by the model, not by "check then update".
//! * PKCE S256 verification against the RFC 7636 vector.
//!
//! **Not implemented here:** Google OIDC, WebAuthn/passkeys, SMTP delivery, the
//! compatibility (OpenSubsonic/Jellyfin) credential matrix, and browser cookie
//! flows. Those need provider credentials, real browsers/devices and an
//! independent security review; the threat model and the exact gaps are recorded
//! in `design/evidence/implementation/s0-06.md`.

pub mod automation;
pub mod budget;
mod challenge;
pub mod device;
pub mod durable;
pub mod google;
pub mod linking;
pub mod magic_link;
pub mod management;
pub mod passkey;
mod pkce;
mod session;
mod token;

pub use challenge::{ChallengeError, IssuedChallenge, OneTimeChallenge};
pub use pkce::{CodeChallenge, CodeVerifier, PkceError, challenge_for, verify_challenge};
pub use session::{
    AccountId, AuthError, FamilyId, IssuedSession, Session, SessionId, SessionState, SessionStore,
};
pub use token::{SessionToken, TokenDigest, TokenError};

/// Default absolute lifetime of one session family in milliseconds (90 days).
pub const DEFAULT_SESSION_ABSOLUTE_MS: u64 = 90 * 24 * 60 * 60 * 1_000;
/// Default rotation interval in milliseconds (15 minutes).
pub const DEFAULT_SESSION_ROTATION_MS: u64 = 15 * 60 * 1_000;
