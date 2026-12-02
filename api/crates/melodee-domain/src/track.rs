//! Canonical Track identity.
//!
//! A Track is an independently playable catalog item. It may be music, speech,
//! an interlude, a movement, or any other audio. Its identity is not a pathname,
//! a Release position, an encoded file, or a provider identifier.

use crate::ids::TrackId;
use crate::public_id::{PublicId, kind};
use crate::text::{DisplayText, SearchKey, TextError, search_key};

/// Construction failures for a Track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackError {
    /// The title is not publishable text.
    Title(TextError),
    /// The title has no usable search key.
    UnusableTitleKey,
}

impl core::fmt::Display for TrackError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Title(error) => write!(formatter, "invalid Track title: {error}"),
            Self::UnusableTitleKey => {
                formatter.write_str("Track title produces no usable normalized search key")
            }
        }
    }
}

impl core::error::Error for TrackError {}

/// A canonical Track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    id: TrackId,
    public_id: PublicId<kind::Track>,
    title: DisplayText,
    title_key: SearchKey,
}

impl Track {
    /// Construct a Track from stored values.
    ///
    /// # Errors
    /// Rejects invalid titles.
    pub fn new(
        id: TrackId,
        public_id: PublicId<kind::Track>,
        title: &str,
    ) -> Result<Self, TrackError> {
        let title = DisplayText::parse(title).map_err(TrackError::Title)?;
        let title_key = search_key(title.as_str()).ok_or(TrackError::UnusableTitleKey)?;
        Ok(Self {
            id,
            public_id,
            title,
            title_key,
        })
    }

    /// Internal key.
    #[must_use]
    pub fn id(&self) -> TrackId {
        self.id
    }

    /// Stable public identifier.
    #[must_use]
    pub fn public_id(&self) -> PublicId<kind::Track> {
        self.public_id
    }

    /// Display title. A one-character title and a 1,000-character title are both
    /// valid; the value is never truncated.
    #[must_use]
    pub fn title(&self) -> &DisplayText {
        &self.title
    }

    /// Non-unique lookup key.
    #[must_use]
    pub fn title_key(&self) -> &SearchKey {
        &self.title_key
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str) -> Result<Track, TrackError> {
        Track::new(TrackId::new(1).expect("key"), PublicId::generate(), title)
    }

    #[test]
    fn non_musical_tracks_are_first_class() {
        let spoken = track("Chapter 1: The Boy Who Lived").expect("valid");
        assert_eq!(spoken.title().as_str(), "Chapter 1: The Boy Who Lived");
    }

    #[test]
    fn track_titles_preserve_unicode_and_quotes() {
        for title in ["🎵", "L'hymne à l'amour", "«Наш» трек", "a\"b\\c"] {
            let parsed = track(title).expect("valid title");
            assert_eq!(parsed.title().as_str(), title);
        }
    }

    #[test]
    fn blank_tracks_are_rejected() {
        assert!(matches!(
            track("  "),
            Err(TrackError::Title(TextError::Blank))
        ));
    }
}
