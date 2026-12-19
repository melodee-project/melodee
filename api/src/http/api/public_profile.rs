//! Public listener profile surface (ADR-0095).
//!
//! `GET /api/v1/public/profiles/{identifier}` is an anonymous, opt-in
//! projection. The identifier is the stable profile key, the account public id
//! or an active verified email contact. Unknown, private and disabled accounts
//! are indistinguishable (`404`). The response is an explicit allowlist and
//! never includes contacts other than a selected displayed email, devices,
//! sessions, credentials, now-playing, favorites, ratings, dislikes, pins,
//! capabilities or account settings.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};

use super::profile::{ProfileDayDto, ProfileTotalsDto};
use super::{ApiError, system_now_ms};
use crate::artwork::{self, ArtworkError, OwnerKind};
use crate::http::AppState;
use crate::store::public_profile::{self, PublicProfileData};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;

/// Optional public profile query.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PublicProfileQuery {
    /// IANA timezone for the statistics day buckets (default UTC).
    pub timezone: Option<String>,
}

/// All-time public listening totals.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PublicProfileCountsDto {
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

/// One public top Track.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PublicProfileTrackDto {
    /// Track public id.
    pub track_id: String,
    /// Title.
    pub title: String,
    /// Representative Artist public id, when present.
    pub artist_id: Option<String>,
    /// Representative Artist name, when present.
    pub artist_name: Option<String>,
    /// Representative Release public id, when present.
    pub release_id: Option<String>,
    /// Representative Release title, when present.
    pub release_title: Option<String>,
    /// Preferred-asset duration, when known.
    pub duration_millis: Option<i64>,
    /// Qualified plays in the window.
    pub plays: i64,
    /// Played milliseconds in the window.
    pub played_millis: i64,
    /// Public artwork URL.
    pub artwork_url: String,
}

/// One public top Artist.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PublicProfileArtistDto {
    /// Artist public id.
    pub artist_id: String,
    /// Artist name.
    pub name: String,
    /// Qualified plays in the window.
    pub plays: i64,
    /// Played milliseconds in the window.
    pub played_millis: i64,
    /// Public artwork URL.
    pub artwork_url: String,
}

/// One public top Release.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PublicProfileReleaseDto {
    /// Release public id.
    pub release_id: String,
    /// Title.
    pub title: String,
    /// Main Release Artist public id.
    pub artist_id: Option<String>,
    /// Main Release Artist name.
    pub artist_name: Option<String>,
    /// Qualified plays in the window.
    pub plays: i64,
    /// Played milliseconds in the window.
    pub played_millis: i64,
    /// Public artwork URL.
    pub artwork_url: String,
}

/// One public recent qualified play.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PublicProfileActivityDto {
    /// Listening-event public id.
    pub id: String,
    /// Track public id.
    pub track_id: String,
    /// Track title.
    pub title: String,
    /// Representative Artist public id.
    pub artist_id: Option<String>,
    /// Representative Artist name.
    pub artist_name: Option<String>,
    /// Representative Release public id.
    pub release_id: Option<String>,
    /// Representative Release title.
    pub release_title: Option<String>,
    /// Occurrence epoch milliseconds.
    pub occurred_at_millis: i64,
    /// Played milliseconds.
    pub played_millis: i64,
    /// Preferred-asset duration, when known.
    pub duration_millis: Option<i64>,
    /// Public artwork URL.
    pub artwork_url: String,
}

/// One public playlist summary.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PublicProfilePlaylistDto {
    /// Playlist public id.
    pub id: String,
    /// Playlist title.
    pub title: String,
    /// Playlist description.
    pub description: Option<String>,
    /// Playlist kind.
    pub kind: &'static str,
    /// Stored entry count.
    pub entry_count: i64,
    /// Last update epoch milliseconds.
    pub updated_at_millis: i64,
    /// Public playlist artwork URL, when assigned.
    pub artwork_url: Option<String>,
}

/// Public listening statistics for the declared window.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PublicProfileStatsDto {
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
    pub top_tracks: Vec<PublicProfileTrackDto>,
    /// Top Artists.
    pub top_artists: Vec<PublicProfileArtistDto>,
    /// Top Releases.
    pub top_releases: Vec<PublicProfileReleaseDto>,
}

/// Public listener profile response.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PublicProfileDto {
    /// Response generation epoch milliseconds.
    pub generated_at_millis: i64,
    /// Stable public profile key.
    pub profile_key: String,
    /// Canonical public profile path.
    pub profile_path: String,
    /// Account display name.
    pub display_name: String,
    /// Public tagline, when set.
    pub tagline: Option<String>,
    /// Account creation epoch milliseconds.
    pub created_at_millis: i64,
    /// Displayed verified email, only when the owner enabled display.
    pub email: Option<String>,
    /// Website URL, only when the owner enabled display.
    pub website_url: Option<String>,
    /// Public avatar URL, when an avatar exists.
    pub avatar_url: Option<String>,
    /// All-time public listening totals.
    pub counts: PublicProfileCountsDto,
    /// Bounded 30-day statistics.
    pub stats: PublicProfileStatsDto,
    /// Recent qualified plays, newest first.
    pub recent_activity: Vec<PublicProfileActivityDto>,
    /// Active public playlists owned by the account.
    pub playlists: Vec<PublicProfilePlaylistDto>,
}

fn track_artwork_url(track: PublicId<kind::Track>) -> String {
    format!("/api/v1/artworks/track/{}", track.to_hyphenated())
}

fn artist_artwork_url(artist: PublicId<kind::Artist>) -> String {
    format!("/api/v1/artworks/artist/{}", artist.to_hyphenated())
}

fn release_artwork_url(release: PublicId<kind::Release>) -> String {
    format!("/api/v1/artworks/release/{}", release.to_hyphenated())
}

#[allow(clippy::too_many_lines)] // one explicit public allowlist mapping
fn public_profile_dto(data: PublicProfileData) -> PublicProfileDto {
    let identity = data.identity;
    let profile_path = format!("/user/{}", identity.profile_key);
    let avatar_url = identity
        .avatar_revision
        .map(|_| format!("/api/v1/public/profiles/{}/avatar", identity.profile_key));
    PublicProfileDto {
        generated_at_millis: i64::try_from(system_now_ms()).unwrap_or(i64::MAX),
        profile_key: identity.profile_key,
        profile_path,
        display_name: identity.display_name,
        tagline: identity.tagline,
        created_at_millis: identity.created_at_ms,
        email: identity.email,
        website_url: identity.website_url,
        avatar_url,
        counts: PublicProfileCountsDto {
            qualified_plays: data.counts.qualified_plays,
            played_millis: data.counts.played_ms,
            distinct_tracks: data.counts.distinct_tracks,
            distinct_artists: data.counts.distinct_artists,
            distinct_releases: data.counts.distinct_releases,
        },
        stats: PublicProfileStatsDto {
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
                .map(|track| PublicProfileTrackDto {
                    track_id: track.track.to_hyphenated(),
                    title: track.title,
                    artist_id: track.artist_id.map(PublicId::to_hyphenated),
                    artist_name: track.artist_name,
                    release_id: track.release_id.map(PublicId::to_hyphenated),
                    release_title: track.release_title,
                    duration_millis: track.duration_ms,
                    plays: track.plays,
                    played_millis: track.played_ms,
                    artwork_url: track_artwork_url(track.track),
                })
                .collect(),
            top_artists: data
                .stats
                .top_artists
                .into_iter()
                .map(|artist| PublicProfileArtistDto {
                    artist_id: artist.id.to_hyphenated(),
                    name: artist.name,
                    plays: artist.plays,
                    played_millis: artist.played_ms,
                    artwork_url: artist_artwork_url(artist.id),
                })
                .collect(),
            top_releases: data
                .stats
                .top_releases
                .into_iter()
                .map(|release| PublicProfileReleaseDto {
                    release_id: release.release.to_hyphenated(),
                    title: release.title,
                    artist_id: release.artist_id.map(PublicId::to_hyphenated),
                    artist_name: release.artist_name,
                    plays: release.plays,
                    played_millis: release.played_ms,
                    artwork_url: release_artwork_url(release.release),
                })
                .collect(),
        },
        recent_activity: data
            .recent
            .into_iter()
            .map(|event| PublicProfileActivityDto {
                id: event.id.to_hyphenated(),
                track_id: event.track.to_hyphenated(),
                title: event.title,
                artist_id: event.artist_id.map(PublicId::to_hyphenated),
                artist_name: event.artist_name,
                release_id: event.release_id.map(PublicId::to_hyphenated),
                release_title: event.release_title,
                occurred_at_millis: event.occurred_at_ms,
                played_millis: event.played_ms,
                duration_millis: event.duration_ms,
                artwork_url: track_artwork_url(event.track),
            })
            .collect(),
        playlists: data
            .playlists
            .into_iter()
            .map(|playlist| PublicProfilePlaylistDto {
                id: playlist.public_id.to_hyphenated(),
                title: playlist.title,
                description: playlist.description,
                kind: playlist.kind.as_str(),
                entry_count: playlist.entry_count,
                updated_at_millis: playlist.updated_at_ms,
                artwork_url: playlist.artwork.map(|_| {
                    format!(
                        "/api/v1/artworks/playlist/{}",
                        playlist.public_id.to_hyphenated()
                    )
                }),
            })
            .collect(),
    }
}

fn api(state: &AppState) -> Result<std::sync::Arc<super::NativeApi>, ApiError> {
    state
        .api()
        .cloned()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))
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

/// `GET /api/v1/public/profiles/{identifier}`
pub async fn view(
    State(state): State<AppState>,
    Path(identifier): Path<String>,
    Query(query): Query<PublicProfileQuery>,
) -> Result<Response, ApiError> {
    let api = api(&state)?;
    let timezone = query.timezone.as_deref().unwrap_or("UTC");
    let now = Timestamp::from_millis(system_now_ms());
    let data = public_profile::load_public(api.pool(), &identifier, now, timezone)
        .await
        .map_err(ApiError::from_store)?
        .ok_or_else(|| ApiError::not_found("profile"))?;
    let mut response = Json(public_profile_dto(data)).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

/// `GET /api/v1/public/profiles/{identifier}/avatar`
///
/// Serves the current avatar of a public profile. Unknown, private and disabled
/// accounts are indistinguishable from an absent avatar. The response is
/// `no-store` so hiding the profile takes effect immediately.
pub async fn avatar(
    State(state): State<AppState>,
    Path(identifier): Path<String>,
) -> Result<Response, ApiError> {
    let api = api(&state)?;
    let Some(identity) = public_profile::public_identity(api.pool(), &identifier)
        .await
        .map_err(ApiError::from_store)?
    else {
        return Err(ApiError::not_found("profile"));
    };
    let source =
        artwork::current_source(api.pool(), OwnerKind::Account, identity.account.as_uuid())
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
        HeaderValue::from_str(&source.media_type)
            .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream")),
    );
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}
