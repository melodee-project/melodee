//! Playlist commands (static, dynamic and concert) over the published API.
//!
//! An entry is a stable occurrence id, not a Track id. The CLI never
//! deduplicates entries: the same canonical Track may appear deliberately more
//! than once. Every mutation carries the caller-supplied playlist revision so a
//! stale write is rejected by the server as `409 revision_conflict`.

use crate::{
    client::ApiClient,
    command::{self, Outcome},
    error::{CliError, Result},
    output::Output,
};
use clap::Subcommand;
use serde_json::{Map, Value, json};
use std::path::PathBuf;

#[derive(Subcommand, Debug)]
pub enum Command {
    /// List playlists visible to the authenticated account.
    List {
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Show one playlist and its ordered occurrences.
    Show {
        id: String,
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Create a static, dynamic or concert playlist.
    Create {
        #[arg(long)]
        title: String,
        /// Playlist kind.
        #[arg(long, value_parser = ["static", "dynamic", "concert"])]
        kind: String,
        #[arg(long)]
        description: Option<String>,
        /// Visibility (default private).
        #[arg(long, value_parser = ["private", "public"])]
        visibility: Option<String>,
        /// Saved server-owned MQL query (dynamic playlists only).
        #[arg(long)]
        mql: Option<String>,
        /// Concert headline Artist public id.
        #[arg(long)]
        concert_artist: Option<String>,
        /// Concert date (YYYY-MM-DD).
        #[arg(long)]
        concert_date: Option<String>,
        #[arg(long)]
        concert_venue: Option<String>,
        #[arg(long)]
        concert_city: Option<String>,
    },
    /// Update playlist metadata or a dynamic playlist's saved MQL.
    Update {
        id: String,
        #[arg(long)]
        revision: i64,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        description: Option<String>,
        #[arg(long)]
        clear_description: bool,
        #[arg(long, value_parser = ["private", "public"])]
        visibility: Option<String>,
        #[arg(long)]
        mql: Option<String>,
        #[arg(long)]
        concert_artist: Option<String>,
        #[arg(long)]
        concert_date: Option<String>,
        #[arg(long)]
        concert_venue: Option<String>,
        #[arg(long)]
        concert_city: Option<String>,
    },
    /// Retire (delete) a playlist at an expected revision.
    Delete {
        id: String,
        #[arg(long)]
        revision: i64,
        #[arg(long)]
        yes: bool,
    },
    /// Append or insert one Track occurrence.
    AddEntry {
        playlist: String,
        #[arg(long)]
        track: String,
        #[arg(long)]
        revision: i64,
        /// Insert at this 1-based position; omit to append.
        #[arg(long)]
        position: Option<u32>,
        #[arg(long)]
        section: Option<String>,
        #[arg(long)]
        note: Option<String>,
    },
    /// Move an existing occurrence to a new position.
    MoveEntry {
        playlist: String,
        entry: String,
        #[arg(long)]
        revision: i64,
        #[arg(long)]
        position: u32,
        #[arg(long)]
        section: Option<String>,
        #[arg(long)]
        note: Option<String>,
    },
    /// Remove one occurrence at an expected revision.
    RemoveEntry {
        playlist: String,
        entry: String,
        #[arg(long)]
        revision: i64,
    },
    /// Reorder every occurrence exactly once.
    Order {
        id: String,
        #[arg(long)]
        revision: i64,
        /// Occurrence id; repeat in the desired order.
        #[arg(long = "entry-id", required = true)]
        entry_ids: Vec<String>,
    },
    /// Export a point-in-time snapshot (dynamic playlists include their MQL).
    Export {
        id: String,
        #[arg(long)]
        revision: Option<i64>,
        /// Write the JSON snapshot to a private file instead of stdout.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Alias for `export` emphasising a dynamic playlist snapshot.
    Snapshot {
        id: String,
        #[arg(long)]
        revision: Option<i64>,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Validate a local, provisional playlist draft without resolving tracks.
    Validate { file: PathBuf },
    /// Import a `melodee-playlist/1` snapshot in create, append or replace mode.
    Import {
        file: PathBuf,
        #[arg(long, value_parser = ["create", "append", "replace"])]
        mode: String,
        /// Replay-safe key; reuse the same key for a retry of the same document.
        #[arg(long)]
        idempotency_key: String,
        /// Target playlist for append/replace.
        #[arg(long)]
        playlist: Option<String>,
        /// Expected target revision for append/replace.
        #[arg(long)]
        revision: Option<i64>,
        /// Confirm a replace that rewrites every occurrence.
        #[arg(long)]
        yes: bool,
    },
}

pub fn run(command: &Command, client: &ApiClient, _output: Output) -> Result<Outcome> {
    match command {
        Command::List { limit, cursor } => {
            let mut query = Vec::new();
            if let Some(limit) = limit {
                validate_limit(*limit)?;
                query.push(("limit".to_owned(), limit.to_string()));
            }
            if let Some(cursor) = cursor {
                validate_cursor(cursor)?;
                query.push(("cursor".to_owned(), cursor.clone()));
            }
            Ok(Outcome::Report(command::call(
                client,
                "GET",
                "api/v1/playlists",
                &query,
                None,
            )?))
        }
        Command::Show { id, limit, cursor } => {
            let mut query = Vec::new();
            if let Some(limit) = limit {
                validate_limit(*limit)?;
                query.push(("limit".to_owned(), limit.to_string()));
            }
            if let Some(cursor) = cursor {
                validate_cursor(cursor)?;
                query.push(("cursor".to_owned(), cursor.clone()));
            }
            Ok(Outcome::Report(command::call(
                client,
                "GET",
                &playlist_path(id)?,
                &query,
                None,
            )?))
        }
        Command::Create {
            title,
            kind,
            description,
            visibility,
            mql,
            concert_artist,
            concert_date,
            concert_venue,
            concert_city,
        } => {
            validate_title(title)?;
            let mut body = json!({"title": title, "kind": kind});
            if let Some(description) = description {
                body["description"] = json!(description);
            }
            if let Some(visibility) = visibility {
                body["visibility"] = json!(visibility);
            }
            if let Some(mql) = mql {
                if kind != "dynamic" {
                    return Err(CliError::input("--mql is valid only for dynamic playlists"));
                }
                validate_mql_text(mql)?;
                body["mqlQuery"] = json!(mql);
            }
            if kind == "dynamic" && mql.is_none() {
                return Err(CliError::input("dynamic playlists require --mql"));
            }
            if let Some(concert) = concert_body(
                concert_artist.as_deref(),
                concert_date.as_deref(),
                concert_venue.as_deref(),
                concert_city.as_deref(),
            )? {
                if kind != "concert" {
                    return Err(CliError::input(
                        "concert metadata is valid only for concert playlists",
                    ));
                }
                body["concert"] = concert;
            }
            Ok(Outcome::Report(command::call(
                client,
                "POST",
                "api/v1/playlists",
                &[],
                Some(&body),
            )?))
        }
        Command::Update {
            id,
            revision,
            title,
            description,
            clear_description,
            visibility,
            mql,
            concert_artist,
            concert_date,
            concert_venue,
            concert_city,
        } => {
            validate_revision(*revision)?;
            let mut body = Map::new();
            body.insert("revision".to_owned(), json!(revision));
            if let Some(title) = title {
                validate_title(title)?;
                body.insert("title".to_owned(), json!(title));
            }
            match (description, clear_description) {
                (Some(_), true) => {
                    return Err(CliError::input(
                        "pass either --description or --clear-description",
                    ));
                }
                (Some(description), false) => {
                    body.insert("description".to_owned(), json!(description));
                }
                (None, true) => {
                    body.insert("description".to_owned(), Value::Null);
                }
                (None, false) => {}
            }
            if let Some(visibility) = visibility {
                body.insert("visibility".to_owned(), json!(visibility));
            }
            if let Some(mql) = mql {
                validate_mql_text(mql)?;
                body.insert("mqlQuery".to_owned(), json!(mql));
            }
            if let Some(concert) = concert_body(
                concert_artist.as_deref(),
                concert_date.as_deref(),
                concert_venue.as_deref(),
                concert_city.as_deref(),
            )? {
                body.insert("concert".to_owned(), concert);
            }
            if body.len() == 1 {
                return Err(CliError::input("nothing to update"));
            }
            Ok(Outcome::Report(command::call(
                client,
                "PUT",
                &playlist_path(id)?,
                &[],
                Some(&Value::Object(body)),
            )?))
        }
        Command::Delete { id, revision, yes } => {
            validate_revision(*revision)?;
            command::confirm("retire playlist", id, *yes)?;
            let value = command::call(
                client,
                "DELETE",
                &playlist_path(id)?,
                &[("revision".to_owned(), revision.to_string())],
                None,
            )?;
            Ok(Outcome::Report(if value.is_null() {
                json!({"deleted": true, "playlist_id": id, "revision": revision})
            } else {
                value
            }))
        }
        Command::AddEntry {
            playlist,
            track,
            revision,
            position,
            section,
            note,
        } => {
            validate_revision(*revision)?;
            if let Some(position) = position {
                validate_position(*position)?;
            }
            let mut body = json!({
                "revision": revision,
                "trackId": command::public_id(track)?
            });
            if let Some(position) = position {
                body["position"] = json!(position);
            }
            if let Some(section) = section {
                body["section"] = json!(section);
            }
            if let Some(note) = note {
                body["note"] = json!(note);
            }
            Ok(Outcome::Report(command::call(
                client,
                "POST",
                &format!("{}/entries", playlist_path(playlist)?),
                &[],
                Some(&body),
            )?))
        }
        Command::MoveEntry {
            playlist,
            entry,
            revision,
            position,
            section,
            note,
        } => {
            validate_revision(*revision)?;
            validate_position(*position)?;
            let mut body = json!({"revision": revision, "position": position});
            if let Some(section) = section {
                body["section"] = json!(section);
            }
            if let Some(note) = note {
                body["note"] = json!(note);
            }
            Ok(Outcome::Report(command::call(
                client,
                "PUT",
                &entry_path(playlist, entry)?,
                &[],
                Some(&body),
            )?))
        }
        Command::RemoveEntry {
            playlist,
            entry,
            revision,
        } => {
            validate_revision(*revision)?;
            Ok(Outcome::Report(command::call(
                client,
                "DELETE",
                &entry_path(playlist, entry)?,
                &[("revision".to_owned(), revision.to_string())],
                None,
            )?))
        }
        Command::Order {
            id,
            revision,
            entry_ids,
        } => {
            validate_revision(*revision)?;
            if entry_ids.is_empty() || entry_ids.len() > 9_999 {
                return Err(CliError::input(
                    "the order must name between 1 and 9999 occurrences",
                ));
            }
            for entry in entry_ids {
                command::public_id(entry)?;
            }
            let mut seen = std::collections::HashSet::new();
            if let Some(duplicate) = entry_ids.iter().find(|entry| !seen.insert(*entry)) {
                return Err(CliError::input(format!(
                    "occurrence {duplicate} is named more than once"
                )));
            }
            Ok(Outcome::Report(command::call(
                client,
                "PUT",
                &format!("{}/order", playlist_path(id)?),
                &[],
                Some(&json!({"revision": revision, "entryIds": entry_ids})),
            )?))
        }
        Command::Export { id, revision, out } | Command::Snapshot { id, revision, out } => {
            let query = match revision {
                Some(revision) => {
                    validate_revision(*revision)?;
                    vec![("revision".to_owned(), revision.to_string())]
                }
                None => Vec::new(),
            };
            if let Some(path) = out {
                let response = client
                    .admin_stream(
                        &format!("{}/export", playlist_path(id)?),
                        &query,
                        "application/json",
                    )
                    .map_err(command::forbidden_context)?;
                let content_type = response
                    .headers()
                    .get(reqwest::header::CONTENT_TYPE)
                    .and_then(|value| value.to_str().ok())
                    .unwrap_or_default();
                if !content_type.starts_with("application/json") {
                    return Err(CliError::contract(
                        "playlist export is not application/json",
                    ));
                }
                command::write_stream(response, Some(path))?;
                Ok(Outcome::Written)
            } else {
                let value = command::call(
                    client,
                    "GET",
                    &format!("{}/export", playlist_path(id)?),
                    &query,
                    None,
                )?;
                Ok(Outcome::Report(value))
            }
        }
        Command::Validate { file } => Ok(Outcome::Report(crate::formats::playlist(file)?)),
        Command::Import {
            file,
            mode,
            idempotency_key,
            playlist,
            revision,
            yes,
        } => {
            if idempotency_key.trim().is_empty() || idempotency_key.len() > 200 {
                return Err(CliError::input("idempotency key must be 1–200 characters"));
            }
            if *mode == "replace" {
                command::confirm(
                    "replace all playlist occurrences",
                    playlist.as_deref().unwrap_or(""),
                    *yes,
                )?;
            }
            let document = command::read_json_file(file, 16 * 1024 * 1024)?;
            let body = import_body(
                document,
                mode,
                idempotency_key,
                playlist.as_deref(),
                *revision,
            )?;
            Ok(Outcome::Report(command::call(
                client,
                "POST",
                "api/v1/playlists/import",
                &[],
                Some(&body),
            )?))
        }
    }
}

fn import_body(
    document: Value,
    mode: &str,
    idempotency_key: &str,
    playlist: Option<&str>,
    revision: Option<i64>,
) -> Result<Value> {
    let (playlist_meta, entries) = if document.get("schema").and_then(Value::as_str)
        == Some("melodee-playlist/1")
    {
        let kind = document["kind"]
            .as_str()
            .ok_or_else(|| CliError::input("snapshot is missing kind"))?;
        let mut meta = json!({
            "title": document["title"].clone(),
            "kind": kind
        });
        for field in ["description", "visibility", "mqlQuery", "concert"] {
            if document.get(field).is_some_and(|value| !value.is_null()) {
                meta[field] = document[field].clone();
            }
        }
        let entries = document["entries"]
            .as_array()
            .ok_or_else(|| CliError::input("snapshot is missing entries"))?;
        let entries: Vec<Value> = entries
            .iter()
            .map(|entry| {
                let track_id = entry["trackId"]
                    .as_str()
                    .ok_or_else(|| CliError::input("snapshot entry is missing trackId"))?;
                command::public_id(track_id)?;
                let mut mapped = json!({"trackId": track_id});
                for field in ["section", "note"] {
                    if entry.get(field).is_some_and(|value| !value.is_null()) {
                        mapped[field] = entry[field].clone();
                    }
                }
                Ok(mapped)
            })
            .collect::<Result<Vec<_>>>()?;
        (Some(meta), entries)
    } else {
        let raw_entries = document["entries"]
            .as_array()
            .ok_or_else(|| {
                CliError::input(
                    "import document must be a melodee-playlist/1 snapshot or a published import body with entries",
                )
            })?;
        let mut mapped = Vec::new();
        for entry in raw_entries {
            let track_id = entry["trackId"]
                .as_str()
                .ok_or_else(|| CliError::input("import entry is missing trackId"))?;
            command::public_id(track_id)?;
            mapped.push(entry.clone());
        }
        (document.get("playlist").cloned(), mapped)
    };
    if entries.is_empty() || entries.len() > 9_999 {
        return Err(CliError::input(
            "an import must contain between 1 and 9999 entries",
        ));
    }
    let mut body = json!({
        "mode": mode,
        "idempotencyKey": idempotency_key,
        "entries": entries
    });
    match mode {
        "create" => {
            let meta = playlist_meta
                .ok_or_else(|| CliError::input("create import requires playlist metadata"))?;
            let title = meta["title"]
                .as_str()
                .ok_or_else(|| CliError::input("playlist metadata is missing title"))?;
            validate_title(title)?;
            body["playlist"] = meta;
        }
        "append" | "replace" => {
            let playlist = playlist.ok_or_else(|| {
                CliError::input("append/replace import requires --playlist and --revision")
            })?;
            let revision = revision
                .ok_or_else(|| CliError::input("append/replace import requires --revision"))?;
            validate_revision(revision)?;
            body["playlistId"] = json!(command::public_id(playlist)?);
            body["revision"] = json!(revision);
        }
        _ => return Err(CliError::input("unsupported import mode")),
    }
    Ok(body)
}

fn playlist_path(id: &str) -> Result<String> {
    Ok(format!("api/v1/playlists/{}", command::public_id(id)?))
}

fn entry_path(playlist: &str, entry: &str) -> Result<String> {
    Ok(format!(
        "api/v1/playlists/{}/entries/{}",
        command::public_id(playlist)?,
        command::public_id(entry)?
    ))
}

fn validate_revision(revision: i64) -> Result<()> {
    if revision < 1 {
        return Err(CliError::input("revision must be at least 1"));
    }
    Ok(())
}

fn validate_limit(limit: u32) -> Result<()> {
    if !(1..=100).contains(&limit) {
        return Err(CliError::input("limit must be between 1 and 100"));
    }
    Ok(())
}

fn validate_position(position: u32) -> Result<()> {
    if !(1..=10_000).contains(&position) {
        return Err(CliError::input("position must be between 1 and 10000"));
    }
    Ok(())
}

fn validate_cursor(cursor: &str) -> Result<()> {
    if cursor.is_empty() || cursor.len() > 512 || cursor.chars().any(char::is_control) {
        return Err(CliError::input(
            "cursor must be 1–512 characters without control characters",
        ));
    }
    Ok(())
}

fn validate_title(title: &str) -> Result<()> {
    let length = title.chars().count();
    if title.trim().is_empty() || length > 200 {
        return Err(CliError::input("title must be 1–200 characters"));
    }
    Ok(())
}

fn validate_mql_text(mql: &str) -> Result<()> {
    if mql.trim().is_empty() || mql.len() > 2_000 {
        return Err(CliError::input("MQL query must be 1–2000 UTF-8 bytes"));
    }
    Ok(())
}

fn concert_body(
    artist_id: Option<&str>,
    date: Option<&str>,
    venue: Option<&str>,
    city: Option<&str>,
) -> Result<Option<Value>> {
    if artist_id.is_none() && date.is_none() && venue.is_none() && city.is_none() {
        return Ok(None);
    }
    let mut concert = Map::new();
    if let Some(artist_id) = artist_id {
        concert.insert("artistId".to_owned(), json!(command::public_id(artist_id)?));
    }
    if let Some(date) = date {
        if !valid_iso_date(date) {
            return Err(CliError::input(
                "concert date must be a valid YYYY-MM-DD date",
            ));
        }
        concert.insert("date".to_owned(), json!(date));
    }
    if let Some(venue) = venue {
        if venue.chars().count() > 300 {
            return Err(CliError::input(
                "concert venue must be at most 300 characters",
            ));
        }
        concert.insert("venue".to_owned(), json!(venue));
    }
    if let Some(city) = city {
        if city.chars().count() > 200 {
            return Err(CliError::input(
                "concert city must be at most 200 characters",
            ));
        }
        concert.insert("city".to_owned(), json!(city));
    }
    Ok(Some(Value::Object(concert)))
}

fn valid_iso_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let year = value[0..4].parse::<u32>().ok();
    let month = value[5..7].parse::<u32>().ok();
    let day = value[8..10].parse::<u32>().ok();
    let (Some(year), Some(month), Some(day)) = (year, month, day) else {
        return false;
    };
    if year == 0 || !(1..=12).contains(&month) {
        return false;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&day)
}
