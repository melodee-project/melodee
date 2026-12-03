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

/// Release classification spellings.
pub const RELEASE_CLASSIFICATIONS: [&str; 8] = [
    "studio",
    "live",
    "compilation",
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
    if display_name.is_none() && sort_name.is_none() && kind.is_none() {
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
    if title.is_none()
        && original_year.is_none()
        && main_artist.is_none()
        && classification.is_none()
    {
        return Err(StoreError::InvalidInput(
            "at least one Release field must be supplied".to_owned(),
        ));
    }

    let mut tx = pool.begin().await?;
    let row: Option<(i64, String, i16, i64, Uuid, String, i64)> = sqlx::query_as(
        "SELECT r.id, r.title, r.original_year, r.main_artist_id, a.public_id, \
                r.classification, r.revision \
         FROM release r JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.public_id = $1 AND r.retired_at IS NULL FOR UPDATE OF r",
    )
    .bind(release.as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((
        release_key,
        current_title,
        current_year,
        current_artist_key,
        current_artist_public,
        current_class,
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
    .fetch_optional(&mut *tx)
    .await?;
    let Some((next_artist_key, next_artist_name)) = next_artist else {
        return Err(StoreError::NotFound);
    };
    let next_class = classification.unwrap_or(current_class.clone());
    if revision != expected_revision {
        return Err(StoreError::RevisionConflict {
            scope: "release".to_owned(),
        });
    }
    if next_title != current_title {
        let locked = locked_value(
            &mut tx,
            "release_field_lock",
            "release_id",
            release_key,
            "title",
        )
        .await?;
        check_lock(locked.as_deref(), &next_title, "release.title")?;
    }
    if next_year != current_year {
        let locked = locked_value(
            &mut tx,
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
            &mut tx,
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
            &mut tx,
            "release_field_lock",
            "release_id",
            release_key,
            "classification",
        )
        .await?;
        check_lock(locked.as_deref(), &next_class, "release.classification")?;
    }
    let title_key = search_key(&next_title)
        .ok_or_else(|| StoreError::InvalidInput("title has no usable key".to_owned()))?;
    let (next,): (i64,) = sqlx::query_as(
        "UPDATE release SET title = $2, title_key = $3, original_year = $4, main_artist_id = $5, \
                classification = $6, revision = revision + 1, updated_at = now() \
         WHERE id = $1 RETURNING revision",
    )
    .bind(release_key)
    .bind(&next_title)
    .bind(title_key.as_str())
    .bind(next_year)
    .bind(next_artist_key)
    .bind(&next_class)
    .fetch_one(&mut *tx)
    .await?;
    audit(
        &mut tx,
        actor,
        "release.edit",
        &release.to_hyphenated(),
        &format!(
            "revision={next} title={} year={next_year} main_artist={} classification={next_class} \
             reason={reason}",
            next_title,
            next_artist_public.to_hyphenated()
        ),
    )
    .await?;
    tx.commit().await?;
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
    if actor.trim().is_empty() || reason.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "actor and reason must not be blank".to_owned(),
        ));
    }
    let title = validate_title(title, "title")?;
    let mut tx = pool.begin().await?;
    let row: Option<(i64, String, i64)> = sqlx::query_as(
        "SELECT id, title, revision FROM track WHERE public_id = $1 AND retired_at IS NULL \
         FOR UPDATE",
    )
    .bind(track.as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((track_key, _current_title, revision)) = row else {
        return Err(StoreError::NotFound);
    };
    if revision != expected_revision {
        return Err(StoreError::RevisionConflict {
            scope: "track".to_owned(),
        });
    }
    let locked = locked_value(&mut tx, "track_field_lock", "track_id", track_key, "title").await?;
    check_lock(locked.as_deref(), &title, "track.title")?;
    let title_key = search_key(&title)
        .ok_or_else(|| StoreError::InvalidInput("title has no usable key".to_owned()))?;
    let (next,): (i64,) = sqlx::query_as(
        "UPDATE track SET title = $2, title_key = $3, revision = revision + 1, updated_at = now() \
         WHERE id = $1 RETURNING revision",
    )
    .bind(track_key)
    .bind(&title)
    .bind(title_key.as_str())
    .fetch_one(&mut *tx)
    .await?;
    audit(
        &mut tx,
        actor,
        "track.edit",
        &track.to_hyphenated(),
        &format!("revision={next} title={title} reason={reason}"),
    )
    .await?;
    tx.commit().await?;
    Ok(EditResult { revision: next })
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
