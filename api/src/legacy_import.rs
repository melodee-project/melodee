//! Legacy C# export preview (S2-01 / A65).
//!
//! This validates a bounded JSON export against the reviewed field inventory and
//! reports what would map, what is deferred and what is unknown. It deliberately
//! does **not** write Catalog state: actual reconstruction requires the protected
//! historical export and a separately rehearsed migration.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Preview schema version.
pub const PREVIEW_SCHEMA_VERSION: u16 = 1;
/// Maximum rows accepted by one preview.
pub const MAX_ROWS: usize = 50_000;

/// A synthetic/legacy export envelope.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LegacyExport {
    /// Schema version.
    pub schema_version: u16,
    /// Track rows.
    #[serde(default)]
    pub tracks: Vec<LegacyTrackRow>,
}

/// One legacy Track row. `PascalCase` names match the historical export; unknown
/// properties are captured rather than silently ignored.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct LegacyTrackRow {
    /// Legacy id.
    #[serde(rename = "Id", default)]
    pub id: Option<String>,
    /// Legacy API key.
    #[serde(rename = "ApiKey", default)]
    pub api_key: Option<String>,
    /// Legacy album id.
    #[serde(rename = "AlbumId", default)]
    pub album_id: Option<String>,
    /// Track title.
    #[serde(rename = "Title", default)]
    pub title: Option<String>,
    /// Sort title.
    #[serde(rename = "TitleSort", default)]
    pub title_sort: Option<String>,
    /// Genres.
    #[serde(rename = "Genres", default)]
    pub genres: Vec<String>,
    /// Legacy song number.
    #[serde(rename = "SongNumber", default)]
    pub song_number: Option<i64>,
    /// Legacy sort order.
    #[serde(rename = "SortOrder", default)]
    pub sort_order: Option<i64>,
    /// Source file name.
    #[serde(rename = "FileName", default)]
    pub file_name: Option<String>,
    /// File size.
    #[serde(rename = "FileSize", default)]
    pub file_size: Option<i64>,
    /// File hash.
    #[serde(rename = "FileHash", default)]
    pub file_hash: Option<String>,
    /// Duration milliseconds.
    #[serde(rename = "Duration", default)]
    pub duration: Option<i64>,
    /// Sampling rate.
    #[serde(rename = "SamplingRate", default)]
    pub sampling_rate: Option<i64>,
    /// Bit rate.
    #[serde(rename = "BitRate", default)]
    pub bit_rate: Option<i64>,
    /// Channel count.
    #[serde(rename = "ChannelCount", default)]
    pub channel_count: Option<i64>,
    /// Locked flag.
    #[serde(rename = "IsLocked", default)]
    pub is_locked: Option<bool>,
    /// Provider id.
    #[serde(rename = "MusicBrainzId", default)]
    pub musicbrainz_id: Option<String>,
    /// Provider id.
    #[serde(rename = "SpotifyId", default)]
    pub spotify_id: Option<String>,
    /// Listener state.
    #[serde(rename = "LastPlayedAt", default)]
    pub last_played_at: Option<String>,
    /// Listener state.
    #[serde(rename = "PlayedCount", default)]
    pub played_count: Option<i64>,
    /// Listener state.
    #[serde(rename = "CalculatedRating", default)]
    pub calculated_rating: Option<String>,
    /// Unrecognized properties.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

/// One accepted preview row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewTrack {
    /// Legacy id.
    pub legacy_id: String,
    /// Title.
    pub title: String,
    /// Membership hint.
    pub album_id: Option<String>,
    /// Source provenance name.
    pub file_name: Option<String>,
    /// Duration.
    pub duration_ms: Option<i64>,
    /// External identifiers keyed by provider namespace.
    pub external_ids: BTreeMap<String, String>,
    /// Fields accepted but deferred from publication.
    pub deferred_fields: Vec<String>,
    /// Unknown fields on this row.
    pub unknown_fields: Vec<String>,
}

/// One rejected row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RejectedTrack {
    /// Row index.
    pub index: usize,
    /// Stable reasons.
    pub reasons: Vec<String>,
}

/// Preview outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyPreview {
    /// Schema version.
    pub schema_version: u16,
    /// Rows seen.
    pub rows: u64,
    /// Accepted rows.
    pub accepted: Vec<PreviewTrack>,
    /// Rejected rows.
    pub rejected: Vec<RejectedTrack>,
    /// Whether any row carried unknown fields.
    pub has_unknown_fields: bool,
    /// Explicitly no Catalog writes occurred.
    pub writes: bool,
}

/// Preview failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewError {
    /// Unsupported schema/version or over-limit row count.
    Invalid(String),
}

impl core::fmt::Display for PreviewError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Invalid(detail) => write!(formatter, "legacy preview: {detail}"),
        }
    }
}

impl core::error::Error for PreviewError {}

fn external_ids(row: &LegacyTrackRow) -> BTreeMap<String, String> {
    let mut ids = BTreeMap::new();
    if let Some(value) = row
        .musicbrainz_id
        .as_ref()
        .filter(|value| !value.trim().is_empty())
    {
        ids.insert("musicbrainz".to_owned(), value.clone());
    }
    if let Some(value) = row
        .spotify_id
        .as_ref()
        .filter(|value| !value.trim().is_empty())
    {
        ids.insert("spotify".to_owned(), value.clone());
    }
    ids
}

fn deferred(row: &LegacyTrackRow) -> Vec<String> {
    let mut fields = Vec::new();
    if row.bit_rate.is_some() {
        fields.push("BitRate".to_owned());
    }
    if row.last_played_at.is_some() {
        fields.push("LastPlayedAt".to_owned());
    }
    if row.played_count.is_some() {
        fields.push("PlayedCount".to_owned());
    }
    if row.calculated_rating.is_some() {
        fields.push("CalculatedRating".to_owned());
    }
    fields
}

/// Validate and preview a legacy export without writing Catalog state.
///
/// # Errors
/// Returns [`PreviewError::Invalid`] for an unsupported schema or too many rows.
pub fn preview(export: &LegacyExport) -> Result<LegacyPreview, PreviewError> {
    if export.schema_version != PREVIEW_SCHEMA_VERSION {
        return Err(PreviewError::Invalid(format!(
            "unsupported schema version {}",
            export.schema_version
        )));
    }
    if export.tracks.len() > MAX_ROWS {
        return Err(PreviewError::Invalid(format!(
            "row count exceeds {MAX_ROWS}"
        )));
    }
    let mut accepted = Vec::new();
    let mut rejected = Vec::new();
    let mut has_unknown = false;
    for (index, row) in export.tracks.iter().enumerate() {
        let mut reasons = Vec::new();
        let id = row
            .id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let title = row
            .title
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if id.is_none() {
            reasons.push("missing_id".to_owned());
        }
        match title {
            None => reasons.push("missing_title".to_owned()),
            Some(value) if value.chars().count() > 1_000 => {
                reasons.push("title_too_long".to_owned());
            }
            Some(_) => {}
        }
        if row.duration.is_none_or(|value| value <= 0) {
            reasons.push("invalid_duration".to_owned());
        }
        if row.file_size.is_some_and(|value| value <= 0) {
            reasons.push("invalid_file_size".to_owned());
        }
        if !reasons.is_empty() {
            rejected.push(RejectedTrack { index, reasons });
            continue;
        }
        let unknown_fields: Vec<String> = row.extra.keys().cloned().collect();
        has_unknown |= !unknown_fields.is_empty();
        accepted.push(PreviewTrack {
            legacy_id: id.unwrap_or_default().to_owned(),
            title: title.unwrap_or_default().to_owned(),
            album_id: row.album_id.clone(),
            file_name: row.file_name.clone(),
            duration_ms: row.duration,
            external_ids: external_ids(row),
            deferred_fields: deferred(row),
            unknown_fields,
        });
    }
    Ok(LegacyPreview {
        schema_version: PREVIEW_SCHEMA_VERSION,
        rows: u64::try_from(export.tracks.len()).unwrap_or(u64::MAX),
        accepted,
        rejected,
        has_unknown_fields: has_unknown,
        writes: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str) -> LegacyTrackRow {
        LegacyTrackRow {
            id: Some(id.to_owned()),
            title: Some("Legacy Title".to_owned()),
            duration: Some(180_000),
            ..LegacyTrackRow::default()
        }
    }

    #[test]
    fn valid_rows_preview_without_writes_and_deferred_fields_are_explicit() {
        let mut track = row("1");
        track.musicbrainz_id = Some("mbid".to_owned());
        track.last_played_at = Some("2020-01-01T00:00:00Z".to_owned());
        track
            .extra
            .insert("UnknownColumn".to_owned(), serde_json::json!(1));
        let preview = preview(&LegacyExport {
            schema_version: PREVIEW_SCHEMA_VERSION,
            tracks: vec![track],
        })
        .expect("preview");
        assert_eq!(preview.rows, 1);
        assert_eq!(preview.accepted.len(), 1);
        assert!(!preview.writes);
        assert_eq!(
            preview.accepted[0]
                .external_ids
                .get("musicbrainz")
                .map(String::as_str),
            Some("mbid")
        );
        assert_eq!(preview.accepted[0].deferred_fields, vec!["LastPlayedAt"]);
        assert_eq!(preview.accepted[0].unknown_fields, vec!["UnknownColumn"]);
        assert!(preview.has_unknown_fields);
    }

    #[test]
    fn missing_required_fields_are_rejected_not_fabricated() {
        let bad = LegacyTrackRow {
            id: None,
            title: None,
            duration: Some(0),
            ..LegacyTrackRow::default()
        };
        let preview = preview(&LegacyExport {
            schema_version: PREVIEW_SCHEMA_VERSION,
            tracks: vec![bad],
        })
        .expect("preview");
        assert_eq!(preview.accepted.len(), 0);
        assert_eq!(preview.rejected.len(), 1);
        assert_eq!(preview.rejected[0].reasons.len(), 3);
    }

    #[test]
    fn unsupported_schema_is_rejected() {
        assert!(
            preview(&LegacyExport {
                schema_version: 99,
                tracks: vec![row("1")],
            })
            .is_err()
        );
    }
}
