//! Opaque session tokens and their stored digests.

use getrandom::fill;
use sha2::{Digest, Sha256};

/// Raw entropy per opaque token.
pub const TOKEN_BYTES: usize = 32;
/// Hex length of a token or digest.
pub const TOKEN_HEX_LEN: usize = TOKEN_BYTES * 2;

/// A generated opaque bearer token. The value is shown to the client once and
/// never stored; only its [`TokenDigest`] is persisted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionToken(String);

/// A SHA-256 digest of a token, stored in place of the token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TokenDigest([u8; 32]);

/// Rejection reasons for token construction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenError {
    /// The operating system did not provide entropy.
    RandomUnavailable,
    /// The value was not 64 lowercase hexadecimal characters.
    Malformed,
}

impl core::fmt::Display for TokenError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::RandomUnavailable => {
                formatter.write_str("operating-system entropy is unavailable")
            }
            Self::Malformed => {
                formatter.write_str("token must be 64 lowercase hexadecimal characters")
            }
        }
    }
}

impl core::error::Error for TokenError {}

impl SessionToken {
    /// Generate a new opaque token from the operating system entropy source.
    ///
    /// # Errors
    /// Returns [`TokenError::RandomUnavailable`] when entropy cannot be read.
    pub fn generate() -> Result<Self, TokenError> {
        let mut bytes = [0_u8; TOKEN_BYTES];
        fill(&mut bytes).map_err(|_| TokenError::RandomUnavailable)?;
        Ok(Self(hex_lower(&bytes)))
    }

    /// Parse an existing token (client presentation).
    ///
    /// # Errors
    /// Returns [`TokenError::Malformed`] unless the value is 64 lowercase hex.
    pub fn parse(value: &str) -> Result<Self, TokenError> {
        if value.len() != TOKEN_HEX_LEN
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(TokenError::Malformed);
        }
        Ok(Self(value.to_owned()))
    }

    /// The token value. Use only to return it to the client at issue time.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// The digest stored in the session record.
    #[must_use]
    pub fn digest(&self) -> TokenDigest {
        let mut hasher = Sha256::new();
        hasher.update(self.0.as_bytes());
        TokenDigest(hasher.finalize().into())
    }
}

impl TokenDigest {
    /// Digest of a presented token.
    #[must_use]
    pub fn of(value: &str) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(value.as_bytes());
        TokenDigest(hasher.finalize().into())
    }

    /// Reconstruct a digest from its stored lowercase hex form.
    #[must_use]
    pub fn from_hex(value: &str) -> Option<Self> {
        if value.len() != 64 {
            return None;
        }
        let mut bytes = [0_u8; 32];
        for (index, chunk) in value.as_bytes().as_chunks::<2>().0.iter().enumerate() {
            let text = core::str::from_utf8(chunk).ok()?;
            if !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return None;
            }
            bytes[index] = u8::from_str_radix(text, 16).ok()?;
        }
        Some(Self(bytes))
    }

    /// Lowercase hex form, for comparison and storage.
    #[must_use]
    pub fn to_hex(self) -> String {
        hex_lower(&self.0)
    }

    /// Constant-time equality, so a comparison cannot leak a prefix match.
    #[must_use]
    pub fn ct_eq(self, other: Self) -> bool {
        let mut difference = 0_u8;
        for (left, right) in self.0.iter().zip(other.0.iter()) {
            difference |= left ^ right;
        }
        difference == 0
    }
}

impl core::fmt::Display for TokenDigest {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(&self.to_hex())
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(HEX[usize::from(byte >> 4)]));
        out.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_random_lowercase_hex_and_stored_as_digests() {
        let first = SessionToken::generate().expect("entropy");
        let second = SessionToken::generate().expect("entropy");
        assert_ne!(first, second);
        assert_eq!(first.expose().len(), TOKEN_HEX_LEN);
        assert_ne!(
            first.expose(),
            first.digest().to_hex(),
            "raw token is not stored"
        );
        assert!(
            first
                .digest()
                .ct_eq(SessionToken::parse(first.expose()).expect("parse").digest())
        );
        assert!(!first.digest().ct_eq(second.digest()));
    }

    #[test]
    fn malformed_tokens_are_rejected() {
        assert_eq!(SessionToken::parse("ABC"), Err(TokenError::Malformed));
        assert!(SessionToken::parse(&"A".repeat(64)).is_err());
        assert!(SessionToken::parse(&"a".repeat(63)).is_err());
    }
}
