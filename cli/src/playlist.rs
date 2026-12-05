//! Playlist commands (static, dynamic and concert) over the published API.
//!
//! An entry is a stable occurrence id, not a Track id. The CLI never
//! deduplicates entries: the same canonical Track may appear deliberately more
//! than once. Every mutation carries the caller-supplied playlist revision so a
//! stale write is rejected by the server as `409 revision_conflict`.
//!
//! Dynamic definitions use the additive definition routes: personal
//! `--scope personal` calls the native definition endpoints and
//! `--scope catalog` calls the catalog-administration endpoints. Commands that
//! pass no new dynamic flags keep their historical request shapes. The CLI never
//! parses or evaluates MQL locally; draft preview and validation are server-owned.

use crate::{
    client::ApiClient,
    command::{self, Outcome},
    error::{CliError, Result},
    output::Output,
};
use clap::Subcommand;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const DEFINITION_SCHEMA: &str = "melodee-dynamic-playlist/1";
const SNAPSHOT_SCHEMA: &str = "melodee-playlist-snapshot/1";
const USER_STATE_SCHEMA: &str = "melodee-user-state/1";
const SNAPSHOT_MAX_BYTES: u64 = 4 * 1024 * 1024;
const DEFINITION_MAX_BYTES: u64 = 256 * 1024;
const LEGACY_IMPORT_MAX_BYTES: u64 = 16 * 1024 * 1024;
const MAX_SNAPSHOT_ENTRIES: usize = 9_999;
const LEGACY_REFERENCE_MAX_BYTES: usize = 300;

#[derive(Subcommand, Debug)]
pub enum Command {
    /// List playlists visible to the authenticated account.
    ///
    /// Without `--scope` (or a definition filter) this keeps the historical
    /// generic playlist list. `--scope personal|catalog` lists dynamic
    /// definition metadata without evaluating anything.
    List {
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
        /// Definition scope. Omit for the legacy all-playlist inventory.
        #[arg(long, value_parser = ["personal", "catalog"])]
        scope: Option<String>,
        /// Personal definition view: mine (default) or shared.
        #[arg(long, value_parser = ["mine", "shared"])]
        view: Option<String>,
        /// Case-insensitive literal title/description search (at most 200 chars).
        #[arg(long)]
        q: Option<String>,
        /// Lifecycle filter (definition lists).
        #[arg(long, value_parser = ["active", "inactive", "all"])]
        state: Option<String>,
        /// Visibility filter (definition lists).
        #[arg(long, value_parser = ["private", "public"])]
        visibility: Option<String>,
        /// Saved result-order filter (definition lists).
        #[arg(
            long,
            value_parser = [
                "title_asc",
                "title_desc",
                "random",
                "play_count_desc",
                "last_played_desc",
                "rating_desc"
            ]
        )]
        order: Option<String>,
        /// Server sort: title_asc (default) or updated_desc.
        #[arg(long = "list-sort", value_parser = ["title_asc", "updated_desc"])]
        list_sort: Option<String>,
    },
    /// Show one playlist and its ordered occurrences.
    ///
    /// With `--scope` this reads definition metadata only; pass `--evaluate` to
    /// begin a server evaluation. Without `--scope` the historical detail call
    /// is preserved.
    Show {
        id: String,
        #[arg(long)]
        limit: Option<u32>,
        #[arg(long)]
        cursor: Option<String>,
        /// Definition scope. Omit for the legacy detail response.
        #[arg(long, value_parser = ["personal", "catalog"])]
        scope: Option<String>,
        /// Evaluate the definition instead of returning metadata only.
        #[arg(long)]
        evaluate: bool,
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
        /// Explicit saved result order (dynamic definition routes).
        #[arg(
            long,
            value_parser = [
                "title_asc",
                "title_desc",
                "random",
                "play_count_desc",
                "last_played_desc",
                "rating_desc"
            ]
        )]
        order: Option<String>,
        /// Whole-evaluation result cap, 1–1000 (dynamic definition routes).
        #[arg(long)]
        max_tracks: Option<u32>,
        /// Explicit initial lifecycle state (dynamic definition routes).
        #[arg(long, value_parser = clap::value_parser!(bool))]
        active: Option<bool>,
        /// Definition route authority: personal native or catalog admin.
        #[arg(long, value_parser = ["personal", "catalog"])]
        scope: Option<String>,
        /// Replay-safe create key. A unique key is generated when omitted.
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Update playlist metadata or a dynamic playlist's saved MQL/policy.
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
        /// Replacement saved result order (dynamic definition routes).
        #[arg(
            long,
            value_parser = [
                "title_asc",
                "title_desc",
                "random",
                "play_count_desc",
                "last_played_desc",
                "rating_desc"
            ]
        )]
        order: Option<String>,
        /// Replacement whole-evaluation result cap, 1–1000.
        #[arg(long)]
        max_tracks: Option<u32>,
        /// Explicit desired lifecycle state.
        #[arg(long, value_parser = clap::value_parser!(bool))]
        active: Option<bool>,
        /// Definition route authority: personal native or catalog admin.
        #[arg(long, value_parser = ["personal", "catalog"])]
        scope: Option<String>,
    },
    /// Retire (delete) a playlist at an expected revision.
    Delete {
        id: String,
        #[arg(long)]
        revision: i64,
        #[arg(long)]
        yes: bool,
    },
    /// Set a dynamic definition active at an expected revision.
    Activate {
        id: String,
        #[arg(long)]
        revision: i64,
        /// Definition route authority: personal native or catalog admin.
        #[arg(long, value_parser = ["personal", "catalog"])]
        scope: Option<String>,
    },
    /// Set a dynamic definition inactive at an expected revision.
    Deactivate {
        id: String,
        #[arg(long)]
        revision: i64,
        /// Definition route authority: personal native or catalog admin.
        #[arg(long, value_parser = ["personal", "catalog"])]
        scope: Option<String>,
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
    /// Preview a saved definition evaluation or an unsaved draft.
    ///
    /// Draft previews are validated and evaluated by the server only; the CLI
    /// never parses MQL or performs an external lookup.
    Preview {
        /// Saved playlist id. Omit when using `--file` for a draft.
        #[arg(conflicts_with = "file")]
        id: Option<String>,
        /// Native definition document (or editable definition body) to preview.
        #[arg(long)]
        file: Option<PathBuf>,
        /// Definition route authority for a draft: personal native or catalog admin.
        #[arg(long, value_parser = ["personal", "catalog"])]
        scope: Option<String>,
        /// Evaluation mode.
        #[arg(long, value_parser = ["explicit", "automatic"])]
        mode: Option<String>,
        /// Page size, 1–100 (server default 25).
        #[arg(long)]
        page_size: Option<u32>,
        /// Current revision for a saved preview; read from metadata when omitted.
        #[arg(long)]
        revision: Option<i64>,
    },
    /// Export a legacy playlist snapshot or a portable dynamic definition.
    ///
    /// The default `legacy` format is unchanged. `--format definition` selects
    /// `melodee-dynamic-playlist/1` from the definition route.
    Export {
        id: String,
        #[arg(long)]
        revision: Option<i64>,
        /// `legacy` (default, `melodee-playlist/1`) or `definition`.
        #[arg(long, value_parser = ["legacy", "definition"])]
        format: Option<String>,
        /// Definition route authority: personal native or catalog admin.
        #[arg(long, value_parser = ["personal", "catalog"])]
        scope: Option<String>,
        /// Write the JSON snapshot to a private file instead of stdout.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Export an evaluated static snapshot.
    ///
    /// With `--evaluation` the named server session is exported. Without it the
    /// CLI explicitly begins one evaluation at the current revision and reports
    /// the mode and cap before serializing the complete ordered membership.
    Snapshot {
        id: String,
        /// Existing evaluation session id to export.
        #[arg(long)]
        evaluation: Option<String>,
        /// Revision to evaluate when building a new session; defaults to current.
        #[arg(long)]
        revision: Option<i64>,
        /// Evaluation mode when building a new session (default explicit).
        #[arg(long, value_parser = ["explicit", "automatic"])]
        mode: Option<String>,
        /// Page size, 1–100, when building a new session.
        #[arg(long)]
        page_size: Option<u32>,
        /// Definition route authority used to read the current revision.
        #[arg(long, value_parser = ["personal", "catalog"])]
        scope: Option<String>,
        /// Write the snapshot to a private file instead of stdout.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Validate a local, provisional playlist draft without resolving tracks.
    Validate { file: PathBuf },
    /// Import a legacy snapshot or a native definition/snapshot document.
    ///
    /// Legacy `melodee-playlist/1` imports keep the historical create/append/
    /// replace flags. `--format definition` uses server import plans; a
    /// `--format snapshot` document is adapted into the user-state preview/
    /// reconciliation workflow as a create-only static playlist.
    Import {
        /// Input document. Omit only with `--plan ID --apply`.
        file: Option<PathBuf>,
        /// `legacy` (default), `definition` or `snapshot`.
        #[arg(long, value_parser = ["legacy", "definition", "snapshot"])]
        format: Option<String>,
        /// `create`, `append`, `replace` (legacy) or `copy` (definition).
        #[arg(long, value_parser = ["create", "append", "replace", "copy"])]
        mode: Option<String>,
        /// Definition route authority: personal native or catalog admin.
        #[arg(long, value_parser = ["personal", "catalog"])]
        scope: Option<String>,
        /// Replay-safe key; reuse the same key for a retry of the same request.
        #[arg(long)]
        idempotency_key: Option<String>,
        /// Target playlist for legacy append/replace and definition replace.
        #[arg(long)]
        playlist: Option<String>,
        /// Expected target/personal revision, or the snapshot plan revision.
        #[arg(long)]
        revision: Option<i64>,
        /// Confirm a legacy replace that rewrites every occurrence.
        #[arg(long)]
        yes: bool,
        /// Print the server import plan without applying it.
        #[arg(long)]
        preview: bool,
        /// Apply this plan id (requires `--apply`).
        #[arg(long)]
        plan: Option<String>,
        /// Apply the named plan; never implied by preview.
        #[arg(long)]
        apply: bool,
        /// Required acknowledgement code; repeat for each server requirement.
        #[arg(long = "ack")]
        acknowledgements: Vec<String>,
        /// Explicit source namespace for a legacy document.
        #[arg(long)]
        source_namespace: Option<String>,
        /// Explicit source instance for a legacy document.
        #[arg(long)]
        source_instance: Option<String>,
        /// Write the plan/preview report to a private JSON file.
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    Personal,
    Catalog,
}

impl Scope {
    fn parse(value: Option<&str>) -> Result<Self> {
        match value {
            None | Some("personal") => Ok(Self::Personal),
            Some("catalog") => Ok(Self::Catalog),
            Some(_) => Err(CliError::input("scope must be personal or catalog")),
        }
    }

    fn is_catalog(self) -> bool {
        matches!(self, Self::Catalog)
    }
}

pub fn run(command: &Command, client: &ApiClient, _output: Output) -> Result<Outcome> {
    match command {
        Command::List {
            limit,
            cursor,
            scope,
            view,
            q,
            state,
            visibility,
            order,
            list_sort,
        } => list(
            client,
            *limit,
            cursor.as_deref(),
            scope.as_deref(),
            view.as_deref(),
            q.as_deref(),
            state.as_deref(),
            visibility.as_deref(),
            order.as_deref(),
            list_sort.as_deref(),
        ),
        Command::Show {
            id,
            limit,
            cursor,
            scope,
            evaluate,
        } => show(
            client,
            id,
            *limit,
            cursor.as_deref(),
            scope.as_deref(),
            *evaluate,
        ),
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
            order,
            max_tracks,
            active,
            scope,
            idempotency_key,
        } => create(
            client,
            title,
            kind,
            description.as_deref(),
            visibility.as_deref(),
            mql.as_deref(),
            concert_artist.as_deref(),
            concert_date.as_deref(),
            concert_venue.as_deref(),
            concert_city.as_deref(),
            order.as_deref(),
            *max_tracks,
            *active,
            scope.as_deref(),
            idempotency_key.as_deref(),
        ),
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
            order,
            max_tracks,
            active,
            scope,
        } => update(
            client,
            id,
            *revision,
            title.as_deref(),
            description.as_deref(),
            *clear_description,
            visibility.as_deref(),
            mql.as_deref(),
            concert_artist.as_deref(),
            concert_date.as_deref(),
            concert_venue.as_deref(),
            concert_city.as_deref(),
            order.as_deref(),
            *max_tracks,
            *active,
            scope.as_deref(),
        ),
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
        Command::Activate {
            id,
            revision,
            scope,
        } => set_active(client, id, *revision, scope.as_deref(), true),
        Command::Deactivate {
            id,
            revision,
            scope,
        } => set_active(client, id, *revision, scope.as_deref(), false),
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
            let mut seen = HashSet::new();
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
        Command::Preview {
            id,
            file,
            scope,
            mode,
            page_size,
            revision,
        } => preview(
            client,
            id.as_deref(),
            file.as_deref(),
            scope.as_deref(),
            mode.as_deref(),
            *page_size,
            *revision,
        ),
        Command::Export {
            id,
            revision,
            format,
            scope,
            out,
        } => export(
            client,
            id,
            *revision,
            format.as_deref(),
            scope.as_deref(),
            out.as_deref(),
        ),
        Command::Snapshot {
            id,
            evaluation,
            revision,
            mode,
            page_size,
            scope,
            out,
        } => snapshot(
            client,
            id,
            evaluation.as_deref(),
            *revision,
            mode.as_deref(),
            *page_size,
            scope.as_deref(),
            out.as_deref(),
        ),
        Command::Validate { file } => Ok(Outcome::Report(crate::formats::playlist(file)?)),
        Command::Import {
            file,
            format,
            mode,
            scope,
            idempotency_key,
            playlist,
            revision,
            yes,
            preview,
            plan,
            apply,
            acknowledgements,
            source_namespace,
            source_instance,
            out,
        } => import(
            client,
            ImportOptions {
                file: file.as_deref(),
                format: format.as_deref(),
                mode: mode.as_deref(),
                scope: scope.as_deref(),
                idempotency_key: idempotency_key.as_deref(),
                playlist: playlist.as_deref(),
                revision: *revision,
                yes: *yes,
                preview: *preview,
                plan: plan.as_deref(),
                apply: *apply,
                acknowledgements,
                source_namespace: source_namespace.as_deref(),
                source_instance: source_instance.as_deref(),
                out: out.as_deref(),
            },
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn list(
    client: &ApiClient,
    limit: Option<u32>,
    cursor: Option<&str>,
    scope: Option<&str>,
    view: Option<&str>,
    q: Option<&str>,
    state: Option<&str>,
    visibility: Option<&str>,
    order: Option<&str>,
    list_sort: Option<&str>,
) -> Result<Outcome> {
    if let Some(limit) = limit {
        validate_limit(limit)?;
    }
    if let Some(cursor) = cursor {
        validate_cursor(cursor)?;
    }
    let definition_filters = view.is_some()
        || q.is_some()
        || state.is_some()
        || visibility.is_some()
        || order.is_some()
        || list_sort.is_some();
    if scope.is_none() && !definition_filters {
        let mut query = Vec::new();
        if let Some(limit) = limit {
            query.push(("limit".to_owned(), limit.to_string()));
        }
        if let Some(cursor) = cursor {
            query.push(("cursor".to_owned(), cursor.to_owned()));
        }
        return Ok(Outcome::Report(command::call(
            client,
            "GET",
            "api/v1/playlists",
            &query,
            None,
        )?));
    }
    let scope = Scope::parse(scope)?;
    if scope.is_catalog() && view.is_some() {
        return Err(CliError::input("--view applies only to --scope personal"));
    }
    let mut query = Vec::new();
    if let Some(limit) = limit {
        query.push(("limit".to_owned(), limit.to_string()));
    }
    if let Some(cursor) = cursor {
        query.push(("cursor".to_owned(), cursor.to_owned()));
    }
    if let Some(view) = view {
        query.push(("view".to_owned(), view.to_owned()));
    }
    if let Some(q) = q {
        validate_search(q)?;
        query.push(("q".to_owned(), q.to_owned()));
    }
    if let Some(state) = state {
        query.push(("state".to_owned(), state.to_owned()));
    }
    if let Some(visibility) = visibility {
        query.push(("visibility".to_owned(), visibility.to_owned()));
    }
    if let Some(order) = order {
        query.push(("order".to_owned(), order.to_owned()));
    }
    if let Some(list_sort) = list_sort {
        query.push(("listSort".to_owned(), list_sort.to_owned()));
    }
    let path = if scope.is_catalog() {
        "api/v1/admin/dynamic-playlists"
    } else {
        "api/v1/playlists/definitions"
    };
    Ok(Outcome::Report(command::call(
        client, "GET", path, &query, None,
    )?))
}

fn show(
    client: &ApiClient,
    id: &str,
    limit: Option<u32>,
    cursor: Option<&str>,
    scope: Option<&str>,
    evaluate: bool,
) -> Result<Outcome> {
    if let Some(limit) = limit {
        validate_limit(limit)?;
    }
    if let Some(cursor) = cursor {
        validate_cursor(cursor)?;
    }
    let scope = Scope::parse(scope)?;
    let metadata = match command::call(client, "GET", &metadata_path(scope, id)?, &[], None) {
        Ok(metadata) => metadata,
        Err(error) if error.http_status == Some(404) && !scope.is_catalog() => {
            // Static and concert playlists have no definition metadata; the
            // historical detail response remains their show surface.
            return legacy_show(client, id, limit, cursor);
        }
        Err(error) => return Err(error),
    };
    let dynamic = metadata["kind"].as_str() == Some("dynamic");
    if !dynamic {
        return legacy_show(client, id, limit, cursor);
    }
    if !evaluate {
        if cursor.is_some() || limit.is_some() {
            return Err(CliError::input(
                "limit/cursor apply only with --evaluate; metadata reads do not evaluate",
            ));
        }
        return Ok(Outcome::Report(metadata));
    }
    if cursor.is_some() {
        return Err(CliError::input(
            "--cursor is not accepted when beginning an evaluation; use --limit for the first page",
        ));
    }
    let revision = metadata["revision"]
        .as_i64()
        .ok_or_else(|| CliError::contract("playlist metadata omitted the revision"))?;
    let mut body = json!({"revision": revision, "mode": "explicit"});
    if let Some(limit) = limit {
        body["pageSize"] = json!(limit);
    }
    Ok(Outcome::Report(command::call(
        client,
        "POST",
        &format!("{}/evaluations", playlist_path(id)?),
        &[],
        Some(&body),
    )?))
}

fn legacy_show(
    client: &ApiClient,
    id: &str,
    limit: Option<u32>,
    cursor: Option<&str>,
) -> Result<Outcome> {
    let mut query = Vec::new();
    if let Some(limit) = limit {
        query.push(("limit".to_owned(), limit.to_string()));
    }
    if let Some(cursor) = cursor {
        query.push(("cursor".to_owned(), cursor.to_owned()));
    }
    Ok(Outcome::Report(command::call(
        client,
        "GET",
        &playlist_path(id)?,
        &query,
        None,
    )?))
}

#[allow(clippy::too_many_arguments)]
fn create(
    client: &ApiClient,
    title: &str,
    kind: &str,
    description: Option<&str>,
    visibility: Option<&str>,
    mql: Option<&str>,
    concert_artist: Option<&str>,
    concert_date: Option<&str>,
    concert_venue: Option<&str>,
    concert_city: Option<&str>,
    order: Option<&str>,
    max_tracks: Option<u32>,
    active: Option<bool>,
    scope: Option<&str>,
    idempotency_key: Option<&str>,
) -> Result<Outcome> {
    validate_title(title)?;
    let definition_route =
        scope.is_some() || order.is_some() || max_tracks.is_some() || active.is_some();
    if definition_route {
        if kind != "dynamic" {
            return Err(CliError::input(
                "--scope, --order, --max-tracks and --active apply only to dynamic playlists",
            ));
        }
        if concert_artist.is_some()
            || concert_date.is_some()
            || concert_venue.is_some()
            || concert_city.is_some()
        {
            return Err(CliError::input(
                "concert metadata is valid only for concert playlists",
            ));
        }
        let order = order.ok_or_else(|| {
            CliError::input("dynamic definition create requires --order (and --max-tracks)")
        })?;
        let max_tracks = max_tracks.ok_or_else(|| {
            CliError::input("dynamic definition create requires --max-tracks (and --order)")
        })?;
        validate_max_tracks(max_tracks)?;
        let mql = mql.ok_or_else(|| CliError::input("dynamic playlists require --mql"))?;
        validate_mql_text(mql)?;
        let scope = Scope::parse(scope)?;
        let key = match idempotency_key {
            Some(value) => validate_idempotency_key(value)?.to_owned(),
            None => generated_idempotency_key(),
        };
        let mut body = json!({
            "title": title,
            "mqlVersion": "mql/1",
            "mqlQuery": mql,
            "resultPolicy": {"order": order, "maxTracks": max_tracks}
        });
        if let Some(description) = description {
            body["description"] = json!(description);
        }
        if let Some(visibility) = visibility {
            body["visibility"] = json!(visibility);
        }
        if let Some(active) = active {
            body["isActive"] = json!(active);
        }
        let path = if scope.is_catalog() {
            "api/v1/admin/dynamic-playlists"
        } else {
            "api/v1/playlists/definitions"
        };
        let value = command::call_headers(
            client,
            "POST",
            path,
            &[],
            Some(&body),
            &[("Idempotency-Key", key.as_str())],
        )?;
        return Ok(Outcome::Report(value));
    }
    if idempotency_key.is_some() {
        return Err(CliError::input(
            "--idempotency-key requires a dynamic definition create (--scope/--order/--max-tracks/--active)",
        ));
    }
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
    if let Some(concert) = concert_body(concert_artist, concert_date, concert_venue, concert_city)?
    {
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

#[allow(clippy::too_many_arguments)]
fn update(
    client: &ApiClient,
    id: &str,
    revision: i64,
    title: Option<&str>,
    description: Option<&str>,
    clear_description: bool,
    visibility: Option<&str>,
    mql: Option<&str>,
    concert_artist: Option<&str>,
    concert_date: Option<&str>,
    concert_venue: Option<&str>,
    concert_city: Option<&str>,
    order: Option<&str>,
    max_tracks: Option<u32>,
    active: Option<bool>,
    scope: Option<&str>,
) -> Result<Outcome> {
    validate_revision(revision)?;
    if description.is_some() && clear_description {
        return Err(CliError::input(
            "pass either --description or --clear-description",
        ));
    }
    if let Some(title) = title {
        validate_title(title)?;
    }
    if let Some(mql) = mql {
        validate_mql_text(mql)?;
    }
    if let Some(max_tracks) = max_tracks {
        validate_max_tracks(max_tracks)?;
    }
    let policy_requested = order.is_some() || max_tracks.is_some();
    let scope_value = Scope::parse(scope)?;
    if scope_value.is_catalog() {
        if concert_artist.is_some()
            || concert_date.is_some()
            || concert_venue.is_some()
            || concert_city.is_some()
        {
            return Err(CliError::input(
                "concert metadata is not editable through the catalog definition route",
            ));
        }
        return update_catalog(
            client,
            id,
            revision,
            title,
            description,
            clear_description,
            visibility,
            mql,
            order,
            max_tracks,
            active,
        );
    }
    let result_policy = if policy_requested {
        let current = command::call(
            client,
            "GET",
            &format!("api/v1/playlists/{}/metadata", command::public_id(id)?),
            &[],
            None,
        )?;
        let current_policy = &current["resultPolicy"];
        Some(match (order, max_tracks) {
            (Some(order), Some(max_tracks)) => json!({"order": order, "maxTracks": max_tracks}),
            (Some(order), None) => json!({
                "order": order,
                "maxTracks": current_policy["maxTracks"].as_u64().ok_or_else(|| {
                    CliError::input("this definition has no saved result-policy cap")
                })?
            }),
            (None, Some(max_tracks)) => json!({
                "order": current_policy["order"].as_str().ok_or_else(|| {
                    CliError::input("this definition has no saved result order")
                })?,
                "maxTracks": max_tracks
            }),
            (None, None) => unreachable!("policy_requested"),
        })
    } else {
        None
    };
    let mut body = Map::new();
    body.insert("revision".to_owned(), json!(revision));
    if let Some(title) = title {
        body.insert("title".to_owned(), json!(title));
    }
    match (description, clear_description) {
        (Some(description), false) => {
            body.insert("description".to_owned(), json!(description));
        }
        (None, true) => {
            body.insert("description".to_owned(), Value::Null);
        }
        _ => {}
    }
    if let Some(policy) = result_policy {
        body.insert("resultPolicy".to_owned(), policy);
    }
    if let Some(visibility) = visibility {
        body.insert("visibility".to_owned(), json!(visibility));
    }
    if let Some(mql) = mql {
        body.insert("mqlQuery".to_owned(), json!(mql));
    }
    if let Some(concert) = concert_body(concert_artist, concert_date, concert_venue, concert_city)?
    {
        body.insert("concert".to_owned(), concert);
    }
    let mut result_revision = revision;
    let mut updated: Option<Value> = None;
    if body.len() > 1 {
        let value = command::call(
            client,
            "PUT",
            &playlist_path(id)?,
            &[],
            Some(&Value::Object(body)),
        )?;
        result_revision = value["revision"].as_i64().unwrap_or(revision);
        updated = Some(value);
    }
    if let Some(active) = active {
        // A state-only update still uses the explicit desired-state route.
        let value = command::call(
            client,
            "PUT",
            &format!("{}/active", playlist_path(id)?),
            &[],
            Some(&json!({"revision": result_revision, "isActive": active})),
        )?;
        let resulting = value["revision"].as_i64().unwrap_or(result_revision);
        return Ok(Outcome::Report(if value.is_null() {
            json!({"playlist_id": id, "revision": resulting, "isActive": active})
        } else {
            value
        }));
    }
    match updated {
        Some(value) => Ok(Outcome::Report(value)),
        None => Err(CliError::input("nothing to update")),
    }
}

#[allow(clippy::too_many_arguments)]
fn update_catalog(
    client: &ApiClient,
    id: &str,
    revision: i64,
    title: Option<&str>,
    description: Option<&str>,
    clear_description: bool,
    visibility: Option<&str>,
    mql: Option<&str>,
    order: Option<&str>,
    max_tracks: Option<u32>,
    active: Option<bool>,
) -> Result<Outcome> {
    let editable = title.is_some()
        || description.is_some()
        || clear_description
        || visibility.is_some()
        || mql.is_some()
        || order.is_some()
        || max_tracks.is_some();
    if !editable && active.is_none() {
        return Err(CliError::input("nothing to update"));
    }
    let mut result_revision = revision;
    let mut updated: Option<Value> = None;
    if editable {
        let current = command::call(
            client,
            "GET",
            &format!("api/v1/admin/dynamic-playlists/{}", command::public_id(id)?),
            &[],
            None,
        )?;
        let title = match title {
            Some(title) => title.to_owned(),
            None => current["title"]
                .as_str()
                .ok_or_else(|| CliError::contract("definition metadata omitted the title"))?
                .to_owned(),
        };
        let mql = match mql {
            Some(mql) => mql.to_owned(),
            None => current["mqlQuery"]
                .as_str()
                .ok_or_else(|| CliError::contract("definition metadata omitted mqlQuery"))?
                .to_owned(),
        };
        let current_policy = &current["resultPolicy"];
        let result_policy = match (order, max_tracks) {
            (Some(order), Some(max_tracks)) => json!({"order": order, "maxTracks": max_tracks}),
            (Some(order), None) => json!({
                "order": order,
                "maxTracks": current_policy["maxTracks"].as_u64().ok_or_else(|| {
                    CliError::input("this definition has no saved result-policy cap")
                })?
            }),
            (None, Some(max_tracks)) => json!({
                "order": current_policy["order"].as_str().ok_or_else(|| {
                    CliError::input("this definition has no saved result order")
                })?,
                "maxTracks": max_tracks
            }),
            (None, None) => {
                if current_policy.is_null() {
                    return Err(CliError::input(
                        "this definition has a legacy null result policy; pass --order and --max-tracks to upgrade it",
                    ));
                }
                current_policy.clone()
            }
        };
        let description = if clear_description {
            Value::Null
        } else if let Some(description) = description {
            json!(description)
        } else {
            current["description"].clone()
        };
        let visibility =
            visibility.map_or_else(|| current["visibility"].clone(), |value| json!(value));
        let body = json!({
            "revision": revision,
            "title": title,
            "description": description,
            "visibility": visibility,
            "mqlVersion": "mql/1",
            "mqlQuery": mql,
            "resultPolicy": result_policy
        });
        let value = command::call(
            client,
            "PUT",
            &format!("api/v1/admin/dynamic-playlists/{}", command::public_id(id)?),
            &[],
            Some(&body),
        )?;
        result_revision = value["revision"].as_i64().unwrap_or(revision);
        updated = Some(value);
    }
    if let Some(active) = active {
        let value = command::call(
            client,
            "PUT",
            &format!(
                "api/v1/admin/dynamic-playlists/{}/active",
                command::public_id(id)?
            ),
            &[],
            Some(&json!({"revision": result_revision, "isActive": active})),
        )?;
        let resulting = value["revision"].as_i64().unwrap_or(result_revision);
        return Ok(Outcome::Report(if value.is_null() {
            json!({"playlist_id": id, "revision": resulting, "isActive": active})
        } else {
            value
        }));
    }
    match updated {
        Some(value) => Ok(Outcome::Report(value)),
        None => Err(CliError::input("nothing to update")),
    }
}

fn set_active(
    client: &ApiClient,
    id: &str,
    revision: i64,
    scope: Option<&str>,
    is_active: bool,
) -> Result<Outcome> {
    validate_revision(revision)?;
    let scope = Scope::parse(scope)?;
    let path = if scope.is_catalog() {
        format!(
            "api/v1/admin/dynamic-playlists/{}/active",
            command::public_id(id)?
        )
    } else {
        format!("{}/active", playlist_path(id)?)
    };
    let value = command::call(
        client,
        "PUT",
        &path,
        &[],
        Some(&json!({"revision": revision, "isActive": is_active})),
    )?;
    Ok(Outcome::Report(if value.is_null() {
        json!({"playlist_id": id, "revision": revision, "isActive": is_active})
    } else {
        value
    }))
}

fn preview(
    client: &ApiClient,
    id: Option<&str>,
    file: Option<&std::path::Path>,
    scope: Option<&str>,
    mode: Option<&str>,
    page_size: Option<u32>,
    revision: Option<i64>,
) -> Result<Outcome> {
    if let Some(page_size) = page_size {
        validate_limit(page_size)?;
    }
    match (id, file) {
        (Some(id), None) => {
            // The saved evaluation route is shared; scope only guides the
            // metadata revision read when no revision was supplied.
            let revision = match revision {
                Some(revision) => {
                    validate_revision(revision)?;
                    revision
                }
                None => {
                    let scope = Scope::parse(scope)?;
                    let metadata =
                        command::call(client, "GET", &metadata_path(scope, id)?, &[], None)?;
                    metadata["revision"].as_i64().ok_or_else(|| {
                        CliError::contract("playlist metadata omitted the revision")
                    })?
                }
            };
            let mut body = json!({"revision": revision});
            if let Some(mode) = mode {
                body["mode"] = json!(mode);
            }
            if let Some(page_size) = page_size {
                body["pageSize"] = json!(page_size);
            }
            Ok(Outcome::Report(command::call(
                client,
                "POST",
                &format!("{}/evaluations", playlist_path(id)?),
                &[],
                Some(&body),
            )?))
        }
        (None, Some(file)) => {
            if revision.is_some() {
                return Err(CliError::input(
                    "--revision applies to a saved preview, not a --file draft",
                ));
            }
            let scope = Scope::parse(scope)?;
            let document = read_bounded_json(file, DEFINITION_MAX_BYTES, "definition draft")?;
            let mut body = draft_preview_body(&document)?;
            if let Some(mode) = mode {
                body["mode"] = json!(mode);
            }
            if let Some(page_size) = page_size {
                body["pageSize"] = json!(page_size);
            }
            let path = if scope.is_catalog() {
                "api/v1/admin/dynamic-playlists/preview"
            } else {
                "api/v1/playlists/preview"
            };
            Ok(Outcome::Report(command::call(
                client,
                "POST",
                path,
                &[],
                Some(&body),
            )?))
        }
        _ => Err(CliError::input(
            "preview requires exactly one of PLAYLIST_ID or --file FILE",
        )),
    }
}

fn draft_preview_body(document: &Value) -> Result<Value> {
    let object = document
        .as_object()
        .ok_or_else(|| CliError::input("definition draft must be a JSON object"))?;
    if let Some(schema) = object.get("schema").and_then(Value::as_str)
        && schema != DEFINITION_SCHEMA
    {
        return Err(CliError::input(format!(
            "unsupported definition schema; expected {DEFINITION_SCHEMA}"
        )));
    }
    if let Some(kind) = object.get("kind").and_then(Value::as_str)
        && kind != "dynamic"
    {
        return Err(CliError::input(
            "a dynamic definition draft must have kind=dynamic",
        ));
    }
    let mut body = Map::new();
    for field in [
        "title",
        "description",
        "visibility",
        "isActive",
        "mqlVersion",
        "mqlQuery",
        "resultPolicy",
    ] {
        if let Some(value) = object.get(field) {
            body.insert(field.to_owned(), value.clone());
        }
    }
    Ok(Value::Object(body))
}

fn export(
    client: &ApiClient,
    id: &str,
    revision: Option<i64>,
    format: Option<&str>,
    scope: Option<&str>,
    out: Option<&std::path::Path>,
) -> Result<Outcome> {
    match format.unwrap_or("legacy") {
        "legacy" => {
            if scope.is_some() {
                return Err(CliError::input(
                    "--scope applies only to --format definition",
                ));
            }
            let query = match revision {
                Some(revision) => {
                    validate_revision(revision)?;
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
        "definition" => {
            let scope = Scope::parse(scope)?;
            let query = match revision {
                Some(revision) => {
                    validate_revision(revision)?;
                    vec![("revision".to_owned(), revision.to_string())]
                }
                None => Vec::new(),
            };
            let path = if scope.is_catalog() {
                format!(
                    "api/v1/admin/dynamic-playlists/{}/definition",
                    command::public_id(id)?
                )
            } else {
                format!("{}/definition", playlist_path(id)?)
            };
            let value = command::call(client, "GET", &path, &query, None)?;
            match out {
                Some(path) => {
                    command::write_value_file(path, &value, Output::Json)?;
                    Ok(Outcome::Report(json!({
                        "written": true,
                        "format": "definition",
                        "playlist_id": id,
                        "schema": value["schema"]
                    })))
                }
                None => Ok(Outcome::Report(value)),
            }
        }
        _ => Err(CliError::input("format must be legacy or definition")),
    }
}

#[allow(clippy::too_many_arguments)]
fn snapshot(
    client: &ApiClient,
    id: &str,
    evaluation: Option<&str>,
    revision: Option<i64>,
    mode: Option<&str>,
    page_size: Option<u32>,
    scope: Option<&str>,
    out: Option<&std::path::Path>,
) -> Result<Outcome> {
    if let Some(page_size) = page_size {
        validate_limit(page_size)?;
    }
    if let Some(evaluation) = evaluation {
        if revision.is_some() || mode.is_some() || page_size.is_some() {
            return Err(CliError::input(
                "--revision, --mode and --page-size apply only when building a new evaluation",
            ));
        }
        let value = command::call(
            client,
            "GET",
            &format!(
                "api/v1/playlist-evaluations/{}/snapshot",
                command::public_id(evaluation)?
            ),
            &[],
            None,
        )?;
        verify_snapshot_source(&value, id, evaluation)?;
        return snapshot_outcome(value, out, evaluation);
    }
    if revision.is_some_and(|revision| revision < 1) {
        return Err(CliError::input("revision must be at least 1"));
    }
    let scope = Scope::parse(scope)?;
    let revision = match revision {
        Some(revision) => revision,
        None => {
            let metadata = command::call(client, "GET", &metadata_path(scope, id)?, &[], None)?;
            metadata["revision"]
                .as_i64()
                .ok_or_else(|| CliError::contract("playlist metadata omitted the revision"))?
        }
    };
    let mut body = json!({
        "revision": revision,
        "mode": mode.unwrap_or("explicit")
    });
    if let Some(page_size) = page_size {
        body["pageSize"] = json!(page_size);
    }
    let opened = command::call(
        client,
        "POST",
        &format!("{}/evaluations", playlist_path(id)?),
        &[],
        Some(&body),
    )?;
    let evaluation_id = opened["evaluationId"]
        .as_str()
        .ok_or_else(|| CliError::contract("evaluation response omitted evaluationId"))?;
    let applied_mode = opened["mode"]
        .as_str()
        .unwrap_or(mode.unwrap_or("explicit"));
    let applied_cap = opened["appliedPolicy"]["maxTracks"]
        .as_u64()
        .map_or_else(|| "unknown".to_owned(), |cap| cap.to_string());
    eprintln!("built evaluation {evaluation_id} mode={applied_mode} maxTracks={applied_cap}");
    let value = command::call(
        client,
        "GET",
        &format!(
            "api/v1/playlist-evaluations/{}/snapshot",
            command::public_id(evaluation_id)?
        ),
        &[],
        None,
    )?;
    let summary = json!({
        "written": out.is_some(),
        "format": "snapshot",
        "playlist_id": id,
        "evaluation_id": evaluation_id,
        "selection_mode": value["selectionMode"].as_str().unwrap_or(mode.unwrap_or("explicit")),
        "result_policy": value["resultPolicy"].clone(),
        "result_count": value["entries"].as_array().map_or(0, Vec::len)
    });
    match out {
        Some(path) => {
            command::write_value_file(path, &value, Output::Json)?;
            Ok(Outcome::Report(summary))
        }
        None => Ok(Outcome::Report(value)),
    }
}

fn verify_snapshot_source(value: &Value, id: &str, evaluation: &str) -> Result<()> {
    if let Some(source) = value["source"]["id"].as_str()
        && !source.is_empty()
        && !source.eq_ignore_ascii_case(id)
        && !source.eq_ignore_ascii_case(evaluation)
    {
        return Err(CliError::input(
            "the evaluation snapshot belongs to a different playlist",
        ));
    }
    Ok(())
}

fn snapshot_outcome(
    value: Value,
    out: Option<&std::path::Path>,
    evaluation: &str,
) -> Result<Outcome> {
    let summary = json!({
        "written": out.is_some(),
        "format": "snapshot",
        "playlist_id": value["source"]["id"].as_str().unwrap_or(""),
        "evaluation_id": evaluation,
        "selection_mode": value["selectionMode"],
        "result_policy": value["resultPolicy"],
        "result_count": value["entries"].as_array().map_or(0, Vec::len)
    });
    match out {
        Some(path) => {
            command::write_value_file(path, &value, Output::Json)?;
            Ok(Outcome::Report(summary))
        }
        None => Ok(Outcome::Report(value)),
    }
}

struct ImportOptions<'a> {
    file: Option<&'a std::path::Path>,
    format: Option<&'a str>,
    mode: Option<&'a str>,
    scope: Option<&'a str>,
    idempotency_key: Option<&'a str>,
    playlist: Option<&'a str>,
    revision: Option<i64>,
    yes: bool,
    preview: bool,
    plan: Option<&'a str>,
    apply: bool,
    acknowledgements: &'a [String],
    source_namespace: Option<&'a str>,
    source_instance: Option<&'a str>,
    out: Option<&'a std::path::Path>,
}

fn import(client: &ApiClient, options: ImportOptions<'_>) -> Result<Outcome> {
    let format = options.format.unwrap_or("legacy");
    if let Some(plan) = options.plan {
        if !options.apply {
            return Err(CliError::input("--plan requires --apply"));
        }
        if options.file.is_some() {
            return Err(CliError::input(
                "--plan --apply does not accept an input file",
            ));
        }
        if options.preview {
            return Err(CliError::input(
                "--preview cannot be combined with --plan --apply",
            ));
        }
        return match format {
            "definition" => apply_definition_plan(client, plan, &options),
            "snapshot" => apply_snapshot_plan(client, plan, &options),
            _ => Err(CliError::input(
                "--plan --apply requires --format definition or snapshot",
            )),
        };
    }
    let file = options
        .file
        .ok_or_else(|| CliError::input("playlist import requires FILE or --plan ID --apply"))?;
    if options.apply {
        return Err(CliError::input("--apply requires --plan ID"));
    }
    match format {
        "legacy" => import_legacy(client, file, &options),
        "definition" => preview_definition_import(client, file, &options),
        "snapshot" => preview_snapshot_import(client, file, &options),
        _ => Err(CliError::input(
            "format must be legacy, definition or snapshot",
        )),
    }
}

fn import_legacy(
    client: &ApiClient,
    file: &std::path::Path,
    options: &ImportOptions<'_>,
) -> Result<Outcome> {
    if options.preview
        || !options.acknowledgements.is_empty()
        || options.source_namespace.is_some()
        || options.source_instance.is_some()
        || options.scope.is_some()
        || options.out.is_some()
    {
        return Err(CliError::input(
            "--preview/--ack/--scope/--source-namespace/--source-instance/--out apply only to the new import formats",
        ));
    }
    let mode = options
        .mode
        .ok_or_else(|| CliError::usage("legacy import requires --mode"))?;
    if mode == "copy" {
        return Err(CliError::input(
            "copy mode applies only to --format definition",
        ));
    }
    let idempotency_key = options
        .idempotency_key
        .ok_or_else(|| CliError::usage("legacy import requires --idempotency-key"))?;
    validate_idempotency_key(idempotency_key)?;
    if mode == "replace" {
        command::confirm(
            "replace all playlist occurrences",
            options.playlist.unwrap_or(""),
            options.yes,
        )?;
    }
    let document = command::read_json_file(file, LEGACY_IMPORT_MAX_BYTES)?;
    let body = import_body(
        document,
        mode,
        idempotency_key,
        options.playlist,
        options.revision,
    )?;
    Ok(Outcome::Report(command::call(
        client,
        "POST",
        "api/v1/playlists/import",
        &[],
        Some(&body),
    )?))
}

fn preview_definition_import(
    client: &ApiClient,
    file: &std::path::Path,
    options: &ImportOptions<'_>,
) -> Result<Outcome> {
    if !options.preview {
        return Err(CliError::input(
            "a definition import requires --preview, or a separate --plan ID --apply",
        ));
    }
    if options.idempotency_key.is_some() {
        return Err(CliError::input(
            "--idempotency-key applies to --plan ID --apply, not the preview",
        ));
    }
    if options.source_namespace.is_some() != options.source_instance.is_some() {
        return Err(CliError::input(
            "--source-namespace and --source-instance must be supplied together",
        ));
    }
    if let Some(namespace) = options.source_namespace {
        validate_source_part(namespace, "source namespace")?;
    }
    if let Some(instance) = options.source_instance {
        validate_source_part(instance, "source instance")?;
    }
    let scope = Scope::parse(options.scope())?;
    let mode = options.mode.unwrap_or("create");
    if !matches!(mode, "create" | "replace" | "copy") {
        return Err(CliError::input(
            "definition import mode must be create, replace or copy",
        ));
    }
    let document = command::read_json_file(file, DEFINITION_MAX_BYTES)?;
    if !document.is_object() {
        return Err(CliError::input(
            "definition import document must be a JSON object",
        ));
    }
    let native_schema = document.get("schema").and_then(Value::as_str) == Some(DEFINITION_SCHEMA);
    if !native_schema && options.source_namespace.is_none() {
        return Err(CliError::input(
            "a legacy definition document requires --source-namespace and --source-instance",
        ));
    }
    let mut body = json!({"document": document, "mode": mode});
    match mode {
        "replace" => {
            let target = options.playlist.ok_or_else(|| {
                CliError::input("definition replace requires --playlist and --revision")
            })?;
            let revision = options
                .revision
                .ok_or_else(|| CliError::input("definition replace requires --revision"))?;
            validate_revision(revision)?;
            body["targetPlaylistId"] = json!(command::public_id(target)?);
            body["revision"] = json!(revision);
        }
        "copy" => {
            if options.playlist.is_some() || options.revision.is_some() {
                return Err(CliError::input(
                    "definition copy creates a new identity and does not take a target",
                ));
            }
        }
        _ => {
            if options.playlist.is_some() || options.revision.is_some() {
                return Err(CliError::input(
                    "--playlist/--revision apply only to definition replace",
                ));
            }
        }
    }
    if let (Some(namespace), Some(instance)) = (options.source_namespace, options.source_instance) {
        body["sourceOverride"] = json!({"namespace": namespace, "instance": instance});
    }
    let path = if scope.is_catalog() {
        "api/v1/admin/dynamic-playlists/imports/preview"
    } else {
        "api/v1/playlists/definition-imports/preview"
    };
    let value = command::call(client, "POST", path, &[], Some(&body))?;
    match options.out {
        Some(path) => {
            command::write_value_file(path, &value, Output::Json)?;
            Ok(Outcome::Report(json!({
                "written": true,
                "format": "definition_import_preview"
            })))
        }
        None => Ok(Outcome::Report(value)),
    }
}

fn preview_snapshot_import(
    client: &ApiClient,
    file: &std::path::Path,
    options: &ImportOptions<'_>,
) -> Result<Outcome> {
    if !options.preview {
        return Err(CliError::input(
            "a snapshot import requires --preview, or a separate --plan ID --apply",
        ));
    }
    let scope = Scope::parse(options.scope())?;
    if scope.is_catalog() {
        return Err(CliError::input(
            "snapshot import creates a personal static playlist; --scope must be personal",
        ));
    }
    match options.mode.unwrap_or("create") {
        "create" => {}
        _ => {
            return Err(CliError::input(
                "snapshot import supports only --mode create",
            ));
        }
    }
    if options.playlist.is_some()
        || options.revision.is_some()
        || !options.acknowledgements.is_empty()
        || options.source_namespace.is_some()
        || options.source_instance.is_some()
    {
        return Err(CliError::input(
            "--playlist/--revision/--ack/--source-* do not apply to snapshot import",
        ));
    }
    let document = read_bounded_json(file, SNAPSHOT_MAX_BYTES, "snapshot")?;
    let portable = snapshot_to_user_state(&document)?;
    let mut body = json!({"document": portable});
    if let Some(key) = options.idempotency_key {
        validate_idempotency_key(key)?;
        body["idempotencyKey"] = json!(key);
    }
    let value = command::call(
        client,
        "POST",
        "api/v1/user-state/import/preview",
        &[],
        Some(&body),
    )?;
    match options.out {
        Some(path) => {
            command::write_value_file(path, &value, Output::Json)?;
            Ok(Outcome::Report(json!({
                "written": true,
                "format": "snapshot_import_preview"
            })))
        }
        None => Ok(Outcome::Report(value)),
    }
}

fn apply_definition_plan(
    client: &ApiClient,
    plan: &str,
    options: &ImportOptions<'_>,
) -> Result<Outcome> {
    let scope = Scope::parse(options.scope())?;
    let key = options
        .idempotency_key
        .ok_or_else(|| CliError::input("definition import apply requires --idempotency-key"))?;
    validate_idempotency_key(key)?;
    if options.mode.is_some() || options.playlist.is_some() || options.revision.is_some() {
        return Err(CliError::input(
            "--mode/--playlist/--revision apply only to a FILE preview",
        ));
    }
    if options.source_namespace.is_some() || options.source_instance.is_some() {
        return Err(CliError::input(
            "--source-namespace/--source-instance apply only to a FILE preview",
        ));
    }
    if options.out.is_some() {
        return Err(CliError::input(
            "--out applies only to a FILE preview, not --plan --apply",
        ));
    }
    for code in options.acknowledgements {
        validate_acknowledgement(code)?;
    }
    let path = if scope.is_catalog() {
        format!(
            "api/v1/admin/dynamic-playlists/imports/{}/apply",
            command::public_id(plan)?
        )
    } else {
        format!(
            "api/v1/playlists/definition-imports/{}/apply",
            command::public_id(plan)?
        )
    };
    let body = json!({"acknowledgements": options.acknowledgements});
    Ok(Outcome::Report(command::call_headers(
        client,
        "POST",
        &path,
        &[],
        Some(&body),
        &[("Idempotency-Key", key)],
    )?))
}

fn apply_snapshot_plan(
    client: &ApiClient,
    plan: &str,
    options: &ImportOptions<'_>,
) -> Result<Outcome> {
    let scope = Scope::parse(options.scope())?;
    if scope.is_catalog() {
        return Err(CliError::input(
            "snapshot import plans are personal; --scope must be personal",
        ));
    }
    match options.mode.unwrap_or("create") {
        "create" => {}
        _ => {
            return Err(CliError::input(
                "snapshot import supports only --mode create",
            ));
        }
    }
    if options.playlist.is_some()
        || !options.acknowledgements.is_empty()
        || options.source_namespace.is_some()
        || options.source_instance.is_some()
        || options.idempotency_key.is_some()
        || options.out.is_some()
    {
        return Err(CliError::input(
            "--playlist/--ack/--source-*/--idempotency-key/--out do not apply to snapshot apply",
        ));
    }
    let plan = command::public_id(plan)?;
    let plan_revision = match options.revision {
        Some(revision) => {
            validate_revision(revision)?;
            revision
        }
        None => {
            let detail = command::call(
                client,
                "GET",
                &format!("api/v1/user-state/imports/{plan}"),
                &[],
                None,
            )?;
            detail["plan"]["planRevision"]
                .as_i64()
                .ok_or_else(|| CliError::contract("import plan detail omitted planRevision"))?
        }
    };
    Ok(Outcome::Report(command::call(
        client,
        "POST",
        &format!("api/v1/user-state/imports/{plan}/apply"),
        &[],
        Some(&json!({"planRevision": plan_revision})),
    )?))
}

impl ImportOptions<'_> {
    fn scope(&self) -> Option<&str> {
        self.scope
    }
}

fn snapshot_to_user_state(document: &Value) -> Result<Value> {
    let schema = document
        .get("schema")
        .and_then(Value::as_str)
        .ok_or_else(|| CliError::input("snapshot document is missing schema"))?;
    if schema != SNAPSHOT_SCHEMA {
        return Err(CliError::input(format!(
            "unsupported snapshot schema; expected {SNAPSHOT_SCHEMA}"
        )));
    }
    if document.get("kind").and_then(Value::as_str) != Some("static") {
        return Err(CliError::input("snapshot kind must be static"));
    }
    let source = document
        .get("source")
        .and_then(Value::as_object)
        .ok_or_else(|| CliError::input("snapshot document is missing source"))?;
    let namespace = snapshot_text(source.get("namespace"), "source namespace", 200)?;
    let instance = snapshot_text(source.get("instance"), "source instance", 200)?;
    let evaluation_id = snapshot_text(document.get("evaluationId"), "evaluationId", 200)?;
    let exported_at_millis = document
        .get("exportedAtMillis")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let entries = document
        .get("entries")
        .and_then(Value::as_array)
        .ok_or_else(|| CliError::input("snapshot document is missing entries"))?;
    if entries.len() > MAX_SNAPSHOT_ENTRIES {
        return Err(CliError::input(format!(
            "a snapshot may contain at most {MAX_SNAPSHOT_ENTRIES} entries"
        )));
    }
    let mut ordered: Vec<(u64, Value)> = Vec::with_capacity(entries.len());
    let mut ordinals = HashSet::new();
    for entry in entries {
        let ordinal = entry
            .get("ordinal")
            .and_then(Value::as_u64)
            .ok_or_else(|| CliError::input("snapshot entry is missing ordinal"))?;
        if ordinal == 0 || !ordinals.insert(ordinal) {
            return Err(CliError::input(
                "snapshot entry ordinals must be unique positive integers",
            ));
        }
        let track = entry
            .get("track")
            .and_then(Value::as_object)
            .ok_or_else(|| CliError::input("snapshot entry is missing its Track reference"))?;
        let track_namespace = snapshot_text(track.get("namespace"), "Track namespace", 200)?;
        let track_instance = snapshot_text(track.get("instance"), "Track instance", 200)?;
        let track_id = snapshot_text(track.get("id"), "Track id", 200)?;
        let legacy_ref = format!("{track_namespace}\u{1f}{track_instance}\u{1f}{track_id}");
        if legacy_ref.len() > LEGACY_REFERENCE_MAX_BYTES {
            return Err(CliError::input(
                "snapshot Track reference exceeds the 300-byte portable reference bound",
            ));
        }
        let mut reference = Map::new();
        reference.insert("legacyRef".to_owned(), json!(legacy_ref));
        if let Some(title) = track.get("capturedTitle").and_then(Value::as_str)
            && !title.trim().is_empty()
            && title.chars().count() <= 1_000
        {
            reference.insert("title".to_owned(), json!(title));
        }
        if let Some(artist) = track.get("artist").and_then(Value::as_str)
            && !artist.trim().is_empty()
        {
            reference.insert("artist".to_owned(), json!(artist));
        }
        if let Some(duration) = track.get("capturedDurationMillis").and_then(Value::as_i64)
            && duration >= 0
        {
            reference.insert("durationMs".to_owned(), json!(duration));
        }
        ordered.push((ordinal, json!({"track": Value::Object(reference)})));
    }
    ordered.sort_by_key(|(ordinal, _)| *ordinal);
    let entries: Vec<Value> = ordered.into_iter().map(|(_, entry)| entry).collect();
    let title: String = format!(
        "Imported snapshot {}",
        evaluation_id.chars().take(8).collect::<String>()
    );
    let playlist = json!({
        "id": format!("melodee-snapshot:{evaluation_id}"),
        "title": title,
        "kind": "static",
        "visibility": "private",
        "entries": entries
    });
    Ok(json!({
        "schema": USER_STATE_SCHEMA,
        "source": {
            "namespace": namespace,
            "instance": instance,
            "exportedAtMillis": exported_at_millis
        },
        "playlists": [playlist]
    }))
}

fn snapshot_text(value: Option<&Value>, what: &str, max: usize) -> Result<String> {
    let text = value
        .and_then(Value::as_str)
        .ok_or_else(|| CliError::input(format!("{what} must be a string")))?;
    if text.trim().is_empty() || text.chars().count() > max || text.chars().any(char::is_control) {
        return Err(CliError::input(format!(
            "{what} must be 1–{max} characters without control characters"
        )));
    }
    Ok(text.to_owned())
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
        let raw_entries = document["entries"].as_array().ok_or_else(|| {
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

fn metadata_path(scope: Scope, id: &str) -> Result<String> {
    if scope.is_catalog() {
        Ok(format!(
            "api/v1/admin/dynamic-playlists/{}",
            command::public_id(id)?
        ))
    } else {
        Ok(format!(
            "api/v1/playlists/{}/metadata",
            command::public_id(id)?
        ))
    }
}

fn entry_path(playlist: &str, entry: &str) -> Result<String> {
    Ok(format!(
        "api/v1/playlists/{}/entries/{}",
        command::public_id(playlist)?,
        command::public_id(entry)?
    ))
}

fn read_bounded_json(path: &std::path::Path, limit: u64, what: &str) -> Result<Value> {
    let metadata =
        std::fs::symlink_metadata(path).map_err(|_| CliError::io(format!("cannot read {what}")))?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(CliError::io(format!(
            "{what} must be a regular file within its size bound"
        )));
    }
    let bytes = std::fs::read(path).map_err(|_| CliError::io(format!("cannot read {what}")))?;
    serde_json::from_slice(&bytes).map_err(|error| {
        CliError::input(format!(
            "{what} is not valid JSON (line {}, column {})",
            error.line(),
            error.column()
        ))
    })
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

fn validate_max_tracks(max_tracks: u32) -> Result<()> {
    if !(1..=1_000).contains(&max_tracks) {
        return Err(CliError::input("max-tracks must be between 1 and 1000"));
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

fn validate_search(value: &str) -> Result<()> {
    if value.chars().count() > 200 || value.chars().any(char::is_control) {
        return Err(CliError::input(
            "search text must be at most 200 characters without control characters",
        ));
    }
    Ok(())
}

fn validate_idempotency_key(value: &str) -> Result<&str> {
    if value.trim().is_empty() || value.len() > 200 || value.chars().any(char::is_control) {
        return Err(CliError::input("idempotency key must be 1–200 characters"));
    }
    Ok(value)
}

fn validate_acknowledgement(value: &str) -> Result<()> {
    if value.trim().is_empty() || value.len() > 200 || value.chars().any(char::is_control) {
        return Err(CliError::input(
            "acknowledgement codes must be 1–200 characters",
        ));
    }
    Ok(())
}

fn validate_source_part(value: &str, what: &str) -> Result<()> {
    if value.trim().is_empty() || value.chars().count() > 200 || value.chars().any(char::is_control)
    {
        return Err(CliError::input(format!(
            "{what} must be 1–200 characters without control characters"
        )));
    }
    Ok(())
}

fn generated_idempotency_key() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!(
        "{:x}",
        Sha256::digest(
            format!(
                "{nanos}:{}:{counter}:melodee-cli-definition-create",
                std::process::id()
            )
            .as_bytes()
        )
    )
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
