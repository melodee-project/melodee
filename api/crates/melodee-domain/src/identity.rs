//! Identity redirects.
//!
//! A merge retires one canonical identity in favour of a surviving one and leaves
//! a durable redirect. Resolution must be type-correct (guaranteed by
//! [`crate::public_id::EntityKind`]), loop-free, and bounded in cost even if the
//! stored links are wrong.

use crate::public_id::{EntityKind, PublicId};

/// Maximum redirect hops resolved before declaring the chain unusable.
///
/// Real merge chains are short. The bound keeps a corrupted or malicious chain
/// from turning one request into unbounded work.
pub const MAX_REDIRECT_HOPS: usize = 32;

/// Failure reasons for redirect resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RedirectError {
    /// A redirect points at itself.
    SelfRedirect {
        /// The offending identifier.
        public_id: String,
    },
    /// The chain revisited an identifier.
    Cycle {
        /// The identifier at which the cycle was detected.
        public_id: String,
    },
    /// The chain exceeded [`MAX_REDIRECT_HOPS`].
    ChainTooLong,
}

impl core::fmt::Display for RedirectError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::SelfRedirect { public_id } => {
                write!(formatter, "identity redirect {public_id} points at itself")
            }
            Self::Cycle { public_id } => {
                write!(formatter, "identity redirect cycle detected at {public_id}")
            }
            Self::ChainTooLong => write!(
                formatter,
                "identity redirect chain exceeds {MAX_REDIRECT_HOPS} hops"
            ),
        }
    }
}

impl core::error::Error for RedirectError {}

/// Follow redirects from `start` to the surviving identity.
///
/// `lookup` returns the redirect target for one identifier, or `None` when the
/// identifier is live. The walk is bounded and rejects cycles; it never returns a
/// different entity kind because the type parameter is part of [`PublicId`].
///
/// # Errors
/// Returns [`RedirectError`] for a self-redirect, a cycle, or an over-long chain.
pub fn resolve_redirect<K: EntityKind>(
    start: PublicId<K>,
    lookup: impl Fn(PublicId<K>) -> Option<PublicId<K>>,
) -> Result<PublicId<K>, RedirectError> {
    let mut current = start;
    let mut visited = std::collections::HashSet::new();
    for _ in 0..=MAX_REDIRECT_HOPS {
        if !visited.insert(current) {
            return Err(RedirectError::Cycle {
                public_id: current.to_string(),
            });
        }
        match lookup(current) {
            None => return Ok(current),
            Some(next) if next == current => {
                return Err(RedirectError::SelfRedirect {
                    public_id: current.to_string(),
                });
            }
            Some(next) => current = next,
        }
    }
    Err(RedirectError::ChainTooLong)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::public_id::kind;
    use std::collections::HashMap;

    type ArtistId = PublicId<kind::Artist>;

    fn chain(links: &[(u128, u128)]) -> HashMap<ArtistId, ArtistId> {
        links
            .iter()
            .map(|(from, to)| {
                (
                    ArtistId::from_uuid(uuid::Uuid::from_u128(*from)),
                    ArtistId::from_uuid(uuid::Uuid::from_u128(*to)),
                )
            })
            .collect()
    }

    #[test]
    fn live_identity_resolves_to_itself() {
        let start = ArtistId::from_uuid(uuid::Uuid::from_u128(1));
        let links = chain(&[]);
        assert_eq!(
            resolve_redirect(start, |id| links.get(&id).copied()).expect("no redirect"),
            start
        );
    }

    #[test]
    fn chain_resolves_to_the_survivor() {
        let (a, b, c) = (
            ArtistId::from_uuid(uuid::Uuid::from_u128(1)),
            ArtistId::from_uuid(uuid::Uuid::from_u128(2)),
            ArtistId::from_uuid(uuid::Uuid::from_u128(3)),
        );
        let links = chain(&[(1, 2), (2, 3)]);
        assert_eq!(
            resolve_redirect(a, |id| links.get(&id).copied()).expect("resolves"),
            c
        );
        assert_eq!(
            resolve_redirect(b, |id| links.get(&id).copied()).expect("resolves"),
            c
        );
    }

    #[test]
    fn cycle_is_reported_not_followed_forever() {
        let links = chain(&[(1, 2), (2, 1)]);
        let start = ArtistId::from_uuid(uuid::Uuid::from_u128(1));
        assert!(matches!(
            resolve_redirect(start, |id| links.get(&id).copied()),
            Err(RedirectError::Cycle { .. })
        ));
    }

    #[test]
    fn self_redirect_is_reported() {
        let links = chain(&[(1, 1)]);
        let start = ArtistId::from_uuid(uuid::Uuid::from_u128(1));
        assert!(matches!(
            resolve_redirect(start, |id| links.get(&id).copied()),
            Err(RedirectError::SelfRedirect { .. })
        ));
    }

    #[test]
    fn over_long_chain_is_bounded() {
        let links = chain(
            &(1..=(MAX_REDIRECT_HOPS as u128 + 2))
                .map(|value| (value, value + 1))
                .collect::<Vec<_>>(),
        );
        let start = ArtistId::from_uuid(uuid::Uuid::from_u128(1));
        assert_eq!(
            resolve_redirect(start, |id| links.get(&id).copied()),
            Err(RedirectError::ChainTooLong)
        );
    }
}
