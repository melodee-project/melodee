//! Internal surrogate keys.
//!
//! The catalog uses compact 64-bit integer keys for storage and joins, and a
//! separate public identifier ([`crate::public_id::PublicId`]) for every
//! externally visible reference. The reasoning is recorded in
//! `design/evidence/implementation/s0-02.md`; in short:
//!
//! * integer keys are locality-friendly primary keys (random UUID primary keys
//!   fragment B-tree locality and inflate every foreign key to 16 bytes),
//! * public UUIDs keep API/clients decoupled from row-ordering information,
//! * the two spaces never mix: internal keys are not exposed, public IDs are not
//!   used as join keys.
//!
//! Internal keys are positive and never reused. A newtype per entity stops a
//! `TrackId` from being passed where an `ArtistId` is expected.

macro_rules! internal_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(i64);

        impl $name {
            /// Wrap a positive catalog key.
            ///
            /// # Errors
            /// Returns [`IdError::NotPositive`] for zero or negative values,
            /// which cannot identify a row.
            pub fn new(raw: i64) -> Result<Self, IdError> {
                if raw <= 0 {
                    return Err(IdError::NotPositive { raw });
                }
                Ok(Self(raw))
            }

            /// The raw positive key, for binding to a parameterized query.
            #[must_use]
            pub fn raw(self) -> i64 {
                self.0
            }
        }
    };
}

/// Rejection of an internal key that cannot identify a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdError {
    /// A key must be a positive integer.
    NotPositive {
        /// The rejected value.
        raw: i64,
    },
}

impl core::fmt::Display for IdError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotPositive { raw } => {
                write!(
                    formatter,
                    "internal catalog key must be positive, got {raw}"
                )
            }
        }
    }
}

impl core::error::Error for IdError {}

internal_id! {
    /// Canonical Artist key.
    ArtistId
}
internal_id! {
    /// Canonical Track key.
    TrackId
}
internal_id! {
    /// Canonical Release key.
    ReleaseId
}
internal_id! {
    /// Release membership key.
    MembershipId
}
internal_id! {
    /// Artist-credit key.
    CreditId
}
internal_id! {
    /// Media asset key.
    MediaAssetId
}
internal_id! {
    /// Media fingerprint evidence key.
    MediaFingerprintId
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positive_keys_round_trip() {
        let id = TrackId::new(42).expect("positive key");
        assert_eq!(id.raw(), 42);
    }

    #[test]
    fn zero_and_negative_keys_are_rejected() {
        assert_eq!(ArtistId::new(0), Err(IdError::NotPositive { raw: 0 }));
        assert_eq!(ReleaseId::new(-7), Err(IdError::NotPositive { raw: -7 }));
    }

    #[test]
    fn entity_keys_are_distinct_types() {
        // Compile-time property: this test would not compile with one shared key
        // type, and the `type_name` assertion documents the intent at runtime.
        let track = TrackId::new(1).expect("positive key");
        assert!(std::any::type_name_of_val(&track).ends_with("TrackId"));
    }
}
