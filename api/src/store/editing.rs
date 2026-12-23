//! Canonical Artist/Release/Track metadata correction (PROD-02).
//!
//! Edits are bounded, field-validated and conditional: each request carries the
//! revision the editor read, every changed field is checked against an active
//! editorial lock, and one transaction applies the change, increments the
//! revision and appends an operations-audit row. A stale revision is a conflict
//! and never overwrites another edit.
//!
//! The canonical identity is never replaced. Listener state (favorites, ratings,
//! dislikes, listening history), Release memberships and asset references are
//! keyed by the internal identity and therefore survive a metadata edit.
//!
//! Search and compatibility views read the persisted normalized keys, so a title
//! or name edit propagates to browse, native search and the compatibility
//! adapters without a separate projection.

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::text::search_key;
use sqlx::types::Uuid;
use sqlx::{PgPool, Postgres, Transaction};

use super::StoreError;

/// Role spellings accepted for a Track credit.
pub const CREDIT_ROLES: [&str; 13] = [
    "primary_artist",
    "featured_artist",
    "composer",
    "lyricist",
    "arranger",
    "conductor",
    "orchestra",
    "ensemble",
    "soloist",
    "narrator",
    "producer",
    "remixer",
    "other",
];

/// Artist kind spellings accepted for an edit.
pub const ARTIST_KINDS: [&str; 7] = [
    "person",
    "group",
    "ensemble",
    "orchestra",
    "choir",
    "organization",
    "system",
];

/// Release kind spellings accepted for an edit.
pub const RELEASE_KINDS: [&str; 2] = ["real", "virtual"];

/// Release classification spellings.
pub const RELEASE_CLASSIFICATIONS: [&str; 11] = [
    "studio",
    "ep",
    "single",
    "live",
    "compilation",
    "remix",
    "soundtrack",
    "original_cast",
    "classical",
    "spoken_word",
    "other",
];

type RawArtist = (i64, String, Option<String>, String, i64, Option<String>);

/// One Track credit in an edit request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditEdit {
    /// Artist public id.
    pub artist_id: PublicId<kind::Artist>,
    /// Role spelling (see [`CREDIT_ROLES`]).
    pub role: String,
    /// Position within the role; 1-1000.
    pub position: i16,
    /// Optional source billing text retained on the relationship.
    pub billing_text: Option<String>,
}

/// The result of a successful metadata edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditResult {
    /// New revision.
    pub revision: i64,
}

/// The result of a full Track editor save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackEditResult {
    /// New Track revision.
    pub revision: i64,
    /// New Release revision, when Release context was edited.
    pub release_revision: Option<i64>,
}

/// Optional Release-context correction submitted from the Track editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseContextEdit<'a> {
    /// Release public id.
    pub release_id: PublicId<kind::Release>,
    /// Revision the editor read for the Release.
    pub expected_revision: i64,
    /// New title, when changed.
    pub title: Option<&'a str>,
    /// New canonical original year, when changed.
    pub original_year: Option<i16>,
    /// New main Artist public id, when changed.
    pub main_artist_id: Option<PublicId<kind::Artist>>,
    /// New classification, when changed.
    pub classification: Option<&'a str>,
}

/// Optional Release Membership placement correction from the Track editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembershipPlacementEdit<'a> {
    /// Membership public id.
    pub membership_id: PublicId<kind::Membership>,
    /// New disc number, when changed.
    pub disc_number: Option<i16>,
    /// New position, when changed.
    pub position: Option<i16>,
    /// New display title; an empty string clears it.
    pub display_title: Option<&'a str>,
    /// New accepted-addition flag, when changed.
    pub is_addition: Option<bool>,
}

/// A full Track editor save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackMetadataEdit<'a> {
    /// Revision the editor read for the Track.
    pub revision: i64,
    /// New title, when changed.
    pub title: Option<&'a str>,
    /// New sort title; an empty string clears it.
    pub sort_title: Option<&'a str>,
    /// New comment; an empty string clears it.
    pub comment: Option<&'a str>,
    /// New BPM; `Some(None)` clears it.
    #[allow(clippy::option_option)]
    pub bpm: Option<Option<i16>>,
    /// Optional Release placement correction.
    pub membership: Option<MembershipPlacementEdit<'a>>,
    /// Optional Release context correction.
    pub release: Option<ReleaseContextEdit<'a>>,
}

/// Accepted external identifiers editable on an Artist.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ArtistExternalIds<'a> {
    /// `MusicBrainz` Artist UUID; empty string clears the accepted identifier.
    pub musicbrainz_id: Option<&'a str>,
    /// Wikidata QID (`Q<digits>`); empty string clears the accepted identifier.
    pub wikidata_id: Option<&'a str>,
}

/// Accepted external identifiers editable on a Release.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReleaseExternalIds<'a> {
    /// `MusicBrainz` Release UUID; empty string clears the accepted identifier.
    pub musicbrainz_release_id: Option<&'a str>,
    /// `MusicBrainz` Release Group UUID; empty string clears the accepted identifier.
    pub musicbrainz_release_group_id: Option<&'a str>,
}

/// Stored accepted Artist external identifiers returned in detail views.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AcceptedArtistExternalIds {
    /// Accepted `MusicBrainz` Artist UUID.
    pub musicbrainz_id: Option<String>,
    /// Accepted Wikidata QID.
    pub wikidata_id: Option<String>,
}

/// Stored accepted Release external identifiers returned in detail views.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AcceptedReleaseExternalIds {
    /// Accepted `MusicBrainz` Release UUID.
    pub musicbrainz_release_id: Option<String>,
    /// Accepted `MusicBrainz` Release Group UUID.
    pub musicbrainz_release_group_id: Option<String>,
}

fn validate_optional_uuid_id(value: &str, field: &str) -> Result<Option<String>, StoreError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let parsed = Uuid::parse_str(trimmed).map_err(|_| {
        StoreError::InvalidInput(format!("{field} must be a valid MusicBrainz UUID"))
    })?;
    Ok(Some(parsed.hyphenated().to_string()))
}

fn validate_optional_wikidata_id(value: &str) -> Result<Option<String>, StoreError> {
    let trimmed = value.trim().to_ascii_uppercase();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let Some(digits) = trimmed.strip_prefix('Q') else {
        return Err(StoreError::InvalidInput(
            "wikidataId must have Q<digits> form (for example Q12345)".to_owned(),
        ));
    };
    if digits.is_empty()
        || digits.starts_with('0')
        || digits.len() > 20
        || !digits.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(StoreError::InvalidInput(
            "wikidataId must have Q<digits> form (for example Q12345)".to_owned(),
        ));
    }
    Ok(Some(trimmed))
}

async fn replace_artist_external_identifier(
    tx: &mut Transaction<'_, Postgres>,
    artist_key: i64,
    namespace: &str,
    value: Option<&str>,
    actor: &str,
) -> Result<(), StoreError> {
    sqlx::query(
        "DELETE FROM artist_external_identifier \
         WHERE artist_id = $1 AND namespace = $2 AND status = 'accepted'",
    )
    .bind(artist_key)
    .bind(namespace)
    .execute(&mut **tx)
    .await?;
    if let Some(value) = value {
        let evidence = format!("admin-edit:{actor}");
        sqlx::query(
            "INSERT INTO artist_external_identifier \
             (artist_id, namespace, value, status, evidence_ref) \
             VALUES ($1, $2, $3, 'accepted', $4)",
        )
        .bind(artist_key)
        .bind(namespace)
        .bind(value)
        .bind(&evidence)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

async fn replace_release_external_identifier(
    tx: &mut Transaction<'_, Postgres>,
    release_key: i64,
    namespace: &str,
    value: Option<&str>,
    actor: &str,
) -> Result<(), StoreError> {
    sqlx::query(
        "DELETE FROM release_external_identifier \
         WHERE release_id = $1 AND namespace = $2 AND status = 'accepted'",
    )
    .bind(release_key)
    .bind(namespace)
    .execute(&mut **tx)
    .await?;
    if let Some(value) = value {
        let evidence = format!("admin-edit:{actor}");
        sqlx::query(
            "INSERT INTO release_external_identifier \
             (release_id, namespace, value, status, evidence_ref) \
             VALUES ($1, $2, $3, 'accepted', $4)",
        )
        .bind(release_key)
        .bind(namespace)
        .bind(value)
        .bind(&evidence)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// Read accepted external identifiers for an Artist.
///
/// # Errors
/// Returns [`StoreError`] on database failure.
pub async fn accepted_artist_external_ids(
    pool: &PgPool,
    artist: PublicId<kind::Artist>,
) -> Result<AcceptedArtistExternalIds, StoreError> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT e.namespace, e.value \
         FROM artist_external_identifier e \
         JOIN artist a ON a.id = e.artist_id \
         WHERE a.public_id = $1 AND a.retired_at IS NULL \
           AND e.status = 'accepted' \
           AND e.namespace IN ('musicbrainz', 'wikidata') \
         ORDER BY e.created_at DESC, e.id DESC",
    )
    .bind(artist.as_uuid())
    .fetch_all(pool)
    .await?;
    let mut result = AcceptedArtistExternalIds::default();
    for (namespace, value) in rows {
        match namespace.as_str() {
            "musicbrainz" if result.musicbrainz_id.is_none() => {
                result.musicbrainz_id = Some(value);
            }
            "wikidata" if result.wikidata_id.is_none() => {
                result.wikidata_id = Some(value);
            }
            _ => {}
        }
    }
    Ok(result)
}

/// Read accepted external identifiers for a Release.
///
/// # Errors
/// Returns [`StoreError`] on database failure.
pub async fn accepted_release_external_ids(
    pool: &PgPool,
    release: PublicId<kind::Release>,
) -> Result<AcceptedReleaseExternalIds, StoreError> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT e.namespace, e.value \
         FROM release_external_identifier e \
         JOIN release r ON r.id = e.release_id \
         WHERE r.public_id = $1 AND r.retired_at IS NULL \
           AND e.status = 'accepted' \
           AND e.namespace IN ('musicbrainz', 'musicbrainz_release_group') \
         ORDER BY e.created_at DESC, e.id DESC",
    )
    .bind(release.as_uuid())
    .fetch_all(pool)
    .await?;
    let mut result = AcceptedReleaseExternalIds::default();
    for (namespace, value) in rows {
        match namespace.as_str() {
            "musicbrainz" if result.musicbrainz_release_id.is_none() => {
                result.musicbrainz_release_id = Some(value);
            }
            "musicbrainz_release_group" if result.musicbrainz_release_group_id.is_none() => {
                result.musicbrainz_release_group_id = Some(value);
            }
            _ => {}
        }
    }
    Ok(result)
}

fn validate_optional_text(
    value: &str,
    field: &str,
    limit: usize,
) -> Result<Option<String>, StoreError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > limit {
        return Err(StoreError::InvalidInput(format!(
            "{field} must be at most {limit} characters"
        )));
    }
    if trimmed.contains('\0') {
        return Err(StoreError::InvalidInput(format!(
            "{field} must not contain NUL"
        )));
    }
    Ok(Some(trimmed.to_owned()))
}

fn validate_title(value: &str, field: &str) -> Result<String, StoreError> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 1_000 {
        return Err(StoreError::InvalidInput(format!(
            "{field} must be 1-1000 characters"
        )));
    }
    if search_key(trimmed).is_none() {
        return Err(StoreError::InvalidInput(format!(
            "{field} must contain a usable letter or digit"
        )));
    }
    Ok(trimmed.to_owned())
}

fn validate_sort_name(value: &str) -> Result<Option<String>, StoreError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > 1_000 {
        return Err(StoreError::InvalidInput(
            "sortName must be at most 1000 characters".to_owned(),
        ));
    }
    Ok(Some(trimmed.to_owned()))
}

async fn audit(
    tx: &mut Transaction<'_, Postgres>,
    actor: &str,
    action: &str,
    target: &str,
    detail: &str,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO operations_audit (actor, action, target, detail) VALUES ($1, $2, $3, $4)",
    )
    .bind(actor)
    .bind(action)
    .bind(target)
    .bind(detail)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn locked_value(
    tx: &mut Transaction<'_, Postgres>,
    table: &str,
    key_column: &str,
    key: i64,
    field: &str,
) -> Result<Option<String>, StoreError> {
    // Table/column names are compile-time constants from this module, never
    // client input.
    let sql = format!(
        "SELECT locked_value FROM {table} WHERE {key_column} = $1 AND field = $2 \
           AND released_at IS NULL"
    );
    let row: Option<(String,)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(key)
        .bind(field)
        .fetch_optional(&mut **tx)
        .await?;
    Ok(row.map(|(value,)| value))
}

fn check_lock(locked: Option<&str>, proposed: &str, scope: &str) -> Result<(), StoreError> {
    if let Some(locked) = locked
        && locked != proposed
    {
        return Err(StoreError::LockConflict {
            scope: scope.to_owned(),
        });
    }
    Ok(())
}

/// Correct an Artist's display name, sort name and kind.
///
/// Passing `None` leaves a field unchanged. An empty `sort_name` clears it.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown Artist,
/// [`StoreError::RevisionConflict`] for a stale revision,
/// [`StoreError::LockConflict`] for a protected value,
/// [`StoreError::ReservedArtistProtected`] when a system Artist is edited and
/// [`StoreError::InvalidInput`] for invalid text.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub async fn update_artist(
    pool: &PgPool,
    artist: PublicId<kind::Artist>,
    expected_revision: i64,
    display_name: Option<&str>,
    sort_name: Option<&str>,
    kind: Option<&str>,
    external_ids: ArtistExternalIds<'_>,
    actor: &str,
    reason: &str,
) -> Result<EditResult, StoreError> {
    if actor.trim().is_empty() || reason.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "actor and reason must not be blank".to_owned(),
        ));
    }
    let display_name = display_name
        .map(|value| validate_title(value, "displayName"))
        .transpose()?;
    let sort_name = sort_name.map(validate_sort_name).transpose()?;
    let kind = kind
        .map(|value| {
            if ARTIST_KINDS.contains(&value) {
                Ok(value.to_owned())
            } else {
                Err(StoreError::InvalidInput(format!(
                    "unknown Artist kind {value:?}"
                )))
            }
        })
        .transpose()?;
    let musicbrainz_id = external_ids
        .musicbrainz_id
        .map(|value| validate_optional_uuid_id(value, "musicbrainzId"))
        .transpose()?;
    let wikidata_id = external_ids
        .wikidata_id
        .map(validate_optional_wikidata_id)
        .transpose()?;
    if display_name.is_none()
        && sort_name.is_none()
        && kind.is_none()
        && musicbrainz_id.is_none()
        && wikidata_id.is_none()
    {
        return Err(StoreError::InvalidInput(
            "at least one Artist field must be supplied".to_owned(),
        ));
    }

    let mut tx = pool.begin().await?;
    let row: Option<RawArtist> = sqlx::query_as(
        "SELECT id, display_name, sort_name, kind, revision, system_key \
         FROM artist WHERE public_id = $1 AND retired_at IS NULL FOR UPDATE",
    )
    .bind(artist.as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((artist_key, current_name, current_sort, current_kind, revision, system_key)) = row
    else {
        return Err(StoreError::NotFound);
    };
    if system_key.is_some() && (display_name.is_some() || kind.is_some()) {
        return Err(StoreError::ReservedArtistProtected);
    }
    let next_name = display_name.unwrap_or_else(|| current_name.clone());
    let next_sort = match sort_name {
        Some(value) => value,
        None => current_sort,
    };
    let next_kind = kind.unwrap_or_else(|| current_kind.clone());
    if revision != expected_revision {
        return Err(StoreError::RevisionConflict {
            scope: "artist".to_owned(),
        });
    }
    if next_name != current_name {
        let locked = locked_value(
            &mut tx,
            "artist_field_lock",
            "artist_id",
            artist_key,
            "display_name",
        )
        .await?;
        check_lock(locked.as_deref(), &next_name, "artist.display_name")?;
    }
    if next_kind != current_kind {
        let locked = locked_value(
            &mut tx,
            "artist_field_lock",
            "artist_id",
            artist_key,
            "kind",
        )
        .await?;
        check_lock(locked.as_deref(), &next_kind, "artist.kind")?;
    }
    let name_key = search_key(&next_name)
        .ok_or_else(|| StoreError::InvalidInput("displayName has no usable key".to_owned()))?;
    let (next,): (i64,) = sqlx::query_as(
        "UPDATE artist SET display_name = $2, name_key = $3, sort_name = $4, kind = $5, \
                revision = revision + 1, updated_at = now() \
         WHERE id = $1 RETURNING revision",
    )
    .bind(artist_key)
    .bind(&next_name)
    .bind(name_key.as_str())
    .bind(&next_sort)
    .bind(&next_kind)
    .fetch_one(&mut *tx)
    .await?;
    if let Some(mbid) = &musicbrainz_id {
        replace_artist_external_identifier(
            &mut tx,
            artist_key,
            "musicbrainz",
            mbid.as_deref(),
            actor,
        )
        .await?;
    }
    if let Some(qid) = &wikidata_id {
        replace_artist_external_identifier(&mut tx, artist_key, "wikidata", qid.as_deref(), actor)
            .await?;
    }
    audit(
        &mut tx,
        actor,
        "artist.edit",
        &artist.to_hyphenated(),
        &format!("revision={next} display_name={next_name} kind={next_kind} reason={reason}"),
    )
    .await?;
    tx.commit().await?;
    Ok(EditResult { revision: next })
}

/// Correct a Release title, original year, main Artist and classification.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown Release or main Artist,
/// [`StoreError::RevisionConflict`] for a stale revision,
/// [`StoreError::LockConflict`] for a protected value and
/// [`StoreError::InvalidInput`] for invalid input.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub async fn update_release(
    pool: &PgPool,
    release: PublicId<kind::Release>,
    expected_revision: i64,
    title: Option<&str>,
    original_year: Option<i16>,
    main_artist: Option<PublicId<kind::Artist>>,
    classification: Option<&str>,
    release_kind: Option<&str>,
    external_ids: ReleaseExternalIds<'_>,
    actor: &str,
    reason: &str,
) -> Result<EditResult, StoreError> {
    let mut tx = pool.begin().await?;
    let result = apply_release_edit(
        &mut tx,
        release,
        expected_revision,
        title,
        original_year,
        main_artist,
        classification,
        release_kind,
        external_ids,
        actor,
        reason,
    )
    .await?;
    tx.commit().await?;
    Ok(result)
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn apply_release_edit(
    tx: &mut Transaction<'_, Postgres>,
    release: PublicId<kind::Release>,
    expected_revision: i64,
    title: Option<&str>,
    original_year: Option<i16>,
    main_artist: Option<PublicId<kind::Artist>>,
    classification: Option<&str>,
    release_kind: Option<&str>,
    external_ids: ReleaseExternalIds<'_>,
    actor: &str,
    reason: &str,
) -> Result<EditResult, StoreError> {
    if actor.trim().is_empty() || reason.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "actor and reason must not be blank".to_owned(),
        ));
    }
    let title = title
        .map(|value| validate_title(value, "title"))
        .transpose()?;
    if let Some(year) = original_year
        && !(1877..=2200).contains(&year)
    {
        return Err(StoreError::InvalidInput(
            "originalYear must be between 1877 and 2200".to_owned(),
        ));
    }
    let release_kind = release_kind
        .map(|value| {
            if RELEASE_KINDS.contains(&value) {
                Ok(value.to_owned())
            } else {
                Err(StoreError::InvalidInput(format!(
                    "unknown Release kind {value:?}"
                )))
            }
        })
        .transpose()?;
    let classification = classification
        .map(|value| {
            if RELEASE_CLASSIFICATIONS.contains(&value) {
                Ok(value.to_owned())
            } else {
                Err(StoreError::InvalidInput(format!(
                    "unknown Release classification {value:?}"
                )))
            }
        })
        .transpose()?;
    let musicbrainz_release_id = external_ids
        .musicbrainz_release_id
        .map(|value| validate_optional_uuid_id(value, "musicbrainzReleaseId"))
        .transpose()?;
    let musicbrainz_release_group_id = external_ids
        .musicbrainz_release_group_id
        .map(|value| validate_optional_uuid_id(value, "musicbrainzReleaseGroupId"))
        .transpose()?;
    if title.is_none()
        && original_year.is_none()
        && main_artist.is_none()
        && classification.is_none()
        && release_kind.is_none()
        && musicbrainz_release_id.is_none()
        && musicbrainz_release_group_id.is_none()
    {
        return Err(StoreError::InvalidInput(
            "at least one Release field must be supplied".to_owned(),
        ));
    }

    #[allow(clippy::type_complexity)]
    let row: Option<(i64, String, i16, i64, Uuid, String, String, i64)> = sqlx::query_as(
        "SELECT r.id, r.title, r.original_year, r.main_artist_id, a.public_id, \
                r.classification, r.release_kind, r.revision \
         FROM release r JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.public_id = $1 AND r.retired_at IS NULL FOR UPDATE OF r",
    )
    .bind(release.as_uuid())
    .fetch_optional(&mut **tx)
    .await?;
    let Some((
        release_key,
        current_title,
        current_year,
        current_artist_key,
        current_artist_public,
        current_class,
        current_kind,
        revision,
    )) = row
    else {
        return Err(StoreError::NotFound);
    };
    let next_title = title.unwrap_or_else(|| current_title.clone());
    let next_year = original_year.unwrap_or(current_year);
    let next_artist_public = main_artist.unwrap_or(PublicId::from_uuid(current_artist_public));
    let next_artist: Option<(i64, String)> = sqlx::query_as(
        "SELECT id, display_name FROM artist WHERE public_id = $1 AND retired_at IS NULL",
    )
    .bind(next_artist_public.as_uuid())
    .fetch_optional(&mut **tx)
    .await?;
    let Some((next_artist_key, next_artist_name)) = next_artist else {
        return Err(StoreError::NotFound);
    };
    let next_class = classification.unwrap_or(current_class.clone());
    let next_kind = release_kind.unwrap_or(current_kind.clone());
    if revision != expected_revision {
        return Err(StoreError::RevisionConflict {
            scope: "release".to_owned(),
        });
    }
    if next_title != current_title {
        let locked =
            locked_value(tx, "release_field_lock", "release_id", release_key, "title").await?;
        check_lock(locked.as_deref(), &next_title, "release.title")?;
    }
    if next_year != current_year {
        let locked = locked_value(
            tx,
            "release_field_lock",
            "release_id",
            release_key,
            "original_year",
        )
        .await?;
        check_lock(
            locked.as_deref(),
            &next_year.to_string(),
            "release.original_year",
        )?;
    }
    if next_artist_key != current_artist_key {
        let locked = locked_value(
            tx,
            "release_field_lock",
            "release_id",
            release_key,
            "main_artist",
        )
        .await?;
        if let Some(locked) = locked
            && locked != next_artist_public.to_hyphenated()
            && locked != next_artist_name
        {
            return Err(StoreError::LockConflict {
                scope: "release.main_artist".to_owned(),
            });
        }
    }
    if next_class != current_class {
        let locked = locked_value(
            tx,
            "release_field_lock",
            "release_id",
            release_key,
            "classification",
        )
        .await?;
        check_lock(locked.as_deref(), &next_class, "release.classification")?;
    }
    if next_kind != current_kind {
        let locked = locked_value(
            tx,
            "release_field_lock",
            "release_id",
            release_key,
            "release_kind",
        )
        .await?;
        check_lock(locked.as_deref(), &next_kind, "release.kind")?;
    }
    let title_key = search_key(&next_title)
        .ok_or_else(|| StoreError::InvalidInput("title has no usable key".to_owned()))?;
    let identity_changed = next_title != current_title
        || next_year != current_year
        || next_artist_key != current_artist_key
        || next_kind != current_kind;
    if identity_changed {
        let collision: Option<Uuid> = sqlx::query_scalar(
            "SELECT r.public_id FROM release r \
             WHERE r.id <> $1 AND r.retired_at IS NULL \
               AND r.main_artist_id = $2 AND r.release_kind = $3 \
               AND r.original_year = $4 \
               AND r.canonical_title_key = melodee_canonical_release_key($5) \
             LIMIT 1",
        )
        .bind(release_key)
        .bind(next_artist_key)
        .bind(&next_kind)
        .bind(next_year)
        .bind(title_key.as_str())
        .fetch_optional(&mut **tx)
        .await?;
        if let Some(colliding) = collision {
            return Err(StoreError::InvalidInput(format!(
                "Release identity collides with {}. Use the explicit Release merge workflow instead.",
                PublicId::<kind::Release>::from_uuid(colliding).to_hyphenated()
            )));
        }
    }
    let (next,): (i64,) = sqlx::query_as(
        "UPDATE release SET title = $2, title_key = $3, original_year = $4, main_artist_id = $5, \
                classification = $6, release_kind = $7, revision = revision + 1, updated_at = now() \
         WHERE id = $1 RETURNING revision",
    )
    .bind(release_key)
    .bind(&next_title)
    .bind(title_key.as_str())
    .bind(next_year)
    .bind(next_artist_key)
    .bind(&next_class)
    .bind(&next_kind)
    .fetch_one(&mut **tx)
    .await?;
    if let Some(mbid) = &musicbrainz_release_id {
        replace_release_external_identifier(tx, release_key, "musicbrainz", mbid.as_deref(), actor)
            .await?;
    }
    if let Some(group_mbid) = &musicbrainz_release_group_id {
        replace_release_external_identifier(
            tx,
            release_key,
            "musicbrainz_release_group",
            group_mbid.as_deref(),
            actor,
        )
        .await?;
    }
    audit(
        tx,
        actor,
        "release.edit",
        &release.to_hyphenated(),
        &format!(
            "revision={next} title={} year={next_year} main_artist={} classification={next_class} \
             kind={next_kind} reason={reason}",
            next_title,
            next_artist_public.to_hyphenated()
        ),
    )
    .await?;
    Ok(EditResult { revision: next })
}

/// Correct a Track title.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown Track,
/// [`StoreError::RevisionConflict`] for a stale revision,
/// [`StoreError::LockConflict`] for a protected title and
/// [`StoreError::InvalidInput`] for invalid text.
pub async fn update_track(
    pool: &PgPool,
    track: PublicId<kind::Track>,
    expected_revision: i64,
    title: &str,
    actor: &str,
    reason: &str,
) -> Result<EditResult, StoreError> {
    let result = update_track_metadata(
        pool,
        track,
        &TrackMetadataEdit {
            revision: expected_revision,
            title: Some(title),
            sort_title: None,
            comment: None,
            bpm: None,
            membership: None,
            release: None,
        },
        actor,
        reason,
    )
    .await?;
    Ok(EditResult {
        revision: result.revision,
    })
}

type RawTrackEditorRow = (
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<i16>,
    i64,
);

/// Apply a full Track editor save.
///
/// Track display fields, an optional Release Membership placement and an
/// optional Release context are validated and written in one transaction. The
/// Track revision always increments when the request supplies at least one
/// edit; a stale Track or Release revision aborts the whole transaction.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown Track, membership, Release
/// or Artist, [`StoreError::RevisionConflict`] for a stale revision,
/// [`StoreError::LockConflict`] for a protected field,
/// [`StoreError::MembershipPositionTaken`] for an occupied slot and
/// [`StoreError::InvalidInput`] for invalid input.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub async fn update_track_metadata(
    pool: &PgPool,
    track: PublicId<kind::Track>,
    edit: &TrackMetadataEdit<'_>,
    actor: &str,
    reason: &str,
) -> Result<TrackEditResult, StoreError> {
    if actor.trim().is_empty() || reason.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "actor and reason must not be blank".to_owned(),
        ));
    }
    let title = edit
        .title
        .map(|value| validate_title(value, "title"))
        .transpose()?;
    let sort_title = edit
        .sort_title
        .map(|value| validate_optional_text(value, "sortTitle", 1_000))
        .transpose()?;
    let comment = edit
        .comment
        .map(|value| validate_optional_text(value, "comment", 4_000))
        .transpose()?;
    if let Some(Some(bpm)) = edit.bpm
        && !(1..=1_000).contains(&bpm)
    {
        return Err(StoreError::InvalidInput(
            "bpm must be between 1 and 1000".to_owned(),
        ));
    }
    let has_track_fields =
        title.is_some() || sort_title.is_some() || comment.is_some() || edit.bpm.is_some();
    if !has_track_fields && edit.membership.is_none() && edit.release.is_none() {
        return Err(StoreError::InvalidInput(
            "at least one Track field must be supplied".to_owned(),
        ));
    }

    let mut tx = pool.begin().await?;
    let row: Option<RawTrackEditorRow> = sqlx::query_as(
        "SELECT id, title, sort_title, comment, bpm, revision FROM track \
         WHERE public_id = $1 AND retired_at IS NULL FOR UPDATE",
    )
    .bind(track.as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((
        track_key,
        current_title,
        current_sort_title,
        current_comment,
        current_bpm,
        revision,
    )) = row
    else {
        return Err(StoreError::NotFound);
    };
    if revision != edit.revision {
        return Err(StoreError::RevisionConflict {
            scope: "track".to_owned(),
        });
    }

    let next_title = title.clone().unwrap_or_else(|| current_title.clone());
    let next_sort_title = match sort_title {
        Some(value) => value,
        None => current_sort_title.clone(),
    };
    let next_comment = match comment {
        Some(value) => value,
        None => current_comment.clone(),
    };
    let next_bpm = match edit.bpm {
        Some(value) => value,
        None => current_bpm,
    };
    let title_changed = next_title != current_title;
    let sort_title_changed = next_sort_title != current_sort_title;
    let comment_changed = next_comment != current_comment;
    let bpm_changed = next_bpm != current_bpm;

    if title_changed {
        let locked =
            locked_value(&mut tx, "track_field_lock", "track_id", track_key, "title").await?;
        check_lock(locked.as_deref(), &next_title, "track.title")?;
    }
    if sort_title_changed {
        let locked = locked_value(
            &mut tx,
            "track_field_lock",
            "track_id",
            track_key,
            "sort_title",
        )
        .await?;
        check_lock(
            locked.as_deref(),
            next_sort_title.as_deref().unwrap_or(""),
            "track.sort_title",
        )?;
    }
    if comment_changed {
        let locked = locked_value(
            &mut tx,
            "track_field_lock",
            "track_id",
            track_key,
            "comment",
        )
        .await?;
        check_lock(
            locked.as_deref(),
            next_comment.as_deref().unwrap_or(""),
            "track.comment",
        )?;
    }
    if bpm_changed {
        let locked =
            locked_value(&mut tx, "track_field_lock", "track_id", track_key, "bpm").await?;
        check_lock(
            locked.as_deref(),
            &next_bpm.map_or_else(String::new, |value| value.to_string()),
            "track.bpm",
        )?;
    }

    let membership_changed = match &edit.membership {
        Some(placement) => apply_membership_placement(&mut tx, track_key, placement).await?,
        None => false,
    };
    let release_revision = match &edit.release {
        Some(context) => {
            let has_release_fields = context.title.is_some()
                || context.original_year.is_some()
                || context.main_artist_id.is_some()
                || context.classification.is_some();
            if has_release_fields {
                let associated: Option<(i64,)> = sqlx::query_as(
                    "SELECT r.id FROM release r \
                     JOIN release_membership m ON m.release_id = r.id \
                     WHERE r.public_id = $1 AND m.track_id = $2 AND r.retired_at IS NULL",
                )
                .bind(context.release_id.as_uuid())
                .bind(track_key)
                .fetch_optional(&mut *tx)
                .await?;
                if associated.is_none() {
                    return Err(StoreError::InvalidInput(
                        "the Release is not a membership of this Track".to_owned(),
                    ));
                }
                Some(
                    apply_release_edit(
                        &mut tx,
                        context.release_id,
                        context.expected_revision,
                        context.title,
                        context.original_year,
                        context.main_artist_id,
                        context.classification,
                        None,
                        ReleaseExternalIds::default(),
                        actor,
                        reason,
                    )
                    .await?
                    .revision,
                )
            } else {
                None
            }
        }
        None => None,
    };

    let title_key = search_key(&next_title)
        .ok_or_else(|| StoreError::InvalidInput("title has no usable key".to_owned()))?;
    let (next,): (i64,) = sqlx::query_as(
        "UPDATE track SET title = $2, title_key = $3, sort_title = $4, comment = $5, \
                bpm = $6, revision = revision + 1, updated_at = now() \
         WHERE id = $1 RETURNING revision",
    )
    .bind(track_key)
    .bind(&next_title)
    .bind(title_key.as_str())
    .bind(next_sort_title.as_deref())
    .bind(next_comment.as_deref())
    .bind(next_bpm)
    .fetch_one(&mut *tx)
    .await?;
    audit(
        &mut tx,
        actor,
        "track.edit",
        &track.to_hyphenated(),
        &format!(
            "revision={next} title={next_title} title_changed={title_changed} \
             sort_title_changed={sort_title_changed} comment_changed={comment_changed} \
             bpm_changed={bpm_changed} membership_changed={membership_changed} \
             release_revision={release_revision:?} reason={reason}"
        ),
    )
    .await?;
    tx.commit().await?;
    Ok(TrackEditResult {
        revision: next,
        release_revision,
    })
}

#[allow(clippy::too_many_lines)]
async fn apply_membership_placement(
    tx: &mut Transaction<'_, Postgres>,
    track_key: i64,
    placement: &MembershipPlacementEdit<'_>,
) -> Result<bool, StoreError> {
    let row: Option<(i64, i64, i16, i16, bool, Option<String>)> = sqlx::query_as(
        "SELECT m.id, m.release_id, m.disc_number, m.position, m.is_addition, m.display_title \
         FROM release_membership m JOIN track t ON t.id = m.track_id \
         WHERE m.public_id = $1 AND t.id = $2 AND t.retired_at IS NULL FOR UPDATE OF m",
    )
    .bind(placement.membership_id.as_uuid())
    .bind(track_key)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((membership_key, release_key, disc, position, is_addition, display_title)) = row
    else {
        return Err(StoreError::NotFound);
    };
    let next_disc = placement.disc_number.unwrap_or(disc);
    let next_position = placement.position.unwrap_or(position);
    if !(1..=1_000).contains(&next_disc) {
        return Err(StoreError::InvalidInput(
            "discNumber must be between 1 and 1000".to_owned(),
        ));
    }
    if !(1..=5_000).contains(&next_position) {
        return Err(StoreError::InvalidInput(
            "position must be between 1 and 5000".to_owned(),
        ));
    }
    let next_display_title = match placement.display_title {
        Some(value) => validate_optional_text(value, "displayTitle", 1_000)?,
        None => display_title.clone(),
    };
    let next_addition = placement.is_addition.unwrap_or(is_addition);
    if next_disc != disc || next_position != position {
        let occupant: Option<(i64,)> = sqlx::query_as(
            "SELECT id FROM release_membership WHERE release_id = $1 AND disc_number = $2 \
             AND position = $3 AND id <> $4",
        )
        .bind(release_key)
        .bind(next_disc)
        .bind(next_position)
        .bind(membership_key)
        .fetch_optional(&mut **tx)
        .await?;
        if occupant.is_some() {
            return Err(StoreError::MembershipPositionTaken {
                release_id: release_key,
                disc_number: next_disc,
                position: next_position,
            });
        }
    }
    if next_disc == disc
        && next_position == position
        && next_display_title == display_title
        && next_addition == is_addition
    {
        return Ok(false);
    }
    sqlx::query(
        "UPDATE release_membership SET disc_number = $2, position = $3, display_title = $4, \
                is_addition = $5 WHERE id = $1",
    )
    .bind(membership_key)
    .bind(next_disc)
    .bind(next_position)
    .bind(next_display_title.as_deref())
    .bind(next_addition)
    .execute(&mut **tx)
    .await?;
    Ok(true)
}

/// Replace a Track's structured credit set.
///
/// The whole set is validated and written in one transaction so a partial credit
/// list can never be observed. An active `track_artist_credits` lock rejects a
/// changed set; an identical set is a no-op and does not bump the revision.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown Track or credited Artist,
/// [`StoreError::RevisionConflict`] for a stale revision,
/// [`StoreError::LockConflict`] for a protected set,
/// [`StoreError::CreditConflict`] for a duplicate slot and
/// [`StoreError::InvalidInput`] for invalid input.
#[allow(clippy::too_many_lines)]
pub async fn replace_track_credits(
    pool: &PgPool,
    track: PublicId<kind::Track>,
    expected_revision: i64,
    credits: &[CreditEdit],
    actor: &str,
    reason: &str,
) -> Result<EditResult, StoreError> {
    if actor.trim().is_empty() || reason.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "actor and reason must not be blank".to_owned(),
        ));
    }
    if credits.len() > 100 {
        return Err(StoreError::InvalidInput(
            "at most 100 credits may be supplied".to_owned(),
        ));
    }
    let mut slots = std::collections::BTreeSet::new();
    let mut artist_roles = std::collections::BTreeSet::new();
    for credit in credits {
        if !CREDIT_ROLES.contains(&credit.role.as_str()) {
            return Err(StoreError::InvalidInput(format!(
                "unknown credit role {:?}",
                credit.role
            )));
        }
        if !(1..=1000).contains(&credit.position) {
            return Err(StoreError::InvalidInput(
                "credit position must be 1-1000".to_owned(),
            ));
        }
        if let Some(billing) = &credit.billing_text
            && (billing.trim().is_empty() || billing.chars().count() > 1_000)
        {
            return Err(StoreError::InvalidInput(
                "billingText must be 1-1000 characters when supplied".to_owned(),
            ));
        }
        if !slots.insert((credit.role.clone(), credit.position)) {
            return Err(StoreError::CreditConflict);
        }
        if !artist_roles.insert((credit.artist_id.as_uuid(), credit.role.clone())) {
            return Err(StoreError::CreditConflict);
        }
    }

    let mut tx = pool.begin().await?;
    let row: Option<(i64, i64)> = sqlx::query_as(
        "SELECT id, revision FROM track WHERE public_id = $1 AND retired_at IS NULL FOR UPDATE",
    )
    .bind(track.as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((track_key, revision)) = row else {
        return Err(StoreError::NotFound);
    };
    if revision != expected_revision {
        return Err(StoreError::RevisionConflict {
            scope: "track".to_owned(),
        });
    }
    // Resolve every credited Artist before touching the existing rows.
    let mut resolved: Vec<(i64, String, i16, Option<String>)> = Vec::with_capacity(credits.len());
    for credit in credits {
        let artist: Option<(i64,)> =
            sqlx::query_as("SELECT id FROM artist WHERE public_id = $1 AND retired_at IS NULL")
                .bind(credit.artist_id.as_uuid())
                .fetch_optional(&mut *tx)
                .await?;
        let Some((artist_key,)) = artist else {
            return Err(StoreError::NotFound);
        };
        resolved.push((
            artist_key,
            credit.role.clone(),
            credit.position,
            credit
                .billing_text
                .as_ref()
                .map(|value| value.trim().to_owned()),
        ));
    }
    let current: Vec<(i64, String, i16, Option<String>)> = sqlx::query_as(
        "SELECT artist_id, role, position, billing_text FROM track_artist_credit \
         WHERE track_id = $1 ORDER BY role, position",
    )
    .bind(track_key)
    .fetch_all(&mut *tx)
    .await?;
    let mut sorted_next = resolved.clone();
    sorted_next.sort_unstable();
    let mut sorted_current = current.clone();
    sorted_current.sort_unstable();
    if sorted_next == sorted_current {
        tx.rollback().await?;
        return Ok(EditResult { revision });
    }
    let locked = locked_value(
        &mut tx,
        "track_field_lock",
        "track_id",
        track_key,
        "track_artist_credits",
    )
    .await?;
    if locked.is_some() {
        return Err(StoreError::LockConflict {
            scope: "track.track_artist_credits".to_owned(),
        });
    }
    sqlx::query("DELETE FROM track_artist_credit WHERE track_id = $1")
        .bind(track_key)
        .execute(&mut *tx)
        .await?;
    for (artist_key, role, position, billing) in &resolved {
        sqlx::query(
            "INSERT INTO track_artist_credit \
             (track_id, artist_id, role, position, billing_text) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(track_key)
        .bind(artist_key)
        .bind(role)
        .bind(position)
        .bind(billing)
        .execute(&mut *tx)
        .await?;
    }
    let (next,): (i64,) = sqlx::query_as(
        "UPDATE track SET revision = revision + 1, updated_at = now() \
         WHERE id = $1 RETURNING revision",
    )
    .bind(track_key)
    .fetch_one(&mut *tx)
    .await?;
    audit(
        &mut tx,
        actor,
        "track.credits",
        &track.to_hyphenated(),
        &format!("revision={next} credits={} reason={reason}", resolved.len()),
    )
    .await?;
    tx.commit().await?;
    Ok(EditResult { revision: next })
}
