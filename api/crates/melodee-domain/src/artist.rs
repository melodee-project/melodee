//! Canonical Artist identity.
//!
//! An Artist is a credited identity: a person, group, orchestra, choir, or
//! another supported organization. Several real Artists may share a name, so
//! nothing here treats a normalized name as unique. The reserved
//! [`VARIOUS_ARTISTS_DISPLAY_NAME`] identity is a system Artist with protected
//! semantics; it is created by the schema seed, never by ordinary resolution.

use crate::ids::ArtistId;
use crate::public_id::{PublicId, kind};
use crate::text::{DisplayText, SearchKey, TextError, search_key};
use uuid::Uuid;

/// Public identifier of the reserved Various Artists system Artist.
///
/// The value is a fixed constant, not a generated one: compatibility adapters
/// and old links may reference it, so it must be identical in every installation
/// and must never be reused for another Artist.
pub const VARIOUS_ARTISTS_PUBLIC_ID: &str = "01930000-0000-7000-8000-000000000001";

/// Display name of the reserved Various Artists identity.
pub const VARIOUS_ARTISTS_DISPLAY_NAME: &str = "Various Artists";

/// Stable schema key of the reserved Various Artists identity.
pub const VARIOUS_ARTISTS_SYSTEM_KEY: &str = "various_artists";

/// The kind of credited identity an Artist represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArtistKind {
    /// A single person.
    Person,
    /// An established group with a stable name.
    Group,
    /// A named ensemble that is a meaningful identity.
    Ensemble,
    /// An orchestra.
    Orchestra,
    /// A choir.
    Choir,
    /// Another credited organization.
    Organization,
    /// A reserved Melodee system identity with protected semantics.
    System,
}

impl ArtistKind {
    /// Schema/log spelling.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Group => "group",
            Self::Ensemble => "ensemble",
            Self::Orchestra => "orchestra",
            Self::Choir => "choir",
            Self::Organization => "organization",
            Self::System => "system",
        }
    }

    /// Parse the schema spelling.
    ///
    /// # Errors
    /// Returns the unknown value so a caller can log it without echoing a
    /// provider payload.
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "person" => Ok(Self::Person),
            "group" => Ok(Self::Group),
            "ensemble" => Ok(Self::Ensemble),
            "orchestra" => Ok(Self::Orchestra),
            "choir" => Ok(Self::Choir),
            "organization" => Ok(Self::Organization),
            "system" => Ok(Self::System),
            other => Err(other.to_owned()),
        }
    }

    /// Whether this kind may be created by ordinary resolution.
    #[must_use]
    pub fn is_resolvable(self) -> bool {
        self != Self::System
    }
}

/// Construction failures for a canonical Artist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArtistError {
    /// The display name is not publishable text.
    Name(TextError),
    /// The display name has no usable search key.
    UnusableNameKey,
    /// `ArtistKind::System` is reserved for seeded identities.
    SystemKindRequiresSeed,
    /// An alias needs a non-blank scope.
    BlankAliasScope,
}

impl core::fmt::Display for ArtistError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Name(error) => write!(formatter, "invalid Artist name: {error}"),
            Self::UnusableNameKey => {
                formatter.write_str("Artist name produces no usable normalized search key")
            }
            Self::BlankAliasScope => {
                formatter.write_str("an Artist alias requires a non-blank scope")
            }
            Self::SystemKindRequiresSeed => formatter.write_str(
                "ArtistKind::System is reserved for the seeded system identity, not for \
                 resolution or creation",
            ),
        }
    }
}

impl core::error::Error for ArtistError {}

/// A canonical Artist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artist {
    id: ArtistId,
    public_id: PublicId<kind::Artist>,
    kind: ArtistKind,
    display_name: DisplayText,
    name_key: SearchKey,
}

impl Artist {
    /// Construct an Artist from stored values.
    ///
    /// # Errors
    /// Rejects invalid display text, unusable search keys, and any attempt to
    /// construct a system identity outside the seed.
    pub fn new(
        id: ArtistId,
        public_id: PublicId<kind::Artist>,
        kind: ArtistKind,
        display_name: &str,
    ) -> Result<Self, ArtistError> {
        if !kind.is_resolvable() {
            return Err(ArtistError::SystemKindRequiresSeed);
        }
        let display_name = DisplayText::parse(display_name).map_err(ArtistError::Name)?;
        let name_key = search_key(display_name.as_str()).ok_or(ArtistError::UnusableNameKey)?;
        Ok(Self {
            id,
            public_id,
            kind,
            display_name,
            name_key,
        })
    }

    /// Rebuild an Artist from stored values, including a seeded system identity.
    ///
    /// This is the read path. It exists because [`Artist::new`] deliberately
    /// refuses to construct a system identity: creation must come from the
    /// migration seed, not from resolution. Nothing in the resolution path may
    /// call this function.
    ///
    /// # Errors
    /// Rejects invalid display text or an unusable key.
    pub fn from_stored(
        id: ArtistId,
        public_id: PublicId<kind::Artist>,
        kind: ArtistKind,
        display_name: &str,
    ) -> Result<Self, ArtistError> {
        let display_name = DisplayText::parse(display_name).map_err(ArtistError::Name)?;
        let name_key = search_key(display_name.as_str()).ok_or(ArtistError::UnusableNameKey)?;
        Ok(Self {
            id,
            public_id,
            kind,
            display_name,
            name_key,
        })
    }

    /// The reserved Various Artists identity, as seeded by the schema.
    ///
    /// # Panics
    /// Never in practice: the constants above are valid by construction. The
    /// unit tests assert this rather than the type system.
    #[must_use]
    pub fn reserved_various_artists() -> Self {
        let public_id =
            PublicId::from_uuid(Uuid::from_u128(0x0193_0000_0000_7000_8000_0000_0000_0001));
        assert_eq!(public_id.to_hyphenated(), VARIOUS_ARTISTS_PUBLIC_ID);
        let display_name =
            DisplayText::parse(VARIOUS_ARTISTS_DISPLAY_NAME).expect("reserved name is valid");
        let name_key = search_key(display_name.as_str()).expect("reserved name has a key");
        Self {
            id: ArtistId::new(1).expect("seed key"),
            public_id,
            kind: ArtistKind::System,
            display_name,
            name_key,
        }
    }

    /// Internal key.
    #[must_use]
    pub fn id(&self) -> ArtistId {
        self.id
    }

    /// Stable public identifier.
    #[must_use]
    pub fn public_id(&self) -> PublicId<kind::Artist> {
        self.public_id
    }

    /// What kind of credited identity this is.
    #[must_use]
    pub fn kind(&self) -> ArtistKind {
        self.kind
    }

    /// The chosen display name.
    #[must_use]
    pub fn display_name(&self) -> &DisplayText {
        &self.display_name
    }

    /// Non-unique candidate-lookup key.
    #[must_use]
    pub fn name_key(&self) -> &SearchKey {
        &self.name_key
    }

    /// Whether this is a protected Melodee system identity.
    #[must_use]
    pub fn is_system(&self) -> bool {
        self.kind == ArtistKind::System
    }
}

/// An alternative spelling or billing that denotes one Artist.
///
/// Scope is part of the key: the same alias string may mean different things in
/// different source contexts, so an alias is never a global instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistAlias {
    artist_id: ArtistId,
    name: DisplayText,
    name_key: SearchKey,
    scope: String,
}

impl ArtistAlias {
    /// Construct an alias.
    ///
    /// # Errors
    /// Rejects invalid alias text, an unusable key, and a blank scope.
    pub fn new(artist_id: ArtistId, name: &str, scope: &str) -> Result<Self, ArtistError> {
        let name = DisplayText::parse(name).map_err(ArtistError::Name)?;
        let name_key = search_key(name.as_str()).ok_or(ArtistError::UnusableNameKey)?;
        let scope = scope.trim();
        if scope.is_empty() {
            return Err(ArtistError::BlankAliasScope);
        }
        Ok(Self {
            artist_id,
            name,
            name_key,
            scope: scope.to_owned(),
        })
    }

    /// The Artist this alias denotes.
    #[must_use]
    pub fn artist_id(&self) -> ArtistId {
        self.artist_id
    }

    /// Alias display text.
    #[must_use]
    pub fn name(&self) -> &DisplayText {
        &self.name
    }

    /// Alias lookup key.
    #[must_use]
    pub fn name_key(&self) -> &SearchKey {
        &self.name_key
    }

    /// The scope in which this alias is asserted.
    #[must_use]
    pub fn scope(&self) -> &str {
        &self.scope
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn artist(display_name: &str) -> Artist {
        Artist::new(
            ArtistId::new(7).expect("key"),
            PublicId::generate(),
            ArtistKind::Group,
            display_name,
        )
        .expect("valid artist")
    }

    #[test]
    fn punctuation_rich_group_names_are_one_identity() {
        for name in [
            "AC/DC",
            "Earth, Wind & Fire",
            "!!!",
            "Godspeed You! Black Emperor",
        ] {
            let artist = artist(name);
            assert_eq!(artist.display_name().as_str(), name);
        }
    }

    #[test]
    fn same_name_artists_share_a_key_but_are_distinct_values() {
        let first = artist("Nirvana");
        let second = artist("nirvana");
        assert_eq!(first.name_key(), second.name_key());
        assert_ne!(first.public_id(), second.public_id());
    }

    #[test]
    fn system_kind_cannot_be_constructed_by_resolution() {
        let error = Artist::new(
            ArtistId::new(9).expect("key"),
            PublicId::generate(),
            ArtistKind::System,
            "Anything",
        )
        .expect_err("system identity comes from the seed");
        assert_eq!(error, ArtistError::SystemKindRequiresSeed);
    }

    #[test]
    fn reserved_identity_constants_agree() {
        let reserved = Artist::reserved_various_artists();
        assert_eq!(
            reserved.public_id().to_hyphenated(),
            VARIOUS_ARTISTS_PUBLIC_ID
        );
        assert_eq!(
            reserved.display_name().as_str(),
            VARIOUS_ARTISTS_DISPLAY_NAME
        );
        assert_eq!(reserved.name_key().as_str(), "various artists");
        assert!(reserved.is_system());
        assert!(!reserved.kind().is_resolvable());
    }

    #[test]
    fn aliases_are_scoped_and_validated() {
        let alias = ArtistAlias::new(ArtistId::new(7).expect("key"), "The Beatles", "musicbrainz")
            .expect("valid alias");
        assert_eq!(alias.scope(), "musicbrainz");
        assert!(ArtistAlias::new(ArtistId::new(7).expect("key"), "x", "  ").is_err());
        assert!(ArtistAlias::new(ArtistId::new(7).expect("key"), "", "scope").is_err());
    }
}
