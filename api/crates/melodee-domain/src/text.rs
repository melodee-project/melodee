//! Display text and search keys.
//!
//! Two different values are derived from a source string and must never be
//! confused:
//!
//! * [`DisplayText`] is the value a listener sees. It preserves punctuation,
//!   quotes, emoji and non-Latin scripts exactly, subject only to the accepted
//!   length and control-character rules.
//! * [`SearchKey`] is a normalized lookup key for candidate discovery. It is
//!   *not* identity evidence: equal keys only mean "look at these candidates".

use unicode_normalization::UnicodeNormalization;

/// Product limit for Track and Release titles, counted in Unicode scalar values
/// after boundary whitespace is removed.
pub const MAX_TITLE_CHARS: usize = 1_000;

/// Defensive bound for a stored search key. Normalization never lengthens a
/// string by more than a small factor; the limit catches accidental key input.
pub const SEARCH_KEY_MAX_CHARS: usize = 4_000;

/// Rejection reasons for display text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextError {
    /// Nothing but whitespace (or nothing at all) was supplied.
    Blank,
    /// The value exceeds [`MAX_TITLE_CHARS`] scalar values.
    TooLong {
        /// Measured length in Unicode scalar values.
        chars: usize,
    },
    /// A C0/C1 control character was supplied. Tabs and newlines are control
    /// characters too: a title is a single display line, and a source that
    /// needs multiple lines must pick the display value deliberately.
    ControlCharacter {
        /// The offending scalar value.
        scalar: u32,
    },
}

impl core::fmt::Display for TextError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Blank => write!(formatter, "value is blank"),
            Self::TooLong { chars } => write!(
                formatter,
                "value has {chars} characters, the maximum is {MAX_TITLE_CHARS}"
            ),
            Self::ControlCharacter { scalar } => {
                write!(formatter, "value contains control character U+{scalar:04X}")
            }
        }
    }
}

impl core::error::Error for TextError {}

/// Validated listener-facing text (a Track or Release title, a display name, a
/// billing string).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DisplayText(String);

impl DisplayText {
    /// Validate and normalize boundary whitespace.
    ///
    /// Leading and trailing whitespace is removed (a source tag commonly pads a
    /// title); interior text is preserved exactly. The value is never truncated
    /// and never transliterated.
    ///
    /// # Errors
    /// Returns a [`TextError`] for blank input, over-limit input, or input
    /// containing a control character.
    pub fn parse(input: &str) -> Result<Self, TextError> {
        let trimmed = input.trim_matches(is_boundary_whitespace);
        if trimmed.is_empty() {
            return Err(TextError::Blank);
        }
        let mut chars = 0_usize;
        for character in trimmed.chars() {
            if character.is_control() {
                return Err(TextError::ControlCharacter {
                    scalar: u32::from(character),
                });
            }
            chars += 1;
        }
        if chars > MAX_TITLE_CHARS {
            return Err(TextError::TooLong { chars });
        }
        Ok(Self(trimmed.to_owned()))
    }

    /// The display value.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Consume the value.
    #[must_use]
    pub fn into_string(self) -> String {
        self.0
    }
}

impl core::fmt::Display for DisplayText {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl AsRef<str> for DisplayText {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Normalized candidate-lookup key.
///
/// The derivation is: trim, NFKC-normalize, lowercase each scalar, collapse any
/// run of whitespace to one space, trim again. It is deterministic and
/// version-stable for a given Unicode table; the key is stored next to the
/// display text so a future normalization revision can backfill deliberately.
///
/// It is deliberately *non-unique* in every catalog table: two evidenced
/// same-name Artists keep equal keys.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SearchKey(String);

impl SearchKey {
    /// The normalized key.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl core::fmt::Display for SearchKey {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Derive a [`SearchKey`] from a source string.
///
/// Blank input produces an empty key rather than an error: key derivation is
/// used on partially known candidates, and the admission rules — not this
/// function — decide whether blank text may be published. The bound is
/// [`SEARCH_KEY_MAX_CHARS`]; beyond it the key is rejected by returning `None`.
#[must_use]
pub fn search_key(input: &str) -> Option<SearchKey> {
    let mut normalized = String::with_capacity(input.len());
    let mut pending_space = false;
    for character in input.trim().nfkc() {
        if character.is_whitespace() {
            pending_space = !normalized.is_empty();
            continue;
        }
        if pending_space {
            normalized.push(' ');
            pending_space = false;
        }
        for lowered in character.to_lowercase() {
            normalized.push(lowered);
        }
    }
    if normalized.chars().count() > SEARCH_KEY_MAX_CHARS {
        return None;
    }
    Some(SearchKey(normalized))
}

/// `char::is_whitespace` plus the zero-width joiner handling note: only
/// whitespace is stripped at the boundaries, never interior punctuation.
fn is_boundary_whitespace(character: char) -> bool {
    character.is_whitespace()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_text_preserves_quotes_emoji_and_scripts() {
        let source = "  \"Don't Stop\" — Björk 🎵 日本語  ";
        let text = DisplayText::parse(source).expect("valid title");
        assert_eq!(text.as_str(), "\"Don't Stop\" — Björk 🎵 日本語");
    }

    #[test]
    fn display_text_accepts_one_character_and_the_limit() {
        assert!(DisplayText::parse("𝄞").is_ok());
        let at_limit = "é".repeat(MAX_TITLE_CHARS);
        assert!(DisplayText::parse(&at_limit).is_ok());
        let over_limit = "é".repeat(MAX_TITLE_CHARS + 1);
        assert_eq!(
            DisplayText::parse(&over_limit),
            Err(TextError::TooLong {
                chars: MAX_TITLE_CHARS + 1
            })
        );
    }

    #[test]
    fn display_text_rejects_blank_and_control_characters() {
        assert_eq!(DisplayText::parse("   \t "), Err(TextError::Blank));
        assert_eq!(
            DisplayText::parse("Track\u{0007}Name"),
            Err(TextError::ControlCharacter { scalar: 7 })
        );
    }

    #[test]
    fn search_key_normalizes_case_width_and_whitespace() {
        let key = search_key("  BJÖRK   \t  Guðmundsdóttir ").expect("bounded key");
        assert_eq!(key.as_str(), "björk guðmundsdóttir");

        // Full-width Latin normalizes to the same key as ASCII.
        let wide = search_key("ＢＪＯＲＫ").expect("bounded key");
        assert_eq!(wide.as_str(), "bjork");
    }

    #[test]
    fn search_key_does_not_equate_different_names() {
        assert_ne!(
            search_key("AC/DC").expect("key").as_str(),
            search_key("AC DC").expect("key").as_str()
        );
        assert_ne!(
            search_key("Earth, Wind & Fire").expect("key").as_str(),
            search_key("Earth Wind Fire").expect("key").as_str()
        );
    }

    #[test]
    fn search_key_is_bounded() {
        let huge = "a".repeat(SEARCH_KEY_MAX_CHARS + 1);
        assert!(search_key(&huge).is_none());
    }
}
