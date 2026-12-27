//! Small bounded parsing helpers shared by format modules.

use std::path::Path;

use crate::model::MAX_LINE_CHARS;

/// Parse a four-digit year without inventing a date.
#[must_use]
pub fn parse_year(value: &str) -> Option<u16> {
    let value = value.trim().trim_matches('"').trim();
    let head = value
        .split(['-', '/', 'T', ' ', '.', ','])
        .next()
        .unwrap_or_default();
    if head.len() != 4 || !head.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let year: u16 = head.parse().ok()?;
    (1877..=2200).contains(&year).then_some(year)
}

/// Reject control characters in metadata values.
#[must_use]
pub fn clean_text(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty()
        || value.chars().count() > MAX_LINE_CHARS
        || value.chars().any(char::is_control)
    {
        return None;
    }
    Some(value.to_owned())
}

/// Validate a sidecar-provided file reference without touching the filesystem.
///
/// Backslashes are accepted as Windows separators and normalized to `/`.
/// Absolute paths, drive prefixes, URL schemes, traversal and control bytes are
/// refused.
///
/// # Errors
/// Returns a stable reason when the reference is unsafe.
pub fn safe_relative_path(value: &str) -> Result<String, &'static str> {
    let value = value.trim().trim_matches('"');
    if value.is_empty() || value.chars().count() > 1_000 {
        return Err("reference is empty or exceeds the path bound");
    }
    if value.chars().any(char::is_control) {
        return Err("reference contains control characters");
    }
    if value.starts_with('/') || value.starts_with('\\') {
        return Err("absolute references are not accepted");
    }
    let mut normalized = value.replace('\\', "/");
    if normalized.contains("://") || normalized.contains(':') {
        return Err("remote or drive-qualified references are not accepted");
    }
    while let Some(rest) = normalized.strip_prefix("./") {
        normalized = rest.to_owned();
    }
    let mut parts = Vec::new();
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err("parent traversal is not accepted");
        }
        parts.push(part);
    }
    if parts.is_empty() {
        return Err("reference has no path component");
    }
    Ok(parts.join("/"))
}

/// Return the final component of a path-like value.
#[must_use]
pub fn basename(value: &str) -> Option<&str> {
    Path::new(value)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
}

/// Parse a quoted value, permitting an unterminated quote only for metadata
/// salvage. The caller decides whether salvage is appropriate.
#[must_use]
pub fn quoted(value: &str) -> Option<String> {
    let value = value.trim();
    let rest = value.strip_prefix('"')?;
    let mut out = String::new();
    let mut escaped = false;
    for character in rest.chars() {
        if escaped {
            out.push(character);
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == '"' {
            return clean_text(&out);
        } else {
            out.push(character);
        }
        if out.chars().count() > MAX_LINE_CHARS {
            return None;
        }
    }
    clean_text(out.trim_end_matches('"'))
}

/// Parse a quoted CUE metadata value that may contain unescaped inner quotes
/// (for example `TITLE "Poem "Title""`), taking the span from the opening quote
/// to the final quote on the line when present.
#[must_use]
pub fn quoted_span(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if let Some(rest) = trimmed.strip_prefix('"')
        && let Some(end) = rest.rfind('"')
    {
        let inner = &rest[..end];
        let mut out = String::with_capacity(inner.len());
        let mut escaped = false;
        for character in inner.chars() {
            if escaped {
                out.push(character);
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else {
                out.push(character);
            }
            if out.chars().count() > MAX_LINE_CHARS {
                return None;
            }
        }
        return clean_text(&out);
    }
    quoted(value)
}

/// Decode the small entity set found in NFO text. No DTD or external entity is
/// resolved.
#[must_use]
pub fn decode_entities(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start + 1..].find(';') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let entity = &rest[start + 1..start + 1 + end];
        let replacement = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => {
                entity[1..].parse::<u32>().ok().and_then(char::from_u32)
            }
            _ => None,
        };
        if let Some(character) = replacement
            && !character.is_control()
        {
            out.push(character);
        } else {
            out.push('&');
            out.push_str(entity);
            out.push(';');
        }
        rest = &rest[start + 1 + end + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_references_without_filesystem_access() {
        assert_eq!(
            safe_relative_path("Disc 1/01.flac").as_deref(),
            Ok("Disc 1/01.flac")
        );
        assert!(safe_relative_path("../album.flac").is_err());
        assert!(safe_relative_path("/tmp/album.flac").is_err());
        assert!(safe_relative_path("https://example.test/a.flac").is_err());
        assert!(safe_relative_path("C:\\music\\a.flac").is_err());
    }

    #[test]
    fn years_require_an_explicit_four_digit_field() {
        assert_eq!(parse_year("1981-05-01"), Some(1981));
        assert_eq!(parse_year("5. Březen 2008"), None);
    }
}
