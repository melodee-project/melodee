//! Public identifiers.
//!
//! Every canonical entity carries an opaque, stable public identifier that
//! survives metadata edits, media replacement, and merges (through a redirect).
//! The public identifier is a `UUIDv7`: time-ordered enough to index sanely if a
//! projection ever needs it, while remaining unguessable in the sense that it
//! reveals no row cardinality.
//!
//! The type is generic over an [`EntityKind`] marker so that, for example, a
//! Track public ID cannot be passed where an Artist public ID is expected, and
//! redirect resolution cannot silently cross entity types.

use core::marker::PhantomData;
use uuid::Uuid;

/// Entity-kind markers for [`PublicId`].
pub mod kind {
    /// Canonical Artist.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Artist;
    /// Canonical Release.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Release;
    /// Canonical Track.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Track;
    /// One ordered Release membership occurrence.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Membership;
    /// An immutable media asset identity.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct MediaAsset;
    /// A durable logical ingestion/reconciliation operation.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Operation;
    /// One execution attempt of an operation.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Attempt;
    /// One committed business effect.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Effect;
    /// One physical storage volume.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct StorageVolume;
    /// One Melodee account (independent of login methods).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Account;
    /// One device session.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Session;
    /// One durable job.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Job;
    /// One bounded ingestion review case.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Review;
    /// One reversible identity-merge journal entry.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Merge;
    /// One scoped positive/negative match decision.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Decision;
    /// One provider snapshot activation.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct ProviderSnapshot;
    /// One artwork selection.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Artwork;
    /// One durable artwork discovery request or target (ADR-0100).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct ArtworkSearch;
    /// One immutable report snapshot.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct ReportSnapshot;
    /// One protected authentication object.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct AuthObject;
    /// One registered passkey credential.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct PasskeyCredential;
    /// Canonical genre identity (S4 C3).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Genre;
    /// Playlist identity (S4 C2).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Playlist;
    /// Playlist entry identity (S4 C2).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct PlaylistEntry;
    /// Qualified listening event identity (S4 C5).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct ListeningEvent;
    /// Bounded dynamic playlist evaluation session identity (DP-03).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct PlaylistEvaluation;
    /// One frozen evaluation occurrence identity (DP-03).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct PlaylistEvaluationItem;
    /// One factual Artist-to-Artist relationship (ADR-0063).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct ArtistRelationship;
    /// One Curation source and its publication policy.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct CurationSource;
    /// One Curation definition and active-edition pointer.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct Curation;
    /// One immutable published or staged Curation edition.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct CurationEdition;
    /// One source-positioned Curation entry.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct CurationEntry;
    /// One durable reference Release identity.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct CurationReference;
    /// One staged Curation import run.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct CurationImport;
    /// One per-account saved Curation report view.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct CurationSavedView;
}

/// A marker type naming the entity a [`PublicId`] belongs to.
pub trait EntityKind {
    /// Stable lowercase name used in logs, errors and schema checks.
    const NAME: &'static str;
}

impl EntityKind for kind::Artist {
    const NAME: &'static str = "artist";
}

impl EntityKind for kind::Release {
    const NAME: &'static str = "release";
}

impl EntityKind for kind::Track {
    const NAME: &'static str = "track";
}

impl EntityKind for kind::Membership {
    const NAME: &'static str = "membership";
}

impl EntityKind for kind::MediaAsset {
    const NAME: &'static str = "media_asset";
}

impl EntityKind for kind::Operation {
    const NAME: &'static str = "operation";
}

impl EntityKind for kind::Attempt {
    const NAME: &'static str = "attempt";
}

impl EntityKind for kind::Effect {
    const NAME: &'static str = "effect";
}

impl EntityKind for kind::StorageVolume {
    const NAME: &'static str = "storage_volume";
}

impl EntityKind for kind::Account {
    const NAME: &'static str = "account";
}

impl EntityKind for kind::Session {
    const NAME: &'static str = "session";
}

impl EntityKind for kind::Job {
    const NAME: &'static str = "job";
}

impl EntityKind for kind::Review {
    const NAME: &'static str = "review";
}

impl EntityKind for kind::Merge {
    const NAME: &'static str = "merge";
}

impl EntityKind for kind::Decision {
    const NAME: &'static str = "decision";
}

impl EntityKind for kind::ProviderSnapshot {
    const NAME: &'static str = "provider_snapshot";
}

impl EntityKind for kind::Artwork {
    const NAME: &'static str = "artwork";
}

impl EntityKind for kind::ArtworkSearch {
    const NAME: &'static str = "artwork_search";
}

impl EntityKind for kind::ReportSnapshot {
    const NAME: &'static str = "report_snapshot";
}

impl EntityKind for kind::AuthObject {
    const NAME: &'static str = "auth_object";
}

impl EntityKind for kind::Genre {
    const NAME: &'static str = "genre";
}

impl EntityKind for kind::Playlist {
    const NAME: &'static str = "playlist";
}

impl EntityKind for kind::PlaylistEntry {
    const NAME: &'static str = "playlist_entry";
}

impl EntityKind for kind::PlaylistEvaluation {
    const NAME: &'static str = "playlist_evaluation";
}

impl EntityKind for kind::PlaylistEvaluationItem {
    const NAME: &'static str = "playlist_evaluation_item";
}

impl EntityKind for kind::ListeningEvent {
    const NAME: &'static str = "listening_event";
}

impl EntityKind for kind::PasskeyCredential {
    const NAME: &'static str = "passkey_credential";
}

impl EntityKind for kind::ArtistRelationship {
    const NAME: &'static str = "artist_relationship";
}

impl EntityKind for kind::CurationSource {
    const NAME: &'static str = "curation_source";
}

impl EntityKind for kind::Curation {
    const NAME: &'static str = "curation";
}

impl EntityKind for kind::CurationEdition {
    const NAME: &'static str = "curation_edition";
}

impl EntityKind for kind::CurationEntry {
    const NAME: &'static str = "curation_entry";
}

impl EntityKind for kind::CurationReference {
    const NAME: &'static str = "curation_reference";
}

impl EntityKind for kind::CurationImport {
    const NAME: &'static str = "curation_import";
}

impl EntityKind for kind::CurationSavedView {
    const NAME: &'static str = "curation_saved_view";
}

/// Parse failure for an externally supplied public identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublicIdError {
    /// The value is not a hyphenated UUID.
    Malformed {
        /// The rejected input, bounded to 64 characters for logging.
        input: String,
    },
}

impl core::fmt::Display for PublicIdError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Malformed { input } => {
                write!(formatter, "not a valid UUID public identifier: {input:?}")
            }
        }
    }
}

impl core::error::Error for PublicIdError {}

/// An opaque, stable public identifier for one canonical entity kind.
///
/// Equality, ordering and hashing are implemented over the UUID only: the kind
/// marker is a compile-time distinction and must not force trait bounds on it.
#[derive(Debug)]
pub struct PublicId<K: EntityKind> {
    value: Uuid,
    kind: PhantomData<K>,
}

impl<K: EntityKind> Clone for PublicId<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: EntityKind> Copy for PublicId<K> {}

impl<K: EntityKind> PartialEq for PublicId<K> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<K: EntityKind> Eq for PublicId<K> {}

impl<K: EntityKind> PartialOrd for PublicId<K> {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<K: EntityKind> Ord for PublicId<K> {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.value.cmp(&other.value)
    }
}

impl<K: EntityKind> core::hash::Hash for PublicId<K> {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.value.hash(state);
    }
}

impl<K: EntityKind> PublicId<K> {
    /// Generate a new time-ordered public identifier.
    ///
    /// Generation happens in the domain layer, not in SQL, so that a caller can
    /// construct the identity it is about to persist and retry with the same
    /// value if the transaction loses a race.
    #[must_use]
    pub fn generate() -> Self {
        Self::from_uuid(Uuid::now_v7())
    }

    /// Wrap an existing UUID. Used when reading a stored identifier.
    #[must_use]
    pub fn from_uuid(value: Uuid) -> Self {
        Self {
            value,
            kind: PhantomData,
        }
    }

    /// Parse a client-supplied identifier.
    ///
    /// # Errors
    /// Returns [`PublicIdError::Malformed`] for anything that is not a
    /// hyphenated UUID.
    pub fn parse(input: &str) -> Result<Self, PublicIdError> {
        Uuid::parse_str(input)
            .map(Self::from_uuid)
            .map_err(|_| PublicIdError::Malformed {
                input: input.chars().take(64).collect(),
            })
    }

    /// The underlying UUID, for binding to a parameterized query.
    #[must_use]
    pub fn as_uuid(self) -> Uuid {
        self.value
    }

    /// Canonical lowercase hyphenated form.
    #[must_use]
    pub fn to_hyphenated(self) -> String {
        self.value.hyphenated().to_string()
    }
}

impl<K: EntityKind> core::fmt::Display for PublicId<K> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{}", self.value.hyphenated())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_ids_are_v7_and_parse_back() {
        let first = PublicId::<kind::Track>::generate();
        let second = PublicId::<kind::Track>::generate();
        assert_eq!(first.as_uuid().get_version_num(), 7);
        assert_ne!(first, second);
        assert_eq!(
            PublicId::<kind::Track>::parse(&first.to_hyphenated()).expect("round trip"),
            first
        );
    }

    #[test]
    fn malformed_ids_are_rejected_with_bounded_input() {
        let long = "z".repeat(300);
        let error = PublicId::<kind::Artist>::parse(&long).expect_err("not a uuid");
        match error {
            PublicIdError::Malformed { input } => assert_eq!(input.chars().count(), 64),
        }
    }

    #[test]
    fn kind_markers_name_the_entity() {
        assert_eq!(kind::Artist::NAME, "artist");
        assert_eq!(kind::Release::NAME, "release");
        assert_eq!(kind::Track::NAME, "track");
        assert_eq!(kind::Membership::NAME, "membership");
        assert_eq!(kind::MediaAsset::NAME, "media_asset");
        assert_eq!(kind::Operation::NAME, "operation");
        assert_eq!(kind::Attempt::NAME, "attempt");
        assert_eq!(kind::Effect::NAME, "effect");
        assert_eq!(kind::StorageVolume::NAME, "storage_volume");
        assert_eq!(kind::Account::NAME, "account");
        assert_eq!(kind::Session::NAME, "session");
        assert_eq!(kind::Job::NAME, "job");
    }
}
