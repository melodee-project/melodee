//! Canonical metadata edit endpoints (PROD-02).
//!
//! Each endpoint is capability-gated by `admin_catalog`, requires the revision the
//! editor read, and returns the new revision. A stale revision is `409
//! revision_conflict`; a protected field is `409 lock_conflict`; neither
//! overwrites the other edit. The Admin UI re-reads the entity on conflict so the
//! operator can compare and retry.
//!
//! No endpoint replaces a canonical identity: Listener state, Release memberships
//! and asset references remain attached to the same internal identity.

use std::io::Read;

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use serde::{Deserialize, Deserializer, Serialize};

use super::{ApiError, Authenticated, path_id, require_capability};
use crate::http::AppState;
use crate::media::WorkDir;
use crate::media::tag_write::{self, TagProjection};
use crate::storage::MediaFormat;
use crate::store::editing::{
    self, ArtistExternalIds, CreditEdit, EditResult, MembershipPlacementEdit, ReleaseContextEdit,
    ReleaseExternalIds, TrackEditResult, TrackMetadataEdit,
};
use crate::store::editing::{ARTIST_KINDS, CREDIT_ROLES, RELEASE_CLASSIFICATIONS};
use crate::store::ingest::{AssetFacts, LocationInput};
use crate::store::tags::{self as tag_store, TagWriteContext};
use melodee_domain::public_id::{PublicId, kind};

/// Distinguish an absent optional field from an explicit `null`.
fn deserialize_some<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

const CAPABILITY: &str = "admin_catalog";

/// Edit result.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EditResultDto {
    /// New revision after the edit.
    pub revision: i64,
    /// New Release revision, when the save changed Release context.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_revision: Option<i64>,
}

impl From<EditResult> for EditResultDto {
    fn from(result: EditResult) -> Self {
        Self {
            revision: result.revision,
            release_revision: None,
        }
    }
}

impl From<TrackEditResult> for EditResultDto {
    fn from(result: TrackEditResult) -> Self {
        Self {
            revision: result.revision,
            release_revision: result.release_revision,
        }
    }
}

/// Artist edit body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistEditBody {
    /// Revision the editor read.
    pub revision: i64,
    /// New display name.
    pub display_name: Option<String>,
    /// New sort name; an empty string clears it.
    pub sort_name: Option<String>,
    /// New Artist kind.
    pub kind: Option<String>,
    /// Accepted `MusicBrainz` Artist UUID; an empty string clears it.
    pub musicbrainz_id: Option<String>,
    /// Accepted Wikidata QID (`Q<digits>`); an empty string clears it.
    pub wikidata_id: Option<String>,
}

/// Release edit body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseEditBody {
    /// Revision the editor read.
    pub revision: i64,
    /// New title.
    pub title: Option<String>,
    /// New canonical original year.
    pub original_year: Option<i16>,
    /// New main Artist public id.
    pub main_artist_id: Option<String>,
    /// New classification.
    pub classification: Option<String>,
    /// New Release kind (`real` or `virtual`).
    pub kind: Option<String>,
    /// Accepted `MusicBrainz` Release UUID; an empty string clears it.
    pub musicbrainz_release_id: Option<String>,
    /// Accepted `MusicBrainz` Release Group UUID; an empty string clears it.
    pub musicbrainz_release_group_id: Option<String>,
}

/// Track edit body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackEditBody {
    /// Revision the editor read.
    pub revision: i64,
    /// New title.
    #[serde(default)]
    pub title: Option<String>,
    /// New sort title; an empty string clears it.
    #[serde(default)]
    pub sort_title: Option<String>,
    /// New comment; an empty string clears it.
    #[serde(default)]
    pub comment: Option<String>,
    /// New BPM; `null` clears it.
    #[allow(clippy::option_option)]
    #[serde(default, deserialize_with = "deserialize_some")]
    pub bpm: Option<Option<i16>>,
    /// Optional Release Membership placement correction.
    #[serde(default)]
    pub membership: Option<MembershipEditBody>,
    /// Optional Release context correction.
    #[serde(default)]
    pub release: Option<ReleaseEditContextBody>,
}

/// One Release Membership placement correction.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MembershipEditBody {
    /// Membership public id.
    pub id: String,
    /// New disc number.
    #[serde(default)]
    pub disc_number: Option<i16>,
    /// New position.
    #[serde(default)]
    pub position: Option<i16>,
    /// New display title; an empty string clears it.
    #[serde(default)]
    pub display_title: Option<String>,
    /// New accepted-addition flag.
    #[serde(default)]
    pub is_addition: Option<bool>,
}

/// One Release-context correction submitted from the Track editor.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseEditContextBody {
    /// Release public id.
    pub id: String,
    /// Revision the editor read for the Release.
    pub revision: i64,
    /// New release title.
    #[serde(default)]
    pub title: Option<String>,
    /// New canonical original year.
    #[serde(default)]
    pub original_year: Option<i16>,
    /// New main Artist public id.
    #[serde(default)]
    pub main_artist_id: Option<String>,
    /// New classification.
    #[serde(default)]
    pub classification: Option<String>,
}

/// One credit input.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreditInput {
    /// Credited Artist public id.
    pub artist_id: String,
    /// Credit role.
    pub role: String,
    /// Position within the role.
    pub position: i16,
    /// Optional retained billing text.
    pub billing_text: Option<String>,
}

/// Track credits replacement body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackCreditsBody {
    /// Revision the editor read.
    pub revision: i64,
    /// Complete bounded credit set.
    pub credits: Vec<CreditInput>,
}

/// `PUT /api/v1/admin/artists/{artist_id}`
pub async fn update_artist(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
    Json(body): Json<ArtistEditBody>,
) -> Result<Json<EditResultDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let artist = path_id::<kind::Artist>(&artist_id, "artist")?;
    if body.revision < 1 {
        return Err(ApiError::bad_request(
            "invalid_revision",
            "revision must be at least 1",
        ));
    }
    let result = editing::update_artist(
        api.pool(),
        artist,
        body.revision,
        body.display_name.as_deref(),
        body.sort_name.as_deref(),
        body.kind.as_deref(),
        ArtistExternalIds {
            musicbrainz_id: body.musicbrainz_id.as_deref(),
            wikidata_id: body.wikidata_id.as_deref(),
        },
        &authenticated.account_public(),
        "administrative canonical correction",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(EditResultDto::from(result)))
}

/// `PUT /api/v1/admin/releases/{release_id}`
pub async fn update_release(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
    Json(body): Json<ReleaseEditBody>,
) -> Result<Json<EditResultDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let release = path_id::<kind::Release>(&release_id, "release")?;
    if body.revision < 1 {
        return Err(ApiError::bad_request(
            "invalid_revision",
            "revision must be at least 1",
        ));
    }
    let main_artist = body
        .main_artist_id
        .as_deref()
        .map(|value| path_id::<kind::Artist>(value, "mainArtistId"))
        .transpose()?;
    let result = editing::update_release(
        api.pool(),
        release,
        body.revision,
        body.title.as_deref(),
        body.original_year,
        main_artist,
        body.classification.as_deref(),
        body.kind.as_deref(),
        ReleaseExternalIds {
            musicbrainz_release_id: body.musicbrainz_release_id.as_deref(),
            musicbrainz_release_group_id: body.musicbrainz_release_group_id.as_deref(),
        },
        &authenticated.account_public(),
        "administrative canonical correction",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(EditResultDto::from(result)))
}

/// `PUT /api/v1/admin/tracks/{track_id}`
pub async fn update_track(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
    Json(body): Json<TrackEditBody>,
) -> Result<Json<EditResultDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let track = path_id::<kind::Track>(&track_id, "track")?;
    if body.revision < 1 {
        return Err(ApiError::bad_request(
            "invalid_revision",
            "revision must be at least 1",
        ));
    }
    let membership = match body.membership.as_ref() {
        Some(membership) => Some(MembershipPlacementEdit {
            membership_id: path_id::<kind::Membership>(&membership.id, "membershipId")?,
            disc_number: membership.disc_number,
            position: membership.position,
            display_title: membership.display_title.as_deref(),
            is_addition: membership.is_addition,
        }),
        None => None,
    };
    let release = body
        .release
        .as_ref()
        .map(|release| {
            let main_artist = release
                .main_artist_id
                .as_deref()
                .map(|value| path_id::<kind::Artist>(value, "mainArtistId"))
                .transpose()?;
            if release.revision < 1 {
                return Err(ApiError::bad_request(
                    "invalid_revision",
                    "release revision must be at least 1",
                ));
            }
            Ok(ReleaseContextEdit {
                release_id: path_id::<kind::Release>(&release.id, "releaseId")?,
                expected_revision: release.revision,
                title: release.title.as_deref(),
                original_year: release.original_year,
                main_artist_id: main_artist,
                classification: release.classification.as_deref(),
            })
        })
        .transpose()?;
    let edit = TrackMetadataEdit {
        revision: body.revision,
        title: body.title.as_deref(),
        sort_title: body.sort_title.as_deref(),
        comment: body.comment.as_deref(),
        bpm: body.bpm,
        membership,
        release,
    };
    let result = editing::update_track_metadata(
        api.pool(),
        track,
        &edit,
        &authenticated.account_public(),
        "administrative canonical correction",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(EditResultDto::from(result)))
}

/// `PUT /api/v1/admin/tracks/{track_id}/credits`
pub async fn replace_track_credits(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
    Json(body): Json<TrackCreditsBody>,
) -> Result<Json<EditResultDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let track = path_id::<kind::Track>(&track_id, "track")?;
    if body.revision < 1 {
        return Err(ApiError::bad_request(
            "invalid_revision",
            "revision must be at least 1",
        ));
    }
    let mut credits = Vec::with_capacity(body.credits.len());
    for credit in &body.credits {
        let artist = path_id::<kind::Artist>(&credit.artist_id, "artistId")?;
        credits.push(CreditEdit {
            artist_id: artist,
            role: credit.role.clone(),
            position: credit.position,
            billing_text: credit.billing_text.clone(),
        });
    }
    let result = editing::replace_track_credits(
        api.pool(),
        track,
        body.revision,
        &credits,
        &authenticated.account_public(),
        "administrative canonical correction",
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(EditResultDto::from(result)))
}

/// One asset descriptor shown by the tag editor.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TagAssetDto {
    /// Asset public id.
    pub id: String,
    /// Stored media format.
    pub format: String,
    /// Stored content digest.
    pub digest: String,
    /// Verified byte size.
    pub byte_size: i64,
}

/// The current id3-style projection and its source asset.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackTagsDto {
    /// Current Track revision.
    pub revision: i64,
    /// Membership selected as the tag context, when one exists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub membership_id: Option<String>,
    /// Preferred asset, when one is available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset: Option<TagAssetDto>,
    /// Deterministic managed tag projection.
    pub tags: TagProjection,
}

/// The result of one tag write-back.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackTagWriteDto {
    /// `written` when a new asset revision became preferred, `unchanged` when
    /// the projection already produced the preferred asset.
    pub status: &'static str,
    /// Current Track revision (unchanged by the media write).
    pub revision: i64,
    /// Asset that was preferred before the write.
    pub previous_asset_id: String,
    /// Asset that is preferred after the write.
    pub asset_id: String,
    /// Projection that was written.
    pub tags: TagProjection,
}

/// Optional tag-context selection.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TagQuery {
    /// Membership public id; omitted uses the first stable membership.
    pub membership_id: Option<String>,
}

/// Tag write request.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagWriteBody {
    /// Revision the editor read.
    pub revision: i64,
    /// Membership public id; omitted uses the first stable membership.
    #[serde(default)]
    pub membership_id: Option<String>,
}

fn tag_asset_dto(context: &TagWriteContext) -> Option<TagAssetDto> {
    context.preferred_asset.as_ref().map(|asset| TagAssetDto {
        id: asset.public_id.to_hyphenated(),
        format: asset.media_format.clone(),
        digest: asset.content_digest.clone(),
        byte_size: asset.byte_size,
    })
}

fn media_failure(error: crate::media::MediaError) -> ApiError {
    tracing::warn!(reason = error.reason_code(), "track tag write failed");
    match error {
        crate::media::MediaError::ToolMissing { .. } => ApiError::unavailable_code(
            "media_tool_unavailable",
            "the media tagging tool is not available",
        ),
        other => ApiError::unprocessable(
            "tag_write_failed",
            format!("the media tag rewrite failed ({})", other.reason_code()),
        ),
    }
}

fn storage_failure(error: &crate::storage::StorageError) -> ApiError {
    tracing::warn!(
        reason = error.reason_code(),
        "track tag write storage failure"
    );
    ApiError::unavailable_code(
        "storage_unavailable",
        "the media volume is not available for writing",
    )
}

/// `GET /api/v1/admin/tracks/{track_id}/tags`
pub async fn track_tags(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
    Query(query): Query<TagQuery>,
) -> Result<Json<TrackTagsDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let track = path_id::<kind::Track>(&track_id, "track")?;
    let membership = query
        .membership_id
        .as_deref()
        .map(|value| path_id::<kind::Membership>(value, "membershipId"))
        .transpose()?;
    let context = tag_store::tag_write_context(
        api.pool(),
        track.as_uuid(),
        membership.map(PublicId::as_uuid),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(TrackTagsDto {
        revision: context.revision,
        membership_id: context.membership_id.map(PublicId::to_hyphenated),
        asset: tag_asset_dto(&context),
        tags: context.tags,
    }))
}

/// `POST /api/v1/admin/tracks/{track_id}/tags/write`
#[allow(clippy::too_many_lines)]
pub async fn write_track_tags(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(track_id): Path<String>,
    Json(body): Json<TagWriteBody>,
) -> Result<Json<TrackTagWriteDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let track = path_id::<kind::Track>(&track_id, "track")?;
    if body.revision < 1 {
        return Err(ApiError::bad_request(
            "invalid_revision",
            "revision must be at least 1",
        ));
    }
    let membership = body
        .membership_id
        .as_deref()
        .map(|value| path_id::<kind::Membership>(value, "membershipId"))
        .transpose()?;
    let context = tag_store::tag_write_context(
        api.pool(),
        track.as_uuid(),
        membership.map(PublicId::as_uuid),
    )
    .await
    .map_err(ApiError::from_store)?;
    if context.revision != body.revision {
        return Err(ApiError::conflict(
            "revision_conflict",
            "the Track was changed by another request; refresh and retry",
        ));
    }
    let Some(source_asset) = context.preferred_asset.as_ref() else {
        return Err(ApiError::conflict(
            "no_preferred_asset",
            "the Track has no available preferred media asset to tag",
        ));
    };
    let format = MediaFormat::parse(&source_asset.media_format).ok_or_else(|| {
        ApiError::internal("the preferred media format is not supported for tagging")
    })?;
    let volume = api
        .volumes()
        .get(source_asset.volume_id)
        .cloned()
        .ok_or_else(|| {
            ApiError::unavailable_code(
                "storage_unavailable",
                "the media volume for this Track is not mounted",
            )
        })?;
    let owner_epoch = volume.owner_epoch();
    let owner_epoch_db = i64::try_from(owner_epoch)
        .map_err(|_| ApiError::internal("the volume owner epoch is out of range"))?;
    let volume_for_cleanup = volume.clone();
    let relative_path = source_asset.relative_path.clone();
    let expected_size = u64::try_from(source_asset.byte_size)
        .map_err(|_| ApiError::internal("stored media size is invalid"))?;
    let tags = context.tags.clone();

    let (facts, digest, published) = tokio::task::spawn_blocking(move || {
        let work = WorkDir::create("tag-write").map_err(media_failure)?;
        let mut source = volume
            .open_object(&relative_path)
            .map_err(|error| storage_failure(&error))?;
        let extension = format.as_str();
        let source_path = work.join(&format!("source.{extension}"));
        let tagged_path = work.join(&format!("tagged.{extension}"));
        let mut staged = std::fs::File::create(&source_path).map_err(|error| {
            ApiError::internal(format!("could not stage the preferred media: {error}"))
        })?;
        let copied = std::io::copy(
            &mut source.by_ref().take(expected_size.saturating_add(1)),
            &mut staged,
        )
        .map_err(|error| {
            ApiError::internal(format!("could not read the preferred media: {error}"))
        })?;
        staged.sync_all().map_err(|error| {
            ApiError::internal(format!("could not stage the preferred media: {error}"))
        })?;
        if copied != expected_size {
            return Err(ApiError::conflict(
                "tag_source_changed",
                "the preferred media object changed; refresh and retry",
            ));
        }
        let facts = tag_write::rewrite(&source_path, &tagged_path, &tags).map_err(media_failure)?;
        let digest = crate::media::digest_of(&tagged_path).map_err(media_failure)?;
        let output = std::fs::File::open(&tagged_path).map_err(|error| {
            ApiError::internal(format!("could not open the tagged media: {error}"))
        })?;
        let published = volume
            .publish(owner_epoch, &digest, format, output)
            .map_err(|error| storage_failure(&error))?;
        Ok::<_, ApiError>((facts, digest, published))
    })
    .await
    .map_err(|error| ApiError::internal(format!("tag write task failed: {error}")))??;

    let byte_size = i64::try_from(published.byte_size)
        .map_err(|_| ApiError::internal("the tagged media is too large"))?;
    let asset_facts = AssetFacts {
        digest_algorithm: "sha256",
        content_digest: &digest,
        byte_size,
        media_format: &source_asset.media_format,
        sample_rate_hz: facts
            .sample_rate_hz
            .and_then(|value| i32::try_from(value).ok()),
        channel_count: facts.channel_count.map(i16::from),
        duration_ms: i64::try_from(facts.duration_ms).ok(),
        bitrate_kbps: facts
            .bitrate_kbps
            .and_then(|value| i16::try_from(value).ok()),
        source_lineage: source_asset.source_lineage.as_deref(),
    };
    let location = LocationInput {
        volume_id: source_asset.volume_id,
        relative_path: &published.relative_path,
        byte_size,
        generation: 1,
        owner_epoch: owner_epoch_db,
    };
    let record = tag_store::record_tag_asset(
        api.pool(),
        track,
        body.revision,
        source_asset.key,
        &source_asset.content_digest,
        &asset_facts,
        &location,
        &authenticated.account_public(),
    )
    .await;
    let record = match record {
        Ok(record) => record,
        Err(error) => {
            if !published.reused {
                let path = published.relative_path.clone();
                let _ =
                    tokio::task::spawn_blocking(move || volume_for_cleanup.remove_object(&path))
                        .await;
            }
            return Err(ApiError::from_store(error));
        }
    };
    let status = if record.asset_id == source_asset.public_id {
        "unchanged"
    } else {
        "written"
    };
    Ok(Json(TrackTagWriteDto {
        status,
        revision: context.revision,
        previous_asset_id: source_asset.public_id.to_hyphenated(),
        asset_id: record.asset_id.to_hyphenated(),
        tags: context.tags,
    }))
}

/// The accepted enum values, so the Admin UI never invents a vocabulary.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EditVocabularyDto {
    /// Artist kinds.
    pub artist_kinds: Vec<&'static str>,
    /// Release classifications.
    pub release_classifications: Vec<&'static str>,
    /// Track credit roles.
    pub credit_roles: Vec<&'static str>,
}

/// `GET /api/v1/admin/editing/vocabulary`
pub async fn vocabulary(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<EditVocabularyDto>, ApiError> {
    let _api = require_capability(&state, &authenticated, CAPABILITY).await?;
    Ok(Json(EditVocabularyDto {
        artist_kinds: ARTIST_KINDS.to_vec(),
        release_classifications: RELEASE_CLASSIFICATIONS.to_vec(),
        credit_roles: CREDIT_ROLES.to_vec(),
    }))
}

// Keep the public identifier type referenced so the module documents that every
// input is a public identifier, never an internal key.
#[allow(dead_code)]
type _PublicArtist = PublicId<kind::Artist>;
