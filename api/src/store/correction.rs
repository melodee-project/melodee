//! Editorial correction, locks, match decisions and reversible Track merges
//! (S2-01).
//!
//! Scope of this increment:
//!
//! * field locks for Artist/Release/Track fields and an asset lock per Track;
//! * scoped positive/negative match decisions (never a global name rule);
//! * an audited Track merge that reassigns memberships, structured credits,
//!   assets, preferred reference, favorites and listening events in one database
//!   transaction, installs the durable redirect and retires the source;
//! * a supported split/reversal that restores the journaled references, redirect,
//!   retirement state, favorites and preferred assets within the merge window.
//!
//! Deliberate limits are recorded in `design/evidence/implementation/s2-01.md`:
//! playlists do not exist yet; post-merge changes can make exact reversal
//! ambiguous, and such cases are preserved rather than fabricated away.

use melodee_domain::identity::MAX_REDIRECT_HOPS;
use melodee_domain::public_id::{PublicId, kind};
use sqlx::types::Uuid;
use sqlx::{PgPool, Postgres, Transaction};

use super::reporting::RecordOutcome;
use super::{StoreError, is_constraint};

/// Advisory-lock class for Track merge/split coordination.
pub const MERGE_LOCK_CLASS: i32 = 1_000_004;

/// One active field lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldLock {
    /// Lock row key.
    pub id: i64,
    /// Locked field name.
    pub field: String,
    /// Protected value.
    pub value: String,
    /// Actor who set it.
    pub actor: String,
    /// Why it was set.
    pub reason: String,
}

/// One scoped match decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchDecision {
    /// Decision public id.
    pub public_id: PublicId<kind::Decision>,
    /// Candidate namespace.
    pub scope_namespace: String,
    /// Candidate value.
    pub scope_value: String,
    /// Subject entity kind.
    pub subject_kind: String,
    /// Subject public id.
    pub subject_public_id: Uuid,
    /// `accept` or `reject`.
    pub decision: String,
}

/// Input for a match decision.
#[derive(Debug, Clone, Copy)]
pub struct NewMatchDecision<'a> {
    /// Candidate namespace.
    pub scope_namespace: &'a str,
    /// Candidate value.
    pub scope_value: &'a str,
    /// Subject entity kind (`artist`, `release`, `track`).
    pub subject_kind: &'a str,
    /// Subject public identifier.
    pub subject_public_id: Uuid,
    /// `accept` or `reject`.
    pub decision: &'a str,
    /// Compact evidence reference, never a raw provider body.
    pub evidence_ref: Option<&'a str>,
    /// Actor.
    pub actor: &'a str,
    /// Reason.
    pub reason: &'a str,
}

/// Result of a Track merge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackMergeSummary {
    /// Merge journal public id, used to reverse.
    pub merge: PublicId<kind::Merge>,
    /// Retired source.
    pub from: PublicId<kind::Track>,
    /// Surviving canonical Track.
    pub to: PublicId<kind::Track>,
    /// Memberships moved.
    pub memberships: u64,
    /// Assets moved.
    pub assets: u64,
    /// Structured credits moved.
    pub credits: u64,
    /// Favorites preserved (moved or already present).
    pub favorites: u64,
    /// Listening events reattributed.
    pub events: u64,
    /// Playlist entry occurrences reattributed.
    pub playlist_entries: u64,
    /// Whether the survivor adopted the source preferred asset.
    pub preferred_changed: bool,
}

/// Result of a Track split/reversal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackSplitSummary {
    /// Reversed merge journal.
    pub merge: PublicId<kind::Merge>,
    /// Restored source.
    pub from: PublicId<kind::Track>,
    /// Surviving Track.
    pub to: PublicId<kind::Track>,
    /// Memberships restored.
    pub memberships: u64,
    /// Assets restored.
    pub assets: u64,
    /// Credits restored.
    pub credits: u64,
    /// Favorites restored/retained.
    pub favorites: u64,
    /// Listening events restored.
    pub events: u64,
    /// Playlist entry occurrences restored.
    pub playlist_entries: u64,
}

// ------------------------------------------------------------------------- //
// Locks
// ------------------------------------------------------------------------- //

/// Set or replay an active Track field lock.
///
/// # Errors
/// Returns [`StoreError::LockConflict`] when a different active value already
/// protects the field, and [`StoreError::NotFound`] for a missing Track.
pub async fn lock_track_field(
    pool: &PgPool,
    track: PublicId<kind::Track>,
    field: &str,
    value: &str,
    actor: &str,
    reason: &str,
) -> Result<RecordOutcome<i64>, StoreError> {
    validate_field(field, &["title", "track_artist_credits"])?;
    lock_field(
        pool,
        "track_field_lock",
        "track_id",
        "track",
        track.as_uuid(),
        field,
        value,
        actor,
        reason,
    )
    .await
}

/// Set or replay an active Release field lock.
///
/// # Errors
/// Same as [`lock_track_field`].
pub async fn lock_release_field(
    pool: &PgPool,
    release: PublicId<kind::Release>,
    field: &str,
    value: &str,
    actor: &str,
    reason: &str,
) -> Result<RecordOutcome<i64>, StoreError> {
    validate_field(
        field,
        &["title", "original_year", "main_artist", "classification"],
    )?;
    lock_field(
        pool,
        "release_field_lock",
        "release_id",
        "release",
        release.as_uuid(),
        field,
        value,
        actor,
        reason,
    )
    .await
}

/// Set or replay an active Artist field lock.
///
/// # Errors
/// Same as [`lock_track_field`].
pub async fn lock_artist_field(
    pool: &PgPool,
    artist: PublicId<kind::Artist>,
    field: &str,
    value: &str,
    actor: &str,
    reason: &str,
) -> Result<RecordOutcome<i64>, StoreError> {
    validate_field(field, &["display_name", "kind"])?;
    lock_field(
        pool,
        "artist_field_lock",
        "artist_id",
        "artist",
        artist.as_uuid(),
        field,
        value,
        actor,
        reason,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn lock_field(
    pool: &PgPool,
    table: &'static str,
    entity_column: &'static str,
    entity_table: &'static str,
    entity_public: Uuid,
    field: &str,
    value: &str,
    actor: &str,
    reason: &str,
) -> Result<RecordOutcome<i64>, StoreError> {
    if value.trim().is_empty() || actor.trim().is_empty() || reason.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "lock value, actor and reason must not be blank".to_owned(),
        ));
    }
    let insert = format!(
        "INSERT INTO {table} ({entity_column}, field, locked_value, actor, reason) \
         SELECT id, $2, $3, $4, $5 FROM {entity_table} WHERE public_id = $1 \
         ON CONFLICT ({entity_column}, field) WHERE released_at IS NULL DO NOTHING \
         RETURNING id"
    );
    let inserted: Option<(i64,)> = sqlx::query_as(sqlx::AssertSqlSafe(insert))
        .bind(entity_public)
        .bind(field)
        .bind(value)
        .bind(actor)
        .bind(reason)
        .fetch_optional(pool)
        .await?;
    if let Some((id,)) = inserted {
        return Ok(RecordOutcome::Recorded(id));
    }
    let select = format!(
        "SELECT l.id, l.locked_value FROM {table} l JOIN {entity_table} e \
         ON e.id = l.{entity_column} \
         WHERE e.public_id = $1 AND l.field = $2 AND l.released_at IS NULL"
    );
    let existing: Option<(i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(select))
        .bind(entity_public)
        .bind(field)
        .fetch_optional(pool)
        .await?;
    let Some((id, existing_value)) = existing else {
        return Err(StoreError::NotFound);
    };
    if existing_value == value {
        Ok(RecordOutcome::AlreadyRecorded(id))
    } else {
        Err(StoreError::LockConflict {
            scope: format!("{table}.{field}"),
        })
    }
}

/// Release an active Track field lock.
///
/// # Errors
/// Returns [`StoreError::NotFound`] when no active lock exists.
pub async fn release_track_field_lock(
    pool: &PgPool,
    track: PublicId<kind::Track>,
    field: &str,
) -> Result<(), StoreError> {
    validate_field(field, &["title", "track_artist_credits"])?;
    release_field_lock(
        pool,
        "track_field_lock",
        "track_id",
        "track",
        track.as_uuid(),
        field,
    )
    .await
}

/// Release an active Release field lock.
///
/// # Errors
/// Returns [`StoreError::NotFound`] when no active lock exists.
pub async fn release_release_field_lock(
    pool: &PgPool,
    release: PublicId<kind::Release>,
    field: &str,
) -> Result<(), StoreError> {
    validate_field(
        field,
        &["title", "original_year", "main_artist", "classification"],
    )?;
    release_field_lock(
        pool,
        "release_field_lock",
        "release_id",
        "release",
        release.as_uuid(),
        field,
    )
    .await
}

/// Release an active Artist field lock.
///
/// # Errors
/// Returns [`StoreError::NotFound`] when no active lock exists.
pub async fn release_artist_field_lock(
    pool: &PgPool,
    artist: PublicId<kind::Artist>,
    field: &str,
) -> Result<(), StoreError> {
    validate_field(field, &["display_name", "kind"])?;
    release_field_lock(
        pool,
        "artist_field_lock",
        "artist_id",
        "artist",
        artist.as_uuid(),
        field,
    )
    .await
}

async fn release_field_lock(
    pool: &PgPool,
    table: &'static str,
    entity_column: &'static str,
    entity_table: &'static str,
    entity_public: Uuid,
    field: &str,
) -> Result<(), StoreError> {
    let query = format!(
        "UPDATE {table} l SET released_at = now() FROM {entity_table} e \
         WHERE e.id = l.{entity_column} AND e.public_id = $1 AND l.field = $2 \
           AND l.released_at IS NULL"
    );
    let updated = sqlx::query(sqlx::AssertSqlSafe(query))
        .bind(entity_public)
        .bind(field)
        .execute(pool)
        .await?;
    if updated.rows_affected() == 0 {
        return Err(StoreError::NotFound);
    }
    Ok(())
}

/// Active locks for one Track.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn track_field_locks(
    pool: &PgPool,
    track: PublicId<kind::Track>,
) -> Result<Vec<FieldLock>, StoreError> {
    let rows: Vec<(i64, String, String, String, String)> = sqlx::query_as(
        "SELECT l.id, l.field, l.locked_value, l.actor, l.reason \
         FROM track_field_lock l JOIN track t ON t.id = l.track_id \
         WHERE t.public_id = $1 AND l.released_at IS NULL ORDER BY l.field",
    )
    .bind(track.as_uuid())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, field, value, actor, reason)| FieldLock {
            id,
            field,
            value,
            actor,
            reason,
        })
        .collect())
}

/// Lock or replay the asset lock for a Track.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for a missing Track.
pub async fn lock_track_asset(
    pool: &PgPool,
    track: PublicId<kind::Track>,
    actor: &str,
    reason: &str,
) -> Result<RecordOutcome<i64>, StoreError> {
    if actor.trim().is_empty() || reason.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "asset lock actor and reason must not be blank".to_owned(),
        ));
    }
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO track_asset_lock (track_id, actor, reason) \
         SELECT id, $2, $3 FROM track WHERE public_id = $1 \
         ON CONFLICT (track_id) WHERE released_at IS NULL DO NOTHING RETURNING id",
    )
    .bind(track.as_uuid())
    .bind(actor)
    .bind(reason)
    .fetch_optional(pool)
    .await?;
    if let Some((id,)) = inserted {
        return Ok(RecordOutcome::Recorded(id));
    }
    let existing: Option<(i64,)> = sqlx::query_as(
        "SELECT l.id FROM track_asset_lock l JOIN track t ON t.id = l.track_id \
         WHERE t.public_id = $1 AND l.released_at IS NULL",
    )
    .bind(track.as_uuid())
    .fetch_optional(pool)
    .await?;
    existing
        .map(|(id,)| RecordOutcome::AlreadyRecorded(id))
        .ok_or(StoreError::NotFound)
}

/// Release the active Track asset lock.
///
/// # Errors
/// Returns [`StoreError::NotFound`] when no active lock exists.
pub async fn release_track_asset_lock(
    pool: &PgPool,
    track: PublicId<kind::Track>,
) -> Result<(), StoreError> {
    let updated = sqlx::query(
        "UPDATE track_asset_lock l SET released_at = now() FROM track t \
         WHERE t.id = l.track_id AND t.public_id = $1 AND l.released_at IS NULL",
    )
    .bind(track.as_uuid())
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(StoreError::NotFound);
    }
    Ok(())
}

/// Whether automatic preferred-audio policy must leave this Track's asset alone.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn track_asset_locked(
    pool: &PgPool,
    track: PublicId<kind::Track>,
) -> Result<bool, StoreError> {
    let row: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM track_asset_lock l JOIN track t ON t.id = l.track_id \
         WHERE t.public_id = $1 AND l.released_at IS NULL",
    )
    .bind(track.as_uuid())
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

/// Correct a Release classification under optimistic revision and field-lock
/// checks, recording an audit row.
///
/// # Errors
/// Returns [`StoreError::LockConflict`] when a different classification is
/// locked, [`StoreError::RevisionConflict`] for a stale revision, and
/// [`StoreError::NotFound`] for an unknown Release.
pub async fn update_release_classification(
    pool: &PgPool,
    release: PublicId<kind::Release>,
    classification: &str,
    expected_revision: i64,
    actor: &str,
    reason: &str,
) -> Result<i64, StoreError> {
    let allowed = [
        "studio",
        "live",
        "compilation",
        "soundtrack",
        "original_cast",
        "classical",
        "spoken_word",
        "other",
    ];
    if !allowed.contains(&classification) {
        return Err(StoreError::InvalidInput(format!(
            "unknown Release classification {classification:?}"
        )));
    }
    if actor.trim().is_empty() || reason.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "actor and reason must not be blank".to_owned(),
        ));
    }
    let mut tx = pool.begin().await?;
    let row: Option<(i64, i64)> = sqlx::query_as(
        "SELECT id, revision FROM release WHERE public_id = $1 AND retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((release_id, revision)) = row else {
        return Err(StoreError::NotFound);
    };
    let locked: Option<(String,)> = sqlx::query_as(
        "SELECT locked_value FROM release_field_lock          WHERE release_id = $1 AND field = 'classification' AND released_at IS NULL",
    )
    .bind(release_id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((locked,)) = locked
        && locked != classification
    {
        return Err(StoreError::LockConflict {
            scope: "release.classification".to_owned(),
        });
    }
    if revision != expected_revision {
        return Err(StoreError::RevisionConflict {
            scope: "release.classification".to_owned(),
        });
    }
    let (next,): (i64,) = sqlx::query_as(
        "UPDATE release SET classification = $2, revision = revision + 1, updated_at = now() \
         WHERE id = $1 RETURNING revision",
    )
    .bind(release_id)
    .bind(classification)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO operations_audit (actor, action, target, detail) VALUES ($1, $2, $3, $4)",
    )
    .bind(actor)
    .bind("release.classification")
    .bind(release.to_hyphenated())
    .bind(format!(
        "classification={classification} revision={next} reason={reason}"
    ))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(next)
}

// ------------------------------------------------------------------------- //
// Match decisions
// ------------------------------------------------------------------------- //

/// Record a scoped positive/negative match decision, idempotently.
///
/// The scope is `(namespace, value)` for one subject entity; this never becomes a
/// global instruction that equal text denotes the same entity.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for invalid scope/decision values and
/// [`StoreError::LockConflict`] when the same scope already has another decision.
pub async fn record_match_decision(
    pool: &PgPool,
    input: &NewMatchDecision<'_>,
) -> Result<RecordOutcome<PublicId<kind::Decision>>, StoreError> {
    if input.scope_namespace.trim().is_empty()
        || input.scope_value.trim().is_empty()
        || input.actor.trim().is_empty()
        || input.reason.trim().is_empty()
    {
        return Err(StoreError::InvalidInput(
            "match decision scope, actor and reason must not be blank".to_owned(),
        ));
    }
    if !matches!(input.subject_kind, "artist" | "release" | "track") {
        return Err(StoreError::InvalidInput(
            "subject_kind must be artist, release or track".to_owned(),
        ));
    }
    if !matches!(input.decision, "accept" | "reject") {
        return Err(StoreError::InvalidInput(
            "decision must be accept or reject".to_owned(),
        ));
    }
    let public_id = PublicId::<kind::Decision>::generate();
    let inserted: Option<(Uuid,)> = sqlx::query_as(
        "INSERT INTO match_decision \
         (public_id, scope_namespace, scope_value, subject_kind, subject_public_id, \
          decision, evidence_ref, actor, reason) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
         ON CONFLICT (scope_namespace, scope_value, subject_kind, subject_public_id) DO NOTHING \
         RETURNING public_id",
    )
    .bind(public_id.as_uuid())
    .bind(input.scope_namespace)
    .bind(input.scope_value)
    .bind(input.subject_kind)
    .bind(input.subject_public_id)
    .bind(input.decision)
    .bind(input.evidence_ref)
    .bind(input.actor)
    .bind(input.reason)
    .fetch_optional(pool)
    .await?;
    if let Some((stored,)) = inserted {
        return Ok(RecordOutcome::Recorded(PublicId::from_uuid(stored)));
    }
    let existing: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT public_id, decision FROM match_decision \
         WHERE scope_namespace = $1 AND scope_value = $2 AND subject_kind = $3 \
           AND subject_public_id = $4",
    )
    .bind(input.scope_namespace)
    .bind(input.scope_value)
    .bind(input.subject_kind)
    .bind(input.subject_public_id)
    .fetch_optional(pool)
    .await?;
    let (public_id, decision) = existing.ok_or(StoreError::NotFound)?;
    if decision == input.decision {
        Ok(RecordOutcome::AlreadyRecorded(PublicId::from_uuid(
            public_id,
        )))
    } else {
        Err(StoreError::LockConflict {
            scope: format!(
                "match_decision.{}:{}",
                input.scope_namespace, input.scope_value
            ),
        })
    }
}

/// Read the scoped decision for one subject, if any.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn match_decision(
    pool: &PgPool,
    scope_namespace: &str,
    scope_value: &str,
    subject_kind: &str,
    subject_public_id: Uuid,
) -> Result<Option<MatchDecision>, StoreError> {
    let row: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT public_id, decision FROM match_decision \
         WHERE scope_namespace = $1 AND scope_value = $2 AND subject_kind = $3 \
           AND subject_public_id = $4",
    )
    .bind(scope_namespace)
    .bind(scope_value)
    .bind(subject_kind)
    .bind(subject_public_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(public_id, decision)| MatchDecision {
        public_id: PublicId::from_uuid(public_id),
        scope_namespace: scope_namespace.to_owned(),
        scope_value: scope_value.to_owned(),
        subject_kind: subject_kind.to_owned(),
        subject_public_id,
        decision,
    }))
}

// ------------------------------------------------------------------------- //
// Track merge / split
// ------------------------------------------------------------------------- //

/// Merge one Track identity into another with an auditable, reversible journal.
///
/// # Errors
/// Returns [`StoreError::MergeNotEligible`] for self/retired/already-merged/
/// redirect-chain cases and [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)] // one transactional merge boundary, kept visible
pub async fn merge_tracks(
    pool: &PgPool,
    from: PublicId<kind::Track>,
    to: PublicId<kind::Track>,
    actor: &str,
    reason: &str,
) -> Result<TrackMergeSummary, StoreError> {
    if actor.trim().is_empty() || reason.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "merge actor and reason must not be blank".to_owned(),
        ));
    }
    let mut tx = pool.begin().await?;
    merge_lock(&mut tx, from, to).await?;
    let from_row = canonical_track(&mut tx, from).await?;
    let to_row = canonical_track(&mut tx, to).await?;
    if from_row.id == to_row.id {
        return Err(StoreError::MergeNotEligible {
            reason: "source and target resolve to the same Track".to_owned(),
        });
    }
    if from_row.retired || to_row.retired {
        return Err(StoreError::MergeNotEligible {
            reason: "source and target Tracks must both be live".to_owned(),
        });
    }
    if active_merge_for(&mut tx, from_row.id).await? {
        return Err(StoreError::MergeNotEligible {
            reason: "source Track already has an active merge".to_owned(),
        });
    }
    if redirect_exists(&mut tx, from_row.id).await? {
        return Err(StoreError::MergeNotEligible {
            reason: "source Track already redirects".to_owned(),
        });
    }

    let merge_public = PublicId::<kind::Merge>::generate();
    let (merge_id,): (i64,) = sqlx::query_as(
        "INSERT INTO track_merge \
         (public_id, from_track_id, to_track_id, from_preferred_asset_id, to_preferred_asset_id, \
          actor, reason) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
    )
    .bind(merge_public.as_uuid())
    .bind(from_row.id)
    .bind(to_row.id)
    .bind(from_row.preferred)
    .bind(to_row.preferred)
    .bind(actor)
    .bind(reason)
    .fetch_one(&mut *tx)
    .await?;

    // The source must stop referencing its preferred asset before that asset can
    // move to the survivor under the composite same-track foreign key.
    sqlx::query("UPDATE track SET preferred_asset_id = NULL, updated_at = now() WHERE id = $1")
        .bind(from_row.id)
        .execute(&mut *tx)
        .await?;

    let memberships = journal_move(
        &mut tx,
        merge_id,
        "membership",
        "UPDATE release_membership SET track_id = $2 WHERE track_id = $1 RETURNING id",
        from_row.id,
        to_row.id,
    )
    .await?;
    let assets = journal_move(
        &mut tx,
        merge_id,
        "asset",
        "UPDATE media_asset SET track_id = $2 WHERE track_id = $1 RETURNING id",
        from_row.id,
        to_row.id,
    )
    .await?;
    let events = journal_move(
        &mut tx,
        merge_id,
        "listening_event",
        "UPDATE listening_event SET track_id = $2 WHERE track_id = $1 RETURNING id",
        from_row.id,
        to_row.id,
    )
    .await?;
    let credits = move_credits(&mut tx, merge_id, from_row.id, to_row.id).await?;
    let favorites = merge_favorites(&mut tx, merge_id, from_row.id, to_row.id).await?;
    // Playlist occurrences follow canonical identity; occurrence ids and order are
    // preserved so a split can restore them exactly.
    let playlist_entries = journal_move(
        &mut tx,
        merge_id,
        "playlist_entry",
        "UPDATE playlist_entry SET track_id = $2 WHERE track_id = $1 RETURNING id",
        from_row.id,
        to_row.id,
    )
    .await?;

    let mut preferred_changed = false;
    if to_row.preferred.is_none()
        && let Some(preferred) = from_row.preferred
    {
        sqlx::query("UPDATE track SET preferred_asset_id = $1, updated_at = now() WHERE id = $2")
            .bind(preferred)
            .bind(to_row.id)
            .execute(&mut *tx)
            .await?;
        preferred_changed = true;
    }

    sqlx::query(
        "INSERT INTO track_redirect (from_track_id, to_track_id, reason) VALUES ($1, $2, $3)",
    )
    .bind(from_row.id)
    .bind(to_row.id)
    .bind(reason)
    .execute(&mut *tx)
    .await
    .map_err(|error| {
        if is_constraint(&error, &["track_redirect_pkey"]) {
            StoreError::MergeNotEligible {
                reason: "source Track already redirects".to_owned(),
            }
        } else {
            StoreError::Database(error)
        }
    })?;
    sqlx::query("UPDATE track SET retired_at = now(), updated_at = now() WHERE id = $1")
        .bind(from_row.id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(TrackMergeSummary {
        merge: merge_public,
        from: from_row.public_id,
        to: to_row.public_id,
        memberships,
        assets,
        credits,
        favorites,
        events,
        playlist_entries,
        preferred_changed,
    })
}

/// Reverse an active Track merge within the supported journal window.
///
/// # Errors
/// Returns [`StoreError::MergeNotEligible`] when the merge is unknown/already
/// reversed and [`StoreError`] for database failure.
pub async fn split_track_merge(
    pool: &PgPool,
    merge: PublicId<kind::Merge>,
    actor: &str,
    reason: &str,
) -> Result<TrackSplitSummary, StoreError> {
    if actor.trim().is_empty() || reason.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "split actor and reason must not be blank".to_owned(),
        ));
    }
    let mut tx = pool.begin().await?;
    let row: Option<MergeJournalRow> = sqlx::query_as(
        "SELECT id, from_track_id, to_track_id, from_preferred_asset_id, \
                to_preferred_asset_id, reversed_at IS NOT NULL \
         FROM track_merge WHERE public_id = $1",
    )
    .bind(merge.as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((merge_id, from_id, to_id, from_preferred, to_preferred, reversed)) = row else {
        return Err(StoreError::MergeNotEligible {
            reason: "merge journal entry not found".to_owned(),
        });
    };
    if reversed {
        return Err(StoreError::MergeNotEligible {
            reason: "merge is already reversed".to_owned(),
        });
    }
    let from_public: (Uuid,) = sqlx::query_as("SELECT public_id FROM track WHERE id = $1")
        .bind(from_id)
        .fetch_one(&mut *tx)
        .await?;
    let to_public: (Uuid,) = sqlx::query_as("SELECT public_id FROM track WHERE id = $1")
        .bind(to_id)
        .fetch_one(&mut *tx)
        .await?;

    // If the survivor's preferred asset is one of the journaled source assets,
    // restore the pre-merge survivor preference before moving those assets back.
    let target_preferred: Option<i64> =
        sqlx::query_scalar("SELECT preferred_asset_id FROM track WHERE id = $1")
            .bind(to_id)
            .fetch_one(&mut *tx)
            .await?;
    if let Some(current) = target_preferred {
        let moved: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM track_merge_reference \
             WHERE merge_id = $1 AND kind = 'asset' AND reference_id = $2",
        )
        .bind(merge_id)
        .bind(current)
        .fetch_optional(&mut *tx)
        .await?;
        if moved.is_some() {
            sqlx::query(
                "UPDATE track SET preferred_asset_id = $1, updated_at = now() WHERE id = $2",
            )
            .bind(to_preferred)
            .bind(to_id)
            .execute(&mut *tx)
            .await?;
        }
    }

    let memberships = restore_references(&mut tx, merge_id, "membership").await?;
    let assets = restore_references(&mut tx, merge_id, "asset").await?;
    let credits = restore_references(&mut tx, merge_id, "credit").await?;
    let events = restore_references(&mut tx, merge_id, "listening_event").await?;
    let playlist_entries = restore_references(&mut tx, merge_id, "playlist_entry").await?;
    let favorites = split_favorites(&mut tx, merge_id, from_id, to_id).await?;
    let dropped_credits = restore_dropped_credits(&mut tx, merge_id, from_id).await?;

    sqlx::query(
        "UPDATE track SET preferred_asset_id = $1, retired_at = NULL, updated_at = now() \
         WHERE id = $2",
    )
    .bind(from_preferred)
    .bind(from_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM track_redirect WHERE from_track_id = $1 AND to_track_id = $2")
        .bind(from_id)
        .bind(to_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE track_merge SET reversed_at = now(), reversed_by = $2, reversed_reason = $3 \
         WHERE id = $1",
    )
    .bind(merge_id)
    .bind(actor)
    .bind(reason)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(TrackSplitSummary {
        merge,
        from: PublicId::from_uuid(from_public.0),
        to: PublicId::from_uuid(to_public.0),
        memberships,
        assets,
        credits: credits.saturating_add(dropped_credits),
        favorites,
        events,
        playlist_entries,
    })
}

type MergeJournalRow = (i64, i64, i64, Option<i64>, Option<i64>, bool);

struct TrackRow {
    id: i64,
    public_id: PublicId<kind::Track>,
    preferred: Option<i64>,
    retired: bool,
}

async fn canonical_track(
    tx: &mut Transaction<'_, Postgres>,
    start: PublicId<kind::Track>,
) -> Result<TrackRow, StoreError> {
    let mut current = start;
    for _ in 0..=MAX_REDIRECT_HOPS {
        let row: Option<(i64, Uuid, Option<i64>, bool)> = sqlx::query_as(
            "SELECT id, public_id, preferred_asset_id, retired_at IS NOT NULL \
             FROM track WHERE public_id = $1",
        )
        .bind(current.as_uuid())
        .fetch_optional(&mut **tx)
        .await?;
        let Some((id, public_id, preferred, retired)) = row else {
            return Err(StoreError::NotFound);
        };
        let next: Option<(Uuid,)> = sqlx::query_as(
            "SELECT t.public_id FROM track_redirect r JOIN track t ON t.id = r.to_track_id \
             WHERE r.from_track_id = $1",
        )
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?;
        if let Some((next,)) = next {
            current = PublicId::from_uuid(next);
            continue;
        }
        return Ok(TrackRow {
            id,
            public_id: PublicId::from_uuid(public_id),
            preferred,
            retired,
        });
    }
    Err(StoreError::MergeNotEligible {
        reason: "redirect chain is too long".to_owned(),
    })
}

async fn merge_lock(
    tx: &mut Transaction<'_, Postgres>,
    from: PublicId<kind::Track>,
    to: PublicId<kind::Track>,
) -> Result<(), StoreError> {
    let mut values = [from.to_hyphenated(), to.to_hyphenated()];
    values.sort();
    let scope = format!("track-merge:{}:{}", values[0], values[1]);
    sqlx::query("SELECT pg_advisory_xact_lock($1::int, hashtext($2)::int)")
        .bind(MERGE_LOCK_CLASS)
        .bind(scope)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn active_merge_for(
    tx: &mut Transaction<'_, Postgres>,
    track_id: i64,
) -> Result<bool, StoreError> {
    let row: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM track_merge WHERE from_track_id = $1 AND reversed_at IS NULL",
    )
    .bind(track_id)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.is_some())
}

async fn redirect_exists(
    tx: &mut Transaction<'_, Postgres>,
    track_id: i64,
) -> Result<bool, StoreError> {
    let row: Option<(i32,)> =
        sqlx::query_as("SELECT 1 FROM track_redirect WHERE from_track_id = $1")
            .bind(track_id)
            .fetch_optional(&mut **tx)
            .await?;
    Ok(row.is_some())
}

/// Move rows addressed by one SQL `UPDATE ... RETURNING id` and journal the ids.
async fn journal_move(
    tx: &mut Transaction<'_, Postgres>,
    merge_id: i64,
    kind: &str,
    statement: &'static str,
    from_id: i64,
    to_id: i64,
) -> Result<u64, StoreError> {
    let query = format!(
        "WITH moved AS ({statement}) \
         INSERT INTO track_merge_reference (merge_id, kind, reference_id) \
         SELECT $3, $4, id FROM moved"
    );
    let result = sqlx::query(sqlx::AssertSqlSafe(query))
        .bind(from_id)
        .bind(to_id)
        .bind(merge_id)
        .bind(kind)
        .execute(&mut **tx)
        .await?;
    Ok(result.rows_affected())
}

async fn move_credits(
    tx: &mut Transaction<'_, Postgres>,
    merge_id: i64,
    from_id: i64,
    to_id: i64,
) -> Result<u64, StoreError> {
    let rows: Vec<(i64, i64, String, i16)> = sqlx::query_as(
        "SELECT id, artist_id, role, position FROM track_artist_credit \
         WHERE track_id = $1 ORDER BY id",
    )
    .bind(from_id)
    .fetch_all(&mut **tx)
    .await?;
    let mut moved = 0;
    for (id, artist_id, role, position) in rows {
        let duplicate: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM track_artist_credit \
             WHERE track_id = $1 AND artist_id = $2 AND role = $3",
        )
        .bind(to_id)
        .bind(artist_id)
        .bind(&role)
        .fetch_optional(&mut **tx)
        .await?;
        if duplicate.is_some() {
            // The survivor already carries this Artist/role; coalesce the
            // redundant source row but journal enough to restore it on split.
            let (billing,): (Option<String>,) =
                sqlx::query_as("SELECT billing_text FROM track_artist_credit WHERE id = $1")
                    .bind(id)
                    .fetch_one(&mut **tx)
                    .await?;
            sqlx::query(
                "INSERT INTO track_merge_dropped_credit                  (merge_id, artist_id, role, position, billing_text)                  VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
            )
            .bind(merge_id)
            .bind(artist_id)
            .bind(&role)
            .bind(position)
            .bind(billing)
            .execute(&mut **tx)
            .await?;
            sqlx::query("DELETE FROM track_artist_credit WHERE id = $1")
                .bind(id)
                .execute(&mut **tx)
                .await?;
            continue;
        }
        let occupied: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM track_artist_credit WHERE track_id = $1 AND role = $2 AND position = $3",
        )
        .bind(to_id)
        .bind(&role)
        .bind(position)
        .fetch_optional(&mut **tx)
        .await?;
        let position = if occupied.is_some() {
            let next: i32 = sqlx::query_scalar(
                "SELECT COALESCE(MAX(position), 0) + 1 FROM track_artist_credit \
                 WHERE track_id = $1 AND role = $2",
            )
            .bind(to_id)
            .bind(&role)
            .fetch_one(&mut **tx)
            .await?;
            let Ok(next) = i16::try_from(next) else {
                return Err(StoreError::MergeNotEligible {
                    reason: "credit positions would exceed the accepted bound".to_owned(),
                });
            };
            if next > 1_000 {
                return Err(StoreError::MergeNotEligible {
                    reason: "credit positions would exceed the accepted bound".to_owned(),
                });
            }
            next
        } else {
            position
        };
        sqlx::query("UPDATE track_artist_credit SET track_id = $1, position = $2 WHERE id = $3")
            .bind(to_id)
            .bind(position)
            .bind(id)
            .execute(&mut **tx)
            .await?;
        sqlx::query(
            "INSERT INTO track_merge_reference (merge_id, kind, reference_id) \
             VALUES ($1, 'credit', $2)",
        )
        .bind(merge_id)
        .bind(id)
        .execute(&mut **tx)
        .await?;
        moved += 1;
    }
    Ok(moved)
}

async fn merge_favorites(
    tx: &mut Transaction<'_, Postgres>,
    merge_id: i64,
    from_id: i64,
    to_id: i64,
) -> Result<u64, StoreError> {
    let journaled = sqlx::query(
        "INSERT INTO track_merge_favorite (merge_id, account_id, favorited_at, moved) \
         SELECT $1, f.account_id, f.favorited_at, \
                NOT EXISTS (SELECT 1 FROM track_favorite x \
                            WHERE x.account_id = f.account_id AND x.track_id = $3) \
         FROM track_favorite f WHERE f.track_id = $2",
    )
    .bind(merge_id)
    .bind(from_id)
    .bind(to_id)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    sqlx::query(
        "DELETE FROM track_favorite f WHERE f.track_id = $1 \
         AND EXISTS (SELECT 1 FROM track_favorite x \
                     WHERE x.account_id = f.account_id AND x.track_id = $2)",
    )
    .bind(from_id)
    .bind(to_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query("UPDATE track_favorite SET track_id = $2 WHERE track_id = $1")
        .bind(from_id)
        .bind(to_id)
        .execute(&mut **tx)
        .await?;
    Ok(journaled)
}

async fn restore_references(
    tx: &mut Transaction<'_, Postgres>,
    merge_id: i64,
    kind: &str,
) -> Result<u64, StoreError> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT reference_id FROM track_merge_reference WHERE merge_id = $1 AND kind = $2",
    )
    .bind(merge_id)
    .bind(kind)
    .fetch_all(&mut **tx)
    .await?;
    if ids.is_empty() {
        return Ok(0);
    }
    let from_id: i64 = sqlx::query_scalar("SELECT from_track_id FROM track_merge WHERE id = $1")
        .bind(merge_id)
        .fetch_one(&mut **tx)
        .await?;
    let result = match kind {
        "membership" => {
            sqlx::query("UPDATE release_membership SET track_id = $2 WHERE id = ANY($1)")
                .bind(&ids)
                .bind(from_id)
                .execute(&mut **tx)
                .await?
        }
        "asset" => {
            sqlx::query("UPDATE media_asset SET track_id = $2 WHERE id = ANY($1)")
                .bind(&ids)
                .bind(from_id)
                .execute(&mut **tx)
                .await?
        }
        "credit" => {
            sqlx::query("UPDATE track_artist_credit SET track_id = $2 WHERE id = ANY($1)")
                .bind(&ids)
                .bind(from_id)
                .execute(&mut **tx)
                .await?
        }
        "listening_event" => {
            sqlx::query("UPDATE listening_event SET track_id = $2 WHERE id = ANY($1)")
                .bind(&ids)
                .bind(from_id)
                .execute(&mut **tx)
                .await?
        }
        "playlist_entry" => {
            sqlx::query("UPDATE playlist_entry SET track_id = $2 WHERE id = ANY($1)")
                .bind(&ids)
                .bind(from_id)
                .execute(&mut **tx)
                .await?
        }
        other => {
            return Err(StoreError::InvalidInput(format!(
                "unknown merge reference kind {other:?}"
            )));
        }
    };
    Ok(result.rows_affected())
}

async fn restore_dropped_credits(
    tx: &mut Transaction<'_, Postgres>,
    merge_id: i64,
    from_id: i64,
) -> Result<u64, StoreError> {
    let restored = sqlx::query(
        "INSERT INTO track_artist_credit (track_id, artist_id, role, position, billing_text)          SELECT $2, artist_id, role, position, billing_text          FROM track_merge_dropped_credit WHERE merge_id = $1          ON CONFLICT DO NOTHING",
    )
    .bind(merge_id)
    .bind(from_id)
    .execute(&mut **tx)
    .await?;
    Ok(restored.rows_affected())
}

async fn split_favorites(
    tx: &mut Transaction<'_, Postgres>,
    merge_id: i64,
    from_id: i64,
    to_id: i64,
) -> Result<u64, StoreError> {
    let rows: Vec<(i64, bool)> =
        sqlx::query_as("SELECT account_id, moved FROM track_merge_favorite WHERE merge_id = $1")
            .bind(merge_id)
            .fetch_all(&mut **tx)
            .await?;
    let mut restored: u64 = 0;
    for (account_id, moved) in rows {
        if moved {
            sqlx::query(
                "UPDATE track_favorite SET track_id = $1 WHERE account_id = $2 AND track_id = $3",
            )
            .bind(from_id)
            .bind(account_id)
            .bind(to_id)
            .execute(&mut **tx)
            .await?;
        }
        let inserted = sqlx::query(
            "INSERT INTO track_favorite (account_id, track_id, favorited_at, source) \
             SELECT j.account_id, $2, j.favorited_at, 'merge_reversal' \
             FROM track_merge_favorite j \
             WHERE j.merge_id = $1 AND j.account_id = $3 \
               AND NOT EXISTS (SELECT 1 FROM track_favorite f \
                               WHERE f.account_id = j.account_id AND f.track_id = $2) \
             ON CONFLICT (account_id, track_id) DO NOTHING",
        )
        .bind(merge_id)
        .bind(from_id)
        .bind(account_id)
        .execute(&mut **tx)
        .await?;
        restored = restored.saturating_add(inserted.rows_affected());
    }
    Ok(restored)
}

fn validate_field(field: &str, allowed: &[&str]) -> Result<(), StoreError> {
    if allowed.contains(&field) {
        Ok(())
    } else {
        Err(StoreError::InvalidInput(format!(
            "unsupported lock field {field:?}"
        )))
    }
}

/// Active field locks for one Release.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn release_field_locks(
    pool: &PgPool,
    release: PublicId<kind::Release>,
) -> Result<Vec<FieldLock>, StoreError> {
    let rows: Vec<(i64, String, String, String, String)> = sqlx::query_as(
        "SELECT l.id, l.field, l.locked_value, l.actor, l.reason \
         FROM release_field_lock l JOIN release r ON r.id = l.release_id \
         WHERE r.public_id = $1 AND l.released_at IS NULL ORDER BY l.field",
    )
    .bind(release.as_uuid())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, field, value, actor, reason)| FieldLock {
            id,
            field,
            value,
            actor,
            reason,
        })
        .collect())
}

/// Active field locks for one Artist.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn artist_field_locks(
    pool: &PgPool,
    artist: PublicId<kind::Artist>,
) -> Result<Vec<FieldLock>, StoreError> {
    let rows: Vec<(i64, String, String, String, String)> = sqlx::query_as(
        "SELECT l.id, l.field, l.locked_value, l.actor, l.reason \
         FROM artist_field_lock l JOIN artist a ON a.id = l.artist_id \
         WHERE a.public_id = $1 AND l.released_at IS NULL ORDER BY l.field",
    )
    .bind(artist.as_uuid())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, field, value, actor, reason)| FieldLock {
            id,
            field,
            value,
            actor,
            reason,
        })
        .collect())
}
