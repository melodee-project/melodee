//! Playlist API: static, dynamic and concert (S4 C2).
//!
//! Entry identity is independent of Track identity, so the same canonical Track
//! may appear at several positions. Dynamic playlists persist validated MQL and
//! are evaluated at read time. All mutations require the current playlist
//! revision; a stale revision is a `409 revision_conflict`.

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use melodee_domain::public_id::kind;
use melodee_domain::reporting::Timestamp;
use serde::{Deserialize, Serialize};

use super::{
    ApiError, Authenticated, catalog::TrackDto, default_page_size, max_page_size, path_id,
    system_now_ms,
};
use crate::http::AppState;
use crate::store::playlists::{
    self, ConcertInfo, ImportEntry, ImportMode, ImportRequest, NewPlaylist, PlaylistEntry,
    PlaylistKind, PlaylistPatch, PlaylistSummary, Visibility,
};
use crate::store::query;

/// Concert metadata DTO.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConcertDto {
    /// Headline Artist public id.
    pub artist_id: Option<String>,
    /// ISO date.
    pub date: Option<String>,
    /// Venue.
    pub venue: Option<String>,
    /// City.
    pub city: Option<String>,
}

/// Playlist summary DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistDto {
    /// Public id.
    pub id: String,
    /// Owner public id.
    pub owner_id: String,
    /// Title.
    pub title: String,
    /// Description.
    pub description: Option<String>,
    /// Kind.
    pub kind: &'static str,
    /// Visibility.
    pub visibility: &'static str,
    /// MQL for dynamic playlists.
    pub mql_query: Option<String>,
    /// Concert metadata.
    pub concert: Option<ConcertDto>,
    /// Revision.
    pub revision: i64,
    /// Stored entry count.
    pub entry_count: i64,
    /// Opt-in bounded dynamic result count, when requested and available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result_count: Option<i64>,
    /// Opt-in bounded dynamic has-more signal, when requested and available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_more_matches: Option<bool>,
    /// Last update epoch milliseconds.
    pub updated_at_millis: i64,
    /// Whether the caller owns it.
    pub owned: bool,
    /// Current artwork URL, when assigned.
    pub artwork_url: Option<String>,
}

impl From<PlaylistSummary> for PlaylistDto {
    fn from(summary: PlaylistSummary) -> Self {
        let concert =
            if summary.kind == PlaylistKind::Concert || summary.concert != ConcertInfo::default() {
                Some(ConcertDto {
                    artist_id: summary
                        .concert
                        .artist_id
                        .map(melodee_domain::public_id::PublicId::to_hyphenated),
                    date: summary.concert.date.clone(),
                    venue: summary.concert.venue.clone(),
                    city: summary.concert.city.clone(),
                })
            } else {
                None
            };
        Self {
            id: summary.public_id.to_hyphenated(),
            owner_id: summary.owner.to_hyphenated(),
            title: summary.title,
            description: summary.description,
            kind: summary.kind.as_str(),
            visibility: summary.visibility.as_str(),
            mql_query: summary.mql_query,
            concert,
            revision: summary.revision,
            entry_count: summary.entry_count,
            result_count: None,
            has_more_matches: None,
            updated_at_millis: summary.updated_at_ms,
            owned: summary.owned,
            artwork_url: summary.artwork.map(|(id, revision)| {
                format!("/api/v1/artworks/{}/{revision}/500", id.to_hyphenated())
            }),
        }
    }
}

/// Playlist entry DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EntryDto {
    /// Occurrence public id.
    pub id: String,
    /// Track public id.
    pub track_id: String,
    /// Track title.
    pub title: String,
    /// Position (1-based).
    pub position: i32,
    /// Section label.
    pub section: Option<String>,
    /// Note.
    pub note: Option<String>,
    /// Whether the preferred asset is playable right now.
    pub available: bool,
    /// Representative performing Artist public id, when the Track has a credit.
    pub artist_id: Option<String>,
    /// Representative performing Artist display name.
    pub artist_name: Option<String>,
    /// Representative Release public id, when the Track has a membership.
    pub release_id: Option<String>,
    /// Representative Release title.
    pub release_title: Option<String>,
    /// Representative Release canonical original year.
    pub release_year: Option<i16>,
}

impl From<PlaylistEntry> for EntryDto {
    fn from(entry: PlaylistEntry) -> Self {
        Self {
            id: entry.public_id.to_hyphenated(),
            track_id: entry.track.to_hyphenated(),
            title: entry.title,
            position: entry.position,
            section: entry.section,
            note: entry.note,
            available: entry.available,
            artist_id: None,
            artist_name: None,
            release_id: None,
            release_title: None,
            release_year: None,
        }
    }
}

/// Fill representative display context for a bounded entry page.
async fn fill_entry_context(
    api: &super::NativeApi,
    entries: &mut [EntryDto],
) -> Result<(), ApiError> {
    let ids: Vec<sqlx::types::Uuid> = entries
        .iter()
        .filter_map(|entry| sqlx::types::Uuid::parse_str(&entry.track_id).ok())
        .collect();
    let mut context = query::track_context(api.pool(), &ids)
        .await
        .map_err(ApiError::from_store)?;
    for entry in entries {
        let Ok(track) = sqlx::types::Uuid::parse_str(&entry.track_id) else {
            continue;
        };
        let Some(found) = context.remove(&track) else {
            continue;
        };
        entry.artist_id = found
            .artist_id
            .map(melodee_domain::public_id::PublicId::to_hyphenated);
        entry.artist_name = found.artist_name;
        entry.release_id = found
            .release_id
            .map(melodee_domain::public_id::PublicId::to_hyphenated);
        entry.release_title = found.release_title;
        entry.release_year = found.release_year;
    }
    Ok(())
}

/// Dynamic playlist evaluation.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EvaluatedDto {
    /// Matching Tracks.
    pub items: Vec<TrackDto>,
    /// Next evaluation cursor.
    pub next_cursor: Option<String>,
}

/// Playlist detail DTO.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistDetailDto {
    /// Summary fields.
    #[serde(flatten)]
    pub playlist: PlaylistDto,
    /// Stored entries (static/concert).
    pub entries: Vec<EntryDto>,
    /// Dynamic evaluation (dynamic only).
    pub evaluated: Option<EvaluatedDto>,
}

/// Page of playlists.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistPage {
    /// Items.
    pub items: Vec<PlaylistDto>,
    /// Next cursor.
    pub next_cursor: Option<String>,
}

/// List query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListQuery {
    /// Page size.
    pub limit: Option<u32>,
    /// Cursor.
    pub cursor: Option<String>,
    /// Opt in to bounded counts for policy-backed dynamic definitions.
    pub include_dynamic_counts: Option<String>,
}

/// Detail query (dynamic evaluation controls).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailQuery {
    /// Evaluation page size.
    pub limit: Option<u32>,
    /// Evaluation cursor.
    pub cursor: Option<String>,
}

/// Concert input.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConcertBody {
    /// Headline Artist.
    pub artist_id: Option<String>,
    /// ISO date.
    pub date: Option<String>,
    /// Venue.
    pub venue: Option<String>,
    /// City.
    pub city: Option<String>,
}

/// Create body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateBody {
    /// Title.
    pub title: String,
    /// Description.
    pub description: Option<String>,
    /// `static`, `dynamic` or `concert`.
    pub kind: String,
    /// `private` (default) or `public`.
    pub visibility: Option<String>,
    /// MQL for dynamic playlists.
    pub mql_query: Option<String>,
    /// Concert metadata.
    pub concert: Option<ConcertBody>,
}

/// Update body. `Option<Option<T>>` distinguishes an absent field (keep) from an
/// explicit `null` (clear); that three-state contract is intentional.
#[allow(clippy::option_option)]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateBody {
    /// Required current revision.
    pub revision: i64,
    /// New title.
    pub title: Option<String>,
    /// New description; `null` clears it.
    #[serde(default, deserialize_with = "double_option")]
    pub description: Option<Option<String>>,
    /// New visibility.
    pub visibility: Option<String>,
    /// Replacement MQL for dynamic playlists.
    pub mql_query: Option<String>,
    /// Replacement concert metadata.
    pub concert: Option<ConcertBody>,
    /// Replacement explicit result policy (dynamic only). Omission keeps it;
    /// null is not accepted by the new definition operations, but this legacy
    /// personal compatibility route keeps its prior partial semantics.
    pub result_policy: Option<super::dynamic_playlists::ResultPolicyDto>,
}

#[allow(clippy::option_option)]
fn double_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// Entry add body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddEntryBody {
    /// Required current revision.
    pub revision: i64,
    /// Track public id.
    pub track_id: String,
    /// Optional explicit position (append when omitted).
    pub position: Option<i32>,
    /// Section label.
    pub section: Option<String>,
    /// Note.
    pub note: Option<String>,
}

/// Entry move body with the same absent/keep versus null/clear contract.
#[allow(clippy::option_option)]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveEntryBody {
    /// Required current revision.
    pub revision: i64,
    /// New position.
    pub position: i32,
    /// New section label; `null` clears it.
    #[serde(default, deserialize_with = "double_option")]
    pub section: Option<Option<String>>,
    /// New note; `null` clears it.
    #[serde(default, deserialize_with = "double_option")]
    pub note: Option<Option<String>>,
}

/// Reorder body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReorderBody {
    /// Required current revision.
    pub revision: i64,
    /// Entry public ids in the new order (every entry exactly once).
    pub entry_ids: Vec<String>,
}

/// Revision response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RevisionDto {
    /// Resulting revision.
    pub revision: i64,
}

/// Add-entry response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AddedEntryDto {
    /// Resulting revision.
    pub revision: i64,
    /// Created occurrence id.
    pub entry_id: String,
}

/// Revision query for DELETE.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RevisionQuery {
    /// Required current revision.
    pub revision: i64,
}

/// Import body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportBody {
    /// `create`, `append` or `replace`.
    pub mode: String,
    /// Client idempotency key.
    pub idempotency_key: String,
    /// Existing playlist for append/replace.
    pub playlist_id: Option<String>,
    /// Expected revision for append/replace.
    pub revision: Option<i64>,
    /// New playlist metadata for create.
    pub playlist: Option<CreateBody>,
    /// Entries in order.
    pub entries: Vec<ImportEntryBody>,
}

/// Import entry body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportEntryBody {
    /// Track public id.
    pub track_id: String,
    /// Section.
    pub section: Option<String>,
    /// Note.
    pub note: Option<String>,
}

/// Import result.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportResultDto {
    /// Playlist id.
    pub playlist_id: String,
    /// Resulting revision.
    pub revision: i64,
    /// Entries written.
    pub entries_written: i64,
    /// Whether this was an idempotent replay.
    pub replayed: bool,
}

/// Export document.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExportDto {
    /// Format schema.
    pub schema: &'static str,
    /// Playlist id.
    pub playlist_id: String,
    /// Captured revision.
    pub revision: i64,
    /// Title.
    pub title: String,
    /// Description.
    pub description: Option<String>,
    /// Kind.
    pub kind: &'static str,
    /// Visibility.
    pub visibility: &'static str,
    /// MQL for dynamic playlists.
    pub mql_query: Option<String>,
    /// Concert metadata.
    pub concert: Option<ConcertDto>,
    /// Export instant.
    pub exported_at_millis: i64,
    /// Entries with stable occurrence ids.
    pub entries: Vec<EntryDto>,
}

fn api(state: &AppState) -> Result<std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .cloned()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
}

fn now() -> Timestamp {
    Timestamp::from_millis(system_now_ms())
}

fn kind_from(value: &str) -> Result<PlaylistKind, ApiError> {
    PlaylistKind::parse(value).ok_or_else(|| {
        ApiError::bad_request("invalid_kind", "kind must be static, dynamic or concert")
    })
}

fn visibility_from(value: Option<&str>) -> Result<Visibility, ApiError> {
    match value.unwrap_or("private") {
        "private" => Ok(Visibility::Private),
        "public" => Ok(Visibility::Public),
        _ => Err(ApiError::bad_request(
            "invalid_visibility",
            "visibility must be private or public",
        )),
    }
}

fn concert_from(body: Option<ConcertBody>) -> Result<ConcertInfo, ApiError> {
    let Some(body) = body else {
        return Ok(ConcertInfo::default());
    };
    let artist_id = match body.artist_id {
        None => None,
        Some(value) => Some(path_id::<kind::Artist>(&value, "artist")?),
    };
    if let Some(date) = &body.date
        && !valid_iso_date(date)
    {
        return Err(ApiError::bad_request(
            "invalid_concert_date",
            "concert date must be YYYY-MM-DD",
        ));
    }
    Ok(ConcertInfo {
        artist_id,
        date: body.date,
        venue: body.venue,
        city: body.city,
    })
}

fn valid_iso_date(value: &str) -> bool {
    if value.len() != 10 {
        return false;
    }
    let bytes = value.as_bytes();
    bytes[4] == b'-'
        && bytes[7] == b'-'
        && value[..4].parse::<i32>().is_ok()
        && value[5..7]
            .parse::<u32>()
            .is_ok_and(|month| (1..=12).contains(&month))
        && value[8..10]
            .parse::<u32>()
            .is_ok_and(|day| (1..=31).contains(&day))
}

fn validate_dynamic_mql(kind: PlaylistKind, query: Option<&str>) -> Result<(), ApiError> {
    if kind == PlaylistKind::Dynamic {
        let query = query.ok_or_else(|| {
            ApiError::bad_request("invalid_mql", "a dynamic playlist requires mqlQuery")
        })?;
        crate::mql::parse(query).map_err(ApiError::mql)?;
    }
    Ok(())
}

fn map_store(error: crate::store::StoreError) -> ApiError {
    match error {
        crate::store::StoreError::RevisionConflict { .. } => ApiError::conflict(
            "revision_conflict",
            "the playlist changed; refresh and retry with the current revision",
        ),
        crate::store::StoreError::InvalidState { .. } => {
            ApiError::conflict("invalid_state", "a dynamic playlist has no stored entries")
        }
        crate::store::StoreError::NotFound => ApiError::not_found("playlist"),
        crate::store::StoreError::InvalidInput(message) => {
            ApiError::bad_request("invalid_input", message)
        }
        other => ApiError::from_store(other),
    }
}

/// `POST /api/v1/playlists`
pub async fn create(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<CreateBody>,
) -> Result<(StatusCode, Json<PlaylistDto>), ApiError> {
    let api = api(&state)?;
    let kind = kind_from(&body.kind)?;
    let visibility = visibility_from(body.visibility.as_deref())?;
    validate_dynamic_mql(kind, body.mql_query.as_deref())?;
    let concert = concert_from(body.concert)?;
    let created = playlists::create(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        now(),
        &NewPlaylist {
            title: body.title,
            description: body.description,
            kind,
            visibility,
            mql_query: body.mql_query,
            concert,
            management_scope: crate::store::playlists::ManagementScope::Personal,
            is_active: true,
            result_policy: None,
        },
    )
    .await
    .map_err(map_store)?;
    Ok((StatusCode::CREATED, Json(PlaylistDto::from(created))))
}

/// `GET /api/v1/playlists`
pub async fn list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<ListQuery>,
) -> Result<Json<PlaylistPage>, ApiError> {
    let api = api(&state)?;
    let max_size = max_page_size();
    let limit = query.limit.unwrap_or_else(default_page_size);
    if limit == 0 || limit > max_size {
        return Err(ApiError::bad_request(
            "invalid_limit",
            format!("limit must be 1-{max_size}"),
        ));
    }
    let include_dynamic_counts = match query.include_dynamic_counts.as_deref() {
        None | Some("false") => false,
        Some("true") => true,
        Some(_) => {
            return Err(ApiError::bad_request(
                "invalid_include_dynamic_counts",
                "includeDynamicCounts must be true or false",
            ));
        }
    };
    let after = match query.cursor.as_deref() {
        None => None,
        Some(value) => Some(path_id::<kind::Playlist>(value, "cursor")?),
    };
    let mut items = playlists::list(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        after,
        limit,
    )
    .await
    .map_err(map_store)?;
    let next_cursor = if u32::try_from(items.len()).unwrap_or(0) > limit {
        items.truncate(limit as usize);
        items.last().map(|item| item.public_id.to_hyphenated())
    } else {
        None
    };
    let summaries = if include_dynamic_counts {
        let targets: Vec<_> = items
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
        if targets.is_empty() {
            std::collections::HashMap::new()
        } else if let Ok(actor) =
            super::dynamic_playlists::personal_actor(&state, &authenticated).await
        {
            if let Ok(summaries) =
                crate::playlist::evaluation::bounded_summaries(api.pool(), &actor, &targets).await
            {
                summaries
            } else {
                // Counts are optional list decoration. A bounded-summary timeout or
                // failure must not make the playlist page itself unavailable.
                tracing::warn!("playlist list summary unavailable; omitting counts");
                std::collections::HashMap::new()
            }
        } else {
            tracing::warn!("playlist list summary actor unavailable; omitting counts");
            std::collections::HashMap::new()
        }
    } else {
        std::collections::HashMap::new()
    };
    let dtos = items
        .into_iter()
        .map(|summary| {
            let id = summary.public_id;
            let dynamic = summary.kind == PlaylistKind::Dynamic;
            let mut dto = PlaylistDto::from(summary);
            if include_dynamic_counts
                && dynamic
                && let Some(row) = summaries.get(&id)
            {
                dto.result_count = Some(row.result_count);
                dto.has_more_matches = Some(row.has_more_matches);
            }
            dto
        })
        .collect();
    Ok(Json(PlaylistPage {
        items: dtos,
        next_cursor,
    }))
}

/// `GET /api/v1/playlists/{playlist_id}`
pub async fn detail(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(playlist_id): Path<String>,
    Query(query): Query<DetailQuery>,
) -> Result<Json<PlaylistDetailDto>, ApiError> {
    let api = api(&state)?;
    let playlist = path_id::<kind::Playlist>(&playlist_id, "playlist")?;
    let detail = playlists::detail(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        playlist,
    )
    .await
    .map_err(map_store)?
    .ok_or_else(|| ApiError::not_found("playlist"))?;
    let mut entries: Vec<EntryDto> = detail.entries.into_iter().map(EntryDto::from).collect();
    fill_entry_context(&api, &mut entries).await?;
    let mut evaluated = None;
    if detail.summary.kind == PlaylistKind::Dynamic {
        // Dynamic playlists are stored entries-free; evaluate the saved MQL.
        entries.clear();
        let max_size = max_page_size();
        let limit = query.limit.unwrap_or_else(default_page_size);
        if limit == 0 || limit > max_size {
            return Err(ApiError::bad_request(
                "invalid_limit",
                format!("limit must be 1-{max_size}"),
            ));
        }
        let cursor = match query.cursor.as_deref() {
            None => None,
            Some(value) => Some(crate::mql::decode_cursor(value).ok_or_else(|| {
                ApiError::bad_request("invalid_cursor", "the cursor is not a valid position")
            })?),
        };
        let query_text = detail
            .summary
            .mql_query
            .as_deref()
            .ok_or_else(|| ApiError::internal("dynamic playlist has no MQL"))?;
        let program = crate::mql::parse(query_text).map_err(ApiError::mql)?;
        let mut page = crate::mql::execute(
            api.pool(),
            authenticated.account_key,
            &authenticated.account_public(),
            &program,
            cursor.as_ref(),
            limit,
        )
        .await
        .map_err(ApiError::from_store)?;
        query::fill_track_context(api.pool(), &mut page.items)
            .await
            .map_err(ApiError::from_store)?;
        evaluated = Some(EvaluatedDto {
            items: page.items.into_iter().map(TrackDto::from).collect(),
            next_cursor: page.next_cursor,
        });
    }
    Ok(Json(PlaylistDetailDto {
        playlist: PlaylistDto::from(detail.summary),
        entries,
        evaluated,
    }))
}

/// `PUT /api/v1/playlists/{playlist_id}`
pub async fn update(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(playlist_id): Path<String>,
    Json(body): Json<UpdateBody>,
) -> Result<Json<PlaylistDto>, ApiError> {
    let api = api(&state)?;
    let playlist = path_id::<kind::Playlist>(&playlist_id, "playlist")?;
    let visibility = match body.visibility.as_deref() {
        None => None,
        Some(value) => Some(visibility_from(Some(value))?),
    };
    if let Some(query) = &body.mql_query {
        crate::mql::parse(query).map_err(ApiError::mql)?;
    }
    let concert = match body.concert {
        None => None,
        Some(concert) => Some(concert_from(Some(concert))?),
    };
    let result_policy = match &body.result_policy {
        None => None,
        Some(policy) => Some(
            crate::store::playlists::ResultPolicy::parse(
                &policy.order,
                i64::from(policy.max_tracks),
            )
            .map_err(|_| {
                ApiError::bad_request(
                    "invalid_result_policy",
                    "resultPolicy requires a known order and maxTracks 1-1000",
                )
            })?,
        ),
    };
    let updated = playlists::update(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        now(),
        playlist,
        body.revision,
        &PlaylistPatch {
            title: body.title,
            description: body.description,
            visibility,
            mql_query: body.mql_query,
            concert,
            result_policy,
        },
    )
    .await
    .map_err(map_store)?;
    Ok(Json(PlaylistDto::from(updated)))
}

/// `DELETE /api/v1/playlists/{playlist_id}`
pub async fn retire(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(playlist_id): Path<String>,
    Query(query): Query<RevisionQuery>,
) -> Result<StatusCode, ApiError> {
    let api = api(&state)?;
    let playlist = path_id::<kind::Playlist>(&playlist_id, "playlist")?;
    playlists::retire(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        now(),
        playlist,
        query.revision,
    )
    .await
    .map_err(map_store)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/v1/playlists/{playlist_id}/entries`
pub async fn add_entry(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(playlist_id): Path<String>,
    Json(body): Json<AddEntryBody>,
) -> Result<(StatusCode, Json<AddedEntryDto>), ApiError> {
    let api = api(&state)?;
    let playlist = path_id::<kind::Playlist>(&playlist_id, "playlist")?;
    let track = path_id::<kind::Track>(&body.track_id, "track")?;
    let (revision, entry) = playlists::add_entry(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        now(),
        playlist,
        body.revision,
        track,
        body.position,
        body.section.as_deref(),
        body.note.as_deref(),
    )
    .await
    .map_err(map_store)?;
    Ok((
        StatusCode::CREATED,
        Json(AddedEntryDto {
            revision,
            entry_id: entry.to_hyphenated(),
        }),
    ))
}

/// `DELETE /api/v1/playlists/{playlist_id}/entries/{entry_id}`
pub async fn remove_entry(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((playlist_id, entry_id)): Path<(String, String)>,
    Query(query): Query<RevisionQuery>,
) -> Result<Json<RevisionDto>, ApiError> {
    let api = api(&state)?;
    let playlist = path_id::<kind::Playlist>(&playlist_id, "playlist")?;
    let entry = path_id::<kind::PlaylistEntry>(&entry_id, "entry")?;
    let revision = playlists::remove_entry(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        now(),
        playlist,
        query.revision,
        entry,
    )
    .await
    .map_err(map_store)?;
    Ok(Json(RevisionDto { revision }))
}

/// `PUT /api/v1/playlists/{playlist_id}/entries/{entry_id}`
pub async fn move_entry(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((playlist_id, entry_id)): Path<(String, String)>,
    Json(body): Json<MoveEntryBody>,
) -> Result<Json<RevisionDto>, ApiError> {
    let api = api(&state)?;
    let playlist = path_id::<kind::Playlist>(&playlist_id, "playlist")?;
    let entry = path_id::<kind::PlaylistEntry>(&entry_id, "entry")?;
    let revision = playlists::move_entry(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        now(),
        playlist,
        body.revision,
        entry,
        body.position,
        body.section.as_ref().map(|value| value.as_deref()),
        body.note.as_ref().map(|value| value.as_deref()),
    )
    .await
    .map_err(map_store)?;
    Ok(Json(RevisionDto { revision }))
}

/// `PUT /api/v1/playlists/{playlist_id}/order`
pub async fn reorder(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(playlist_id): Path<String>,
    Json(body): Json<ReorderBody>,
) -> Result<Json<RevisionDto>, ApiError> {
    let api = api(&state)?;
    let playlist = path_id::<kind::Playlist>(&playlist_id, "playlist")?;
    if body.entry_ids.len() > 9_999 {
        return Err(ApiError::bad_request(
            "invalid_entries",
            "at most 9999 entries",
        ));
    }
    let mut entries = Vec::with_capacity(body.entry_ids.len());
    for value in &body.entry_ids {
        entries.push(path_id::<kind::PlaylistEntry>(value, "entry")?);
    }
    let revision = playlists::reorder(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        now(),
        playlist,
        body.revision,
        &entries,
    )
    .await
    .map_err(map_store)?;
    Ok(Json(RevisionDto { revision }))
}

/// `GET /api/v1/playlists/{playlist_id}/export`
pub async fn export(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(playlist_id): Path<String>,
    Query(query): Query<ExportQuery>,
) -> Result<Json<ExportDto>, ApiError> {
    let api = api(&state)?;
    let playlist = path_id::<kind::Playlist>(&playlist_id, "playlist")?;
    let document = playlists::export(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        now(),
        playlist,
        query.revision,
    )
    .await
    .map_err(map_store)?;
    let mut entries: Vec<EntryDto> = document.entries.into_iter().map(EntryDto::from).collect();
    fill_entry_context(&api, &mut entries).await?;
    Ok(Json(ExportDto {
        schema: document.schema,
        playlist_id: document.playlist.to_hyphenated(),
        revision: document.revision,
        title: document.title,
        description: document.description,
        kind: document.kind.as_str(),
        visibility: document.visibility.as_str(),
        mql_query: document.mql_query,
        concert: if document.concert == ConcertInfo::default() {
            None
        } else {
            Some(ConcertDto {
                artist_id: document
                    .concert
                    .artist_id
                    .map(melodee_domain::public_id::PublicId::to_hyphenated),
                date: document.concert.date,
                venue: document.concert.venue,
                city: document.concert.city,
            })
        },
        exported_at_millis: document.exported_at_ms,
        entries,
    }))
}

/// Export query.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportQuery {
    /// Expected revision; a stale value is `409 revision_conflict`.
    pub revision: Option<i64>,
}

/// `POST /api/v1/playlists/import`
#[allow(clippy::too_many_lines)] // one explicit import contract
pub async fn import(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<ImportBody>,
) -> Result<(StatusCode, Json<ImportResultDto>), ApiError> {
    let api = api(&state)?;
    if body.entries.len() > 9_999 {
        return Err(ApiError::bad_request(
            "invalid_entries",
            "at most 9999 entries",
        ));
    }
    let mode = match body.mode.as_str() {
        "create" => ImportMode::Create,
        "append" => ImportMode::Append,
        "replace" => ImportMode::Replace,
        _ => {
            return Err(ApiError::bad_request(
                "invalid_mode",
                "mode must be create, append or replace",
            ));
        }
    };
    let new_playlist = match (mode, &body.playlist) {
        (ImportMode::Create, Some(playlist)) => {
            let kind = kind_from(&playlist.kind)?;
            if kind == PlaylistKind::Dynamic {
                return Err(ApiError::bad_request(
                    "invalid_kind",
                    "a dynamic playlist cannot import entries",
                ));
            }
            Some(NewPlaylist {
                title: playlist.title.clone(),
                description: playlist.description.clone(),
                kind,
                visibility: visibility_from(playlist.visibility.as_deref())?,
                mql_query: None,
                concert: concert_from(playlist.concert.clone())?,
                management_scope: crate::store::playlists::ManagementScope::Personal,
                is_active: true,
                result_policy: None,
            })
        }
        (ImportMode::Create, None) => {
            return Err(ApiError::bad_request(
                "invalid_import",
                "create requires playlist metadata",
            ));
        }
        _ => None,
    };
    let playlist = match body.playlist_id.as_deref() {
        None => None,
        Some(value) => Some(path_id::<kind::Playlist>(value, "playlist")?),
    };
    let mut entries = Vec::with_capacity(body.entries.len());
    for entry in &body.entries {
        entries.push(ImportEntry {
            track: path_id::<kind::Track>(&entry.track_id, "track")?,
            section: entry.section.clone(),
            note: entry.note.clone(),
        });
    }
    // Digest the request deterministically so an identical retry replays.
    let digest_source = serde_json::to_vec(&(
        body.mode.clone(),
        playlist.map(melodee_domain::public_id::PublicId::to_hyphenated),
        body.revision,
        body.playlist.as_ref().map(|playlist| {
            (
                playlist.title.clone(),
                playlist.description.clone(),
                playlist.kind.clone(),
                playlist.visibility.clone(),
                playlist
                    .concert
                    .clone()
                    .map(|concert| (concert.artist_id, concert.date, concert.venue, concert.city)),
            )
        }),
        body.entries
            .iter()
            .map(|entry| {
                (
                    entry.track_id.clone(),
                    entry.section.clone(),
                    entry.note.clone(),
                )
            })
            .collect::<Vec<_>>(),
    ))
    .map_err(|error| ApiError::internal(error.to_string()))?;
    let request_digest = playlists::digest(&digest_source);
    let outcome = playlists::import(
        api.pool(),
        authenticated.account.public_id().as_uuid(),
        now(),
        &ImportRequest {
            mode,
            playlist,
            revision: body.revision,
            new_playlist,
            entries: &entries,
            idempotency_key: &body.idempotency_key,
            request_digest: &request_digest,
        },
    )
    .await
    .map_err(map_store)?;
    Ok((
        if outcome.replayed {
            StatusCode::OK
        } else {
            StatusCode::CREATED
        },
        Json(ImportResultDto {
            playlist_id: outcome.playlist.to_hyphenated(),
            revision: outcome.revision,
            entries_written: outcome.entries_written,
            replayed: outcome.replayed,
        }),
    ))
}
