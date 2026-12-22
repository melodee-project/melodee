//! `OpenSubsonic` 1.16.1 compatibility adapter (S5-01).
//!
//! The adapter translates protocol requests into the shared canonical services and
//! queries. It never creates a second catalog, listener store or playlist model.
//! Authentication uses revocable per-device credentials created through the native
//! API: `apiKey=<secret>` or `u=<account>&p=<secret>` (optionally `enc:` hex).
//! `t`/`s` token auth is not offered because Melodee stores only a digest and cannot
//! verify `md5(secret+salt)` without the cleartext secret; the capability matrix
//! states this explicitly.

#![allow(clippy::implicit_hasher)] // protocol parameter maps are small and exact

use std::collections::HashMap;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use melodee_domain::ids::TrackId;
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::{
    CompletionStatus, ListeningEvent, PlaybackEventKey, PlaybackSource, Qualification, Timestamp,
    qualify_play,
};
use serde_json::{Value, json};
use sqlx::types::Uuid;
use sqlx::{PgPool, Row};

use crate::http::AppState;
use crate::store::StoreError;
use crate::store::compat::{self, CompatIdentity};
use crate::store::now_playing::{self, NewPresence};
use crate::store::playlists::{self, ConcertInfo, NewPlaylist, PlaylistKind, Visibility};
use crate::store::reporting::{self, NewListeningEvent};

/// Protocol version advertised in every envelope.
pub const PROTOCOL_VERSION: &str = "1.16.1";
/// Page-size bound for adapter responses.
const MAX_PAGE: i64 = 500;

/// Format requested by `f`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Json,
    Xml,
}

/// A protocol fault rendered in the requested format.
#[derive(Debug, Clone)]
struct Fault {
    code: u16,
    message: String,
}

impl Fault {
    fn auth(message: &str) -> Self {
        Self {
            code: 40,
            message: message.to_owned(),
        }
    }

    fn missing(name: &str) -> Self {
        Self {
            code: 10,
            message: format!("required parameter {name} is missing"),
        }
    }

    fn not_found(entity: &str) -> Self {
        Self {
            code: 70,
            message: format!("{entity} not found"),
        }
    }

    fn unsupported(message: impl Into<String>) -> Self {
        Self {
            code: 0,
            message: message.into(),
        }
    }

    fn generic(message: impl Into<String>) -> Self {
        Self {
            code: 0,
            message: message.into(),
        }
    }
}

impl From<StoreError> for Fault {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::NotFound => Self::not_found("object"),
            StoreError::InvalidInput(message) => Self::generic(message),
            StoreError::InvalidState {
                entity: "playlist",
                ref state,
            } if state == "dynamic" => {
                Self::unsupported("operation not supported for a dynamic playlist")
            }
            other => Self::generic(other.to_string()),
        }
    }
}

impl From<crate::playlist::evaluation::SessionError> for Fault {
    fn from(error: crate::playlist::evaluation::SessionError) -> Self {
        use crate::playlist::evaluation::SessionError;
        match error {
            SessionError::NotFound | SessionError::Inactive => Self::not_found("playlist"),
            SessionError::PolicyRequired => {
                Self::unsupported("result policy required for this dynamic playlist")
            }
            SessionError::Forbidden => Self::auth("playlist is not accessible"),
            SessionError::Building => Self::generic("playlist evaluation is still building; retry"),
            SessionError::Expired => {
                Self::generic("playlist evaluation expired; reopen the playlist")
            }
            SessionError::PrivacyChanged => {
                Self::generic("community rating consent changed; reopen the playlist")
            }
            SessionError::DefinitionChanged => {
                Self::generic("playlist definition changed; reopen the playlist")
            }
            SessionError::Timeout => Self::generic("playlist evaluation timed out; retry"),
            other => Self::generic(other.to_string()),
        }
    }
}

impl From<crate::artwork::ArtworkError> for Fault {
    fn from(error: crate::artwork::ArtworkError) -> Self {
        match error {
            crate::artwork::ArtworkError::Store(error) => Self::from(error),
            other => Self::generic(other.to_string()),
        }
    }
}

fn now() -> Timestamp {
    Timestamp::from_millis(crate::http::api::system_now_ms())
}

fn page(params: &HashMap<String, String>, key: &str, default: i64) -> i64 {
    params
        .get(key)
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(default)
        .clamp(0, MAX_PAGE)
}

/// Normalize a client search term into a bounded `LIKE` pattern over the
/// catalog's stored normalized key columns.
///
/// The usable trigram/prefix indexes cover `name_key` and `title_key`, not the
/// display columns, so the predicate must use the normalized key. The query is
/// normalized first (so full-width and case variants match) and then `LIKE`
/// metacharacters are escaped so user text stays literal.
fn search_pattern(query: &str) -> String {
    match melodee_domain::text::search_key(query) {
        Some(key) => {
            let escaped = key
                .as_str()
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            format!("%{escaped}%")
        }
        // Over-long input has no derivable key; match nothing rather than all.
        None => "\u{7}".to_owned(),
    }
}

fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn write_element(out: &mut String, name: &str, value: &Value) {
    match value {
        Value::Null => {}
        Value::Array(items) => {
            for item in items {
                write_element(out, name, item);
            }
        }
        Value::Object(map) => {
            out.push('<');
            out.push_str(name);
            out.push('>');
            for (child, child_value) in map {
                write_element(out, child, child_value);
            }
            out.push_str("</");
            out.push_str(name);
            out.push('>');
        }
        Value::String(text) => {
            out.push('<');
            out.push_str(name);
            out.push('>');
            out.push_str(&escape_xml(text));
            out.push_str("</");
            out.push_str(name);
            out.push('>');
        }
        Value::Number(number) => {
            out.push('<');
            out.push_str(name);
            out.push('>');
            out.push_str(&number.to_string());
            out.push_str("</");
            out.push_str(name);
            out.push('>');
        }
        Value::Bool(value) => {
            out.push('<');
            out.push_str(name);
            out.push('>');
            out.push_str(if *value { "true" } else { "false" });
            out.push_str("</");
            out.push_str(name);
            out.push('>');
        }
    }
}

fn xml_envelope(payload: &Value) -> String {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <subsonic-response xmlns=\"http://subsonic.org/restapi\" status=\"ok\" \
         version=\"{PROTOCOL_VERSION}\" type=\"melodee\" \
         serverVersion=\"{}\" openSubsonic=\"true\">",
        env!("CARGO_PKG_VERSION")
    );
    if let Value::Object(map) = payload {
        for (key, value) in map {
            write_element(&mut out, key, value);
        }
    }
    out.push_str("</subsonic-response>");
    out
}

fn success(payload: Value, format: Format) -> Response {
    let body = match format {
        Format::Json => json!({ "subsonic-response": envelope_object(payload) }).to_string(),
        Format::Xml => xml_envelope(&payload),
    };
    let content_type = match format {
        Format::Json => "application/json; charset=utf-8",
        Format::Xml => "application/xml; charset=utf-8",
    };
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, HeaderValue::from_static(content_type))],
        body,
    )
        .into_response()
}

fn envelope_object(payload: Value) -> Value {
    let mut root = json!({
        "status": "ok",
        "version": PROTOCOL_VERSION,
        "type": "melodee",
        "serverVersion": env!("CARGO_PKG_VERSION"),
        "openSubsonic": true,
    });
    if let (Value::Object(root), Value::Object(payload)) = (&mut root, payload) {
        for (key, value) in payload {
            root.insert(key, value);
        }
    }
    root
}

fn failure(fault: &Fault, format: Format) -> Response {
    let body = match format {
        Format::Json => json!({
            "subsonic-response": {
                "status": "failed",
                "version": PROTOCOL_VERSION,
                "type": "melodee",
                "serverVersion": env!("CARGO_PKG_VERSION"),
                "openSubsonic": true,
                "error": { "code": fault.code, "message": fault.message },
            }
        })
        .to_string(),
        Format::Xml => format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
             <subsonic-response xmlns=\"http://subsonic.org/restapi\" status=\"failed\" \
             version=\"{PROTOCOL_VERSION}\" type=\"melodee\" \
             serverVersion=\"{}\" openSubsonic=\"true\">\
             <error code=\"{}\" message=\"{}\"/></subsonic-response>",
            env!("CARGO_PKG_VERSION"),
            fault.code,
            escape_xml(&fault.message)
        ),
    };
    let content_type = match format {
        Format::Json => "application/json; charset=utf-8",
        Format::Xml => "application/xml; charset=utf-8",
    };
    let status = match fault.code {
        40 | 50 => StatusCode::UNAUTHORIZED,
        _ => StatusCode::OK,
    };
    (
        status,
        [(header::CONTENT_TYPE, HeaderValue::from_static(content_type))],
        body,
    )
        .into_response()
}

fn hex_decode(value: &str) -> Option<String> {
    if !value.len().is_multiple_of(2) {
        return None;
    }
    let bytes = (0..value.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&value[index..index + 2], 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok()
}

async fn authenticate(
    pool: &PgPool,
    params: &HashMap<String, String>,
) -> Result<CompatIdentity, Fault> {
    if params.contains_key("t") || params.contains_key("s") {
        return Err(Fault::auth(
            "token authentication is not supported; use apiKey or p with a compatibility credential",
        ));
    }
    let username = params.get("u");
    let secret = if let Some(api_key) = params.get("apiKey") {
        api_key.trim().to_owned()
    } else {
        match (username, params.get("p")) {
            (Some(_), Some(password)) => {
                let password = password.trim();
                if let Some(encoded) = password.strip_prefix("enc:") {
                    hex_decode(encoded).ok_or_else(|| Fault::auth("invalid encoded password"))?
                } else {
                    password.to_owned()
                }
            }
            _ => {
                return Err(Fault::auth("credentials are required (apiKey, or u and p)"));
            }
        }
    };
    let identity = compat::authenticate(pool, "subsonic", &secret, now())
        .await
        .map_err(Fault::from)?
        .ok_or_else(|| Fault::auth("wrong username or password"))?;
    if let Some(username) = username {
        let expected = PublicId::<kind::Account>::from_uuid(identity.account).to_hyphenated();
        if !username.eq_ignore_ascii_case(&expected) {
            return Err(Fault::auth("wrong username or password"));
        }
    }
    Ok(identity)
}

/// Merge form-encoded `POST` parameters into the query map.
///
/// Query parameters win on collision. The body is parsed only when it looks
/// form-encoded, so a JSON body or an empty body is left untouched.
fn merge_form_body(params: &mut HashMap<String, String>, headers: &HeaderMap, body: &[u8]) {
    if body.is_empty() {
        return;
    }
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let declared_form = content_type.starts_with("application/x-www-form-urlencoded");
    let looks_form = !declared_form && !content_type.contains("json") && body.contains(&b'=');
    if !declared_form && !looks_form {
        return;
    }
    for (key, value) in form_urlencoded::parse(body) {
        params
            .entry(key.into_owned())
            .or_insert_with(|| value.into_owned());
    }
}

/// Whether a `scrobble` request is a completed-play submission.
///
/// The protocol default is `true`; only an explicit falsey value selects the
/// "now playing" presence notification. Accept the common falsey spellings and
/// ignore case so a client that sends `False` or `0` is not silently recorded as
/// a completed play with a now-playing session that is immediately cleared.
#[must_use]
fn is_completed_submission(value: Option<&String>) -> bool {
    value.is_none_or(|raw| {
        !matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "false" | "0" | "no"
        )
    })
}

/// Single dispatch point for every `/rest/{operation}` request.
///
/// `OpenSubsonic` clients are not consistent about where they place parameters:
/// many send every operation as a form-encoded `POST` body instead of a query
/// string. Query parameters win when both are present, and a request without a
/// form body (every `GET`, or a JSON body) is unchanged.
pub async fn handle(
    State(state): State<AppState>,
    Path(operation): Path<String>,
    Query(mut params): Query<HashMap<String, String>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    merge_form_body(&mut params, &headers, &body);
    let format = match params.get("f").map(String::as_str) {
        Some("json") => Format::Json,
        _ => Format::Xml,
    };
    let Some(api) = state.api().cloned() else {
        return failure(&Fault::generic("native API is not configured"), format);
    };
    let operation = operation
        .strip_suffix(".view")
        .unwrap_or(&operation)
        .to_ascii_lowercase();
    let identity = match authenticate(api.pool(), &params).await {
        Ok(identity) => identity,
        Err(fault) => return failure(&fault, format),
    };
    match dispatch(&api, &identity, &operation, &params, &headers, format).await {
        Ok(response) => response,
        Err(fault) => failure(&fault, format),
    }
}

async fn account_key(pool: &PgPool, account: Uuid) -> Result<i64, Fault> {
    let row: Option<(i64,)> = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
        .bind(account)
        .fetch_optional(pool)
        .await
        .map_err(|error| Fault::from(StoreError::Database(error)))?;
    row.map(|(id,)| id)
        .ok_or_else(|| Fault::auth("account not found"))
}

fn text(row: &sqlx::postgres::PgRow, name: &str) -> String {
    row.try_get::<Option<String>, _>(name)
        .ok()
        .flatten()
        .unwrap_or_default()
}

fn opt_text(row: &sqlx::postgres::PgRow, name: &str) -> Option<String> {
    row.try_get::<Option<String>, _>(name).ok().flatten()
}

fn uuid_text(row: &sqlx::postgres::PgRow, name: &str) -> Option<String> {
    row.try_get::<Option<Uuid>, _>(name)
        .ok()
        .flatten()
        .map(|value| value.hyphenated().to_string())
}

fn song_json(row: &sqlx::postgres::PgRow) -> Value {
    let duration = row
        .try_get::<Option<i64>, _>("duration_ms")
        .ok()
        .flatten()
        .unwrap_or(0)
        / 1000;
    let track_id = uuid_text(row, "track_id");
    // OpenSubsonic song covers conventionally resolve to the Album cover. Using
    // the Release public id also keeps the value requestable by `getCoverArt`
    // even when the Track itself has no artwork.
    let cover = uuid_text(row, "release_id");
    let starred = row
        .try_get::<Option<bool>, _>("starred")
        .ok()
        .flatten()
        .unwrap_or(false);
    let rating = row
        .try_get::<Option<i16>, _>("rating")
        .ok()
        .flatten()
        .unwrap_or(0);
    let mut song = json!({
        "id": track_id,
        "isDir": false,
        "title": text(row, "title"),
        "album": text(row, "release_title"),
        "artist": text(row, "artist_name"),
        "track": row.try_get::<Option<i32>, _>("position").ok().flatten().unwrap_or(0),
        "year": row.try_get::<Option<i32>, _>("year").ok().flatten().unwrap_or(0),
        "genre": opt_text(row, "genre"),
        "coverArt": cover,
        "size": row.try_get::<Option<i64>, _>("byte_size").ok().flatten().unwrap_or(0),
        "contentType": opt_text(row, "media_format").map(|format| format!("audio/{format}")),
        "suffix": opt_text(row, "media_format"),
        "duration": duration,
        "type": "music",
        "isVideo": false,
        "userRating": rating,
    });
    if starred {
        song["starred"] = json!(opt_text(row, "favorited_at"));
    }
    if let Some(album) = uuid_text(row, "release_id") {
        song["albumId"] = json!(album);
    }
    if let Some(artist) = uuid_text(row, "artist_id") {
        song["artistId"] = json!(artist);
    }
    song
}

const SONG_SELECT: &str = "SELECT t.public_id AS track_id, t.title, \
     m.duration_ms, m.byte_size, m.media_format, \
     r.public_id AS release_id, r.title AS release_title, r.original_year AS year, \
     ar.public_id AS artist_id, ar.display_name AS artist_name, mbr.position, \
     (SELECT g.name FROM track_genre tg JOIN genre g ON g.id = tg.genre_id \
       WHERE tg.track_id = t.id ORDER BY g.name LIMIT 1) AS genre, \
     (f.track_id IS NOT NULL) AS starred, \
     (EXTRACT(EPOCH FROM f.favorited_at) * 1000)::bigint::text AS favorited_at, \
     tr.rating \
     FROM track t \
     LEFT JOIN LATERAL (SELECT mbr.* FROM release_membership mbr \
                         WHERE mbr.track_id = t.id ORDER BY mbr.release_id, mbr.position \
                         LIMIT 1) mbr ON TRUE \
     LEFT JOIN release r ON r.id = mbr.release_id \
     LEFT JOIN artist ar ON ar.id = r.main_artist_id \
     LEFT JOIN media_asset m ON m.id = t.preferred_asset_id \
     LEFT JOIN track_favorite f ON f.track_id = t.id AND f.account_id = $1 \
     LEFT JOIN track_rating tr ON tr.track_id = t.id AND tr.account_id = $1 \
     WHERE t.retired_at IS NULL";

async fn songs_by_ids(pool: &PgPool, account: i64, ids: &[Uuid]) -> Result<Vec<Value>, Fault> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let query = format!("{SONG_SELECT} AND t.public_id = ANY($2)");
    let rows = sqlx::query(sqlx::AssertSqlSafe(query))
        .bind(account)
        .bind(ids)
        .fetch_all(pool)
        .await
        .map_err(|error| Fault::from(StoreError::Database(error)))?;
    let by_id: HashMap<String, Value> = rows
        .iter()
        .map(|row| {
            let id = uuid_text(row, "track_id").unwrap_or_default();
            (id, song_json(row))
        })
        .collect();
    Ok(ids
        .iter()
        .filter_map(|id| by_id.get(&id.to_string()).cloned())
        .collect())
}

fn album_json(row: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": uuid_text(row, "release_id"),
        "name": text(row, "title"),
        "artist": text(row, "artist_name"),
        "artistId": uuid_text(row, "artist_id"),
        "songCount": row.try_get::<i64, _>("song_count").unwrap_or(0),
        "duration": row.try_get::<i64, _>("duration_seconds").unwrap_or(0),
        "created": opt_text(row, "created"),
        "year": row.try_get::<Option<i32>, _>("year").ok().flatten().unwrap_or(0),
        // The Release public id is the requestable cover identity; `getCoverArt`
        // resolves it to the current artwork or the built-in placeholder.
        "coverArt": uuid_text(row, "release_id"),
    })
}

const ALBUM_SELECT: &str = "SELECT r.public_id AS release_id, r.title, r.original_year AS year, \
     ar.public_id AS artist_id, ar.display_name AS artist_name, \
     (SELECT count(*)::bigint FROM release_membership mbr WHERE mbr.release_id = r.id) AS song_count, \
     (SELECT COALESCE(sum(m.duration_ms), 0)::bigint / 1000 FROM release_membership mbr \
        JOIN media_asset m ON m.id = (SELECT preferred_asset_id FROM track WHERE id = mbr.track_id) \
        WHERE mbr.release_id = r.id) AS duration_seconds, \
     (EXTRACT(EPOCH FROM r.created_at) * 1000)::bigint::text AS created \
     FROM release r LEFT JOIN artist ar ON ar.id = r.main_artist_id \
     WHERE r.retired_at IS NULL";

async fn albums_by_ids(pool: &PgPool, ids: &[Uuid]) -> Result<Vec<Value>, Fault> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let query = format!("{ALBUM_SELECT} AND r.public_id = ANY($1)");
    let rows = sqlx::query(sqlx::AssertSqlSafe(query))
        .bind(ids)
        .fetch_all(pool)
        .await
        .map_err(|error| Fault::from(StoreError::Database(error)))?;
    Ok(rows.iter().map(album_json).collect())
}

fn artist_json(row: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": uuid_text(row, "artist_id"),
        "name": text(row, "display_name"),
        "albumCount": row.try_get::<i64, _>("album_count").unwrap_or(0),
        // The Artist public id is the requestable cover identity; the route
        // returns the Artist image or the built-in placeholder.
        "coverArt": uuid_text(row, "artist_id"),
    })
}

/// Complete, ordered Artist enumeration grouped into `OpenSubsonic` index groups.
///
/// `getArtists` has no paging parameter, so the adapter returns every
/// non-retired Artist exactly once in normalized-key order. There is no
/// alphabetical rank cap: a client-visible Artist is always present at its
/// position. Memory is O(Artists), which the protocol response itself requires.
async fn artist_indexes(pool: &PgPool) -> Result<Vec<Value>, Fault> {
    let rows = sqlx::query(
        "SELECT ar.public_id AS artist_id, ar.display_name, \
                (SELECT count(*)::bigint FROM release r2 WHERE r2.main_artist_id = ar.id \
                  AND r2.retired_at IS NULL) AS album_count \
         FROM artist ar WHERE ar.retired_at IS NULL AND ar.kind <> 'system' \
         ORDER BY ar.name_key, ar.id",
    )
    .fetch_all(pool)
    .await
    .map_err(|error| Fault::from(StoreError::Database(error)))?;
    let mut indexes: Vec<(String, Vec<Value>)> = Vec::new();
    for row in &rows {
        let name = text(row, "display_name");
        let letter = name
            .chars()
            .next()
            .map(|ch| ch.to_uppercase().to_string())
            .filter(|value| value.chars().all(char::is_alphanumeric))
            .unwrap_or_else(|| "#".to_owned());
        if let Some((_, artists)) = indexes.iter_mut().find(|(key, _)| *key == letter) {
            artists.push(artist_json(row));
        } else {
            indexes.push((letter, vec![artist_json(row)]));
        }
    }
    Ok(indexes
        .into_iter()
        .map(|(name, artist)| json!({ "name": name, "artist": artist }))
        .collect())
}

async fn playlist_json(
    pool: &PgPool,
    account: Uuid,
    account_key: i64,
    summary: &playlists::PlaylistSummary,
) -> Result<Value, Fault> {
    if summary.kind == PlaylistKind::Dynamic {
        let actor = crate::playlist::authorization::Actor {
            account: PublicId::<kind::Account>::from_uuid(account),
            account_key,
            admin_catalog: false,
            scopes: None,
        };
        let evaluation = crate::playlist::evaluation::compat_saved(
            pool,
            &actor,
            i64::try_from(now().as_millis()).unwrap_or(i64::MAX),
            summary.public_id,
            "explicit",
            true,
        )
        .await
        .map_err(Fault::from)?
        .ok_or_else(|| Fault::not_found("playlist"))?;
        let ids: Vec<Uuid> = evaluation
            .items
            .iter()
            .map(|item| item.track.as_uuid())
            .collect();
        let songs = songs_by_ids(pool, account_key, &ids).await?;
        let by_track: std::collections::HashMap<Uuid, Value> =
            ids.iter().copied().zip(songs.iter().cloned()).collect();
        let entries: Vec<Value> = evaluation
            .items
            .iter()
            .map(|item| {
                let mut song = by_track
                    .get(&item.track.as_uuid())
                    .cloned()
                    .unwrap_or_else(|| {
                        json!({
                            "id": item.track.to_hyphenated(),
                            "title": item.title,
                            "isDir": false,
                            "duration": item.duration_ms.unwrap_or(0) / 1000,
                        })
                    });
                song["id"] = json!(item.track.to_hyphenated());
                song["title"] = json!(item.title);
                song
            })
            .collect();
        let duration: i64 = entries
            .iter()
            .map(|song| song["duration"].as_i64().unwrap_or(0))
            .sum();
        return Ok(json!({
            "id": summary.public_id.to_hyphenated(),
            "name": summary.title,
            "comment": summary.description,
            "owner": summary.owner.to_hyphenated(),
            "public": matches!(summary.visibility, Visibility::Public),
            "songCount": entries.len(),
            "duration": duration,
            "created": summary.updated_at_ms,
            "changed": summary.updated_at_ms,
            "entry": entries,
        }));
    }
    let detail = playlists::detail(pool, account, summary.public_id)
        .await
        .map_err(Fault::from)?
        .ok_or_else(|| Fault::not_found("playlist"))?;
    let ids: Vec<Uuid> = detail
        .entries
        .iter()
        .map(|entry| entry.track.as_uuid())
        .collect();
    let songs = songs_by_ids(pool, account_key, &ids).await?;
    json!({
        "id": summary.public_id.to_hyphenated(),
        "name": summary.title,
        "comment": summary.description,
        "owner": summary.owner.to_hyphenated(),
        "public": matches!(summary.visibility, Visibility::Public),
        "songCount": summary.entry_count,
        "duration": songs.iter().map(|song| song["duration"].as_i64().unwrap_or(0)).sum::<i64>(),
        "created": summary.updated_at_ms,
        "changed": summary.updated_at_ms,
        "entry": detail.entries.iter().zip(songs.iter()).map(|(entry, song)| {
            let mut value = song.clone();
            value["id"] = json!(entry.track.to_hyphenated());
            value["title"] = json!(entry.title);
            value
        }).collect::<Vec<_>>(),
    })
    .pipe(Ok)
}

trait Pipe: Sized {
    fn pipe<T>(self, function: impl FnOnce(Self) -> T) -> T {
        function(self)
    }
}
impl<T> Pipe for T {}

#[allow(clippy::too_many_lines)] // one protocol dispatch table
async fn dispatch(
    api: &crate::http::api::NativeApi,
    identity: &CompatIdentity,
    operation: &str,
    params: &HashMap<String, String>,
    headers: &HeaderMap,
    format: Format,
) -> Result<Response, Fault> {
    let _ = identity;
    let pool = api.pool();
    let account = identity.account;
    let key = account_key(pool, account).await?;
    let empty = json!({});
    match operation {
        "ping" => {}
        "getlicense" => return Ok(success(json!({"license": {"valid": true}}), format)),
        "getopensubsonicextensions" => {
            return Ok(success(
                json!({"openSubsonicExtensions": [
                    {"name": "apiKeyAuthentication", "versions": [1]}
                ]}),
                format,
            ));
        }
        "getuser" => {
            let username = PublicId::<kind::Account>::from_uuid(account).to_hyphenated();
            return Ok(success(
                json!({"user": {
                    "username": username,
                    "email": "",
                    "scrobblingEnabled": true,
                    "adminRole": false,
                    "settingsRole": false,
                    "downloadRole": false,
                    "uploadRole": false,
                    "playlistRole": true,
                    "coverArtRole": false,
                    "commentRole": false,
                    "podcastRole": false,
                    "streamRole": true,
                    "jukeboxRole": false,
                    "shareRole": false,
                }}),
                format,
            ));
        }
        "getmusicfolders" => {
            return Ok(success(
                json!({"musicFolders": {"musicFolder": [{"id": 1, "name": "Melodee"}]}}),
                format,
            ));
        }
        "getartists" => {
            let indexes = artist_indexes(pool).await?;
            return Ok(success(
                json!({"artists": {
                    "ignoredArticles": "The El La Los Las Le Les",
                    "index": indexes,
                }}),
                format,
            ));
        }
        "getindexes" => {
            let indexes = artist_indexes(pool).await?;
            return Ok(success(
                json!({"indexes": {
                    "ignoredArticles": "The El La Los Las Le Les",
                    "lastModified": now().as_millis(),
                    "shortcut": [],
                    "index": indexes,
                }}),
                format,
            ));
        }
        "getartist" => {
            let Some(raw) = params.get("id") else {
                return Err(Fault::missing("id"));
            };
            let artist =
                PublicId::<kind::Artist>::parse(raw).map_err(|_| Fault::not_found("artist"))?;
            let row = sqlx::query(
                "SELECT ar.public_id AS artist_id, ar.display_name, \
                        (SELECT count(*)::bigint FROM release r2 WHERE r2.main_artist_id = ar.id \
                          AND r2.retired_at IS NULL) AS album_count \
                 FROM artist ar WHERE ar.public_id = $1 \
                   AND ar.retired_at IS NULL AND ar.kind <> 'system'",
            )
            .bind(artist.as_uuid())
            .fetch_optional(pool)
            .await
            .map_err(|error| Fault::from(StoreError::Database(error)))?;
            let Some(row) = row else {
                return Err(Fault::not_found("artist"));
            };
            let albums = sqlx::query(sqlx::AssertSqlSafe(format!(
                "{ALBUM_SELECT} AND r.main_artist_id = (SELECT id FROM artist WHERE public_id = $1) \
                 ORDER BY r.original_year NULLS LAST, r.title_key, r.id"
            )))
            .bind(artist.as_uuid())
            .fetch_all(pool)
            .await
            .map_err(|error| Fault::from(StoreError::Database(error)))?;
            let mut artist_value = artist_json(&row);
            artist_value["album"] = json!(albums.iter().map(album_json).collect::<Vec<_>>());
            return Ok(success(json!({"artist": artist_value}), format));
        }
        "getalbum" => {
            let Some(raw) = params.get("id") else {
                return Err(Fault::missing("id"));
            };
            let release =
                PublicId::<kind::Release>::parse(raw).map_err(|_| Fault::not_found("album"))?;
            let album = albums_by_ids(pool, &[release.as_uuid()]).await?;
            let Some(mut album) = album.into_iter().next() else {
                return Err(Fault::not_found("album"));
            };
            let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
                "{SONG_SELECT} AND r.public_id = $2 ORDER BY mbr.disc_number, mbr.position, t.id"
            )))
            .bind(key)
            .bind(release.as_uuid())
            .fetch_all(pool)
            .await
            .map_err(|error| Fault::from(StoreError::Database(error)))?;
            album["song"] = json!(rows.iter().map(song_json).collect::<Vec<_>>());
            return Ok(success(json!({"album": album}), format));
        }
        "getalbumlist2" => {
            let kind = params.get("type").map_or("newest", String::as_str);
            let size = page(params, "size", 50).clamp(1, MAX_PAGE);
            let offset = page(params, "offset", 0);
            let order = match kind {
                "alphabeticalByName" => "r.title_key ASC",
                "alphabeticalByArtist" => "ar.name_key ASC NULLS LAST, r.title_key ASC",
                "random" => "random()",
                "recent" | "newest" => "r.created_at DESC",
                "frequent" => {
                    "(SELECT count(*)::bigint FROM listening_event le \
                    JOIN release_membership mbr2 ON mbr2.track_id = le.track_id \
                    WHERE mbr2.release_id = r.id AND le.qualification = 'qualified') DESC, \
                    r.created_at DESC"
                }
                _ => {
                    return Err(Fault::generic(format!(
                        "albumList2 type {kind:?} is not supported"
                    )));
                }
            };
            let rows = if kind == "random" {
                // Sample Release identities and evaluate the expensive
                // per-Release aggregates only for the page.
                let picked: Vec<(Uuid,)> = sqlx::query_as(
                    "SELECT id FROM release WHERE retired_at IS NULL \
                     ORDER BY random() LIMIT $1 OFFSET $2",
                )
                .bind(size)
                .bind(offset)
                .fetch_all(pool)
                .await
                .map_err(|error| Fault::from(StoreError::Database(error)))?;
                let picked: Vec<Uuid> = picked.into_iter().map(|(id,)| id).collect();
                let query = format!("{ALBUM_SELECT} AND r.id = ANY($1) ORDER BY random()");
                sqlx::query(sqlx::AssertSqlSafe(query))
                    .bind(&picked)
                    .fetch_all(pool)
                    .await
                    .map_err(|error| Fault::from(StoreError::Database(error)))?
            } else {
                let query = format!("{ALBUM_SELECT} ORDER BY {order} LIMIT $1 OFFSET $2");
                sqlx::query(sqlx::AssertSqlSafe(query))
                    .bind(size)
                    .bind(offset)
                    .fetch_all(pool)
                    .await
                    .map_err(|error| Fault::from(StoreError::Database(error)))?
            };
            return Ok(success(
                json!({"albumList2": {"album": rows.iter().map(album_json).collect::<Vec<_>>()}}),
                format,
            ));
        }
        "getrandomsongs" => {
            let size = page(params, "size", 10).clamp(1, MAX_PAGE);
            // Sample Track identities first and hydrate only the page. Sorting
            // the 8-byte internal keys avoids evaluating the wide projection and
            // its per-Track membership/artwork/favorite joins for every catalog
            // row, while every active Track keeps equal inclusion probability.
            let picked: Vec<(i64,)> = sqlx::query_as(
                "SELECT id FROM track WHERE retired_at IS NULL ORDER BY random() LIMIT $1",
            )
            .bind(size)
            .fetch_all(pool)
            .await
            .map_err(|error| Fault::from(StoreError::Database(error)))?;
            let picked: Vec<i64> = picked.into_iter().map(|(id,)| id).collect();
            let query = format!("{SONG_SELECT} AND t.id = ANY($2) ORDER BY random()");
            let rows = sqlx::query(sqlx::AssertSqlSafe(query))
                .bind(key)
                .bind(&picked)
                .fetch_all(pool)
                .await
                .map_err(|error| Fault::from(StoreError::Database(error)))?;
            return Ok(success(
                json!({"randomSongs": {"song": rows.iter().map(song_json).collect::<Vec<_>>()}}),
                format,
            ));
        }
        "search3" => {
            let query = params.get("query").cloned().unwrap_or_default();
            let pattern = search_pattern(&query);
            let artist_limit = page(params, "artistCount", 20).clamp(0, MAX_PAGE);
            let artist_offset = page(params, "artistOffset", 0).max(0);
            let artists = if query.trim().is_empty() {
                sqlx::query(
                    "SELECT ar.public_id AS artist_id, ar.display_name, \
                            (SELECT count(*)::bigint FROM release r2 WHERE r2.main_artist_id = ar.id \
                              AND r2.retired_at IS NULL) AS album_count \
                     FROM artist ar WHERE ar.retired_at IS NULL AND ar.kind <> 'system' \
                     ORDER BY ar.name_key, ar.id \
                     LIMIT $1 OFFSET $2",
                )
                .bind(artist_limit)
                .bind(artist_offset)
                .fetch_all(pool)
                .await
                .map_err(|error| Fault::from(StoreError::Database(error)))?
            } else {
                let ranked_ids = crate::store::query::search_artist_ids_ranked(
                    pool,
                    &query,
                    artist_limit,
                    artist_offset,
                )
                .await
                .map_err(Fault::from)?;
                if ranked_ids.is_empty() {
                    Vec::new()
                } else {
                    sqlx::query(
                        "SELECT ar.public_id AS artist_id, ar.display_name, \
                                (SELECT count(*)::bigint FROM release r2 WHERE r2.main_artist_id = ar.id \
                                  AND r2.retired_at IS NULL) AS album_count \
                         FROM unnest($1::uuid[]) WITH ORDINALITY AS ord(pub_id, ord_pos) \
                         JOIN artist ar ON ar.public_id = ord.pub_id \
                         ORDER BY ord.ord_pos",
                    )
                    .bind(&ranked_ids)
                    .fetch_all(pool)
                    .await
                    .map_err(|error| Fault::from(StoreError::Database(error)))?
                }
            };
            let albums = sqlx::query(sqlx::AssertSqlSafe(format!(
                "{ALBUM_SELECT} AND r.title_key LIKE $1 ESCAPE '\\' ORDER BY r.title_key, r.id \
                 LIMIT $2"
            )))
            .bind(&pattern)
            .bind(page(params, "albumCount", 20).clamp(0, MAX_PAGE))
            .fetch_all(pool)
            .await
            .map_err(|error| Fault::from(StoreError::Database(error)))?;
            let songs = sqlx::query(sqlx::AssertSqlSafe(format!(
                "{SONG_SELECT} AND t.title_key LIKE $2 ESCAPE '\\' ORDER BY t.title_key, t.id LIMIT $3"
            )))
            .bind(key)
            .bind(&pattern)
            .bind(page(params, "songCount", 20).clamp(0, MAX_PAGE))
            .fetch_all(pool)
            .await
            .map_err(|error| Fault::from(StoreError::Database(error)))?;
            return Ok(success(
                json!({"searchResult3": {
                    "artist": artists.iter().map(artist_json).collect::<Vec<_>>(),
                    "album": albums.iter().map(album_json).collect::<Vec<_>>(),
                    "song": songs.iter().map(song_json).collect::<Vec<_>>(),
                }}),
                format,
            ));
        }
        "getgenres" => {
            let rows = sqlx::query(
                "SELECT g.name, (SELECT count(*)::bigint FROM track_genre tg \
                                    WHERE tg.genre_id = g.id) AS song_count \
                 FROM genre g ORDER BY g.name LIMIT 500",
            )
            .fetch_all(pool)
            .await
            .map_err(|error| Fault::from(StoreError::Database(error)))?;
            return Ok(success(
                json!({"genres": {"genre": rows.iter().map(|row| json!({
                    "value": text(row, "name"),
                    "songCount": row.try_get::<i64, _>("song_count").unwrap_or(0),
                    "albumCount": 0,
                })).collect::<Vec<_>>()}}),
                format,
            ));
        }
        "getsongsbygenre" => {
            let Some(genre) = params.get("genre") else {
                return Err(Fault::missing("genre"));
            };
            let query = format!(
                "{SONG_SELECT} AND EXISTS (SELECT 1 FROM track_genre tg JOIN genre g ON g.id = tg.genre_id \
                  WHERE tg.track_id = t.id AND lower(g.name) = lower($2)) \
                 ORDER BY t.title_key LIMIT $3 OFFSET $4"
            );
            let rows = sqlx::query(sqlx::AssertSqlSafe(query))
                .bind(key)
                .bind(genre)
                .bind(page(params, "count", 50).clamp(1, MAX_PAGE))
                .bind(page(params, "offset", 0))
                .fetch_all(pool)
                .await
                .map_err(|error| Fault::from(StoreError::Database(error)))?;
            return Ok(success(
                json!({"songsByGenre": {"song": rows.iter().map(song_json).collect::<Vec<_>>()}}),
                format,
            ));
        }
        "getstarred2" => {
            let songs = sqlx::query(sqlx::AssertSqlSafe(format!(
                "{SONG_SELECT} AND f.track_id IS NOT NULL ORDER BY f.favorited_at DESC LIMIT 500"
            )))
            .bind(key)
            .fetch_all(pool)
            .await
            .map_err(|error| Fault::from(StoreError::Database(error)))?;
            return Ok(success(
                json!({"starred2": {
                    "artist": [], "album": [],
                    "song": songs.iter().map(song_json).collect::<Vec<_>>(),
                }}),
                format,
            ));
        }
        "star" | "unstar" => {
            let Some(raw) = params.get("id") else {
                return Err(Fault::missing("id"));
            };
            let track =
                PublicId::<kind::Track>::parse(raw).map_err(|_| Fault::not_found("song"))?;
            if operation == "star" {
                sqlx::query(
                    "INSERT INTO track_favorite (account_id, track_id, source) \
                     SELECT $1, id, 'subsonic' FROM track WHERE public_id = $2 \
                     ON CONFLICT (account_id, track_id) DO NOTHING",
                )
                .bind(key)
                .bind(track.as_uuid())
                .execute(pool)
                .await
                .map_err(|error| Fault::from(StoreError::Database(error)))?;
            } else {
                sqlx::query(
                    "DELETE FROM track_favorite WHERE account_id = $1 AND track_id = \
                     (SELECT id FROM track WHERE public_id = $2)",
                )
                .bind(key)
                .bind(track.as_uuid())
                .execute(pool)
                .await
                .map_err(|error| Fault::from(StoreError::Database(error)))?;
            }
            return Ok(success(empty, format));
        }
        "setrating" => {
            let Some(raw) = params.get("id") else {
                return Err(Fault::missing("id"));
            };
            let track =
                PublicId::<kind::Track>::parse(raw).map_err(|_| Fault::not_found("song"))?;
            let rating = params
                .get("rating")
                .and_then(|value| value.parse::<i16>().ok())
                .ok_or_else(|| Fault::missing("rating"))?;
            let id: Option<(i64,)> = sqlx::query_as("SELECT id FROM track WHERE public_id = $1")
                .bind(track.as_uuid())
                .fetch_optional(pool)
                .await
                .map_err(|error| Fault::from(StoreError::Database(error)))?;
            let Some((id,)) = id else {
                return Err(Fault::not_found("song"));
            };
            let track_id = TrackId::new(id).map_err(|_| Fault::not_found("song"))?;
            if rating == 0 {
                crate::store::listener::remove_rating(pool, account, track_id)
                    .await
                    .map_err(Fault::from)?;
            } else {
                crate::store::listener::set_rating(pool, account, track_id, rating, "subsonic")
                    .await
                    .map_err(Fault::from)?;
            }
            return Ok(success(empty, format));
        }
        "scrobble" => {
            let Some(raw) = params.get("id") else {
                return Err(Fault::missing("id"));
            };
            let track =
                PublicId::<kind::Track>::parse(raw).map_err(|_| Fault::not_found("song"))?;
            let submission = is_completed_submission(params.get("submission"));
            let time = params
                .get("time")
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or_else(|| now().as_millis());
            let id: Option<(i64,)> = sqlx::query_as("SELECT id FROM track WHERE public_id = $1")
                .bind(track.as_uuid())
                .fetch_optional(pool)
                .await
                .map_err(|error| Fault::from(StoreError::Database(error)))?;
            let Some((id,)) = id else {
                return Err(Fault::not_found("song"));
            };
            let track_id = TrackId::new(id).map_err(|_| Fault::not_found("song"))?;
            let device_key = format!("subsonic:{}", identity.credential.to_hyphenated());
            if !submission {
                // A `submission=false` scrobble is the protocol's "now playing"
                // notification. It is operational presence, never a play fact.
                let device_label = compat::credential_label(pool, identity.credential)
                    .await
                    .map_err(Fault::from)?;
                let started_at = time.min(now().as_millis());
                now_playing::set(
                    pool,
                    &NewPresence {
                        account,
                        device_key: &device_key,
                        device_label: device_label.as_deref(),
                        client_name: params.get("c").map(String::as_str),
                        protocol: "opensubsonic",
                        track,
                        playback_id: None,
                        played_ms: None,
                        position_ms: 0,
                        started_at: Timestamp::from_millis(started_at),
                        last_seen_at: now(),
                        state: "playing",
                    },
                )
                .await
                .map_err(Fault::from)?;
                return Ok(success(empty, format));
            }
            let duration: Option<(Option<i64>,)> = sqlx::query_as(
                "SELECT m.duration_ms FROM track t LEFT JOIN media_asset m ON m.id = t.preferred_asset_id \
                 WHERE t.id = $1",
            )
            .bind(id)
            .fetch_optional(pool)
            .await
            .map_err(|error| Fault::from(StoreError::Database(error)))?;
            let duration = duration
                .and_then(|(value,)| value)
                .filter(|value| *value > 0)
                .ok_or_else(|| Fault::generic("the track has no verified duration"))?;
            let played_ms = u64::try_from(duration).unwrap_or(0);
            let occurred_at = Timestamp::from_millis(time);
            let key = PlaybackEventKey::new("subsonic", &format!("scrobble:{id}:{time}"))
                .map_err(|error| Fault::generic(error.to_string()))?;
            let policy = api.policy();
            let event = ListeningEvent {
                key,
                listener_namespace: "account".to_owned(),
                listener_id: account.to_string(),
                track: track_id,
                membership: None,
                occurred_at,
                played_ms,
                source: PlaybackSource::OpenSubsonic,
                completion: CompletionStatus::Completed,
                policy_revision: policy.revision,
            };
            let qualification = qualify_play(&event, u64::try_from(duration).ok(), &policy);
            let (name, revision) = match qualification {
                Qualification::Qualified { .. } => ("qualified", policy.revision),
                Qualification::NotQualified { .. } => ("not_qualified", policy.revision),
                Qualification::UnknownCoverage => ("unknown_coverage", policy.revision),
            };
            reporting::record_listening_event(
                pool,
                &NewListeningEvent {
                    listener_namespace: "account",
                    listener_id: &account.to_string(),
                    event_namespace: event.key.namespace(),
                    event_value: event.key.value(),
                    track: event.track,
                    played_ms,
                    source: PlaybackSource::OpenSubsonic.as_str(),
                    completion: "completed",
                    qualification: name,
                    policy_revision: revision,
                    occurred_at,
                },
            )
            .await
            .map_err(Fault::from)?;
            // The completed scrobble ends this device's now-playing presence even
            // when central qualification did not count the play.
            now_playing::clear(pool, account, &device_key)
                .await
                .map_err(Fault::from)?;
            return Ok(success(empty, format));
        }
        "getplaylists" => {
            let list = playlists::list(pool, account, None, 200)
                .await
                .map_err(Fault::from)?;
            let targets: Vec<_> = list
                .iter()
                .filter(|summary| {
                    summary.kind == PlaylistKind::Dynamic
                        && summary.result_policy.is_some()
                        && summary.mql_query.is_some()
                })
                .filter_map(|summary| {
                    let program = summary
                        .mql_query
                        .as_deref()
                        .and_then(|query| crate::mql::parse(query).ok())?;
                    Some((summary.public_id, program, summary.result_policy?))
                })
                .collect();
            let actor = crate::playlist::authorization::Actor {
                account: PublicId::<kind::Account>::from_uuid(account),
                account_key: key,
                admin_catalog: false,
                scopes: None,
            };
            let summaries = crate::playlist::evaluation::bounded_summaries(pool, &actor, &targets)
                .await
                .map_err(Fault::from)?;
            let mut items = Vec::new();
            for summary in list {
                let dynamic = summary.kind == PlaylistKind::Dynamic;
                if dynamic && summary.result_policy.is_none() {
                    // A legacy null-policy definition has no bounded protocol
                    // projection; detail returns the actionable policy fault.
                    continue;
                }
                let (song_count, duration) = if dynamic {
                    let Some(row) = summaries.get(&summary.public_id) else {
                        continue;
                    };
                    (row.result_count, row.known_duration_ms / 1_000)
                } else {
                    (summary.entry_count, 0)
                };
                items.push(json!({
                    "id": summary.public_id.to_hyphenated(),
                    "name": summary.title,
                    "comment": summary.description,
                    "owner": summary.owner.to_hyphenated(),
                    "public": matches!(summary.visibility, Visibility::Public),
                    "songCount": song_count,
                    "duration": duration,
                    "created": summary.updated_at_ms,
                    "changed": summary.updated_at_ms,
                }));
            }
            return Ok(success(json!({"playlists": {"playlist": items}}), format));
        }
        "getplaylist" => {
            let Some(raw) = params.get("id") else {
                return Err(Fault::missing("id"));
            };
            let playlist =
                PublicId::<kind::Playlist>::parse(raw).map_err(|_| Fault::not_found("playlist"))?;
            let summary = playlists::fetch_summary(pool, account, playlist)
                .await
                .map_err(Fault::from)?
                .ok_or_else(|| Fault::not_found("playlist"))?;
            let value = playlist_json(pool, account, key, &summary).await?;
            return Ok(success(json!({"playlist": value}), format));
        }
        "createplaylist" => {
            let name = params
                .get("name")
                .filter(|value| !value.trim().is_empty())
                .ok_or_else(|| Fault::missing("name"))?;
            let created = playlists::create(
                pool,
                account,
                now(),
                &NewPlaylist {
                    title: name.clone(),
                    description: params.get("comment").cloned(),
                    kind: PlaylistKind::Static,
                    visibility: Visibility::Private,
                    mql_query: None,
                    concert: ConcertInfo::default(),
                    management_scope: crate::store::playlists::ManagementScope::Personal,
                    is_active: true,
                    result_policy: None,
                },
            )
            .await
            .map_err(Fault::from)?;
            let mut revision = created.revision;
            for raw in params
                .get("songId")
                .map_or_else(Vec::new, |value| value.split(',').collect())
            {
                let track =
                    PublicId::<kind::Track>::parse(raw).map_err(|_| Fault::not_found("song"))?;
                let (next, _) = playlists::add_entry(
                    pool,
                    account,
                    now(),
                    created.public_id,
                    revision,
                    track,
                    None,
                    None,
                    None,
                )
                .await
                .map_err(Fault::from)?;
                revision = next;
            }
            let summary = playlists::fetch_summary(pool, account, created.public_id)
                .await
                .map_err(Fault::from)?
                .ok_or_else(|| Fault::not_found("playlist"))?;
            let value = playlist_json(pool, account, key, &summary).await?;
            return Ok(success(json!({"playlist": value}), format));
        }
        "deleteplaylist" => {
            let Some(raw) = params.get("id") else {
                return Err(Fault::missing("id"));
            };
            let playlist =
                PublicId::<kind::Playlist>::parse(raw).map_err(|_| Fault::not_found("playlist"))?;
            let summary = playlists::fetch_summary(pool, account, playlist)
                .await
                .map_err(Fault::from)?
                .ok_or_else(|| Fault::not_found("playlist"))?;
            playlists::retire(pool, account, now(), playlist, summary.revision)
                .await
                .map_err(Fault::from)?;
            return Ok(success(empty, format));
        }
        "updateplaylist" => {
            let Some(raw) = params.get("playlistId") else {
                return Err(Fault::missing("playlistId"));
            };
            let playlist =
                PublicId::<kind::Playlist>::parse(raw).map_err(|_| Fault::not_found("playlist"))?;
            let mut summary = playlists::fetch_summary(pool, account, playlist)
                .await
                .map_err(Fault::from)?
                .ok_or_else(|| Fault::not_found("playlist"))?;
            if let Some(name) = params.get("name")
                && !name.trim().is_empty()
                && !summary.owned
            {
                return Err(Fault::auth("only the owner may rename a playlist"));
            }
            if let Some(name) = params.get("name").filter(|value| !value.trim().is_empty()) {
                playlists::update(
                    pool,
                    account,
                    now(),
                    playlist,
                    summary.revision,
                    &playlists::PlaylistPatch {
                        title: Some(name.clone()),
                        description: params.get("comment").map(|value| Some(value.clone())),
                        ..Default::default()
                    },
                )
                .await
                .map_err(Fault::from)?;
                summary = playlists::fetch_summary(pool, account, playlist)
                    .await
                    .map_err(Fault::from)?
                    .ok_or_else(|| Fault::not_found("playlist"))?;
            }
            let mut revision = summary.revision;
            if let Some(add) = params.get("songIdToAdd") {
                for raw in add.split(',') {
                    let track = PublicId::<kind::Track>::parse(raw)
                        .map_err(|_| Fault::not_found("song"))?;
                    let (next, _) = playlists::add_entry(
                        pool,
                        account,
                        now(),
                        playlist,
                        revision,
                        track,
                        None,
                        None,
                        None,
                    )
                    .await
                    .map_err(Fault::from)?;
                    revision = next;
                }
            }
            if let Some(index) = params
                .get("songIndexToRemove")
                .and_then(|value| value.parse::<usize>().ok())
            {
                let entries = playlists::entries(pool, playlist)
                    .await
                    .map_err(Fault::from)?;
                if let Some(entry) = entries.get(index) {
                    let _ = playlists::remove_entry(
                        pool,
                        account,
                        now(),
                        playlist,
                        revision,
                        entry.public_id,
                    )
                    .await
                    .map_err(Fault::from)?;
                }
            }
            return Ok(success(empty, format));
        }
        "getcoverart" => {
            let Some(raw) = params.get("id") else {
                return Err(Fault::missing("id"));
            };
            let public = Uuid::parse_str(raw).map_err(|_| Fault::not_found("cover art"))?;
            let resolved = crate::artwork::resolve_owner(pool, public)
                .await
                .map_err(Fault::from)?;
            let Some((kind, owner)) = resolved else {
                return Err(Fault::not_found("cover art"));
            };
            let requested = page(params, "size", 500).clamp(32, 2048);
            let size = crate::artwork::delivery_size(u32::try_from(requested).unwrap_or(500));
            let current = crate::artwork::current(pool, kind, owner)
                .await
                .map_err(Fault::from)?;
            // Stable owner ids resolve to the current immutable derivative. With
            // no registered artwork, redirect to the owner route so the client
            // receives the built-in placeholder rather than a 404 that aborts
            // the image load.
            let location = current.map_or_else(
                || format!("/api/v1/artworks/{}/{}", kind.as_str(), owner.hyphenated()),
                |current| {
                    format!(
                        "/api/v1/artworks/{}/{}/{size}",
                        current.public_id.to_hyphenated(),
                        current.revision
                    )
                },
            );
            let mut response = StatusCode::FOUND.into_response();
            response.headers_mut().insert(
                header::LOCATION,
                HeaderValue::from_str(&location)
                    .map_err(|_| Fault::generic("invalid artwork location"))?,
            );
            return Ok(response);
        }
        "stream" => {
            let Some(raw) = params.get("id") else {
                return Err(Fault::missing("id"));
            };
            let track =
                PublicId::<kind::Track>::parse(raw).map_err(|_| Fault::not_found("song"))?;
            if sqlx::query_scalar::<_, i64>("SELECT 1::bigint FROM track WHERE public_id = $1")
                .bind(track.as_uuid())
                .fetch_optional(pool)
                .await
                .map_err(|error| Fault::from(StoreError::Database(error)))?
                .is_none()
            {
                return Err(Fault::not_found("song"));
            }
            let response =
                crate::http::api::stream::serve_track(api, track.as_uuid(), None, headers.clone())
                    .await
                    .map_err(|_| Fault::generic("the track could not be streamed"))?;
            if response.status().is_success() || response.status() == StatusCode::NOT_MODIFIED {
                let range = crate::http::api::stream::parse_content_range(response.headers());
                let device_key = format!("subsonic:{}", identity.credential.to_hyphenated());
                let device_label = compat::credential_label(pool, identity.credential)
                    .await
                    .ok()
                    .flatten();
                crate::http::api::stream::record_stream_presence(
                    pool,
                    account,
                    &device_key,
                    device_label.as_deref(),
                    params.get("c").map(String::as_str),
                    "opensubsonic",
                    track.as_uuid(),
                    range,
                )
                .await;
            }
            return Ok(response);
        }
        "getscanstatus" => {
            let count: i64 =
                sqlx::query_scalar("SELECT count(*)::bigint FROM track WHERE retired_at IS NULL")
                    .fetch_one(pool)
                    .await
                    .map_err(|error| Fault::from(StoreError::Database(error)))?;
            return Ok(success(
                json!({"scanStatus": {"scanning": false, "count": count}}),
                format,
            ));
        }
        "getnowplaying" => {
            // The adapter returns only the authenticated caller's active
            // account/device sessions. The administrative native surface is the
            // instance-wide view; a listener never enumerates another account.
            let now_ms = now().as_millis();
            let items = now_playing::list(
                pool,
                Some(account),
                i64::try_from(now_ms).unwrap_or(i64::MAX),
                now_playing::LIKELY_PLAYING_GRACE_MS,
                200,
            )
            .await
            .map_err(Fault::from)?;
            let ids: Vec<Uuid> = items.iter().map(|item| item.track.as_uuid()).collect();
            let songs = songs_by_ids(pool, key, &ids).await?;
            let username = PublicId::<kind::Account>::from_uuid(account).to_hyphenated();
            let entries: Vec<Value> = items
                .iter()
                .zip(songs.iter())
                .map(|(item, song)| {
                    let mut value = song.clone();
                    let started = u64::try_from(item.started_at_ms).unwrap_or(0);
                    let minutes = now_ms.saturating_sub(started) / 60_000;
                    value["username"] = json!(username.as_str());
                    value["minutesAgo"] = json!(minutes);
                    value["playerId"] = json!(item.device_key);
                    value["playerName"] = json!(
                        item.device_label
                            .clone()
                            .or_else(|| item.client_name.clone())
                            .unwrap_or_else(|| item.protocol.clone())
                    );
                    value
                })
                .collect();
            return Ok(success(json!({"nowPlaying": {"entry": entries}}), format));
        }
        other => {
            return Err(Fault::unsupported(format!(
                "operation {other:?} is not implemented by this adapter"
            )));
        }
    }
    Ok(success(empty, format))
}

#[cfg(test)]
mod dynamic_playlist_fault_tests {
    use super::*;

    #[test]
    fn dynamic_playlist_faults_are_actionable_and_never_empty_success() {
        let policy = Fault::from(crate::playlist::evaluation::SessionError::PolicyRequired);
        assert!(policy.message.contains("result policy required"));
        let inactive = Fault::from(crate::playlist::evaluation::SessionError::Inactive);
        assert_eq!(inactive.code, 70);
        let building = Fault::from(crate::playlist::evaluation::SessionError::Building);
        assert!(building.message.contains("retry"));
        let privacy = Fault::from(crate::playlist::evaluation::SessionError::PrivacyChanged);
        assert!(privacy.message.contains("consent changed"));
        let mutation = Fault::from(StoreError::InvalidState {
            entity: "playlist",
            state: "dynamic".to_owned(),
        });
        assert!(mutation.message.contains("dynamic playlist"));
        assert_ne!(
            mutation.code, 70,
            "mutation is a protocol fault, not a missing item"
        );
    }
}

#[cfg(test)]
mod protocol_param_tests {
    use super::{is_completed_submission, merge_form_body};
    use axum::http::{HeaderMap, HeaderValue, header};
    use std::collections::HashMap;

    fn completed(value: &str) -> bool {
        let owned = value.to_owned();
        is_completed_submission(Some(&owned))
    }

    #[test]
    fn scrobble_falsey_values_select_now_playing() {
        assert!(!completed("false"));
        assert!(!completed("FALSE"));
        assert!(!completed("  False "));
        assert!(!completed("0"));
        assert!(!completed("no"));
        assert!(completed("true"));
        assert!(completed("1"));
        assert!(is_completed_submission(None));
    }

    #[test]
    fn form_body_merges_with_query_precedence() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/x-www-form-urlencoded"),
        );
        let mut params = HashMap::new();
        params.insert("u".to_owned(), "query-user".to_owned());
        params.insert("id".to_owned(), "query-id".to_owned());
        merge_form_body(
            &mut params,
            &headers,
            b"u=body-user&submission=false&c=MeloAmp",
        );
        assert_eq!(params.get("u").map(String::as_str), Some("query-user"));
        assert_eq!(params.get("id").map(String::as_str), Some("query-id"));
        assert_eq!(params.get("submission").map(String::as_str), Some("false"));
        assert_eq!(params.get("c").map(String::as_str), Some("MeloAmp"));
    }

    #[test]
    fn json_body_is_not_treated_as_form_parameters() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        let mut params = HashMap::new();
        merge_form_body(&mut params, &headers, br#"{"id":"abc"}"#);
        assert!(params.is_empty());
    }
}
