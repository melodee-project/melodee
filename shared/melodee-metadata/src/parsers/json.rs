//! JSON evidence and scoped operator corrections.

use std::collections::HashSet;

use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value as JsonValue};

use crate::model::{
    Capability, Claim, Confidence, Detection, Diagnostic, FieldKey, FieldKind, InputRole, Location,
    MAX_CUE_TRACKS, MetadataParser, ParseContext, ParseOutput, ParserDescriptor, ParserInput,
    Severity, SourceClass, TrackRef, Value,
};
use crate::util::{clean_text, parse_year, safe_relative_path};

static CAPABILITIES: [Capability; 1] = [Capability::Metadata];
static EXTENSIONS: [&str; 1] = ["json"];
static APPLICATIONS: [&str; 2] = ["generic JSON sidecar", "Melodee operator file"];
static VERSIONS: [&str; 2] = ["legacy unversioned aliases", "schemaVersion 2"];
static FIELDS: [&str; 10] = [
    "release title",
    "release artist",
    "year",
    "original/reissue year",
    "genre",
    "track title",
    "track artist",
    "disc",
    "position",
    "file",
];
static DESCRIPTOR: ParserDescriptor = ParserDescriptor {
    id: "json",
    family: "json",
    description: "Legacy JSON metadata aliases and scoped operator corrections",
    extensions: &EXTENSIONS,
    applications: &APPLICATIONS,
    supported_versions: &VERSIONS,
    fields: &FIELDS,
    capabilities: &CAPABILITIES,
    priority: 70,
    fallback: false,
};

/// JSON sidecar and operator-correction parser.
#[derive(Debug, Clone, Copy, Default)]
pub struct JsonParser;

impl MetadataParser for JsonParser {
    fn descriptor(&self) -> &'static ParserDescriptor {
        &DESCRIPTOR
    }

    fn detect(&self, input: &ParserInput<'_>) -> Detection {
        let trimmed = input.text.trim_start_matches('\u{feff}').trim_start();
        if !(trimmed.starts_with('{') || trimmed.starts_with('[')) {
            return Detection::absent();
        }
        let Ok(value) = serde_json::from_str::<JsonValue>(trimmed) else {
            if let Some(after_bracket) = trimmed.strip_prefix('[') {
                let first_line = trimmed.lines().next().unwrap_or_default().trim();
                let next_char = after_bracket.trim_start().chars().next();
                let looks_like_json_array = matches!(
                    next_char,
                    Some('{' | '"' | '[' | ']' | '-' | '0'..='9' | 't' | 'f' | 'n')
                );
                if !looks_like_json_array
                    || (first_line.starts_with('[')
                        && first_line.ends_with(']')
                        && !first_line.contains(','))
                {
                    return Detection::absent();
                }
            }
            return Detection::strong(
                "JSON structure",
                None,
                true,
                30,
                "JSON-looking content is syntactically invalid",
            );
        };
        let Some(object) = value.as_object() else {
            return Detection::strong(
                "JSON structure",
                None,
                true,
                30,
                "JSON value has no metadata object",
            );
        };
        if object.contains_key("schemaVersion") {
            return Detection::strong(
                "JSON metadata document",
                object.get("schemaVersion").map(JsonValue::to_string),
                true,
                95,
                "explicit schemaVersion",
            );
        }
        if has_metadata_key(object) {
            Detection::strong(
                "JSON metadata sidecar",
                None,
                true,
                75,
                "metadata keys present",
            )
        } else {
            Detection::strong(
                "JSON structure",
                None,
                true,
                30,
                "valid JSON object without recognized metadata keys",
            )
        }
    }

    fn parse(&self, input: &ParserInput<'_>, _context: &ParseContext<'_>) -> ParseOutput {
        let mut out = ParseOutput::default();
        let value = match UniqueValue::from_str(input.text.trim_start_matches('\u{feff}')) {
            Ok(value) => value.0,
            Err(error) => {
                out.diagnostics
                    .push(Diagnostic::new("JSON_INVALID", Severity::Error, error));
                return out;
            }
        };
        let Some(object) = value.as_object() else {
            out.diagnostics.push(Diagnostic::new(
                "JSON_NOT_OBJECT",
                Severity::Error,
                "JSON sidecar root must be an object",
            ));
            return out;
        };
        if let Some(version) = object.get("schemaVersion") {
            if version.as_u64() != Some(2) {
                out.unsupported_version = true;
                out.diagnostics.push(Diagnostic::new(
                    "UNSUPPORTED_SCHEMA_VERSION",
                    Severity::Error,
                    "explicit metadata schemaVersion is not 2; legacy interpretation was not attempted",
                ));
                return out;
            }
            if input.role != InputRole::Operator {
                out.diagnostics.push(Diagnostic::new(
                    "DOCUMENT_NOT_EVIDENCE",
                    Severity::Error,
                    "a generated v2 document is output, not sidecar evidence; only the reserved operator file may supply corrections",
                ));
                return out;
            }
            parse_operator_v2(object, &mut out);
            return out;
        }
        if input.role == InputRole::Operator {
            parse_legacy(object, SourceClass::Operator, input.name, 1, &mut out);
        } else {
            parse_legacy(object, SourceClass::Json, input.name, 1, &mut out);
            if object.contains_key("overrides") {
                out.diagnostics.push(Diagnostic::new(
                    "OVERRIDE_SHAPE_UNSUPPORTED",
                    Severity::Warning,
                    "versioned overrides require schemaVersion 2",
                ));
            }
        }
        out
    }
}

/// Parse JSON while rejecting duplicate keys at every object level.
pub(crate) fn parse_unique_json(input: &str) -> Result<JsonValue, String> {
    UniqueValue::from_str(input).map(|value| value.0)
}

fn has_metadata_key(object: &Map<String, JsonValue>) -> bool {
    const KEYS: &[&str] = &[
        "title",
        "album",
        "release_title",
        "albumartist",
        "album_artist",
        "artist",
        "year",
        "release_year",
        "tracks",
        "disc",
        "track",
    ];
    object
        .keys()
        .any(|key| KEYS.iter().any(|known| key.eq_ignore_ascii_case(known)))
}

fn parse_legacy(
    object: &Map<String, JsonValue>,
    source: SourceClass,
    source_id: &str,
    line: u32,
    out: &mut ParseOutput,
) {
    let confidence = if source == SourceClass::Operator {
        Confidence::High
    } else {
        Confidence::Medium
    };
    let location = Location::Pointer {
        pointer: String::new(),
    };
    if let Some(value) = string_alias(
        object,
        &[
            "title",
            "album",
            "release_title",
            "releasetitle",
            "album_title",
            "albumtitle",
        ],
        "/title",
        out,
    ) {
        out.claims.push(
            Claim::text(
                FieldKey::Release(FieldKind::ReleaseTitle),
                value,
                source,
                source_id,
                location.clone(),
            )
            .with_confidence(confidence),
        );
    }
    if let Some(value) = string_alias(
        object,
        &[
            "artist",
            "album_artist",
            "albumartist",
            "main_artist",
            "mainartist",
            "album_artist_name",
        ],
        "/artist",
        out,
    ) {
        out.claims.push(
            Claim::text(
                FieldKey::Release(FieldKind::ReleaseArtist),
                value,
                source,
                source_id,
                location.clone(),
            )
            .with_confidence(confidence),
        );
    }
    if let Some(value) = year_alias(
        object,
        &["year", "release_year", "releaseyear", "date"],
        "/year",
        out,
    ) {
        out.claims.push(
            Claim::year(
                FieldKey::Release(FieldKind::ReleaseYear),
                value,
                source,
                source_id,
                location.clone(),
            )
            .with_confidence(confidence),
        );
    }
    if let Some(value) = year_alias(
        object,
        &["original_year", "originalyear", "originalYear"],
        "/originalYear",
        out,
    ) {
        out.claims.push(
            Claim::year(
                FieldKey::Release(FieldKind::OriginalYear),
                value,
                source,
                source_id,
                location.clone(),
            )
            .with_confidence(confidence),
        );
    }
    if let Some(value) = year_alias(
        object,
        &["reissue_year", "reissueyear", "reissueYear"],
        "/reissueYear",
        out,
    ) {
        out.claims.push(
            Claim::year(
                FieldKey::Release(FieldKind::ReissueYear),
                value,
                source,
                source_id,
                location.clone(),
            )
            .with_confidence(confidence),
        );
    }
    if let Some(value) = string_alias(object, &["genre"], "/genre", out) {
        out.claims.push(
            Claim::text(
                FieldKey::Release(FieldKind::Genre),
                value,
                source,
                source_id,
                location.clone(),
            )
            .with_confidence(confidence),
        );
    }
    if object.contains_key("overrides") && source != SourceClass::Operator {
        out.diagnostics.push(Diagnostic::new(
            "OVERRIDE_NOT_ALLOWED",
            Severity::Warning,
            "an ordinary sidecar cannot carry correction authority; overrides were ignored",
        ));
    }
    let tracks = object.get("tracks");
    let Some(entries) = tracks.and_then(JsonValue::as_array) else {
        if tracks.is_some() {
            out.diagnostics.push(Diagnostic::new(
                "JSON_TRACKS_INVALID",
                Severity::Warning,
                "tracks is not an array and was ignored",
            ));
        }
        return;
    };
    if entries.len() > MAX_CUE_TRACKS {
        out.diagnostics.push(Diagnostic::new(
            "LIMIT_EXCEEDED",
            Severity::Error,
            format!("tracks exceeds the {MAX_CUE_TRACKS}-entry limit"),
        ));
    }
    for (index, entry) in entries.iter().take(MAX_CUE_TRACKS).enumerate() {
        let Some(track) = entry.as_object() else {
            out.diagnostics.push(Diagnostic::new(
                "JSON_TRACK_INVALID",
                Severity::Warning,
                format!("track entry {index} is not an object"),
            ));
            continue;
        };
        let pointer = format!("/tracks/{index}");
        let file_raw = string_alias(
            track,
            &["file", "filename", "file_name", "path"],
            &format!("{pointer}/file"),
            out,
        );
        let file = match file_raw {
            Some(value) => match safe_relative_path(&value) {
                Ok(safe) => Some(safe),
                Err(reason) => {
                    out.diagnostics.push(Diagnostic::new(
                        "UNSAFE_REFERENCE",
                        Severity::Warning,
                        format!("track file was ignored: {reason}"),
                    ));
                    None
                }
            },
            None => None,
        };
        let number = number_alias(
            track,
            &["number", "track_number", "tracknumber", "position", "track"],
            5_000,
            &format!("{pointer}/number"),
            out,
        )
        .and_then(|value| u16::try_from(value).ok());
        let disc = number_alias(
            track,
            &["disc", "disc_number", "discnumber"],
            1_000,
            &format!("{pointer}/disc"),
            out,
        )
        .and_then(|value| u16::try_from(value).ok());
        if file.is_none() && number.is_none() {
            out.diagnostics.push(Diagnostic::new(
                "TRACK_UNBOUND",
                Severity::Warning,
                format!("track entry {index} has neither a safe file nor a position"),
            ));
            continue;
        }
        let reference = TrackRef {
            disc,
            number,
            file: file.clone(),
            segment: None,
        };
        if let Some(value) =
            string_alias(track, &["title", "name"], &format!("{pointer}/title"), out)
        {
            out.claims.push(
                Claim::text(
                    FieldKey::Track {
                        track: reference.clone(),
                        field: FieldKind::TrackTitle,
                    },
                    value,
                    source,
                    source_id,
                    location.clone(),
                )
                .with_confidence(confidence),
            );
        }
        if let Some(value) = string_alias(
            track,
            &["artist", "performer", "album_artist", "albumartist"],
            &format!("{pointer}/artist"),
            out,
        ) {
            out.claims.push(
                Claim::text(
                    FieldKey::Track {
                        track: reference.clone(),
                        field: FieldKind::TrackArtist,
                    },
                    value,
                    source,
                    source_id,
                    location.clone(),
                )
                .with_confidence(confidence),
            );
        }
        if let Some(file) = file {
            out.claims.push(
                Claim::text(
                    FieldKey::Track {
                        track: reference.clone(),
                        field: FieldKind::TrackFile,
                    },
                    file,
                    source,
                    source_id,
                    location.clone(),
                )
                .with_confidence(confidence),
            );
        }
        if let Some(number) = number {
            out.claims.push(
                Claim::numeric(
                    FieldKey::Track {
                        track: reference.clone(),
                        field: FieldKind::TrackNumber,
                    },
                    u32::from(number),
                    source,
                    source_id,
                    location.clone(),
                )
                .with_confidence(confidence),
            );
        }
        if let Some(disc) = disc {
            out.claims.push(
                Claim::numeric(
                    FieldKey::Track {
                        track: reference,
                        field: FieldKind::TrackDisc,
                    },
                    u32::from(disc),
                    source,
                    source_id,
                    location.clone(),
                )
                .with_confidence(confidence),
            );
        }
    }
    let _ = line;
}

fn parse_operator_v2(object: &Map<String, JsonValue>, out: &mut ParseOutput) {
    if let Some(generated) = object.get("generatedBy") {
        let _ = generated;
        out.diagnostics.push(Diagnostic::new(
            "GENERATED_PROVENANCE_UNTRUSTED",
            Severity::Info,
            "generatedBy is descriptive and does not establish authority; the reserved filename does",
        ));
    }
    let Some(overrides) = object.get("overrides").and_then(JsonValue::as_object) else {
        out.diagnostics.push(Diagnostic::new(
            "OVERRIDE_SHAPE_INVALID",
            Severity::Error,
            "v2 operator file must contain an overrides object",
        ));
        return;
    };
    if overrides.len() > 4_000 {
        out.diagnostics.push(Diagnostic::new(
            "LIMIT_EXCEEDED",
            Severity::Error,
            "overrides exceeds the accepted entry count",
        ));
    }
    for (path, value) in overrides.iter().take(4_000) {
        match parse_override_target(path, value) {
            Ok((key, value)) => {
                out.claims.push(Claim {
                    key,
                    value,
                    original: None,
                    source: SourceClass::Operator,
                    source_id: "operator".to_owned(),
                    location: Location::Pointer {
                        pointer: format!("/overrides/{path}"),
                    },
                    confidence: Confidence::High,
                    field_rank: 100,
                });
            }
            Err(reason) => out.diagnostics.push(Diagnostic::new(
                "INVALID_OVERRIDE_TARGET",
                Severity::Error,
                format!("override {path:?} was not applied: {reason}"),
            )),
        }
    }
    // An operator file may also carry resolved fields. They are processed as
    // operator evidence, never consulted for authority.
    let mut resolved = object.clone();
    resolved.remove("overrides");
    parse_legacy(&resolved, SourceClass::Operator, "operator", 1, out);
}

fn parse_override_target(path: &str, value: &JsonValue) -> Result<(FieldKey, Value), &'static str> {
    if let Some(field) = path.strip_prefix("release.") {
        let kind = release_field(field).ok_or("unknown release field")?;
        return Ok((FieldKey::Release(kind), scalar_value(kind, value)?));
    }
    let Some(rest) = path.strip_prefix("track[") else {
        return Err("expected release.<field> or track[...].<field>");
    };
    let Some((selector, field)) = rest.split_once("].") else {
        return Err("track selector is not closed");
    };
    let kind = match field {
        "title" => FieldKind::TrackTitle,
        "artist" => FieldKind::TrackArtist,
        _ => return Err("unknown track field"),
    };
    let mut reference = TrackRef {
        disc: None,
        number: None,
        file: None,
        segment: None,
    };
    for part in selector.split(',') {
        let Some((name, raw)) = part.split_once('=') else {
            return Err("track selector must use name=value pairs");
        };
        match name {
            "disc" => reference.disc = Some(raw.parse().map_err(|_| "invalid disc")?),
            "number" => reference.number = Some(raw.parse().map_err(|_| "invalid track number")?),
            "file" => {
                reference.file = Some(safe_relative_path(raw)?);
            }
            "segment" => reference.segment = Some(raw.parse().map_err(|_| "invalid segment")?),
            _ => return Err("unknown track selector"),
        }
    }
    if reference.number.is_none() && reference.file.is_none() {
        return Err("track selector requires a position or file");
    }
    Ok((
        FieldKey::Track {
            track: reference,
            field: kind,
        },
        scalar_value(kind, value)?,
    ))
}

fn release_field(field: &str) -> Option<FieldKind> {
    Some(match field {
        "title" => FieldKind::ReleaseTitle,
        "artist" => FieldKind::ReleaseArtist,
        "year" => FieldKind::ReleaseYear,
        "originalYear" => FieldKind::OriginalYear,
        "reissueYear" => FieldKind::ReissueYear,
        "genre" => FieldKind::Genre,
        "releaseType" => FieldKind::ReleaseType,
        _ => return None,
    })
}

fn scalar_value(kind: FieldKind, value: &JsonValue) -> Result<Value, &'static str> {
    match kind {
        FieldKind::ReleaseYear | FieldKind::OriginalYear | FieldKind::ReissueYear => {
            let raw = value
                .as_u64()
                .and_then(|year| u16::try_from(year).ok())
                .or_else(|| value.as_str().and_then(parse_year))
                .ok_or("year must be 1877..=2200")?;
            Ok(Value::Year(raw))
        }
        FieldKind::TrackNumber => {
            let number = value
                .as_u64()
                .and_then(|value| u32::try_from(value).ok())
                .filter(|value| (1..=5_000).contains(value))
                .ok_or("track number must be 1..=5000")?;
            Ok(Value::Number(number))
        }
        FieldKind::TrackDisc => {
            let number = value
                .as_u64()
                .and_then(|value| u32::try_from(value).ok())
                .filter(|value| (1..=1_000).contains(value))
                .ok_or("disc must be 1..=1000")?;
            Ok(Value::Number(number))
        }
        FieldKind::TrackSegment => {
            let number = value
                .as_u64()
                .and_then(|value| u32::try_from(value).ok())
                .filter(|value| (1..=1_000).contains(value))
                .ok_or("segment must be 1..=1000")?;
            Ok(Value::Number(number))
        }
        FieldKind::TrackFile => {
            let raw = value.as_str().ok_or("file must be a string")?;
            Ok(Value::Text(safe_relative_path(raw)?))
        }
        _ => {
            let raw = value.as_str().ok_or("value must be a string")?;
            let clean = clean_text(raw).ok_or("value is empty or unsafe")?;
            Ok(Value::Text(clean))
        }
    }
}

fn string_alias(
    object: &Map<String, JsonValue>,
    keys: &[&str],
    pointer: &str,
    out: &mut ParseOutput,
) -> Option<String> {
    let (_, value) = lookup(object, keys)?;
    match value {
        JsonValue::String(text) => clean_text(text),
        JsonValue::Number(number) => clean_text(&number.to_string()),
        _ => {
            out.diagnostics.push(
                Diagnostic::new(
                    "INVALID_FIELD_TYPE",
                    Severity::Warning,
                    "metadata value has an invalid type and was ignored",
                )
                .at(Location::Pointer {
                    pointer: pointer.to_owned(),
                }),
            );
            None
        }
    }
}

fn year_alias(
    object: &Map<String, JsonValue>,
    keys: &[&str],
    pointer: &str,
    out: &mut ParseOutput,
) -> Option<u16> {
    let (_, value) = lookup(object, keys)?;
    let parsed = match value {
        JsonValue::Number(number) => number.as_u64().and_then(|v| u16::try_from(v).ok()),
        JsonValue::String(text) => parse_year(text),
        _ => None,
    };
    if parsed.is_none() {
        out.diagnostics.push(
            Diagnostic::new(
                "INVALID_YEAR",
                Severity::Warning,
                "year is invalid or outside 1877..=2200 and was ignored",
            )
            .at(Location::Pointer {
                pointer: pointer.to_owned(),
            }),
        );
    }
    parsed
}

fn number_alias(
    object: &Map<String, JsonValue>,
    keys: &[&str],
    max: u32,
    pointer: &str,
    out: &mut ParseOutput,
) -> Option<u32> {
    let (_, value) = lookup(object, keys)?;
    let parsed = match value {
        JsonValue::Number(number) => number.as_u64().and_then(|v| u32::try_from(v).ok()),
        JsonValue::String(text) => text
            .trim()
            .split('/')
            .next()
            .and_then(|head| head.parse::<u32>().ok()),
        _ => None,
    }
    .filter(|value| *value > 0 && *value <= max);
    if parsed.is_none() {
        out.diagnostics.push(
            Diagnostic::new(
                "INVALID_POSITION",
                Severity::Warning,
                "position is invalid or out of range and was ignored",
            )
            .at(Location::Pointer {
                pointer: pointer.to_owned(),
            }),
        );
    }
    parsed
}

fn lookup<'a>(
    object: &'a Map<String, JsonValue>,
    keys: &[&str],
) -> Option<(&'a str, &'a JsonValue)> {
    keys.iter().find_map(|key| {
        object
            .iter()
            .find(|(candidate, _)| candidate.eq_ignore_ascii_case(key))
            .map(|(candidate, value)| (candidate.as_str(), value))
    })
}

/// Deserialize a JSON value while rejecting duplicate object keys at every
/// nesting level. `serde_json::Value` alone would silently keep the last one.
struct UniqueValue(JsonValue);

impl UniqueValue {
    fn from_str(input: &str) -> Result<Self, String> {
        serde_json::from_str::<Self>(input).map_err(|error| error.to_string())
    }
}

impl<'de> Deserialize<'de> for UniqueValue {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ValueVisitor;
        impl<'de> Visitor<'de> for ValueVisitor {
            type Value = UniqueValue;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("any JSON value with unique object keys")
            }

            fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E> {
                Ok(UniqueValue(JsonValue::Bool(value)))
            }

            fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E> {
                Ok(UniqueValue(JsonValue::Number(Number::from(value))))
            }

            fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E> {
                Ok(UniqueValue(JsonValue::Number(Number::from(value))))
            }

            fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
                Number::from_f64(value)
                    .map(|number| UniqueValue(JsonValue::Number(number)))
                    .ok_or_else(|| E::custom("non-finite number"))
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                Ok(UniqueValue(JsonValue::String(value.to_owned())))
            }

            fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
                Ok(UniqueValue(JsonValue::String(value)))
            }

            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(UniqueValue(JsonValue::Null))
            }

            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(UniqueValue(JsonValue::Null))
            }

            fn visit_seq<A>(self, mut sequence: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut values = Vec::new();
                while let Some(value) = sequence.next_element::<UniqueValue>()? {
                    values.push(value.0);
                }
                Ok(UniqueValue(JsonValue::Array(values)))
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut seen = HashSet::new();
                let mut values = Map::new();
                while let Some(key) = map.next_key::<String>()? {
                    if !seen.insert(key.clone()) {
                        return Err(de::Error::custom(format!("duplicate object key {key:?}")));
                    }
                    let value = map.next_value::<UniqueValue>()?;
                    values.insert(key, value.0);
                }
                Ok(UniqueValue(JsonValue::Object(values)))
            }
        }
        deserializer.deserialize_any(ValueVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_duplicate_keys_instead_of_using_the_last() {
        assert!(UniqueValue::from_str(r#"{"year":1981,"year":2024}"#).is_err());
        assert!(UniqueValue::from_str(r#"{"tracks":[{"title":"A","title":"B"}]}"#).is_err());
    }

    #[test]
    fn unrelated_json_is_recognized_as_json_without_metadata_claims() {
        let input = ParserInput {
            name: "unrelated.json",
            extension: "json",
            text: r#"{"theme":"dark","build":2024}"#,
            role: InputRole::Ordinary,
        };
        assert!(JsonParser.detect(&input).recognized);
        let output = JsonParser.parse(&input, &ParseContext::default());
        assert_eq!(output.claims.len(), 0);
        assert_eq!(output.diagnostics.len(), 0);
    }

    #[test]
    fn ordinary_document_is_not_evidence() {
        let input = ParserInput {
            name: "generated.json",
            extension: "json",
            text: r#"{"schemaVersion":2,"generatedBy":"melodee","release":{"title":"A"}}"#,
            role: InputRole::Ordinary,
        };
        let result = JsonParser.parse(&input, &ParseContext::default());
        assert_eq!(result.claims.len(), 0);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|item| item.code == "DOCUMENT_NOT_EVIDENCE")
        );
    }
}
