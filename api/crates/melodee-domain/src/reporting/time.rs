//! Epoch-millisecond timestamps and durable elapsed-time arithmetic.
//!
//! The domain has no clock dependency: timestamps arrive from the caller. UTC
//! epoch milliseconds are scalar, timezone-free and JSON-safe below 2^53. Elapsed
//! spans are computed with checked arithmetic so a clock skew or an out-of-order
//! milestone is reported instead of producing a negative duration.

/// A UTC instant in milliseconds since the Unix epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(u64);

impl Timestamp {
    /// Wrap an epoch-millisecond value.
    #[must_use]
    pub const fn from_millis(millis: u64) -> Self {
        Self(millis)
    }

    /// The raw epoch milliseconds.
    #[must_use]
    pub const fn as_millis(self) -> u64 {
        self.0
    }

    /// Elapsed milliseconds from `self` to `later`.
    ///
    /// # Errors
    /// Returns `None` when `later` is earlier than `self`, which indicates a
    /// clock skew or an out-of-order observation. The caller must mark the
    /// timing invalid rather than clamp it to zero.
    #[must_use]
    pub fn elapsed_to(self, later: Self) -> Option<u64> {
        later.0.checked_sub(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elapsed_is_checked_not_clamped() {
        let start = Timestamp::from_millis(1_000);
        let end = Timestamp::from_millis(1_850);
        assert_eq!(start.elapsed_to(end), Some(850));
        assert_eq!(end.elapsed_to(start), None);
    }
}
