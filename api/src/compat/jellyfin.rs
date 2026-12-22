//! Music-oriented Jellyfin compatibility adapter (S5-02).
//!
//! This is intentionally a **music** surface, not a general media server. It maps
//! Jellyfin item/user concepts onto the shared canonical Artist/Release/Track model
//! and the same listener services as the native API. Authentication uses revocable
//! per-device compatibility credentials (`X-Emby-Token`, `Authorization: Bearer`, or
//! `api_key`), created through the native API. Item and user ids are canonical UUIDs
//! without hyphens, as Jellyfin clients expect.
//!
//! Durations use Jellyfin ticks (100 ns); `ticks = milliseconds * 10_000`.

#![allow(
    clippy::result_large_err,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::implicit_hasher
)] // protocol handlers return response errors and parse small exact maps

use std::collections::HashMap;

use axum::Json;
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

use crate::artwork;
use crate::http::AppState;
use crate::store::compat::{self, CompatIdentity};
use crate::store::now_playing::{self, NewPresence};
use crate::store::playlists::{self, NewPlaylist, PlaylistKind, Visibility};
use crate::store::reporting::{self, NewListeningEvent};

const MUSIC_LIBRARY_ID: &str = "6d656c6f646565000000000000000001";
const MAX_LIMIT: i64 = 500;

fn now() -> Timestamp {
    Timestamp::from_millis(crate::http::api::system_now_ms())
}

fn id32(value: Uuid) -> String {
    value.simple().to_string()
}

fn parse32(value: &str) -> Option<Uuid> {
    Uuid::parse_str(value).ok()
}

fn ticks(milliseconds: i64) -> i64 {
    milliseconds.saturating_mul(10_000)
}

/// Normalize a client search term into a bounded `LIKE` pattern over the
/// stored normalized key (`name_key`/`title_key`).
///
/// The catalog keeps trigram and prefix indexes on the normalized key columns,
/// not on the display columns, so matching the display text directly would
/// bypass them. Normalizing first and escaping the `LIKE` metacharacters keeps
/// both the index usable and the user's literal text safe.
fn like_pattern(search: Option<&str>) -> Option<String> {
    let query = search?;
    match melodee_domain::text::search_key(query) {
        Some(key) => {
            let escaped = key
                .as_str()
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            Some(format!("%{escaped}%"))
        }
        // Over-long input has no derivable key; match nothing rather than all.
        None => Some("\u{7}".to_owned()),
    }
}

fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({"error": "authentication required"})),
    )
        .into_response()
}

fn fail(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({"error": message}))).into_response()
}

/// Translate a dynamic evaluation failure into the Jellyfin fault envelope.
///
/// Dynamic membership is never silently replaced by an empty playlist or a
/// different shuffle at a nonzero offset.
fn dynamic_fault(error: &crate::playlist::evaluation::SessionError) -> (StatusCode, &'static str) {
    use crate::playlist::evaluation::SessionError;
    match error {
        SessionError::NotFound | SessionError::Inactive => {
            (StatusCode::NOT_FOUND, "playlist not found")
        }
        SessionError::Forbidden => (StatusCode::FORBIDDEN, "playlist is not accessible"),
        SessionError::PolicyRequired => (
            StatusCode::CONFLICT,
            "result policy required for this dynamic playlist",
        ),
        SessionError::Building => (
            StatusCode::CONFLICT,
            "playlist evaluation is building; retry",
        ),
        SessionError::Expired => (
            StatusCode::CONFLICT,
            "evaluation expired; restart from StartIndex=0",
        ),
        SessionError::PrivacyChanged => (
            StatusCode::CONFLICT,
            "community rating consent changed; reopen the playlist",
        ),
        SessionError::DefinitionChanged => (
            StatusCode::CONFLICT,
            "playlist definition changed; reopen the playlist",
        ),
        SessionError::CatalogChanged => (
            StatusCode::CONFLICT,
            "playlist catalog changed; reopen the playlist",
        ),
        SessionError::Timeout => (
            StatusCode::SERVICE_UNAVAILABLE,
            "evaluation timed out; retry",
        ),
        SessionError::Quota => (
            StatusCode::TOO_MANY_REQUESTS,
            "evaluation limit reached; retry",
        ),
        _ => (
            StatusCode::CONFLICT,
            crate::playlist::evaluation::error_code(error),
        ),
    }
}

fn api(state: &AppState) -> Result<std::sync::Arc<crate::http::api::NativeApi>, Response> {
    state.api().cloned().ok_or_else(|| {
        fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "native API is not configured",
        )
    })
}

async fn authenticate(
    api: &crate::http::api::NativeApi,
    headers: &HeaderMap,
    params: &HashMap<String, String>,
) -> Option<CompatIdentity> {
    let token = headers
        .get("x-emby-token")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
        .or_else(|| {
            headers
                .get(header::AUTHORIZATION)
                .and_then(|value| value.to_str().ok())
                .and_then(authorization_token)
        })
        .or_else(|| params.get("api_key").cloned())
        .or_else(|| params.get("apiKey").cloned())?;
    compat::authenticate(api.pool(), "jellyfin", &token, now())
        .await
        .ok()
        .flatten()
}

/// Extract a token from a `Bearer` or Jellyfin `MediaBrowser` authorization.
///
/// Jellyfin/Emby clients send `Authorization: MediaBrowser Client="…",
/// Device="…", Token="…"` rather than a bearer token. The token is the only
/// value used here; client metadata is ignored and never persisted from this
/// header.
fn authorization_token(value: &str) -> Option<String> {
    let value = value.trim();
    if let Some(token) = value.strip_prefix("Bearer ") {
        let token = token.trim();
        return (!token.is_empty()).then(|| token.to_owned());
    }
    let scheme = value
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if scheme != "mediabrowser" && scheme != "emby" {
        return None;
    }
    let scheme_end = value.find(char::is_whitespace).unwrap_or(value.len());
    for part in value[scheme_end..].split(',') {
        let part = part.trim();
        let Some((key, raw)) = part.split_once('=') else {
            continue;
        };
        if !key.trim().eq_ignore_ascii_case("token") {
            continue;
        }
        let token = raw.trim().trim_matches('"');
        if !token.is_empty() {
            return Some(token.to_owned());
        }
    }
    None
}

fn user_dto(account: Uuid) -> Value {
    json!({
        "Id": id32(account),
        "Name": id32(account),
        "ServerId": id32(account),
        "HasPassword": true,
        "HasConfiguredPassword": true,
        "Configuration": {"PlayDefaultAudioTrack": true},
        "Policy": {
            "IsAdministrator": false,
            "EnableAllFolders": false,
            "EnabledFolders": [MUSIC_LIBRARY_ID],
            "EnableAudioPlaybackTranscoding": false,
            "EnableVideoPlaybackTranscoding": false,
            "EnablePlaybackRemuxing": false,
            "EnableContentDownloading": false,
            "EnableSyncTranscoding": false,
            "EnableMediaPlayback": true,
        },
    })
}

fn library_dto() -> Value {
    json!({
        "Id": MUSIC_LIBRARY_ID,
        "Name": "Music",
        "ServerId": MUSIC_LIBRARY_ID,
        "Type": "CollectionFolder",
        "CollectionType": "music",
        "IsFolder": true,
        "ImageTags": {},
        "BackdropImageTags": [],
    })
}

fn user_data(favorite: bool, plays: i64, rating: Option<i16>) -> Value {
    json!({
        "IsFavorite": favorite,
        "Played": plays > 0,
        "PlayCount": plays,
        "PlaybackPositionTicks": 0,
        "Rating": rating,
    })
}

type SongRow = (
    Uuid,
    String,
    Option<i64>,
    Option<String>,
    Option<Uuid>,
    Option<Uuid>,
    Option<String>,
    Option<String>,
    Option<i16>,
    Option<i16>,
    Option<i16>,
    Option<Uuid>,
    bool,
    i64,
    Option<i16>,
);

async fn songs_for_release(
    pool: &PgPool,
    account: Uuid,
    release: Option<Uuid>,
    search: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<Value>, Response> {
    let rows: Vec<SongRow> = sqlx::query_as(
        "SELECT t.public_id, t.title, m.duration_ms, m.media_format, NULL::uuid, \
                r.public_id, r.title, ar.display_name, mbr.position, mbr.disc_number, r.original_year, \
                aw.public_id, (f.track_id IS NOT NULL), \
                (SELECT count(*)::bigint FROM listening_event le \
                  WHERE le.track_id = t.id AND le.listener_namespace = 'account' \
                    AND le.listener_id = $2::text AND le.qualification = 'qualified') AS plays, \
                tr.rating \
         FROM track t \
         LEFT JOIN LATERAL (SELECT mbr.* FROM release_membership mbr \
                             WHERE mbr.track_id = t.id \
                               AND ($3::uuid IS NULL OR mbr.release_id = \
                                    (SELECT id FROM release WHERE public_id = $3)) \
                             ORDER BY mbr.release_id, mbr.position LIMIT 1) mbr ON TRUE \
         LEFT JOIN release r ON r.id = mbr.release_id \
         LEFT JOIN artist ar ON ar.id = r.main_artist_id \
         LEFT JOIN media_asset m ON m.id = t.preferred_asset_id \
         LEFT JOIN artwork aw ON aw.owner_kind = 'track' \
              AND aw.owner_public_id = t.public_id AND aw.retired_at IS NULL \
         LEFT JOIN track_favorite f ON f.track_id = t.id \
              AND f.account_id = (SELECT id FROM account WHERE public_id = $1) \
         LEFT JOIN track_rating tr ON tr.track_id = t.id \
              AND tr.account_id = (SELECT id FROM account WHERE public_id = $1) \
         WHERE t.retired_at IS NULL AND ($3::uuid IS NULL OR r.public_id = $3) \
           AND ($6::text IS NULL OR t.title_key LIKE $6 ESCAPE '\\') \
         ORDER BY CASE WHEN $3::uuid IS NULL THEN t.title_key ELSE r.title_key END, \
                  mbr.disc_number, mbr.position, t.title_key, t.id \
         LIMIT $4 OFFSET $5",
    )
    .bind(account)
    .bind(account.to_string())
    .bind(release)
    .bind(limit)
    .bind(offset)
    .bind(like_pattern(search))
    .fetch_all(pool)
    .await
    .map_err(|error| fail(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()))?;
    Ok(rows.into_iter().map(song_value).collect())
}

/// Serialize one canonical Track row using the Jellyfin item shape.
#[allow(clippy::type_complexity)] // the row tuple mirrors the explicit SELECT
fn song_value(row: SongRow) -> Value {
    let (
        track,
        title,
        duration_ms,
        media_format,
        _digest,
        release_id,
        release_title,
        artist_name,
        position,
        disc,
        year,
        artwork,
        favorite,
        plays,
        rating,
    ) = row;
    let duration = duration_ms.unwrap_or(0);
    let mut tags = serde_json::Map::new();
    if let Some(art) = artwork {
        tags.insert("Primary".to_owned(), json!(id32(art)));
    }
    json!({
        "Id": id32(track),
        "Name": title,
        "ServerId": MUSIC_LIBRARY_ID,
        "Type": "Audio",
        "MediaType": "Audio",
        "IsFolder": false,
        "Album": release_title,
        "AlbumId": release_id.map(id32),
        "AlbumArtist": artist_name.clone(),
        "Artists": artist_name.clone().map_or_else(Vec::new, |name| vec![name]),
        "ArtistItems": [],
        "RunTimeTicks": ticks(duration),
        "IndexNumber": position,
        "ParentIndexNumber": disc,
        "ProductionYear": year.map(i32::from),
        "Container": media_format,
        "ImageTags": tags,
        "UserData": user_data(favorite, plays, rating),
    })
}

/// Exact, indexed Track lookup by canonical public id.
///
/// One query regardless of alphabetical rank; retired Tracks are not resolvable
/// exactly as their listing counterpart.
async fn song_by_id(pool: &PgPool, account: Uuid, id: Uuid) -> Result<Option<Value>, Response> {
    let row: Option<SongRow> = sqlx::query_as(
        "SELECT t.public_id, t.title, m.duration_ms, m.media_format, NULL::uuid, \
                r.public_id, r.title, ar.display_name, mbr.position, mbr.disc_number, \
                r.original_year, aw.public_id, (f.track_id IS NOT NULL), \
                (SELECT count(*)::bigint FROM listening_event le WHERE le.track_id = t.id \
                  AND le.listener_id = $2::text AND le.qualification = 'qualified'), tr.rating \
         FROM track t \
         LEFT JOIN LATERAL (SELECT mbr.* FROM release_membership mbr WHERE mbr.track_id = t.id \
                             ORDER BY mbr.release_id, mbr.position LIMIT 1) mbr ON TRUE \
         LEFT JOIN release r ON r.id = mbr.release_id \
         LEFT JOIN artist ar ON ar.id = r.main_artist_id \
         LEFT JOIN media_asset m ON m.id = t.preferred_asset_id \
         LEFT JOIN artwork aw ON aw.owner_kind = 'track' \
              AND aw.owner_public_id = t.public_id AND aw.retired_at IS NULL \
         LEFT JOIN track_favorite f ON f.track_id = t.id \
              AND f.account_id = (SELECT id FROM account WHERE public_id = $1) \
         LEFT JOIN track_rating tr ON tr.track_id = t.id \
              AND tr.account_id = (SELECT id FROM account WHERE public_id = $1) \
         WHERE t.public_id = $1 AND t.retired_at IS NULL",
    )
    .bind(id)
    .bind(account.to_string())
    .fetch_optional(pool)
    .await
    .map_err(|error| fail(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()))?;
    Ok(row.map(song_value))
}

/// Load many Tracks in one indexed query, keyed by canonical public id.
///
/// The caller reassembles playlist occurrences from the requested order; this
/// function never de-duplicates or reorders, so repeated entries stay distinct.
async fn songs_by_track_ids(
    pool: &PgPool,
    account: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, Value>, Response> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<SongRow> = sqlx::query_as(
        "SELECT t.public_id, t.title, m.duration_ms, m.media_format, NULL::uuid, \
                r.public_id, r.title, ar.display_name, mbr.position, mbr.disc_number, \
                r.original_year, aw.public_id, (f.track_id IS NOT NULL), \
                (SELECT count(*)::bigint FROM listening_event le WHERE le.track_id = t.id \
                  AND le.listener_id = $2::text AND le.qualification = 'qualified'), tr.rating \
         FROM track t \
         LEFT JOIN LATERAL (SELECT mbr.* FROM release_membership mbr WHERE mbr.track_id = t.id \
                             ORDER BY mbr.release_id, mbr.position LIMIT 1) mbr ON TRUE \
         LEFT JOIN release r ON r.id = mbr.release_id \
         LEFT JOIN artist ar ON ar.id = r.main_artist_id \
         LEFT JOIN media_asset m ON m.id = t.preferred_asset_id \
         LEFT JOIN artwork aw ON aw.owner_kind = 'track' \
              AND aw.owner_public_id = t.public_id AND aw.retired_at IS NULL \
         LEFT JOIN track_favorite f ON f.track_id = t.id \
              AND f.account_id = (SELECT id FROM account WHERE public_id = $1) \
         LEFT JOIN track_rating tr ON tr.track_id = t.id \
              AND tr.account_id = (SELECT id FROM account WHERE public_id = $1) \
         WHERE t.retired_at IS NULL AND t.public_id = ANY($3)",
    )
    .bind(account)
    .bind(account.to_string())
    .bind(ids)
    .fetch_all(pool)
    .await
    .map_err(|error| fail(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let value = song_value(row);
            (
                value["Id"].as_str().and_then(parse32).unwrap_or_default(),
                value,
            )
        })
        .collect())
}

fn album_dto(
    release: Uuid,
    title: &str,
    artist_id: Option<Uuid>,
    artist_name: Option<&str>,
    year: Option<i32>,
    artwork: Option<Uuid>,
    song_count: i64,
    duration_ms: i64,
    created_ms: i64,
) -> Value {
    let mut tags = serde_json::Map::new();
    if let Some(art) = artwork {
        tags.insert("Primary".to_owned(), json!(id32(art)));
    }
    json!({
        "Id": id32(release),
        "Name": title,
        "ServerId": MUSIC_LIBRARY_ID,
        "Type": "MusicAlbum",
        "CollectionType": "music",
        "IsFolder": true,
        "AlbumArtist": artist_name,
        "AlbumArtists": artist_name.map_or_else(Vec::new, |name| vec![json!({
            "Id": artist_id.map(id32), "Name": name
        })]),
        "ProductionYear": year,
        "ChildCount": song_count,
        "RunTimeTicks": ticks(duration_ms),
        "DateCreated": created_ms,
        "ImageTags": tags,
        "UserData": user_data(false, 0, None),
    })
}

const ALBUM_SELECT: &str = "SELECT r.public_id, r.title, ar.public_id AS artist_id, \
        ar.display_name, r.original_year, \
        (SELECT aw.public_id FROM artwork aw WHERE aw.owner_kind = 'release' \
          AND aw.owner_public_id = r.public_id AND aw.retired_at IS NULL LIMIT 1) AS art, \
        (SELECT count(*)::bigint FROM release_membership mbr WHERE mbr.release_id = r.id) \
            AS song_count, \
        (SELECT COALESCE(sum(m.duration_ms), 0)::bigint FROM release_membership mbr \
           JOIN media_asset m ON m.id = (SELECT preferred_asset_id FROM track \
                                          WHERE id = mbr.track_id) \
           WHERE mbr.release_id = r.id) AS duration_ms, \
        (EXTRACT(EPOCH FROM r.created_at) * 1000)::bigint AS created_ms \
 FROM release r LEFT JOIN artist ar ON ar.id = r.main_artist_id \
 WHERE r.retired_at IS NULL";

fn album_value(row: &sqlx::postgres::PgRow) -> Value {
    album_dto(
        row.get::<Uuid, _>("public_id"),
        &row.get::<String, _>("title"),
        row.get::<Option<Uuid>, _>("artist_id"),
        row.get::<Option<String>, _>("display_name").as_deref(),
        row.get::<Option<i16>, _>("original_year").map(i32::from),
        row.get::<Option<Uuid>, _>("art"),
        row.get::<i64, _>("song_count"),
        row.get::<i64, _>("duration_ms"),
        row.get::<i64, _>("created_ms"),
    )
}

async fn albums(
    pool: &PgPool,
    account: Uuid,
    parent: Option<Uuid>,
    search: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<Value>, Response> {
    let query = format!(
        "{ALBUM_SELECT} \
           AND ($1::uuid IS NULL OR r.main_artist_id = \
                (SELECT id FROM artist WHERE public_id = $1)) \
           AND ($2::text IS NULL OR r.title_key LIKE $2 ESCAPE '\\') \
         ORDER BY r.title_key LIMIT $3 OFFSET $4"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(query))
        .bind(parent)
        .bind(like_pattern(search))
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await
        .map_err(|error| fail(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()))?;
    let _ = account;
    Ok(rows.iter().map(album_value).collect())
}

/// Exact, indexed Release lookup by canonical public id.
async fn album_by_id(pool: &PgPool, id: Uuid) -> Result<Option<Value>, Response> {
    let query = format!(
        "{ALBUM_SELECT} AND r.public_id = $1 \
         ORDER BY r.title_key LIMIT 1"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(query))
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|error| fail(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()))?;
    Ok(row.as_ref().map(album_value))
}

const ARTIST_SELECT: &str = "SELECT ar.public_id, ar.display_name, \
        (SELECT count(*)::bigint FROM release r WHERE r.main_artist_id = ar.id \
          AND r.retired_at IS NULL) AS album_count, \
        (SELECT aw.public_id FROM artwork aw WHERE aw.owner_kind = 'artist' \
          AND aw.owner_public_id = ar.public_id AND aw.retired_at IS NULL LIMIT 1) AS art \
 FROM artist ar WHERE ar.retired_at IS NULL AND ar.kind <> 'system'";

fn artist_value(row: &sqlx::postgres::PgRow) -> Value {
    let id = row.get::<Uuid, _>("public_id");
    let name = row.get::<String, _>("display_name");
    let art = row.get::<Option<Uuid>, _>("art");
    let mut tags = serde_json::Map::new();
    if let Some(art) = art {
        tags.insert("Primary".to_owned(), json!(id32(art)));
    }
    json!({
        "Id": id32(id),
        "Name": name,
        "ServerId": MUSIC_LIBRARY_ID,
        "Type": "MusicArtist",
        "IsFolder": true,
        "ChildCount": row.get::<i64, _>("album_count"),
        "ImageTags": tags,
        "UserData": user_data(false, 0, None),
    })
}

async fn artists(
    pool: &PgPool,
    parent: Option<Uuid>,
    search: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<Value>, Response> {
    let _ = parent;
    if let Some(term) = search.map(str::trim).filter(|s| !s.is_empty()) {
        let ranked_ids = crate::store::query::search_artist_ids_ranked(pool, term, limit, offset)
            .await
            .map_err(|error| fail(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()))?;
        if ranked_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query(
            "SELECT ar.public_id, ar.display_name, \
                    (SELECT count(*)::bigint FROM release r WHERE r.main_artist_id = ar.id \
                      AND r.retired_at IS NULL) AS album_count, \
                    (SELECT aw.public_id FROM artwork aw WHERE aw.owner_kind = 'artist' \
                      AND aw.owner_public_id = ar.public_id AND aw.retired_at IS NULL \
                      ORDER BY aw.revision DESC LIMIT 1) AS art \
             FROM unnest($1::uuid[]) WITH ORDINALITY AS ord(pub_id, ord_pos) \
             JOIN artist ar ON ar.public_id = ord.pub_id \
             ORDER BY ord.ord_pos",
        )
        .bind(&ranked_ids)
        .fetch_all(pool)
        .await
        .map_err(|error| fail(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()))?;
        return Ok(rows.iter().map(artist_value).collect());
    }
    let query = format!(
        "{ARTIST_SELECT} \
         ORDER BY ar.name_key, ar.id LIMIT $1 OFFSET $2"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(query))
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await
        .map_err(|error| fail(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()))?;
    Ok(rows.iter().map(artist_value).collect())
}

/// Exact, indexed Artist lookup by canonical public id.
async fn artist_by_id(pool: &PgPool, id: Uuid) -> Result<Option<Value>, Response> {
    let query = format!("{ARTIST_SELECT} AND ar.public_id = $1 LIMIT 1");
    let row = sqlx::query(sqlx::AssertSqlSafe(query))
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|error| fail(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()))?;
    Ok(row.as_ref().map(artist_value))
}

async fn item_by_id(pool: &PgPool, account: Uuid, id: Uuid) -> Result<Option<Value>, Response> {
    // Each branch is a direct canonical-public-id lookup served by the unique
    // `public_id` index. Cost does not depend on an alphabetical rank and no
    // bounded listing is scanned in memory. Retired identities are not items.
    if let Some(value) = song_by_id(pool, account, id).await? {
        return Ok(Some(value));
    }
    if let Some(value) = album_by_id(pool, id).await? {
        return Ok(Some(value));
    }
    artist_by_id(pool, id).await
}

fn library_query(params: &HashMap<String, String>, key: &str, default: i64) -> i64 {
    params
        .get(key)
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(default)
        .clamp(0, MAX_LIMIT)
}

fn system_info_value() -> Value {
    json!({
        "ServerName": "Melodee",
        "Version": env!("CARGO_PKG_VERSION"),
        "ProductName": "Melodee",
        "OperatingSystem": "Linux",
        "Id": MUSIC_LIBRARY_ID,
        "StartupWizardCompleted": true,
        "OperatingSystemDisplayName": "Linux",
        "HasPendingRestart": false,
        "IsShuttingDown": false,
        "SupportsLibraryMonitor": false,
        "WebSocketPortNumber": 0,
        "LocalAddress": "",
        "ServerId": MUSIC_LIBRARY_ID,
    })
}

/// `GET /System/Info/Public`
#[allow(clippy::unused_async)] // axum requires an async handler
pub async fn system_info_public(State(_state): State<AppState>) -> Response {
    Json(system_info_value()).into_response()
}

/// `GET /System/Info`
///
/// The Jellyfin client reads this after sign-in. It is an authenticated,
/// read-only projection of the same bounded server metadata and exposes no
/// account inventory.
pub async fn system_info(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Ok(api) = api(&state) else {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "native API is not configured",
        );
    };
    if authenticate(&api, &headers, &HashMap::new())
        .await
        .is_none()
    {
        return unauthorized();
    }
    Json(system_info_value()).into_response()
}

/// `GET /Users/Public`
///
/// Jellyfin's sign-in screen asks for a public user list. Melodee never
/// enumerates accounts, so the adapter returns an empty list and the client
/// offers manual sign-in with the compatibility credential.
#[allow(clippy::unused_async)] // axum requires an async handler
pub async fn users_public() -> Response {
    Json(json!([])).into_response()
}

/// `POST /Users/AuthenticateByName`
pub async fn authenticate_by_name(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(api) = api(&state) else {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "native API is not configured",
        );
    };
    let Some(username) = body.get("Username").and_then(Value::as_str) else {
        return fail(StatusCode::BAD_REQUEST, "Username is required");
    };
    let Some(password) = body.get("Pw").and_then(Value::as_str) else {
        return fail(StatusCode::BAD_REQUEST, "Pw is required");
    };
    let Some(identity) = compat::authenticate(api.pool(), "jellyfin", password, now())
        .await
        .ok()
        .flatten()
    else {
        return unauthorized();
    };
    if !username.eq_ignore_ascii_case(&id32(identity.account)) {
        return unauthorized();
    }
    Json(json!({
        "User": user_dto(identity.account),
        "AccessToken": password,
        "ServerId": MUSIC_LIBRARY_ID,
    }))
    .into_response()
}

/// `GET /Users/Me`
pub async fn me(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Ok(api) = api(&state) else {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "native API is not configured",
        );
    };
    let Some(identity) = authenticate(&api, &headers, &HashMap::new()).await else {
        return unauthorized();
    };
    Json(user_dto(identity.account)).into_response()
}

/// `GET /Users/{user_id}`
pub async fn get_user(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let Ok(api) = api(&state) else {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "native API is not configured",
        );
    };
    let Some(identity) = authenticate(&api, &headers, &HashMap::new()).await else {
        return unauthorized();
    };
    if parse32(&user_id) != Some(identity.account) {
        return fail(StatusCode::FORBIDDEN, "another user is not accessible");
    }
    Json(user_dto(identity.account)).into_response()
}

/// `GET /Users/{user_id}/Views`
pub async fn views(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let Ok(api) = api(&state) else {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "native API is not configured",
        );
    };
    let Some(identity) = authenticate(&api, &headers, &HashMap::new()).await else {
        return unauthorized();
    };
    if parse32(&user_id) != Some(identity.account) {
        return fail(StatusCode::FORBIDDEN, "another user is not accessible");
    }
    Json(json!({"Items": [library_dto()], "TotalRecordCount": 1})).into_response()
}

/// `GET /Items`
pub async fn items(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Ok(api) = api(&state) else {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "native API is not configured",
        );
    };
    let Some(identity) = authenticate(&api, &headers, &params).await else {
        return unauthorized();
    };
    let limit = library_query(&params, "limit", 100).max(1);
    let start = library_query(&params, "startIndex", 0);
    let search = params.get("searchTerm").filter(|value| !value.is_empty());
    let include = params
        .get("includeItemTypes")
        .cloned()
        .unwrap_or_else(|| "MusicAlbum,MusicArtist,Audio".to_owned());
    let parent = params
        .get("parentId")
        .and_then(|value| parse32(value))
        .filter(|value| id32(*value) != MUSIC_LIBRARY_ID);
    let mut result: Vec<Value> = Vec::new();
    let wants_album = include.contains("MusicAlbum");
    let wants_artist = include.contains("MusicArtist");
    let wants_audio = include.contains("Audio");
    // A parent that is an artist lists albums; a parent that is an album lists songs.
    let parent_is_album = if let Some(parent) = parent {
        sqlx::query_scalar::<_, i64>("SELECT 1::bigint FROM release WHERE public_id = $1")
            .bind(parent)
            .fetch_optional(api.pool())
            .await
            .ok()
            .flatten()
            .is_some()
    } else {
        false
    };
    let parent_is_artist = if let Some(parent) = parent {
        sqlx::query_scalar::<_, i64>("SELECT 1::bigint FROM artist WHERE public_id = $1")
            .bind(parent)
            .fetch_optional(api.pool())
            .await
            .ok()
            .flatten()
            .is_some()
    } else {
        false
    };
    let outcome = async {
        if parent_is_album && wants_audio {
            result.extend(
                songs_for_release(
                    api.pool(),
                    identity.account,
                    parent,
                    search.map(String::as_str),
                    limit,
                    start,
                )
                .await?,
            );
        } else if parent.is_some() && !parent_is_artist {
            if wants_audio {
                result.extend(
                    songs_for_release(
                        api.pool(),
                        identity.account,
                        None,
                        search.map(String::as_str),
                        limit,
                        start,
                    )
                    .await?,
                );
            }
        } else {
            if wants_artist {
                result.extend(
                    artists(api.pool(), None, search.map(String::as_str), limit, start).await?,
                );
            }
            if wants_album {
                result.extend(
                    albums(
                        api.pool(),
                        identity.account,
                        if parent_is_artist { parent } else { None },
                        search.map(String::as_str),
                        limit,
                        start,
                    )
                    .await?,
                );
            }
            if wants_audio && parent.is_none() {
                result.extend(
                    songs_for_release(
                        api.pool(),
                        identity.account,
                        None,
                        search.map(String::as_str),
                        limit,
                        start,
                    )
                    .await?,
                );
            }
        }
        Ok::<(), Response>(())
    }
    .await;
    if let Err(response) = outcome {
        return response;
    }
    let total = i64::try_from(result.len()).unwrap_or(0);
    Json(json!({"Items": result, "TotalRecordCount": total, "StartIndex": start})).into_response()
}

/// `GET /Items/{item_id}`
pub async fn item(
    State(state): State<AppState>,
    Path(item_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let Ok(api) = api(&state) else {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "native API is not configured",
        );
    };
    let Some(identity) = authenticate(&api, &headers, &HashMap::new()).await else {
        return unauthorized();
    };
    let Some(id) = parse32(&item_id) else {
        return fail(StatusCode::NOT_FOUND, "item not found");
    };
    match item_by_id(api.pool(), identity.account, id).await {
        Ok(Some(value)) => Json(value).into_response(),
        Ok(None) => fail(StatusCode::NOT_FOUND, "item not found"),
        Err(response) => response,
    }
}

/// `GET /Items/{item_id}/Images/Primary`
pub async fn primary_image(
    State(state): State<AppState>,
    Path(item_id): Path<String>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Ok(api) = api(&state) else {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "native API is not configured",
        );
    };
    let Some(_identity) = authenticate(&api, &headers, &params).await else {
        return unauthorized();
    };
    let Some(id) = parse32(&item_id) else {
        return fail(StatusCode::NOT_FOUND, "image not found");
    };
    let Ok(resolved) = artwork::resolve_owner(api.pool(), id).await else {
        return fail(StatusCode::INTERNAL_SERVER_ERROR, "image lookup failed");
    };
    let Some((kind, owner)) = resolved else {
        return fail(StatusCode::NOT_FOUND, "image not found");
    };
    let requested = library_query(&params, "maxHeight", 500).clamp(32, 2048);
    let size = artwork::delivery_size(u32::try_from(requested).unwrap_or(500));
    let Ok(current) = artwork::current(api.pool(), kind, owner).await else {
        return fail(StatusCode::INTERNAL_SERVER_ERROR, "image lookup failed");
    };
    // A known item without artwork resolves to the built-in placeholder instead
    // of a 404, so clients render a cover rather than an image error.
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
    if let Ok(value) = HeaderValue::from_str(&location) {
        response.headers_mut().insert(header::LOCATION, value);
    }
    response
}

/// `GET /Audio/{item_id}/stream` and `/Audio/{item_id}/universal`
pub async fn audio_stream(
    State(state): State<AppState>,
    Path(item_id): Path<String>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Ok(api) = api(&state) else {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "native API is not configured",
        );
    };
    let Some(identity) = authenticate(&api, &headers, &params).await else {
        return unauthorized();
    };
    let Some(id) = parse32(&item_id) else {
        return fail(StatusCode::NOT_FOUND, "item not found");
    };
    match crate::http::api::stream::serve_track(&api, id, None, headers.clone()).await {
        Ok(response) => {
            if response.status().is_success() || response.status() == StatusCode::NOT_MODIFIED {
                let range = crate::http::api::stream::parse_content_range(response.headers());
                let device_key = format!("jellyfin:{}", identity.credential.to_hyphenated());
                let device_label = compat::credential_label(api.pool(), identity.credential)
                    .await
                    .ok()
                    .flatten();
                let client_name = headers
                    .get(axum::http::header::USER_AGENT)
                    .and_then(|value| value.to_str().ok())
                    .map(|value| value.chars().take(200).collect::<String>());
                crate::http::api::stream::record_stream_presence(
                    api.pool(),
                    identity.account,
                    &device_key,
                    device_label.as_deref(),
                    client_name.as_deref(),
                    "jellyfin",
                    id,
                    range,
                )
                .await;
            }
            response
        }
        Err(_) => fail(StatusCode::NOT_FOUND, "item is not playable"),
    }
}

async fn toggle_favorite(
    state: &AppState,
    user_id: &str,
    item_id: &str,
    headers: &HeaderMap,
    favorite: bool,
) -> Response {
    let Ok(api) = api(state) else {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "native API is not configured",
        );
    };
    let Some(identity) = authenticate(&api, headers, &HashMap::new()).await else {
        return unauthorized();
    };
    if parse32(user_id) != Some(identity.account) {
        return fail(StatusCode::FORBIDDEN, "another user is not accessible");
    }
    let Some(track) = parse32(item_id) else {
        return fail(StatusCode::NOT_FOUND, "item not found");
    };
    let exists = sqlx::query_scalar::<_, i64>("SELECT 1::bigint FROM track WHERE public_id = $1")
        .bind(track)
        .fetch_optional(api.pool())
        .await
        .ok()
        .flatten()
        .is_some();
    if !exists {
        return fail(StatusCode::NOT_FOUND, "item not found");
    }
    let result = if favorite {
        sqlx::query(
            "INSERT INTO track_favorite (account_id, track_id, source) \
             SELECT a.id, t.id, 'jellyfin' FROM account a, track t \
             WHERE a.public_id = $1 AND t.public_id = $2 \
             ON CONFLICT (account_id, track_id) DO NOTHING",
        )
        .bind(identity.account)
        .bind(track)
        .execute(api.pool())
        .await
    } else {
        sqlx::query(
            "DELETE FROM track_favorite WHERE account_id = \
                (SELECT id FROM account WHERE public_id = $1) \
              AND track_id = (SELECT id FROM track WHERE public_id = $2)",
        )
        .bind(identity.account)
        .bind(track)
        .execute(api.pool())
        .await
    };
    match result {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => fail(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    }
}

/// `POST /Users/{user_id}/FavoriteItems/{item_id}`
pub async fn add_favorite(
    State(state): State<AppState>,
    Path((user_id, item_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    toggle_favorite(&state, &user_id, &item_id, &headers, true).await
}

/// `DELETE /Users/{user_id}/FavoriteItems/{item_id}`
pub async fn remove_favorite(
    State(state): State<AppState>,
    Path((user_id, item_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    toggle_favorite(&state, &user_id, &item_id, &headers, false).await
}

/// `POST /Users/{user_id}/Items/{item_id}/Rating?likes=`
pub async fn set_like(
    State(state): State<AppState>,
    Path((user_id, item_id)): Path<(String, String)>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Ok(api) = api(&state) else {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "native API is not configured",
        );
    };
    let Some(identity) = authenticate(&api, &headers, &params).await else {
        return unauthorized();
    };
    if parse32(&user_id) != Some(identity.account) {
        return fail(StatusCode::FORBIDDEN, "another user is not accessible");
    }
    let Some(track) = parse32(&item_id) else {
        return fail(StatusCode::NOT_FOUND, "item not found");
    };
    let id: Option<(i64,)> = sqlx::query_as("SELECT id FROM track WHERE public_id = $1")
        .bind(track)
        .fetch_optional(api.pool())
        .await
        .ok()
        .flatten();
    let Some((id,)) = id else {
        return fail(StatusCode::NOT_FOUND, "item not found");
    };
    let Ok(track_id) = TrackId::new(id) else {
        return fail(StatusCode::NOT_FOUND, "item not found");
    };
    let likes = params.get("likes").map(|value| value == "true");
    let result = match likes {
        Some(true) => {
            crate::store::listener::set_rating(
                api.pool(),
                identity.account,
                track_id,
                5,
                "jellyfin",
            )
            .await
        }
        Some(false) => {
            crate::store::listener::remove_rating(api.pool(), identity.account, track_id)
                .await
                .map(|_| ())
        }
        None => match crate::store::listener::remove_rating(api.pool(), identity.account, track_id)
            .await
        {
            Ok(_) => Ok(()),
            Err(error) => Err(error),
        },
    };
    match result {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => fail(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    }
}

/// `POST /Sessions/Playing`.
pub async fn playback_started(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
    body: Option<Json<Value>>,
) -> Response {
    playback_progress(state, params, headers, body, false).await
}

/// `POST /Sessions/Playing/Stopped`.
pub async fn playback_stopped(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
    body: Option<Json<Value>>,
) -> Response {
    playback_progress(state, params, headers, body, true).await
}

async fn playback_progress(
    state: AppState,
    params: HashMap<String, String>,
    headers: HeaderMap,
    body: Option<Json<Value>>,
    stopped: bool,
) -> Response {
    let Ok(api) = api(&state) else {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "native API is not configured",
        );
    };
    let Some(identity) = authenticate(&api, &headers, &params).await else {
        return unauthorized();
    };
    let Some(body) = body else {
        return StatusCode::NO_CONTENT.into_response();
    };
    let Some(item_id) = body
        .0
        .get("ItemId")
        .and_then(Value::as_str)
        .and_then(parse32)
    else {
        return StatusCode::NO_CONTENT.into_response();
    };
    let position_ticks = body
        .0
        .get("PositionTicks")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let id: Option<(i64,)> = sqlx::query_as("SELECT id FROM track WHERE public_id = $1")
        .bind(item_id)
        .fetch_optional(api.pool())
        .await
        .ok()
        .flatten();
    let Some((id,)) = id else {
        return StatusCode::NO_CONTENT.into_response();
    };
    let duration: Option<(Option<i64>,)> = sqlx::query_as(
        "SELECT m.duration_ms FROM track t LEFT JOIN media_asset m ON m.id = t.preferred_asset_id \
         WHERE t.id = $1",
    )
    .bind(id)
    .fetch_optional(api.pool())
    .await
    .ok()
    .flatten();
    // Presence is operational state and does not require a verified duration.
    // A Track without a verified duration can still be likely playing; only the
    // completed-play record below needs the duration.
    let duration = duration
        .and_then(|(value,)| value)
        .filter(|value| *value > 0);
    let device_key = format!("jellyfin:{}", identity.credential.to_hyphenated());
    if !stopped {
        // A start/progress request is operational presence only. It must never
        // create a play; only the stopped request records the listening event.
        let position_ms = position_ticks.max(0) / 10_000;
        let now_ms = now().as_millis();
        let started_at = now_ms.saturating_sub(u64::try_from(position_ms).unwrap_or(0));
        let device_label = compat::credential_label(api.pool(), identity.credential)
            .await
            .ok()
            .flatten();
        let client_name = body
            .0
            .get("Client")
            .and_then(Value::as_str)
            .or_else(|| body.0.get("DeviceName").and_then(Value::as_str))
            .map(str::to_owned);
        let paused = body
            .0
            .get("IsPaused")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        return match now_playing::set(
            api.pool(),
            &NewPresence {
                account: identity.account,
                device_key: &device_key,
                device_label: device_label.as_deref(),
                client_name: client_name.as_deref(),
                protocol: "jellyfin",
                track: PublicId::<kind::Track>::from_uuid(item_id),
                playback_id: None,
                played_ms: None,
                position_ms,
                started_at: Timestamp::from_millis(started_at),
                last_seen_at: Timestamp::from_millis(now_ms),
                state: if paused { "paused" } else { "playing" },
            },
        )
        .await
        {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(error) => fail(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
        };
    }
    // A stopped request ends the device's presence even when the position does
    // not qualify as a play.
    let _ = now_playing::clear(api.pool(), identity.account, &device_key).await;
    if position_ticks <= 0 {
        return StatusCode::NO_CONTENT.into_response();
    }
    let Some(duration) = duration else {
        return StatusCode::NO_CONTENT.into_response();
    };
    let played_ms = u64::try_from(position_ticks / 10_000).unwrap_or(0);
    let occurred_at = now();
    let key = PlaybackEventKey::new(
        "jellyfin",
        &format!("stopped:{id}:{}", occurred_at.as_millis()),
    );
    let Ok(key) = key else {
        return fail(StatusCode::BAD_REQUEST, "invalid playback event");
    };
    let policy = api.policy();
    let Ok(track_id) = TrackId::new(id) else {
        return StatusCode::NO_CONTENT.into_response();
    };
    let event = ListeningEvent {
        key,
        listener_namespace: "account".to_owned(),
        listener_id: identity.account.to_string(),
        track: track_id,
        membership: None,
        occurred_at,
        played_ms,
        source: PlaybackSource::Jellyfin,
        completion: CompletionStatus::Completed,
        policy_revision: policy.revision,
    };
    let qualification = qualify_play(&event, u64::try_from(duration).ok(), &policy);
    let (name, reason) = match qualification {
        Qualification::Qualified { .. } => ("qualified", None),
        Qualification::NotQualified { reason } => ("not_qualified", Some(reason.as_str())),
        Qualification::UnknownCoverage => ("unknown_coverage", None),
    };
    let _ = reason;
    match reporting::record_listening_event(
        api.pool(),
        &NewListeningEvent {
            listener_namespace: "account",
            listener_id: &identity.account.to_string(),
            event_namespace: event.key.namespace(),
            event_value: event.key.value(),
            track: track_id,
            played_ms,
            source: PlaybackSource::Jellyfin.as_str(),
            completion: "completed",
            qualification: name,
            policy_revision: policy.revision,
            occurred_at,
        },
    )
    .await
    {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => fail(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    }
}

/// `GET /Playlists`
pub async fn playlists_list(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Ok(api) = api(&state) else {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "native API is not configured",
        );
    };
    let Some(identity) = authenticate(&api, &headers, &params).await else {
        return unauthorized();
    };
    let list = match playlists::list(api.pool(), identity.account, None, 200).await {
        Ok(list) => list,
        Err(error) => return fail(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    };
    let workspace_actor = crate::playlist::authorization::Actor {
        account: PublicId::<kind::Account>::from_uuid(identity.account),
        account_key: match crate::store::community_sharing::resolve_account_key(
            api.pool(),
            identity.account,
        )
        .await
        {
            Ok(key) => key,
            Err(error) => {
                return fail(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string());
            }
        },
        admin_catalog: false,
        scopes: None,
    };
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
    let summaries = match crate::playlist::evaluation::bounded_summaries(
        api.pool(),
        &workspace_actor,
        &targets,
    )
    .await
    {
        Ok(summaries) => summaries,
        Err(error) => {
            return fail(
                StatusCode::SERVICE_UNAVAILABLE,
                crate::playlist::evaluation::error_code(&error),
            );
        }
    };
    let items: Vec<Value> = list
        .into_iter()
        .filter(|summary| summary.kind != PlaylistKind::Dynamic || summary.result_policy.is_some())
        .map(|summary| {
            let child_count = if summary.kind == PlaylistKind::Dynamic {
                summaries
                    .get(&summary.public_id)
                    .map_or(0, |row| row.result_count)
            } else {
                summary.entry_count
            };
            json!({
                "Id": id32(summary.public_id.as_uuid()),
                "Name": summary.title,
                "ServerId": MUSIC_LIBRARY_ID,
                "Type": "Playlist",
                "IsFolder": true,
                "ChildCount": child_count,
                "MediaType": "Audio",
                "UserData": user_data(false, 0, None),
            })
        })
        .collect();
    let total = i64::try_from(items.len()).unwrap_or(0);
    Json(json!({"Items": items, "TotalRecordCount": total})).into_response()
}

/// `GET /Playlists/{playlist_id}`
pub async fn playlist_detail(
    State(state): State<AppState>,
    Path(playlist_id): Path<String>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Ok(api) = api(&state) else {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "native API is not configured",
        );
    };
    let Some(identity) = authenticate(&api, &headers, &params).await else {
        return unauthorized();
    };
    let Some(id) = parse32(&playlist_id) else {
        return fail(StatusCode::NOT_FOUND, "playlist not found");
    };
    let Ok(playlist) = PublicId::<kind::Playlist>::parse(&playlist_id) else {
        return fail(StatusCode::NOT_FOUND, "playlist not found");
    };
    let _ = id;
    let start = usize::try_from(library_query(&params, "startIndex", 0)).unwrap_or(0);
    let limit = usize::try_from(library_query(&params, "limit", 200)).unwrap_or(200);
    let detail = match playlists::detail(api.pool(), identity.account, playlist).await {
        Ok(Some(detail)) => detail,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "playlist not found"),
        Err(error) => return fail(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    };
    if detail.summary.kind == PlaylistKind::Dynamic {
        let actor = crate::playlist::authorization::Actor {
            account: PublicId::<kind::Account>::from_uuid(identity.account),
            account_key: match crate::store::community_sharing::resolve_account_key(
                api.pool(),
                identity.account,
            )
            .await
            {
                Ok(key) => key,
                Err(error) => {
                    return fail(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string());
                }
            },
            admin_catalog: false,
            scopes: None,
        };
        let evaluation = match crate::playlist::evaluation::compat_saved(
            api.pool(),
            &actor,
            i64::try_from(now().as_millis()).unwrap_or(i64::MAX),
            detail.summary.public_id,
            "explicit",
            start == 0,
        )
        .await
        {
            Ok(Some(evaluation)) => evaluation,
            Ok(None) => return fail(StatusCode::NOT_FOUND, "playlist not found"),
            Err(crate::playlist::evaluation::SessionError::Expired) if start > 0 => {
                return fail(
                    StatusCode::CONFLICT,
                    "evaluation expired; restart from StartIndex=0",
                );
            }
            Err(error) => {
                let (status, message) = dynamic_fault(&error);
                return fail(status, message);
            }
        };
        let total = i64::try_from(evaluation.items.len()).unwrap_or(0);
        let selected: Vec<_> = evaluation.items.iter().skip(start).take(limit).collect();
        let ids: Vec<Uuid> = selected.iter().map(|item| item.track.as_uuid()).collect();
        let songs_by_id = match songs_by_track_ids(api.pool(), identity.account, &ids).await {
            Ok(songs) => songs,
            Err(response) => return response,
        };
        let songs: Vec<Value> = selected
            .iter()
            .map(|item| {
                songs_by_id
                    .get(&item.track.as_uuid())
                    .cloned()
                    .unwrap_or_else(|| {
                        json!({
                            "Id": id32(item.track.as_uuid()),
                            "Name": item.title,
                            "Type": "Audio",
                            "MediaType": "Audio",
                        })
                    })
            })
            .collect();
        return Json(json!({
            "Id": id32(detail.summary.public_id.as_uuid()),
            "Name": detail.summary.title,
            "ServerId": MUSIC_LIBRARY_ID,
            "Type": "Playlist",
            "IsFolder": true,
            "ChildCount": total,
            "MediaType": "Audio",
            "Items": songs,
            "TotalRecordCount": total,
            "StartIndex": i64::try_from(start).unwrap_or(0),
        }))
        .into_response();
    }
    let ids: Vec<Uuid> = detail
        .entries
        .iter()
        .map(|entry| entry.track.as_uuid())
        .collect();
    // One indexed query for every entry, then reassemble in playlist order.
    // Repeated Tracks therefore keep their separate occurrence positions and
    // missing/retired entries are omitted without breaking the remaining order.
    let songs_by_id = match songs_by_track_ids(api.pool(), identity.account, &ids).await {
        Ok(songs) => songs,
        Err(response) => return response,
    };
    let songs: Vec<Value> = detail
        .entries
        .iter()
        .skip(start)
        .take(limit)
        .filter_map(|entry| songs_by_id.get(&entry.track.as_uuid()).cloned())
        .collect();
    Json(json!({
        "Id": id32(detail.summary.public_id.as_uuid()),
        "Name": detail.summary.title,
        "ServerId": MUSIC_LIBRARY_ID,
        "Type": "Playlist",
        "IsFolder": true,
        "ChildCount": detail.summary.entry_count,
        "MediaType": "Audio",
        "Items": songs,
        "TotalRecordCount": detail.summary.entry_count,
        "StartIndex": i64::try_from(start).unwrap_or(0),
    }))
    .into_response()
}

/// `POST /Playlists`
pub async fn playlist_create(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let Ok(api) = api(&state) else {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "native API is not configured",
        );
    };
    let Some(identity) = authenticate(&api, &headers, &params).await else {
        return unauthorized();
    };
    let Some(name) = body.get("Name").and_then(Value::as_str) else {
        return fail(StatusCode::BAD_REQUEST, "Name is required");
    };
    let created = match playlists::create(
        api.pool(),
        identity.account,
        now(),
        &NewPlaylist {
            title: name.to_owned(),
            description: None,
            kind: PlaylistKind::Static,
            visibility: Visibility::Private,
            mql_query: None,
            concert: crate::store::playlists::ConcertInfo::default(),
            management_scope: crate::store::playlists::ManagementScope::Personal,
            is_active: true,
            result_policy: None,
        },
    )
    .await
    {
        Ok(created) => created,
        Err(error) => return fail(StatusCode::BAD_REQUEST, &error.to_string()),
    };
    Json(json!({
        "Id": id32(created.public_id.as_uuid()),
        "Name": created.title,
        "ServerId": MUSIC_LIBRARY_ID,
        "Type": "Playlist",
        "IsFolder": true,
        "ChildCount": 0,
        "MediaType": "Audio",
    }))
    .into_response()
}

/// `DELETE /Playlists/{playlist_id}`
pub async fn playlist_delete(
    State(state): State<AppState>,
    Path(playlist_id): Path<String>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Ok(api) = api(&state) else {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "native API is not configured",
        );
    };
    let Some(identity) = authenticate(&api, &headers, &params).await else {
        return unauthorized();
    };
    let Ok(playlist) = PublicId::<kind::Playlist>::parse(&playlist_id) else {
        return fail(StatusCode::NOT_FOUND, "playlist not found");
    };
    let Ok(Some(summary)) = playlists::fetch_summary(api.pool(), identity.account, playlist).await
    else {
        return fail(StatusCode::NOT_FOUND, "playlist not found");
    };
    match playlists::retire(
        api.pool(),
        identity.account,
        now(),
        playlist,
        summary.revision,
    )
    .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => fail(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    }
}

/// `POST /Playlists/{playlist_id}/Items?ids=`
pub async fn playlist_add_items(
    State(state): State<AppState>,
    Path(playlist_id): Path<String>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Ok(api) = api(&state) else {
        return fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "native API is not configured",
        );
    };
    let Some(identity) = authenticate(&api, &headers, &params).await else {
        return unauthorized();
    };
    let Ok(playlist) = PublicId::<kind::Playlist>::parse(&playlist_id) else {
        return fail(StatusCode::NOT_FOUND, "playlist not found");
    };
    let Ok(Some(summary)) = playlists::fetch_summary(api.pool(), identity.account, playlist).await
    else {
        return fail(StatusCode::NOT_FOUND, "playlist not found");
    };
    let mut revision = summary.revision;
    for raw in params
        .get("ids")
        .map_or_else(Vec::new, |value| value.split(',').collect())
    {
        let Ok(track) = PublicId::<kind::Track>::parse(raw) else {
            return fail(StatusCode::BAD_REQUEST, "invalid item id");
        };
        match playlists::add_entry(
            api.pool(),
            identity.account,
            now(),
            playlist,
            revision,
            track,
            None,
            None,
            None,
        )
        .await
        {
            Ok((next, _)) => revision = next,
            Err(error) => return fail(StatusCode::BAD_REQUEST, &error.to_string()),
        }
    }
    StatusCode::NO_CONTENT.into_response()
}

#[cfg(test)]
mod dynamic_playlist_fault_tests {
    use super::*;
    use crate::playlist::evaluation::SessionError;

    #[test]
    fn jellyfin_dynamic_faults_are_explicit_and_actionable() {
        assert_eq!(
            dynamic_fault(&SessionError::PolicyRequired),
            (
                StatusCode::CONFLICT,
                "result policy required for this dynamic playlist"
            )
        );
        assert_eq!(
            dynamic_fault(&SessionError::Expired),
            (
                StatusCode::CONFLICT,
                "evaluation expired; restart from StartIndex=0"
            )
        );
        assert_eq!(
            dynamic_fault(&SessionError::NotFound).0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            dynamic_fault(&SessionError::Inactive).0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            dynamic_fault(&SessionError::Building).0,
            StatusCode::CONFLICT
        );
        assert_eq!(
            dynamic_fault(&SessionError::Quota).0,
            StatusCode::TOO_MANY_REQUESTS
        );
        assert_eq!(
            dynamic_fault(&SessionError::Timeout).0,
            StatusCode::SERVICE_UNAVAILABLE
        );
    }
}

#[cfg(test)]
mod authorization_tests {
    use super::authorization_token;

    #[test]
    fn bearer_and_mediabrowser_tokens_are_accepted() {
        assert_eq!(
            authorization_token("Bearer abc123").as_deref(),
            Some("abc123")
        );
        assert_eq!(
            authorization_token(
                r#"MediaBrowser Client="Jellyfin", Device="Phone", Token="def456", Version="10""#
            )
            .as_deref(),
            Some("def456")
        );
        assert_eq!(
            authorization_token(r#"Emby Token=ghi789, Client="x""#).as_deref(),
            Some("ghi789")
        );
        assert_eq!(authorization_token("Basic abc"), None);
    }
}
