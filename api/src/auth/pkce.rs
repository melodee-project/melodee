//! PKCE S256 verification (RFC 7636) for browser and fixed-client flows.
//!
//! Only S256 is accepted. The `plain` method is not implemented: it provides no
//! protection once an authorization code is observed, and Melodee controls both
//! ends of its own client flows.

use sha2::{Digest, Sha256};

/// PKCE verifier length bounds from RFC 7636 §4.1.
pub const MIN_VERIFIER_CHARS: usize = 43;
/// Upper verifier bound.
pub const MAX_VERIFIER_CHARS: usize = 128;

/// A validated code verifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeVerifier(String);

/// A base64url-encoded S256 challenge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeChallenge(String);

/// Rejection reasons for PKCE values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PkceError {
    /// The verifier length is outside 43..=128 characters.
    VerifierLength {
        /// Measured characters.
        chars: usize,
    },
    /// The verifier contains a character outside the unreserved set.
    VerifierCharacter,
    /// The challenge is not unpadded base64url.
    ChallengeEncoding,
}

impl core::fmt::Display for PkceError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::VerifierLength { chars } => write!(
                formatter,
                "PKCE verifier has {chars} characters; expected {MIN_VERIFIER_CHARS}..={MAX_VERIFIER_CHARS}"
            ),
            Self::VerifierCharacter => {
                formatter.write_str("PKCE verifier contains a character outside [A-Za-z0-9-._~]")
            }
            Self::ChallengeEncoding => {
                formatter.write_str("PKCE challenge is not unpadded base64url")
            }
        }
    }
}

impl core::error::Error for PkceError {}

impl CodeVerifier {
    /// Validate a client-supplied verifier.
    ///
    /// # Errors
    /// Returns [`PkceError`] for length or character violations.
    pub fn parse(value: &str) -> Result<Self, PkceError> {
        let chars = value.chars().count();
        if !(MIN_VERIFIER_CHARS..=MAX_VERIFIER_CHARS).contains(&chars) {
            return Err(PkceError::VerifierLength { chars });
        }
        if !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~'))
        {
            return Err(PkceError::VerifierCharacter);
        }
        Ok(Self(value.to_owned()))
    }

    /// The verifier text.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl CodeChallenge {
    /// Parse an unpadded base64url challenge.
    ///
    /// # Errors
    /// Returns [`PkceError::ChallengeEncoding`] for padding or foreign characters.
    pub fn parse(value: &str) -> Result<Self, PkceError> {
        if value.is_empty()
            || value.len() > 43
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return Err(PkceError::ChallengeEncoding);
        }
        Ok(Self(value.to_owned()))
    }

    /// The challenge text.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

/// Compute the S256 challenge for a verified verifier.
#[must_use]
pub fn challenge_for(verifier: &CodeVerifier) -> CodeChallenge {
    let digest = Sha256::digest(verifier.expose().as_bytes());
    CodeChallenge(base64url_unpadded(&digest))
}

/// Verify a verifier against a stored challenge.
///
/// Comparison is over the encoded values and is not secret-dependent in a way
/// that matters here: the challenge is public, and the verifier must already be
/// unguessable. The function still avoids early-exit on a prefix match.
#[must_use]
pub fn verify_challenge(verifier: &CodeVerifier, challenge: &CodeChallenge) -> bool {
    let computed = challenge_for(verifier);
    let left = computed.expose().as_bytes();
    let right = challenge.expose().as_bytes();
    if left.len() != right.len() {
        return false;
    }
    let mut difference = 0_u8;
    for (a, b) in left.iter().zip(right.iter()) {
        difference |= a ^ b;
    }
    difference == 0
}

fn base64url_unpadded(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).map_or(0, |value| u32::from(*value));
        let b2 = chunk.get(2).map_or(0, |value| u32::from(*value));
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(char::from(TABLE[((triple >> 18) & 0x3f) as usize]));
        out.push(char::from(TABLE[((triple >> 12) & 0x3f) as usize]));
        if chunk.len() > 1 {
            out.push(char::from(TABLE[((triple >> 6) & 0x3f) as usize]));
        }
        if chunk.len() > 2 {
            out.push(char::from(TABLE[(triple & 0x3f) as usize]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc7636_s256_vector_matches() {
        // RFC 7636 Appendix B.
        let verifier =
            CodeVerifier::parse("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").expect("verifier");
        let challenge = challenge_for(&verifier);
        assert_eq!(
            challenge.expose(),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert!(verify_challenge(&verifier, &challenge));
    }

    #[test]
    fn wrong_or_malformed_verifiers_do_not_verify() {
        let verifier =
            CodeVerifier::parse("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").expect("verifier");
        let challenge = challenge_for(&verifier);
        let other =
            CodeVerifier::parse("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXl").expect("verifier");
        assert!(!verify_challenge(&other, &challenge));
        assert!(CodeVerifier::parse("short").is_err());
        assert!(CodeVerifier::parse(&"a".repeat(129)).is_err());
        assert!(CodeVerifier::parse(&format!("{}!", "a".repeat(42))).is_err());
        assert!(CodeChallenge::parse("abc=").is_err());
        assert!(CodeChallenge::parse("ab+/c").is_err());
    }
}
