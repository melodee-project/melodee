//! User-state portability: export, local inspection, two-phase preview/apply,
//! plan review and unresolved-reference resolution.
//!
//! Preview never mutates listener state. Apply requires an explicit `--yes` and
//! the current plan revision; batches continue until the server reports
//! `status: "applied"`. The portable schema is `melodee-user-state/1`; the CLI
//! validates the published shape locally and verifies the export digest against
//! the same canonical serialization the API uses.

use crate::{
    client::ApiClient,
    command::{self, Outcome},
    error::{CliError, Result},
    output::Output,
};
use clap::Subcommand;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const SCHEMA: &str = "melodee-user-state/1";
const MAX_ITEMS: usize = 20_000;
const MAX_PLAYLISTS: usize = 500;
const MAX_PLAYLIST_ENTRIES: usize = 9_999;
const MAX_PLAYED_MS: u64 = 24 * 60 * 60 * 1_000;

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Export the caller's portable state. Output preserves the server digest.
    Export {
        /// Write the exact server JSON to a private file.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Validate a local portable document, its bounds and its digest.
    Inspect { file: PathBuf },
    /// Create a non-mutating import plan from a portable document.
    Preview {
        file: PathBuf,
        /// Explicit legacy-to-canonical mapping; repeat as LEGACY_REF=TRACK_ID.
        #[arg(long = "mapping", value_parser = parse_mapping)]
        mappings: Vec<(String, String)>,
        /// Import into another account; requires the admin_accounts capability.
        #[arg(long)]
        target_account: Option<String>,
        /// Replay-safe key; reuse for an identical retry.
        #[arg(long)]
        idempotency_key: Option<String>,
        /// Write the preview report to a private JSON file.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// List recent import plans.
    Plans {
        #[arg(long)]
        limit: Option<u32>,
    },
    /// Inspect one import plan and its decision items.
    Plan {
        id: String,
        #[arg(long)]
        limit: Option<u32>,
        /// Integer item cursor returned as `nextCursor`.
        #[arg(long)]
        cursor: Option<i64>,
    },
    /// Apply one bounded batch at the current plan revision.
    Apply {
        id: String,
        #[arg(long)]
        revision: i64,
        /// Batch size, 1–1000 (server default 200).
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        yes: bool,
    },
    /// Queue the durable import job for a plan.
    ApplyJob {
        id: String,
        #[arg(long)]
        yes: bool,
    },
    /// List unresolved legacy references awaiting a canonical mapping.
    Unresolved {
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        include_resolved: bool,
    },
    /// Resolve one unresolved reference to a canonical Track.
    Resolve {
        id: String,
        #[arg(long)]
        track: String,
    },
}

pub fn run(command: &Command, client: &ApiClient, output: Output) -> Result<Outcome> {
    match command {
        Command::Export { out } => export(client, out.as_deref()),
        Command::Inspect { file } => inspect(file),
        Command::Preview {
            file,
            mappings,
            target_account,
            idempotency_key,
            out,
        } => preview(
            client,
            file,
            mappings,
            target_account.as_deref(),
            idempotency_key.as_deref(),
            out.as_deref(),
            output,
        ),
        Command::Plans { limit } => {
            let mut query = Vec::new();
            if let Some(limit) = limit {
                validate_limit(*limit, 100)?;
                query.push(("limit".to_owned(), limit.to_string()));
            }
            Ok(Outcome::Report(command::call(
                client,
                "GET",
                "api/v1/user-state/imports",
                &query,
                None,
            )?))
        }
        Command::Plan { id, limit, cursor } => {
            let mut query = Vec::new();
            if let Some(limit) = limit {
                validate_limit(*limit, 100)?;
                query.push(("limit".to_owned(), limit.to_string()));
            }
            if let Some(cursor) = cursor {
                if *cursor < 0 {
                    return Err(CliError::input("cursor must be non-negative"));
                }
                query.push(("cursor".to_owned(), cursor.to_string()));
            }
            Ok(Outcome::Report(command::call(
                client,
                "GET",
                &format!("api/v1/user-state/imports/{}", command::public_id(id)?),
                &query,
                None,
            )?))
        }
        Command::Apply {
            id,
            revision,
            limit,
            yes,
        } => {
            validate_revision(*revision)?;
            let limit = limit.unwrap_or(200);
            if !(1..=1_000).contains(&limit) {
                return Err(CliError::input("apply limit must be between 1 and 1000"));
            }
            command::confirm("apply user-state import batch", id, *yes)?;
            let value = command::call(
                client,
                "POST",
                &format!(
                    "api/v1/user-state/imports/{}/apply",
                    command::public_id(id)?
                ),
                &[],
                Some(&json!({"planRevision": revision, "limit": limit})),
            )?;
            Ok(Outcome::Report(value))
        }
        Command::ApplyJob { id, yes } => {
            command::confirm("queue durable user-state import job", id, *yes)?;
            Ok(Outcome::Report(command::call(
                client,
                "POST",
                &format!(
                    "api/v1/user-state/imports/{}/apply-job",
                    command::public_id(id)?
                ),
                &[],
                Some(&json!({})),
            )?))
        }
        Command::Unresolved {
            limit,
            include_resolved,
        } => {
            let mut query = Vec::new();
            if let Some(limit) = limit {
                validate_limit(*limit, 100)?;
                query.push(("limit".to_owned(), limit.to_string()));
            }
            if *include_resolved {
                query.push(("includeResolved".to_owned(), "true".to_owned()));
            }
            Ok(Outcome::Report(command::call(
                client,
                "GET",
                "api/v1/user-state/unresolved",
                &query,
                None,
            )?))
        }
        Command::Resolve { id, track } => {
            let value = command::call(
                client,
                "POST",
                &format!(
                    "api/v1/user-state/unresolved/{}/resolve",
                    command::public_id(id)?
                ),
                &[],
                Some(&json!({"trackId": command::public_id(track)?})),
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"resolved": true, "unresolved_id": id, "track_id": track})
            } else {
                value
            }))
        }
    }
}

fn export(client: &ApiClient, out: Option<&Path>) -> Result<Outcome> {
    let response = client
        .admin_stream("api/v1/user-state/export", &[], "application/json")
        .map_err(command::forbidden_context)?;
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    if !content_type.starts_with("application/json") {
        return Err(CliError::contract(
            "user-state export is not application/json",
        ));
    }
    match out {
        Some(path) => {
            command::write_stream(response, Some(path))?;
            Ok(Outcome::Written)
        }
        None => {
            command::write_stream(response, None)?;
            Ok(Outcome::Done)
        }
    }
}

/// Local-only document inspection; no server or credential is loaded.
pub fn inspect_local(file: &Path) -> Result<Outcome> {
    inspect(file)
}

fn inspect(file: &Path) -> Result<Outcome> {
    let bytes = read_document_bytes(file)?;
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|_| CliError::input("portable document is not valid JSON"))?;
    let (document_value, declared_digest) = match value.get("document") {
        Some(document) => (
            document.clone(),
            value
                .get("digest")
                .and_then(Value::as_str)
                .map(str::to_owned),
        ),
        None => (value, None),
    };
    if let Some(digest) = &declared_digest
        && (digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()))
    {
        return Err(CliError::input(
            "export digest is not a 64-character hex digest",
        ));
    }
    let document: UserStateDocument = serde_json::from_value(document_value)
        .map_err(|error| CliError::input(format!("portable document is invalid: {error}")))?;
    validate_document(&document).map_err(CliError::input)?;
    let canonical = serde_json::to_vec(&document)
        .map_err(|_| CliError::contract("cannot canonicalize the portable document"))?;
    let computed = sha256_hex(&canonical);
    let digest_matches = declared_digest
        .as_ref()
        .map(|digest| digest.eq_ignore_ascii_case(&computed));
    let report = json!({
        "schema": document.schema,
        "source_namespace": document.source.namespace,
        "source_instance": document.source.instance,
        "exported_at_millis": document.source.exported_at_millis,
        "favorites": document.favorites.len(),
        "ratings": document.ratings.len(),
        "dislikes": document.dislikes.len(),
        "artist_favorites": document.artist_favorites.as_ref().map_or(0, Vec::len),
        "artist_ratings": document.artist_ratings.as_ref().map_or(0, Vec::len),
        "release_favorites": document.release_favorites.as_ref().map_or(0, Vec::len),
        "release_ratings": document.release_ratings.as_ref().map_or(0, Vec::len),
        "artist_dislikes": document.artist_dislikes.as_ref().map_or(0, Vec::len),
        "release_dislikes": document.release_dislikes.as_ref().map_or(0, Vec::len),
        "track_pins": document.track_pins.as_ref().map_or(0, Vec::len),
        "artist_pins": document.artist_pins.as_ref().map_or(0, Vec::len),
        "release_pins": document.release_pins.as_ref().map_or(0, Vec::len),
        "history_events": document.history.events.len(),
        "history_summaries": document.history.summaries.len(),
        "playlists": document.playlists.len(),
        "has_preferences": document.preferences.is_some(),
        "declared_digest": declared_digest,
        "computed_digest": computed,
        "digest_verified": digest_matches,
        "valid": digest_matches != Some(false),
    });
    if digest_matches == Some(false) {
        Ok(Outcome::ReportExit(report, 4))
    } else {
        Ok(Outcome::Report(report))
    }
}

fn preview(
    client: &ApiClient,
    file: &Path,
    mappings: &[(String, String)],
    target_account: Option<&str>,
    idempotency_key: Option<&str>,
    out: Option<&Path>,
    output: Output,
) -> Result<Outcome> {
    let bytes = read_document_bytes(file)?;
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|_| CliError::input("portable document is not valid JSON"))?;
    let (document_value, declared_digest) = match value.get("document") {
        Some(document) => (
            document.clone(),
            value
                .get("digest")
                .and_then(Value::as_str)
                .map(str::to_owned),
        ),
        None => (value, None),
    };
    let document: UserStateDocument = serde_json::from_value(document_value)
        .map_err(|error| CliError::input(format!("portable document is invalid: {error}")))?;
    validate_document(&document).map_err(CliError::input)?;
    if let Some(digest) = &declared_digest {
        let canonical = serde_json::to_vec(&document)
            .map_err(|_| CliError::contract("cannot canonicalize the portable document"))?;
        if !digest.eq_ignore_ascii_case(&sha256_hex(&canonical)) {
            return Err(CliError::input(
                "portable document digest does not match its canonical content",
            ));
        }
    }
    if let Some(key) = idempotency_key
        && (key.trim().is_empty() || key.len() > 200)
    {
        return Err(CliError::input("idempotency key must be 1–200 characters"));
    }
    if let Some(account) = target_account {
        command::public_id(account)?;
    }
    let mut body = json!({"document": document});
    if !mappings.is_empty() {
        let list: Vec<Value> = mappings
            .iter()
            .map(|(legacy, track)| json!({"legacyRef": legacy, "trackId": track}))
            .collect();
        body["mappings"] = Value::Array(list);
    }
    if let Some(account) = target_account {
        body["targetAccountId"] = json!(account);
    }
    if let Some(key) = idempotency_key {
        body["idempotencyKey"] = json!(key);
    }
    let value = command::call(
        client,
        "POST",
        "api/v1/user-state/import/preview",
        &[],
        Some(&body),
    )?;
    if let Some(path) = out {
        command::write_value_file(path, &value, output)?;
        Ok(Outcome::Written)
    } else {
        Ok(Outcome::Report(value))
    }
}

fn parse_mapping(value: &str) -> std::result::Result<(String, String), String> {
    let (legacy, track) = value
        .split_once('=')
        .ok_or_else(|| "expected LEGACY_REF=TRACK_UUID".to_owned())?;
    if legacy.trim().is_empty() || legacy.len() > 500 || legacy.chars().any(char::is_control) {
        return Err("legacy reference must be 1–500 characters".to_owned());
    }
    crate::client::validate_id(track).map_err(|_| "track must be a canonical UUID".to_owned())?;
    Ok((legacy.to_owned(), track.to_owned()))
}

fn read_document_bytes(path: &Path) -> Result<Vec<u8>> {
    let metadata = std::fs::symlink_metadata(path)
        .map_err(|_| CliError::io("cannot read the portable document"))?;
    if !metadata.is_file() || metadata.len() > 64 * 1024 * 1024 {
        return Err(CliError::io(
            "portable document must be a regular file at most 64 MiB",
        ));
    }
    std::fs::read(path).map_err(|_| CliError::io("cannot read the portable document"))
}

fn validate_limit(limit: u32, max: u32) -> Result<()> {
    if limit == 0 || limit > max {
        return Err(CliError::input(format!(
            "limit must be between 1 and {max}"
        )));
    }
    Ok(())
}

fn validate_revision(revision: i64) -> Result<()> {
    if revision < 1 {
        return Err(CliError::input("revision must be at least 1"));
    }
    Ok(())
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn validate_document(document: &UserStateDocument) -> std::result::Result<(), String> {
    if document.schema != SCHEMA {
        return Err(format!(
            "unsupported schema {:?}; expected {SCHEMA}",
            document.schema
        ));
    }
    validate_text(&document.source.namespace, "source.namespace", 200)?;
    validate_text(&document.source.instance, "source.instance", 200)?;
    let total = document.favorites.len()
        + document.ratings.len()
        + document.dislikes.len()
        + document.history.events.len()
        + document.history.summaries.len()
        + document.playlists.len()
        + usize::from(document.preferences.is_some());
    if total > MAX_ITEMS {
        return Err(format!(
            "a user-state import may contain at most {MAX_ITEMS} items"
        ));
    }
    if document.playlists.len() > MAX_PLAYLISTS {
        return Err(format!(
            "a user-state import may contain at most {MAX_PLAYLISTS} playlists"
        ));
    }
    for playlist in &document.playlists {
        if playlist.entries.len() > MAX_PLAYLIST_ENTRIES {
            return Err("a playlist may contain at most 9999 entries".to_owned());
        }
        validate_text(&playlist.title, "playlist.title", 200)?;
        if !matches!(playlist.kind.as_str(), "static" | "dynamic" | "concert") {
            return Err("playlist.kind must be static, dynamic or concert".to_owned());
        }
    }
    for rating in &document.ratings {
        if !(1..=5).contains(&rating.rating) {
            return Err("rating must be between 1 and 5".to_owned());
        }
    }
    for event in &document.history.events {
        validate_text(&event.id, "history event id", 200)?;
        if event.played_ms > MAX_PLAYED_MS {
            return Err("history playedMs must be at most 24 hours".to_owned());
        }
    }
    for summary in &document.history.summaries {
        if summary.play_count < 0 || summary.played_ms.is_some_and(|value| value < 0) {
            return Err("historical summary counts must be non-negative".to_owned());
        }
    }
    Ok(())
}

fn validate_text(value: &str, what: &str, max: usize) -> std::result::Result<(), String> {
    if value.trim().is_empty() || value.chars().count() > max {
        return Err(format!("{what} must be 1-{max} characters"));
    }
    Ok(())
}

// The structs below mirror the published portable document exactly, including
// field order and null serialization, so the recomputed SHA-256 equals the
// server's export digest.

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct SourceRef {
    namespace: String,
    instance: String,
    exported_at_millis: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct TrackRefDoc {
    track_id: Option<String>,
    legacy_ref: Option<String>,
    title: Option<String>,
    artist: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    release: Option<String>,
    duration_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct FavoriteDoc {
    track: TrackRefDoc,
    favorited_at_millis: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct RatingDoc {
    track: TrackRefDoc,
    rating: i16,
    rated_at_millis: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct DislikeDoc {
    track: TrackRefDoc,
    disliked_at_millis: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ArtistRefDoc {
    artist_id: Option<String>,
    legacy_ref: Option<String>,
    name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ReleaseRefDoc {
    release_id: Option<String>,
    legacy_ref: Option<String>,
    title: Option<String>,
    artist: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ArtistFavoriteDoc {
    artist: ArtistRefDoc,
    favorited_at_millis: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ArtistRatingDoc {
    artist: ArtistRefDoc,
    rating: i16,
    rated_at_millis: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ReleaseFavoriteDoc {
    release: ReleaseRefDoc,
    favorited_at_millis: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ReleaseRatingDoc {
    release: ReleaseRefDoc,
    rating: i16,
    rated_at_millis: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ArtistDislikeDoc {
    artist: ArtistRefDoc,
    disliked_at_millis: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ReleaseDislikeDoc {
    release: ReleaseRefDoc,
    disliked_at_millis: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct TrackPinDoc {
    track: TrackRefDoc,
    pinned_at_millis: Option<i64>,
    sort_order: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ArtistPinDoc {
    artist: ArtistRefDoc,
    pinned_at_millis: Option<i64>,
    sort_order: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ReleasePinDoc {
    release: ReleaseRefDoc,
    pinned_at_millis: Option<i64>,
    sort_order: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct HistoryEventDoc {
    id: String,
    track: TrackRefDoc,
    occurred_at_millis: i64,
    played_ms: u64,
    source: Option<String>,
    qualification: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct HistorySummaryDoc {
    track: TrackRefDoc,
    play_count: i64,
    played_ms: Option<i64>,
    last_played_at_millis: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct HistoryDoc {
    #[serde(default)]
    events: Vec<HistoryEventDoc>,
    #[serde(default)]
    summaries: Vec<HistorySummaryDoc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct PlaylistEntryDoc {
    track: TrackRefDoc,
    section: Option<String>,
    note: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ConcertDoc {
    artist_id: Option<String>,
    date: Option<String>,
    venue: Option<String>,
    city: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct PlaylistDoc {
    id: Option<String>,
    title: String,
    description: Option<String>,
    kind: String,
    visibility: Option<String>,
    mql_query: Option<String>,
    concert: Option<ConcertDoc>,
    #[serde(default)]
    entries: Vec<PlaylistEntryDoc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct PreferencesDoc {
    autoplay_enabled: bool,
    prefer_lossless: bool,
    scrobble_enabled: bool,
    #[serde(default)]
    excluded_genres: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct UserStateDocument {
    schema: String,
    source: SourceRef,
    #[serde(default)]
    favorites: Vec<FavoriteDoc>,
    #[serde(default)]
    ratings: Vec<RatingDoc>,
    #[serde(default)]
    dislikes: Vec<DislikeDoc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    artist_favorites: Option<Vec<ArtistFavoriteDoc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    artist_ratings: Option<Vec<ArtistRatingDoc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    release_favorites: Option<Vec<ReleaseFavoriteDoc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    release_ratings: Option<Vec<ReleaseRatingDoc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    artist_dislikes: Option<Vec<ArtistDislikeDoc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    release_dislikes: Option<Vec<ReleaseDislikeDoc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    track_pins: Option<Vec<TrackPinDoc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    artist_pins: Option<Vec<ArtistPinDoc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    release_pins: Option<Vec<ReleasePinDoc>>,
    #[serde(default)]
    history: HistoryDoc,
    #[serde(default)]
    playlists: Vec<PlaylistDoc>,
    #[serde(default)]
    preferences: Option<PreferencesDoc>,
}
