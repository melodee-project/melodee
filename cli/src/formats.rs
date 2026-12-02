//! Local draft formats. These are not the native API interchange contract.
use crate::{
    error::{CliError, Result},
    io::{decode_json, read_file},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;

const MAX_DRAFT_BYTES: u64 = 8 * 1024 * 1024;
const MAX_ENTRIES: usize = 50_000;

fn text(value: &str, field: &str, max: usize) -> Result<()> {
    if value.trim().is_empty() || value.chars().count() > max || value.chars().any(char::is_control)
    {
        return Err(CliError::input(format!(
            "{field} must contain 1–{max} characters without control characters"
        )));
    }
    Ok(())
}
fn optional(value: &Option<String>, field: &str, max: usize) -> Result<()> {
    if let Some(value) = value {
        text(value, field, max)?;
    }
    Ok(())
}
fn version(value: u32) -> Result<()> {
    if value != 1 {
        return Err(CliError::input("unsupported local draft schema version"));
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CanonicalRef {
    instance: String,
    track_id: String,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Variant {
    Studio,
    Live,
    Any,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    artist: String,
    title: String,
    #[serde(default)]
    canonical: Option<CanonicalRef>,
    #[serde(default)]
    variant: Option<Variant>,
    #[serde(default)]
    section: Option<String>,
    #[serde(default)]
    original_artist: Option<String>,
    #[serde(default)]
    release: Option<String>,
}
impl Entry {
    fn validate(&self) -> Result<()> {
        text(&self.artist, "artist", 1000)?;
        text(&self.title, "title", 1000)?;
        optional(&self.section, "section", 200)?;
        optional(&self.original_artist, "original_artist", 1000)?;
        optional(&self.release, "release", 1000)?;
        if let Some(reference) = &self.canonical {
            text(&reference.instance, "canonical.instance", 512)?;
            text(&reference.track_id, "canonical.track_id", 512)?;
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Playlist {
    Static {
        schema_version: u32,
        name: String,
        entries: Vec<Entry>,
        #[serde(default)]
        description: Option<String>,
    },
    Dynamic {
        schema_version: u32,
        name: String,
        grammar_version: String,
        mql: String,
        #[serde(default)]
        ordering: Option<String>,
        #[serde(default)]
        limit: Option<u32>,
        #[serde(default)]
        description: Option<String>,
    },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Concert {
    schema_version: u32,
    name: String,
    #[serde(default)]
    venue: Option<String>,
    #[serde(default)]
    event_date: Option<String>,
    entries: Vec<Entry>,
}

fn entries(values: &[Entry]) -> Result<Value> {
    if values.len() > MAX_ENTRIES {
        return Err(CliError::input("too many draft entries"));
    }
    for (index, value) in values.iter().enumerate() {
        value
            .validate()
            .map_err(|e| CliError::input(format!("entry {}: {}", index + 1, e.message)))?;
    }
    let refs = values.iter().filter(|v| v.canonical.is_some()).count();
    let covers = values
        .iter()
        .filter(|v| v.original_artist.is_some())
        .count();
    let live = values
        .iter()
        .filter(|v| matches!(v.variant, Some(Variant::Live)))
        .count();
    let studio_default = values
        .iter()
        .filter(|v| matches!(v.variant, None | Some(Variant::Studio)))
        .count();
    Ok(
        json!({"entry_count": values.len(), "explicit_reference_count": refs,
        "cover_context_count": covers, "live_intent_count": live, "studio_intent_count": studio_default,
        "order_and_repeats_preserved": true, "resolved_count": null, "resolution": "not_performed"}),
    )
}

pub fn playlist(path: &Path) -> Result<Value> {
    let file: Playlist = decode_json(&read_file(path, MAX_DRAFT_BYTES)?)?;
    match file {
        Playlist::Static {
            schema_version,
            name,
            entries: values,
            description,
        } => {
            version(schema_version)?;
            text(&name, "name", 1000)?;
            optional(&description, "description", 4000)?;
            Ok(
                json!({"format": "local_playlist_draft_v1", "kind": "static", "valid_structure": true,
                "summary": entries(&values)?, "server_mutated": false, "api_contract": false}),
            )
        }
        Playlist::Dynamic {
            schema_version,
            name,
            grammar_version,
            mql,
            ordering,
            limit,
            description,
        } => {
            version(schema_version)?;
            text(&name, "name", 1000)?;
            text(&grammar_version, "grammar_version", 100)?;
            if mql.trim().is_empty() || mql.len() > 64 * 1024 || mql.contains('\0') {
                return Err(CliError::input(
                    "MQL text must be nonempty, at most 64 KiB and contain no NUL",
                ));
            }
            optional(&ordering, "ordering", 1000)?;
            optional(&description, "description", 4000)?;
            if limit.is_some_and(|n| n == 0 || n > 50_000) {
                return Err(CliError::input("draft limit must be 1–50000"));
            }
            Ok(
                json!({"format": "local_playlist_draft_v1", "kind": "dynamic", "valid_structure": true,
                "grammar_validated": false, "query_executed": false, "server_mutated": false, "api_contract": false}),
            )
        }
    }
}

fn iso_date(value: &str) -> bool {
    let parts: Vec<_> = value.split('-').collect();
    if parts.len() != 3
        || [4, 2, 2]
            .iter()
            .zip(&parts)
            .any(|(n, p)| p.len() != *n || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    let Ok(y) = parts[0].parse::<u32>() else {
        return false;
    };
    let Ok(m) = parts[1].parse::<u32>() else {
        return false;
    };
    let Ok(d) = parts[2].parse::<u32>() else {
        return false;
    };
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if y % 400 == 0 || (y % 4 == 0 && y % 100 != 0) => 29,
        2 => 28,
        _ => 0,
    };
    y > 0 && d > 0 && d <= days
}
pub fn concert(path: &Path) -> Result<Value> {
    let file: Concert = decode_json(&read_file(path, MAX_DRAFT_BYTES)?)?;
    version(file.schema_version)?;
    text(&file.name, "name", 1000)?;
    optional(&file.venue, "venue", 1000)?;
    if file.event_date.as_ref().is_some_and(|v| !iso_date(v)) {
        return Err(CliError::input(
            "event_date must be a valid YYYY-MM-DD date",
        ));
    }
    if file.entries.is_empty() {
        return Err(CliError::input("concert must contain at least one entry"));
    }
    Ok(
        json!({"format": "local_concert_draft_v1", "valid_structure": true,
        "summary": entries(&file.entries)?, "cover_substitution": "never_automatic",
        "server_mutated": false, "api_contract": false}),
    )
}

/// The historical schema-2 wrapper is known from supplied reference examples.
/// This is inspection, not translation to a future native grammar.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LegacyMql {
    schema_version: u32,
    id: String,
    is_enabled: bool,
    name: String,
    comment: Option<String>,
    is_public: bool,
    for_user_id: Option<Value>,
    entity_type: String,
    mql_query: String,
    order_by: String,
    song_limit: u32,
}
pub fn mql(path: &Path) -> Result<Value> {
    let data = read_file(path, 256 * 1024)?;
    if path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|v| v.eq_ignore_ascii_case("json"))
    {
        let file: LegacyMql = decode_json(&data)?;
        if file.schema_version != 2 || file.entity_type != "songs" || file.song_limit == 0 {
            return Err(CliError::input("unsupported historical MQL wrapper"));
        }
        text(&file.id, "legacy definition id", 512)?;
        text(&file.name, "name", 1000)?;
        optional(&file.comment, "comment", 4000)?;
        text(&file.order_by, "ordering", 1000)?;
        if file.mql_query.trim().is_empty()
            || file.mql_query.contains('\0')
            || file.mql_query.len() > 64 * 1024
        {
            return Err(CliError::input("invalid MQL text size or content"));
        }
        // Do not echo user IDs, queries, names, or arbitrary source values.
        Ok(
            json!({"format": "legacy_mql_wrapper_v2", "valid_structure": true,
            "enabled": file.is_enabled, "public_flag_in_source": file.is_public,
            "target_user_present": file.for_user_id.is_some(), "source_limit": file.song_limit,
            "grammar_validated": false, "authorization_validated": false, "query_executed": false,
            "server_mutated": false}),
        )
    } else {
        let text = std::str::from_utf8(&data).map_err(|_| CliError::input("MQL must be UTF-8"))?;
        if text.trim().is_empty() || text.contains('\0') || text.len() > 64 * 1024 {
            return Err(CliError::input("invalid MQL text size or content"));
        }
        Ok(
            json!({"format": "raw_mql_text", "valid_structure": true, "bytes": data.len(),
            "grammar_validated": false, "query_executed": false, "server_mutated": false}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates_are_checked() {
        assert!(iso_date("2024-02-29"));
        assert!(!iso_date("2026-02-29"));
        assert!(!iso_date("2026-13-01"));
        assert!(!iso_date("0000-01-01"));
    }
    #[test]
    fn preserves_deliberate_repeats_and_cover_intent() {
        let source = br#"{"schema_version":1,"name":"Set","entries":[{"artist":"A","title":"T"},{"artist":"A","title":"T","original_artist":"B"}]}"#;
        let file: Concert = decode_json(source).unwrap();
        let summary = entries(&file.entries).unwrap();
        assert_eq!(summary["entry_count"], 2);
        assert_eq!(summary["cover_context_count"], 1);
        assert!(summary["resolved_count"].is_null());
    }
}

#[cfg(test)]
mod preservation_tests {
    use super::*;

    #[test]
    fn quoted_and_unicode_titles_are_preserved_exactly() {
        let source = br#"{"schema_version":1,"kind":"static","name":"x","entries":[{"artist":"\u00c9toile","title":"This is \"SPECIAL\" \u591c\u306e\u9053"}]}"#;
        let playlist: Playlist = decode_json(source).unwrap();
        match playlist {
            Playlist::Static { entries, .. } => {
                assert_eq!(entries[0].title, "This is \"SPECIAL\" 夜の道");
                assert_eq!(entries[0].artist, "Étoile");
            }
            Playlist::Dynamic { .. } => panic!("expected a static playlist"),
        }
    }
}
