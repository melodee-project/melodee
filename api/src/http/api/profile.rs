//! Account profile surface.
//!
//! One aggregate serves two authorized views:
//!
//! * `GET /api/v1/profile` — the authenticated account's own profile. This is an
//!   interactive account surface; automation credentials are denied by the route
//!   policy because the response includes session and device inventory.
//! * `GET /api/v1/admin/accounts/{account_id}/profile` — a platform
//!   administrator's view of any account, requiring `admin_accounts`.
//!
//! Both views return the same shape. Neither exposes contact addresses, token
//! digests, protected objects or credential secrets.

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};

use super::admin_accounts::AccountAvatarDto;
use super::{ApiError, Authenticated, path_id, require_capability, require_recent, system_now_ms};
use crate::artwork::{self, ArtworkError, ArtworkRole, OwnerKind};
use crate::http::AppState;
use crate::store::profile::{self, ProfileCounts, ProfileData};
use crate::store::public_profile as public_profile_store;
use melodee_domain::public_id::kind;
use melodee_domain::reporting::Timestamp;

/// Optional profile query.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProfileQuery {
    /// IANA timezone used for the statistics day buckets (default UTC).
    pub timezone: Option<String>,
}

/// Public-profile settings for the authenticated account.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSettingsDto {
    /// Stable public profile key.
    pub profile_key: String,
    /// Canonical public profile path.
    pub profile_path: String,
    /// Public email path, when a verified email is selected.
    pub email_path: Option<String>,
    /// Whether the public profile is enabled.
    pub is_public: bool,
    /// Account display name.
    pub display_name: String,
    /// Public tagline, when set.
    pub tagline: Option<String>,
    /// Whether the selected email is displayed publicly.
    pub show_email: bool,
    /// Selected verified email, even when not displayed.
    pub email: Option<String>,
    /// Public website URL, even when not displayed.
    pub website_url: Option<String>,
    /// Whether the website URL is displayed publicly.
    pub show_website_url: bool,
    /// Current avatar revision, when present.
    pub avatar_revision: Option<i32>,
    /// Last settings update epoch milliseconds.
    pub updated_at_millis: i64,
}

#[allow(clippy::option_option)] // absent and explicit null are distinct PATCH inputs
fn deserialize_present_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// Partial public-profile settings update. Absent fields are unchanged; an
/// explicit `null` clears a nullable field.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ProfileSettingsUpdateRequest {
    /// New public visibility.
    pub is_public: Option<bool>,
    /// New display name.
    pub display_name: Option<String>,
    /// New tagline; null clears it.
    #[allow(clippy::option_option)] // absent and explicit null are distinct PATCH inputs
    #[serde(default, deserialize_with = "deserialize_present_option")]
    pub tagline: Option<Option<String>>,
    /// New email display switch.
    pub show_email: Option<bool>,
    /// Selected verified email; null clears it.
    #[allow(clippy::option_option)] // absent and explicit null are distinct PATCH inputs
    #[serde(default, deserialize_with = "deserialize_present_option")]
    pub email: Option<Option<String>>,
    /// New website URL; null clears it.
    #[allow(clippy::option_option)] // absent and explicit null are distinct PATCH inputs
    #[serde(default, deserialize_with = "deserialize_present_option")]
    pub website_url: Option<Option<String>>,
    /// New website display switch.
    pub show_website_url: Option<bool>,
}

/// Account lifecycle and administrative summary.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileAccountDto {
    /// Account public id.
    pub id: String,
    /// Display name.
    pub display_name: String,
    /// `active` or `disabled`.
    pub status: String,
    /// Creation epoch milliseconds.
    pub created_at_millis: i64,
    /// Active capability identifiers.
    pub capabilities: Vec<String>,
    /// Verified contact count (no addresses are exposed).
    pub verified_contacts: i64,
    /// Active passkey count.
    pub passkeys: i64,
    /// Unexpired session families.
    pub active_sessions: i64,
    /// Current custom avatar revision, when present.
    pub avatar_revision: Option<i32>,
    /// Whether the requester is the profile owner.
    pub is_self: bool,
}

/// All-time listener counts.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileCountsDto {
    /// Favorite Tracks.
    pub favorite_tracks: i64,
    /// Favorite Artists.
    pub favorite_artists: i64,
    /// Favorite Releases.
    pub favorite_releases: i64,
    /// Disliked Tracks.
    pub disliked_tracks: i64,
    /// Disliked Artists.
    pub disliked_artists: i64,
    /// Disliked Releases.
    pub disliked_releases: i64,
    /// Rated Tracks.
    pub rated_tracks: i64,
    /// Rated Artists.
    pub rated_artists: i64,
    /// Rated Releases.
    pub rated_releases: i64,
    /// Pinned Tracks.
    pub pinned_tracks: i64,
    /// Pinned Artists.
    pub pinned_artists: i64,
    /// Pinned Releases.
    pub pinned_releases: i64,
    /// Qualified live plays.
    pub qualified_plays: i64,
    /// Qualified played milliseconds.
    pub played_millis: i64,
    /// Distinct Tracks played.
    pub distinct_tracks: i64,
    /// Distinct primary Artists played.
    pub distinct_artists: i64,
    /// Distinct containing Releases played.
    pub distinct_releases: i64,
}

/// Listening totals for the statistics window.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileTotalsDto {
    /// Qualified plays.
    pub plays: i64,
    /// Played milliseconds.
    pub played_millis: i64,
    /// Distinct Tracks.
    pub distinct_tracks: i64,
    /// Distinct primary Artists.
    pub distinct_artists: i64,
    /// Distinct containing Releases.
    pub distinct_releases: i64,
}

/// One local-day bucket.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileDayDto {
    /// Local ISO date.
    pub date: String,
    /// Qualified plays.
    pub plays: i64,
    /// Played milliseconds.
    pub played_millis: i64,
}

/// One top Track row.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileTrackDto {
    /// Track public id.
    pub track_id: String,
    /// Track title.
    pub title: String,
    /// Qualified plays.
    pub plays: i64,
    /// Played milliseconds.
    pub played_millis: i64,
}

/// One top Artist row.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileArtistDto {
    /// Artist public id.
    pub artist_id: String,
    /// Artist name.
    pub name: String,
    /// Qualified plays.
    pub plays: i64,
    /// Played milliseconds.
    pub played_millis: i64,
}

/// One top Release row.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileReleaseDto {
    /// Release public id.
    pub release_id: String,
    /// Release title.
    pub title: String,
    /// Qualified plays.
    pub plays: i64,
    /// Played milliseconds.
    pub played_millis: i64,
}

/// Statistics for the profile window.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileStatsDto {
    /// Inclusive window start epoch milliseconds.
    pub from_millis: i64,
    /// Exclusive window end epoch milliseconds.
    pub to_millis: i64,
    /// Effective IANA timezone.
    pub timezone: String,
    /// Totals for the window.
    pub totals: ProfileTotalsDto,
    /// Local-day buckets.
    pub days: Vec<ProfileDayDto>,
    /// Top Tracks.
    pub top_tracks: Vec<ProfileTrackDto>,
    /// Top Artists.
    pub top_artists: Vec<ProfileArtistDto>,
    /// Top Releases.
    pub top_releases: Vec<ProfileReleaseDto>,
}

/// One recent qualified play.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileActivityDto {
    /// Listening-event public id.
    pub id: String,
    /// Track public id.
    pub track_id: String,
    /// Track title.
    pub title: String,
    /// Occurrence epoch milliseconds.
    pub occurred_at_millis: i64,
    /// Played milliseconds.
    pub played_millis: i64,
    /// Playback source.
    pub source: String,
}

/// One interactive session family.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSessionDto {
    /// Latest session public id in the family.
    pub id: String,
    /// Session family public id.
    pub family_id: String,
    /// Authentication method.
    pub method: String,
    /// Issue epoch milliseconds.
    pub issued_at_millis: i64,
    /// Rotation deadline epoch milliseconds.
    pub rotate_at_millis: i64,
    /// Absolute expiry epoch milliseconds.
    pub absolute_expiry_millis: i64,
    /// Whether the current access token is still inside its rotation window.
    pub access_valid: bool,
    /// Whether this is the requester's own session.
    pub current: bool,
}

/// One compatibility credential/device.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileCredentialDto {
    /// Credential public id.
    pub id: String,
    /// Protocol.
    pub protocol: String,
    /// Operator-supplied device label.
    pub label: String,
    /// Creation epoch milliseconds.
    pub created_at_millis: i64,
    /// Last-use epoch milliseconds, when used.
    pub last_used_at_millis: Option<i64>,
    /// Whether the credential has been revoked.
    pub revoked: bool,
}

/// One likely-playing session.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileNowPlayingDto {
    /// Stable device identity.
    pub device_id: String,
    /// Device label, when known.
    pub device_label: Option<String>,
    /// Client name, when known.
    pub client_name: Option<String>,
    /// Playback protocol.
    pub protocol: String,
    /// Track public id.
    pub track_id: String,
    /// Track title.
    pub track_title: String,
    /// Primary Release Artist name.
    pub artist_name: Option<String>,
    /// Containing Release title.
    pub release_title: Option<String>,
    /// Last reported position.
    pub position_millis: i64,
    /// Verified duration.
    pub duration_millis: i64,
    /// Last observation epoch milliseconds.
    pub last_seen_at_millis: i64,
    /// Instant after which the session is no longer likely playing.
    pub expected_end_at_millis: i64,
    /// `playing` or `paused`.
    pub state: String,
}

/// Device inventory.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileDevicesDto {
    /// Active interactive session families.
    pub sessions: Vec<ProfileSessionDto>,
    /// Compatibility credentials, newest first.
    pub compatibility_credentials: Vec<ProfileCredentialDto>,
}

/// Account profile response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileDto {
    /// Response generation epoch milliseconds.
    pub generated_at_millis: i64,
    /// Account lifecycle and administrative summary.
    pub account: ProfileAccountDto,
    /// All-time listener counts.
    pub counts: ProfileCountsDto,
    /// Bounded recent statistics.
    pub stats: ProfileStatsDto,
    /// Recent qualified plays, newest first.
    pub recent_activity: Vec<ProfileActivityDto>,
    /// Device inventory.
    pub devices: ProfileDevicesDto,
    /// Current likely-playing sessions.
    pub now_playing: Vec<ProfileNowPlayingDto>,
}

fn counts_dto(counts: ProfileCounts) -> ProfileCountsDto {
    ProfileCountsDto {
        favorite_tracks: counts.favorite_tracks,
        favorite_artists: counts.favorite_artists,
        favorite_releases: counts.favorite_releases,
        disliked_tracks: counts.disliked_tracks,
        disliked_artists: counts.disliked_artists,
        disliked_releases: counts.disliked_releases,
        rated_tracks: counts.rated_tracks,
        rated_artists: counts.rated_artists,
        rated_releases: counts.rated_releases,
        pinned_tracks: counts.pinned_tracks,
        pinned_artists: counts.pinned_artists,
        pinned_releases: counts.pinned_releases,
        qualified_plays: counts.qualified_plays,
        played_millis: counts.played_ms,
        distinct_tracks: counts.distinct_tracks,
        distinct_artists: counts.distinct_artists,
        distinct_releases: counts.distinct_releases,
    }
}

#[allow(clippy::too_many_lines)] // one aggregate maps directly onto the published schema
fn profile_dto(data: ProfileData, is_self: bool) -> ProfileDto {
    let grace_ms = crate::store::now_playing::LIKELY_PLAYING_GRACE_MS;
    ProfileDto {
        generated_at_millis: data.generated_at_ms,
        account: ProfileAccountDto {
            id: data.account.public_id.to_hyphenated(),
            display_name: data.account.display_name,
            status: data.account.status,
            created_at_millis: data.account.created_at_ms,
            capabilities: data.account.capabilities,
            verified_contacts: data.account.verified_contacts,
            passkeys: data.account.passkeys,
            active_sessions: data.account.active_sessions,
            avatar_revision: data.account.avatar_revision,
            is_self,
        },
        counts: counts_dto(data.counts),
        stats: ProfileStatsDto {
            from_millis: data.stats_from_ms,
            to_millis: data.stats_to_ms,
            timezone: data.stats_timezone,
            totals: ProfileTotalsDto {
                plays: data.stats.totals.plays,
                played_millis: data.stats.totals.played_ms,
                distinct_tracks: data.stats.totals.distinct_tracks,
                distinct_artists: data.stats.totals.distinct_artists,
                distinct_releases: data.stats.totals.distinct_releases,
            },
            days: data
                .stats
                .days
                .into_iter()
                .map(|day| ProfileDayDto {
                    date: day.date,
                    plays: day.plays,
                    played_millis: day.played_ms,
                })
                .collect(),
            top_tracks: data
                .stats
                .top_tracks
                .into_iter()
                .map(|track| ProfileTrackDto {
                    track_id: track.id.to_hyphenated(),
                    title: track.name,
                    plays: track.plays,
                    played_millis: track.played_ms,
                })
                .collect(),
            top_artists: data
                .stats
                .top_artists
                .into_iter()
                .map(|artist| ProfileArtistDto {
                    artist_id: artist.id.to_hyphenated(),
                    name: artist.name,
                    plays: artist.plays,
                    played_millis: artist.played_ms,
                })
                .collect(),
            top_releases: data
                .stats
                .top_releases
                .into_iter()
                .map(|release| ProfileReleaseDto {
                    release_id: release.id.to_hyphenated(),
                    title: release.title,
                    plays: release.plays,
                    played_millis: release.played_ms,
                })
                .collect(),
        },
        recent_activity: data
            .recent
            .into_iter()
            .map(|event| ProfileActivityDto {
                id: event.public_id.to_hyphenated(),
                track_id: event.track.to_hyphenated(),
                title: event.title,
                occurred_at_millis: event.occurred_at_ms,
                played_millis: event.played_ms,
                source: event.source,
            })
            .collect(),
        devices: ProfileDevicesDto {
            sessions: data
                .sessions
                .into_iter()
                .map(|session| ProfileSessionDto {
                    id: session.public_id.to_hyphenated(),
                    family_id: session.family_public.to_hyphenated(),
                    method: session.method,
                    issued_at_millis: session.issued_at_ms,
                    rotate_at_millis: session.rotate_at_ms,
                    absolute_expiry_millis: session.absolute_expiry_ms,
                    access_valid: session.access_valid,
                    current: session.current,
                })
                .collect(),
            compatibility_credentials: data
                .credentials
                .into_iter()
                .map(|credential| ProfileCredentialDto {
                    id: credential.public_id.to_hyphenated(),
                    protocol: credential.protocol,
                    label: credential.label,
                    created_at_millis: credential.created_at_ms,
                    last_used_at_millis: credential.last_used_ms,
                    revoked: credential.revoked,
                })
                .collect(),
        },
        now_playing: data
            .now_playing
            .into_iter()
            .map(|item| ProfileNowPlayingDto {
                expected_end_at_millis: crate::store::now_playing::expected_end_ms(&item, grace_ms),
                device_id: item.device_key,
                device_label: item.device_label,
                client_name: item.client_name,
                protocol: item.protocol,
                track_id: item.track.to_hyphenated(),
                track_title: item.track_title,
                artist_name: item.artist_name,
                release_title: item.release_title,
                position_millis: item.position_ms,
                duration_millis: item.duration_ms,
                last_seen_at_millis: item.last_seen_at_ms,
                state: item.state,
            })
            .collect(),
    }
}

fn encode_path_segment(value: &str) -> String {
    form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

fn settings_dto(settings: public_profile_store::ProfileSettings) -> ProfileSettingsDto {
    let profile_path = format!("/user/{}", settings.profile_key);
    let email_path = settings
        .email
        .as_deref()
        .map(|email| format!("/user/{}", encode_path_segment(email)));
    ProfileSettingsDto {
        profile_key: settings.profile_key,
        profile_path,
        email_path,
        is_public: settings.is_public,
        display_name: settings.display_name,
        tagline: settings.tagline,
        show_email: settings.show_email,
        email: settings.email,
        website_url: settings.website_url,
        show_website_url: settings.show_website_url,
        avatar_revision: settings.avatar_revision,
        updated_at_millis: settings.updated_at_ms,
    }
}

/// `GET /api/v1/profile/settings`
///
/// The authenticated account's public-profile settings. This is an interactive
/// account surface; an automation credential is denied because the response can
/// contain a selected contact address.
pub async fn settings(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<ProfileSettingsDto>, ApiError> {
    let api = api(&state)?;
    let settings = public_profile_store::settings(api.pool(), authenticated.account.public_id())
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("account"))?;
    Ok(Json(settings_dto(settings)))
}

/// `PATCH /api/v1/profile/settings`
///
/// Partial update of the authenticated account's public-profile settings. The
/// mutation requires recent interactive authentication and is audited.
pub async fn update_settings(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<ProfileSettingsUpdateRequest>,
) -> Result<Json<ProfileSettingsDto>, ApiError> {
    require_recent(&authenticated)?;
    let api = api(&state)?;
    let update = public_profile_store::ProfileSettingsUpdate {
        is_public: body.is_public,
        display_name: body.display_name,
        tagline: body.tagline,
        show_email: body.show_email,
        email: body.email,
        website_url: body.website_url,
        show_website_url: body.show_website_url,
    };
    let settings = public_profile_store::update_settings(
        api.pool(),
        authenticated.account.public_id(),
        &update,
        &authenticated.account_public(),
    )
    .await
    .map_err(|error| match error {
        crate::store::StoreError::NotFound => ApiError::not_found("account"),
        other => ApiError::from_store(other),
    })?;
    Ok(Json(settings_dto(settings)))
}

fn api(state: &AppState) -> Result<std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .cloned()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
}

/// `GET /api/v1/profile`
pub async fn own(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<ProfileQuery>,
) -> Result<Json<ProfileDto>, ApiError> {
    let api = api(&state)?;
    let timezone = query.timezone.as_deref().unwrap_or("UTC");
    let data = profile::load(
        api.pool(),
        authenticated.account.public_id(),
        authenticated.session_id,
        Timestamp::from_millis(system_now_ms()),
        timezone,
    )
    .await
    .map_err(ApiError::from_store)?
    .ok_or_else(|| ApiError::not_found("account"))?;
    Ok(Json(profile_dto(data, true)))
}

/// `GET /api/v1/admin/accounts/{account_id}/profile`
pub async fn admin(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(account_id): Path<String>,
    Query(query): Query<ProfileQuery>,
) -> Result<Json<ProfileDto>, ApiError> {
    let api = require_capability(&state, &authenticated, "admin_accounts").await?;
    let account = path_id::<kind::Account>(&account_id, "account")?;
    let timezone = query.timezone.as_deref().unwrap_or("UTC");
    let data = profile::load(
        api.pool(),
        account,
        None,
        Timestamp::from_millis(system_now_ms()),
        timezone,
    )
    .await
    .map_err(ApiError::from_store)?
    .ok_or_else(|| ApiError::not_found("account"))?;
    let is_self = account == authenticated.account.public_id();
    Ok(Json(profile_dto(data, is_self)))
}

fn avatar_error(error: ArtworkError) -> ApiError {
    match error {
        ArtworkError::NotFound => ApiError::not_found("avatar"),
        ArtworkError::Invalid(detail) => ApiError::bad_request("invalid_avatar", detail),
        ArtworkError::Process(detail) => ApiError::internal(detail),
        ArtworkError::Storage(error) => ApiError::unavailable(format!("avatar storage: {error}")),
        ArtworkError::Store(error) => ApiError::from_store(error),
    }
}

/// `GET /api/v1/profile/avatar` — the authenticated account's custom avatar.
///
/// The account comes from the credential, never from a parameter. Interactive
/// sessions and device credentials with `listener.read` are both permitted. A
/// custom avatar is absent until one is uploaded; missing bytes are `404`, never a
/// placeholder or another account's image.
pub async fn avatar(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let api = api(&state)?;
    let account = authenticated.account.public_id();
    let current = artwork::current(api.pool(), OwnerKind::Account, account.as_uuid())
        .await
        .map_err(avatar_error)?
        .ok_or_else(|| ApiError::not_found("avatar"))?;
    let etag = format!(
        "\"avatar-{}-{}\"",
        current.public_id.to_hyphenated(),
        current.revision
    );
    if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        == Some(etag.as_str())
    {
        let mut response = StatusCode::NOT_MODIFIED.into_response();
        set_avatar_headers(&mut response, &etag);
        return Ok(response);
    }
    let source = artwork::current_source(api.pool(), OwnerKind::Account, account.as_uuid())
        .await
        .map_err(avatar_error)?
        .ok_or_else(|| ApiError::not_found("avatar"))?;
    let volume = api
        .volumes()
        .get(source.volume_id)
        .ok_or_else(|| ApiError::unavailable("avatar storage volume is not mounted"))?;
    let bytes = volume
        .read_object(&source.relative_path)
        .map_err(|error| ApiError::unavailable(format!("avatar bytes: {error}")))?;
    let mut response = (StatusCode::OK, bytes).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_str(&source.media_type)
            .unwrap_or_else(|_| header::HeaderValue::from_static("application/octet-stream")),
    );
    set_avatar_headers(&mut response, &etag);
    Ok(response)
}

fn set_avatar_headers(response: &mut Response, etag: &str) {
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("private, max-age=60"),
    );
    if let Ok(value) = header::HeaderValue::from_str(etag) {
        response.headers_mut().insert(header::ETAG, value);
    }
}

/// `POST /api/v1/profile/avatar` — upload or replace the account avatar.
///
/// The account comes from the credential, never from a parameter. The bytes use
/// the existing artwork/Storage Volume pipeline and are never stored in the
/// database.
pub async fn upload_avatar(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<(StatusCode, Json<AccountAvatarDto>), ApiError> {
    require_recent(&authenticated)?;
    let api = api(&state)?;
    let max_avatar = api.max_artwork_bytes();
    if bytes.is_empty() || bytes.len() > max_avatar {
        return Err(ApiError::bad_request(
            "invalid_avatar",
            format!("avatar body must be between 1 byte and {max_avatar} bytes"),
        ));
    }
    let media_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let prepared =
        tokio::task::spawn_blocking(move || artwork::prepare_avatar(bytes.as_ref(), &media_type))
            .await
            .map_err(|error| ApiError::internal(format!("avatar worker failed: {error}")))?
            .map_err(avatar_error)?;
    let (volume_id, volume) = api
        .volumes()
        .writable()
        .ok_or_else(|| ApiError::unavailable("no writable storage volume is mounted"))?;
    let volume = volume.clone();
    let record = artwork::import(
        api.pool(),
        &volume,
        volume_id,
        OwnerKind::Account,
        authenticated.account.public_id().as_uuid(),
        &prepared,
        "upload",
        ArtworkRole::Primary,
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .map_err(avatar_error)?;
    Ok((
        StatusCode::CREATED,
        Json(AccountAvatarDto {
            revision: record.revision,
            width: record.width,
            height: record.height,
            media_type: prepared.media_type,
        }),
    ))
}

/// `DELETE /api/v1/profile/avatar` — remove the account avatar.
pub async fn delete_avatar(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<StatusCode, ApiError> {
    require_recent(&authenticated)?;
    let api = api(&state)?;
    let account = authenticated.account.public_id();
    let paths = artwork::delete_owner(api.pool(), OwnerKind::Account, account.as_uuid())
        .await
        .map_err(avatar_error)?;
    if paths.is_empty() {
        return Err(ApiError::not_found("avatar"));
    }
    for (volume_id, relative_path) in paths {
        if artwork::path_referenced_any(api.pool(), volume_id, &relative_path)
            .await
            .map_err(avatar_error)?
        {
            continue;
        }
        if let Some(volume) = api.volumes().get(volume_id)
            && let Err(error) = volume.remove_object(&relative_path)
        {
            tracing::warn!(%error, volume_id, path = %relative_path, "avatar file cleanup failed");
        }
    }
    Ok(StatusCode::NO_CONTENT)
}
