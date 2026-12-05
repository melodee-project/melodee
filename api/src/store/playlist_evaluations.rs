//! Materialized bounded playlist evaluation persistence.
//!
//! Headers and ordered occurrence rows are normalized scalar metadata. No binary
//! payload, uploaded document or serialized DTO is stored. Admission uses a
//! singleton budget row locked only for the short reservation transaction.

use melodee_domain::public_id::{PublicId, kind};
use sqlx::types::Uuid;
use sqlx::{PgPool, Postgres, Transaction};

use super::StoreError;
use super::playlists::{ResultOrder, ResultPolicy};

/// The source a session was built from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvaluationSource {
    /// A saved definition at a captured revision.
    Saved {
        /// Internal playlist key.
        playlist_id: i64,
        /// Captured definition revision.
        revision: i64,
    },
    /// An unsaved preview draft.
    Draft {
        /// Normalized draft digest.
        digest: String,
        /// Management scope under which the draft was previewed.
        scope: String,
    },
}

/// Maximum live sessions per account.
pub const MAX_LIVE_PER_ACCOUNT: i64 = 5;
/// Maximum live sessions globally.
pub const MAX_LIVE_GLOBAL: i64 = 200;
/// Maximum stored headers per account.
pub const MAX_STORED_PER_ACCOUNT: i64 = 10;
/// Maximum stored headers globally.
pub const MAX_STORED_GLOBAL: i64 = 400;
/// Session lifetime in milliseconds.
pub const EVALUATION_TTL_MS: i64 = 15 * 60 * 1_000;
/// Bounded cleanup batch.
pub const CLEANUP_BATCH: i64 = 20;

/// Admission or persistence failure.
#[derive(Debug)]
pub enum EvaluationError {
    /// Database failure.
    Database(sqlx::Error),
    /// Account live-session limit.
    QuotaExceeded,
    /// Stored-header hard limit with nothing safely reclaimable.
    StorageBusy,
    /// The idempotency key was reused with a different request.
    IdempotencyConflict,
    /// The session does not exist (or is not the caller's).
    NotFound,
}

impl From<sqlx::Error> for EvaluationError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl From<EvaluationError> for StoreError {
    fn from(error: EvaluationError) -> Self {
        match error {
            EvaluationError::Database(error) => StoreError::Database(error),
            other => StoreError::InvalidState {
                entity: "playlist_evaluation",
                state: format!("{other:?}"),
            },
        }
    }
}

/// A reserved or reused evaluation header.
#[derive(Debug, Clone)]
pub struct EvaluationHeader {
    /// Internal key.
    pub id: i64,
    /// Opaque public UUID.
    pub public_id: PublicId<kind::PlaylistEvaluation>,
    /// Owning account key.
    pub account_key: i64,
    /// Saved source, or `None` for a draft.
    pub source: EvaluationSource,
    /// Order key.
    pub order: ResultOrder,
    /// Maximum Tracks.
    pub max_tracks: i32,
    /// `explicit` or `automatic`.
    pub selection_mode: String,
    /// `building`, `ready` or `failed`.
    pub state: String,
    /// Creation epoch milliseconds.
    pub created_at_ms: i64,
    /// Fixed expiry epoch milliseconds.
    pub expires_at_ms: i64,
    /// Captured privacy epoch for a community-dependent draft/saved query.
    pub privacy_epoch: Option<i64>,
    /// Capped result count once ready.
    pub result_count: Option<i32>,
    /// Whether an extra candidate existed.
    pub has_more_matches: Option<bool>,
    /// Sum of known duration milliseconds.
    pub known_duration_ms: Option<i64>,
    /// Number of items with unknown duration.
    pub unknown_duration_count: Option<i32>,
    /// Stable invalidation reason.
    pub invalidated_reason: Option<String>,
    /// Server-owned shuffle seed (never returned to clients).
    pub random_seed: Option<String>,
}

/// Creation input for a reservation.
#[derive(Debug, Clone)]
pub struct NewEvaluation {
    /// Owning account key.
    pub account_key: i64,
    /// Source.
    pub source: EvaluationSource,
    /// Normalized policy.
    pub policy: ResultPolicy,
    /// Selection mode.
    pub selection_mode: String,
    /// Captured privacy epoch, when the query depends on community membership.
    pub privacy_epoch: Option<i64>,
    /// Normalized build-request digest.
    pub request_digest: String,
    /// Optional idempotency key.
    pub idempotency_key: Option<String>,
    /// Server-generated seed for random order.
    pub random_seed: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct RawHeader {
    id: i64,
    public_id: Uuid,
    account_id: i64,
    playlist_id: Option<i64>,
    saved_revision: Option<i64>,
    draft_digest: Option<String>,
    draft_scope: Option<String>,
    order_key: String,
    max_tracks: i32,
    selection_mode: String,
    state: String,
    created_at_ms: i64,
    expires_at_ms: i64,
    privacy_epoch: Option<i64>,
    result_count: Option<i32>,
    has_more_matches: Option<bool>,
    known_duration_ms: Option<i64>,
    unknown_duration_count: Option<i32>,
    invalidated_reason: Option<String>,
    random_seed: Option<String>,
}

const HEADER_SELECT: &str = "SELECT id, public_id, account_id, playlist_id, saved_revision, \
     draft_digest, draft_scope, order_key, max_tracks, selection_mode, state, \
     (EXTRACT(EPOCH FROM created_at) * 1000)::bigint AS created_at_ms, \
     (EXTRACT(EPOCH FROM expires_at) * 1000)::bigint AS expires_at_ms, privacy_epoch, result_count, \
     has_more_matches, known_duration_ms, unknown_duration_count, invalidated_reason, random_seed \
     FROM playlist_evaluation";

fn header_from(row: RawHeader) -> EvaluationHeader {
    let source = match (
        row.playlist_id,
        row.saved_revision,
        row.draft_digest,
        row.draft_scope,
    ) {
        (Some(playlist_id), Some(revision), _, _) => EvaluationSource::Saved {
            playlist_id,
            revision,
        },
        (_, _, Some(digest), scope) => EvaluationSource::Draft {
            digest,
            scope: scope.unwrap_or_else(|| "personal".to_owned()),
        },
        _ => EvaluationSource::Draft {
            digest: String::new(),
            scope: "personal".to_owned(),
        },
    };
    EvaluationHeader {
        id: row.id,
        public_id: PublicId::from_uuid(row.public_id),
        account_key: row.account_id,
        source,
        order: ResultOrder::parse(&row.order_key).unwrap_or(ResultOrder::TitleAsc),
        max_tracks: row.max_tracks,
        selection_mode: row.selection_mode,
        state: row.state,
        created_at_ms: row.created_at_ms,
        expires_at_ms: row.expires_at_ms,
        privacy_epoch: row.privacy_epoch,
        result_count: row.result_count,
        has_more_matches: row.has_more_matches,
        known_duration_ms: row.known_duration_ms,
        unknown_duration_count: row.unknown_duration_count,
        invalidated_reason: row.invalidated_reason,
        random_seed: row.random_seed,
    }
}

/// Reserve capacity and insert a building header in one short transaction.
///
/// # Errors
/// Returns quota, storage, idempotency or database failures.
#[allow(clippy::too_many_lines)]
pub async fn reserve(
    pool: &PgPool,
    input: &NewEvaluation,
    now_ms: i64,
) -> Result<(EvaluationHeader, bool), EvaluationError> {
    let mut tx = pool.begin().await?;
    // The budget row serializes only admission, not MQL execution.
    sqlx::query("SELECT revision FROM playlist_evaluation_budget WHERE id = 1 FOR UPDATE")
        .execute(&mut *tx)
        .await?;
    if let Some(key) = input.idempotency_key.as_deref() {
        let existing: Option<(String, Uuid, Option<String>, i64)> = sqlx::query_as(
            "SELECT request_digest, public_id, invalidated_reason, \
                    (EXTRACT(EPOCH FROM expires_at) * 1000)::bigint \
             FROM playlist_evaluation WHERE account_id = $1 AND idempotency_key = $2",
        )
        .bind(input.account_key)
        .bind(key)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((digest, public_id, invalidated, expires_at_ms)) = existing {
            if digest != input.request_digest {
                return Err(EvaluationError::IdempotencyConflict);
            }
            if invalidated.is_none() && expires_at_ms > now_ms {
                let header = fetch_by_public_key(&mut tx, PublicId::from_uuid(public_id))
                    .await?
                    .ok_or(EvaluationError::NotFound)?;
                tx.commit().await?;
                return Ok((header, true));
            }
            // An expired or invalidated session no longer satisfies the retry;
            // remove it so the same key can reserve a fresh bounded session.
            sqlx::query("DELETE FROM playlist_evaluation WHERE public_id = $1 AND account_id = $2")
                .bind(public_id)
                .bind(input.account_key)
                .execute(&mut *tx)
                .await?;
        }
    }
    // Reclaim bounded expired/failed rows before enforcing the hard stored limit.
    sqlx::query(
        "DELETE FROM playlist_evaluation WHERE id IN ( \
             SELECT id FROM playlist_evaluation \
             WHERE state = 'failed' \
                OR expires_at <= to_timestamp($1::bigint / 1000.0) \
                OR (state = 'building' \
                    AND created_at <= to_timestamp($1::bigint / 1000.0) - interval '5 seconds') \
             ORDER BY id LIMIT $2)",
    )
    .bind(now_ms)
    .bind(CLEANUP_BATCH)
    .execute(&mut *tx)
    .await?;
    let live: (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE account_id = $1)::bigint, count(*)::bigint \
         FROM playlist_evaluation \
         WHERE state IN ('building', 'ready') AND invalidated_reason IS NULL \
           AND expires_at > to_timestamp($2::bigint / 1000.0)",
    )
    .bind(input.account_key)
    .bind(now_ms)
    .fetch_one(&mut *tx)
    .await?;
    if live.0 >= MAX_LIVE_PER_ACCOUNT || live.1 >= MAX_LIVE_GLOBAL {
        return Err(EvaluationError::QuotaExceeded);
    }
    let stored: (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE account_id = $1)::bigint, count(*)::bigint \
         FROM playlist_evaluation",
    )
    .bind(input.account_key)
    .fetch_one(&mut *tx)
    .await?;
    if stored.0 >= MAX_STORED_PER_ACCOUNT || stored.1 >= MAX_STORED_GLOBAL {
        return Err(EvaluationError::StorageBusy);
    }
    let public_id = PublicId::<kind::PlaylistEvaluation>::generate();
    let (playlist_id, saved_revision, draft_digest, draft_scope) = match &input.source {
        EvaluationSource::Saved {
            playlist_id,
            revision,
        } => (Some(*playlist_id), Some(*revision), None, None),
        EvaluationSource::Draft { digest, scope } => {
            (None, None, Some(digest.clone()), Some(scope.clone()))
        }
    };
    let expires_ms = now_ms.saturating_add(EVALUATION_TTL_MS);
    sqlx::query(
        "INSERT INTO playlist_evaluation \
         (public_id, account_id, playlist_id, saved_revision, draft_digest, draft_scope, \
          mql_version, order_key, max_tracks, selection_mode, state, created_at, expires_at, \
          privacy_epoch, request_digest, idempotency_key, random_seed) \
         VALUES ($1, $2, $3, $4, $5, $6, 'mql/1', $7, $8, $9, 'building', \
                 to_timestamp($10::bigint / 1000.0), to_timestamp($11::bigint / 1000.0), \
                 $12, $13, $14, $15)",
    )
    .bind(public_id.as_uuid())
    .bind(input.account_key)
    .bind(playlist_id)
    .bind(saved_revision)
    .bind(draft_digest)
    .bind(draft_scope)
    .bind(input.policy.order.as_str())
    .bind(input.policy.max_tracks)
    .bind(&input.selection_mode)
    .bind(now_ms)
    .bind(expires_ms)
    .bind(input.privacy_epoch)
    .bind(&input.request_digest)
    .bind(input.idempotency_key.as_deref())
    .bind(input.random_seed.as_deref())
    .execute(&mut *tx)
    .await?;
    let header = fetch_by_public_key(&mut tx, public_id)
        .await?
        .ok_or(EvaluationError::NotFound)?;
    tx.commit().await?;
    Ok((header, false))
}

async fn fetch_by_public_key(
    tx: &mut Transaction<'_, Postgres>,
    public_id: PublicId<kind::PlaylistEvaluation>,
) -> Result<Option<EvaluationHeader>, EvaluationError> {
    let row: Option<RawHeader> = sqlx::query_as::<_, RawHeader>(sqlx::AssertSqlSafe(format!(
        "{HEADER_SELECT} WHERE public_id = $1"
    )))
    .bind(public_id.as_uuid())
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(header_from))
}

/// Fetch one header by public id.
///
/// # Errors
/// Returns [`EvaluationError::Database`] for database failure.
pub async fn fetch(
    pool: &PgPool,
    public_id: PublicId<kind::PlaylistEvaluation>,
) -> Result<Option<EvaluationHeader>, EvaluationError> {
    let row: Option<RawHeader> = sqlx::query_as::<_, RawHeader>(sqlx::AssertSqlSafe(format!(
        "{HEADER_SELECT} WHERE public_id = $1"
    )))
    .bind(public_id.as_uuid())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(header_from))
}

/// Fetch one header by internal key.
///
/// # Errors
/// Returns [`EvaluationError::Database`] for database failure.
pub async fn fetch_by_id(
    pool: &PgPool,
    id: i64,
) -> Result<Option<EvaluationHeader>, EvaluationError> {
    let row: Option<RawHeader> = sqlx::query_as::<_, RawHeader>(sqlx::AssertSqlSafe(format!(
        "{HEADER_SELECT} WHERE id = $1"
    )))
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(header_from))
}

/// One frozen evaluation occurrence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationItem {
    /// Occurrence UUID (never the Track UUID).
    pub occurrence: PublicId<kind::PlaylistEvaluationItem>,
    /// 1-based ordinal.
    pub ordinal: i32,
    /// Canonical Track public id.
    pub track: PublicId<kind::Track>,
    /// Captured title.
    pub title: String,
    /// Captured preferred duration.
    pub duration_ms: Option<i64>,
    /// Whether a playable preferred asset exists right now.
    pub available: bool,
}

type RawItem = (Uuid, i32, Uuid, String, Option<i64>, bool);

const ITEM_SELECT: &str = "SELECT i.public_id, i.ordinal, i.track_public_id, i.captured_title, \
     i.captured_duration_ms, \
     (t.id IS NOT NULL AND t.retired_at IS NULL AND t.preferred_asset_id IS NOT NULL \
      AND EXISTS (SELECT 1 FROM asset_location l \
                  WHERE l.asset_id = t.preferred_asset_id \
                    AND l.state IN ('published', 'verified')) \
      AND EXISTS (SELECT 1 FROM media_asset m \
                  WHERE m.id = t.preferred_asset_id AND m.lifecycle_state = 'available')) \
     FROM playlist_evaluation_item i LEFT JOIN track t ON t.id = i.track_id";

fn item_from(row: RawItem) -> EvaluationItem {
    let (occurrence, ordinal, track, title, duration_ms, available) = row;
    EvaluationItem {
        occurrence: PublicId::from_uuid(occurrence),
        ordinal,
        track: PublicId::from_uuid(track),
        title,
        duration_ms,
        available,
    }
}

/// Store a ready header and its ordered items atomically.
///
/// # Errors
/// Returns [`EvaluationError::Database`] for database failure.
pub async fn mark_ready(
    pool: &PgPool,
    header_id: i64,
    items: &[(PublicId<kind::Track>, String, Option<i64>)],
    has_more: bool,
    known_duration_ms: i64,
    unknown_duration_count: i32,
    now_ms: i64,
) -> Result<(), EvaluationError> {
    let mut tx = pool.begin().await?;
    mark_ready_tx(
        &mut tx,
        header_id,
        items,
        has_more,
        known_duration_ms,
        unknown_duration_count,
        now_ms,
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Store a ready header and its ordered items inside an existing transaction.
///
/// # Errors
/// Returns [`EvaluationError::Database`] for database failure.
#[allow(clippy::too_many_arguments)] // explicit frozen-session fields
pub async fn mark_ready_tx(
    tx: &mut Transaction<'_, Postgres>,
    header_id: i64,
    items: &[(PublicId<kind::Track>, String, Option<i64>)],
    has_more: bool,
    known_duration_ms: i64,
    unknown_duration_count: i32,
    now_ms: i64,
) -> Result<(), EvaluationError> {
    for (index, (track, title, duration)) in items.iter().enumerate() {
        let ordinal = i32::try_from(index).unwrap_or(0) + 1;
        sqlx::query(
            "INSERT INTO playlist_evaluation_item \
             (evaluation_id, public_id, ordinal, track_id, track_public_id, \
              captured_title, captured_duration_ms) \
             VALUES ($1, $2, $3, (SELECT id FROM track WHERE public_id = $4), $4, $5, $6)",
        )
        .bind(header_id)
        .bind(PublicId::<kind::PlaylistEvaluationItem>::generate().as_uuid())
        .bind(ordinal)
        .bind(track.as_uuid())
        .bind(title)
        .bind(duration)
        .execute(&mut **tx)
        .await?;
    }
    sqlx::query(
        "UPDATE playlist_evaluation SET state = 'ready', ready_at = to_timestamp($2::bigint / 1000.0), \
                result_count = $3, has_more_matches = $4, known_duration_ms = $5, \
                unknown_duration_count = $6, invalidated_reason = NULL \
         WHERE id = $1 AND state = 'building'",
    )
    .bind(header_id)
    .bind(now_ms)
    .bind(i32::try_from(items.len()).unwrap_or(0))
    .bind(has_more)
    .bind(known_duration_ms)
    .bind(unknown_duration_count)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Mark a building header failed with a stable bounded reason.
///
/// # Errors
/// Returns [`EvaluationError::Database`] for database failure.
pub async fn mark_failed(
    pool: &PgPool,
    header_id: i64,
    reason: &str,
) -> Result<(), EvaluationError> {
    sqlx::query(
        "UPDATE playlist_evaluation SET state = 'failed', fail_reason = $2 \
         WHERE id = $1 AND state = 'building'",
    )
    .bind(header_id)
    .bind(reason)
    .execute(pool)
    .await?;
    Ok(())
}

/// Read one ordered page of occurrences.
///
/// # Errors
/// Returns [`EvaluationError::Database`] for database failure.
pub async fn page(
    pool: &PgPool,
    header_id: i64,
    after_ordinal: i32,
    limit: u32,
) -> Result<(Vec<EvaluationItem>, bool), EvaluationError> {
    let rows: Vec<RawItem> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{ITEM_SELECT} WHERE i.evaluation_id = $1 AND i.ordinal > $2 \
         ORDER BY i.ordinal LIMIT $3"
    )))
    .bind(header_id)
    .bind(after_ordinal)
    .bind(i64::from(limit) + 1)
    .fetch_all(pool)
    .await?;
    let has_more = rows.len() > limit as usize;
    Ok((
        rows.into_iter()
            .take(limit as usize)
            .map(item_from)
            .collect(),
        has_more,
    ))
}

/// Read every occurrence of a ready evaluation in ordinal order.
///
/// # Errors
/// Returns [`EvaluationError::Database`] for database failure.
pub async fn all_items(
    pool: &PgPool,
    header_id: i64,
) -> Result<Vec<EvaluationItem>, EvaluationError> {
    let rows: Vec<RawItem> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{ITEM_SELECT} WHERE i.evaluation_id = $1 ORDER BY i.ordinal"
    )))
    .bind(header_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(item_from).collect())
}

/// Delete a caller-owned evaluation and its items transactionally.
///
/// Idempotent for the owner: a repeated call returns `true`. Another account's
/// session is reported as not found and never deleted.
///
/// # Errors
/// Returns [`EvaluationError::Database`] for database failure.
pub async fn cancel(
    pool: &PgPool,
    account_key: i64,
    public_id: PublicId<kind::PlaylistEvaluation>,
) -> Result<bool, EvaluationError> {
    let result =
        sqlx::query("DELETE FROM playlist_evaluation WHERE public_id = $1 AND account_id = $2")
            .bind(public_id.as_uuid())
            .bind(account_key)
            .execute(pool)
            .await?;
    Ok(result.rows_affected() > 0)
}

/// Delete at most `batch` expired, failed or abandoned (>5 s building) headers.
///
/// # Errors
/// Returns [`EvaluationError::Database`] for database failure.
pub async fn cleanup(pool: &PgPool, now_ms: i64, batch: i64) -> Result<u64, EvaluationError> {
    let result = sqlx::query(
        "DELETE FROM playlist_evaluation WHERE id IN ( \
             SELECT id FROM playlist_evaluation \
             WHERE state = 'failed' \
                OR expires_at <= to_timestamp($1::bigint / 1000.0) \
                OR (state = 'building' \
                    AND created_at <= to_timestamp($1::bigint / 1000.0) - interval '5 seconds') \
             ORDER BY id LIMIT $2)",
    )
    .bind(now_ms)
    .bind(batch)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// Invalidate sessions selected by a canonical identity correction.
///
/// # Errors
/// Returns [`EvaluationError::Database`] for database failure.
pub async fn invalidate_tracks(
    tx: &mut Transaction<'_, Postgres>,
    track_public_ids: &[Uuid],
    reason: &str,
) -> Result<u64, EvaluationError> {
    if track_public_ids.is_empty() {
        return Ok(0);
    }
    let result = sqlx::query(
        "UPDATE playlist_evaluation SET invalidated_reason = $2 \
         WHERE invalidated_reason IS NULL AND state IN ('building', 'ready') \
           AND id IN (SELECT DISTINCT evaluation_id FROM playlist_evaluation_item \
                      WHERE track_public_id = ANY($1))",
    )
    .bind(track_public_ids)
    .bind(reason)
    .execute(&mut **tx)
    .await?;
    Ok(result.rows_affected())
}

/// Look up a compatibility binding for an account/source/mode.
///
/// # Errors
/// Returns [`EvaluationError::Database`] for database failure.
pub async fn binding(
    pool: &PgPool,
    account_key: i64,
    playlist_id: i64,
    selection_mode: &str,
) -> Result<Option<i64>, EvaluationError> {
    let row: Option<(i64,)> = sqlx::query_as(
        "SELECT evaluation_id FROM playlist_compat_binding \
         WHERE account_id = $1 AND playlist_id = $2 AND selection_mode = $3",
    )
    .bind(account_key)
    .bind(playlist_id)
    .bind(selection_mode)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id,)| id))
}

/// Create or replace the compatibility binding for an account/source/mode.
///
/// # Errors
/// Returns [`EvaluationError::Database`] for database failure.
pub async fn set_binding(
    pool: &PgPool,
    account_key: i64,
    playlist_id: i64,
    selection_mode: &str,
    evaluation_id: i64,
) -> Result<(), EvaluationError> {
    sqlx::query(
        "INSERT INTO playlist_compat_binding \
         (account_id, playlist_id, selection_mode, evaluation_id) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (account_id, playlist_id, selection_mode) \
         DO UPDATE SET evaluation_id = EXCLUDED.evaluation_id, created_at = now()",
    )
    .bind(account_key)
    .bind(playlist_id)
    .bind(selection_mode)
    .bind(evaluation_id)
    .execute(pool)
    .await?;
    Ok(())
}
