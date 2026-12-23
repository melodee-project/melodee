//! Durable artwork discovery work and owner-scoped decisions (ADR-0100).
//!
//! All functions here are additive to the existing artwork publication path.
//! Image bytes never enter PostgreSQL: targets hold compact intent, expected
//! primary/additional identity, safe outcome codes and provider provenance only.

use melodee_domain::public_id::{PublicId, kind};
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;
use super::operations::audit;
use crate::artwork::{ArtworkPurpose, OwnerKind};

/// Target intent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchIntent {
    /// Fill an empty primary.
    Fill,
    /// Replace a specific current primary or additional revision.
    Replace,
}

impl SearchIntent {
    /// Stable storage value.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fill => "fill",
            Self::Replace => "replace",
        }
    }
}

/// A requested target before it is persisted.
#[derive(Debug, Clone)]
pub struct NewTarget {
    /// Owner kind (`artist` or `release`).
    pub owner_kind: OwnerKind,
    /// Owner public id.
    pub owner_public_id: Uuid,
    /// Purpose of the requested image.
    pub purpose: ArtworkPurpose,
    /// Fill or replace intent.
    pub intent: SearchIntent,
    /// Expected current primary for replacement.
    pub expected_primary: Option<(Uuid, i32)>,
    /// Expected current additional row for gallery replacement.
    pub expected_additional: Option<(Uuid, i32)>,
    /// Operator reason for replacement.
    pub reason: Option<String>,
}

/// A persisted batch.
#[derive(Debug, Clone)]
pub struct SearchBatch {
    /// Public batch id.
    pub public_id: Uuid,
    /// Actor that requested the work.
    pub requested_by: String,
    /// Trigger (`manual`, `nightly`, `ingest`, `replacement`).
    pub trigger: String,
    /// Scope kind (`targets`, `artist_missing`, `nightly_missing`).
    pub scope_kind: String,
    /// Optional Artist anchor.
    pub artist_public_id: Option<Uuid>,
    /// Primary image purpose.
    pub purpose: String,
    /// Whether this was a preview (no work admitted).
    pub preview: bool,
    /// Current status.
    pub status: String,
    /// Target count.
    pub total_targets: i32,
    /// Processed targets.
    pub processed: i32,
    /// Filled count.
    pub filled: i32,
    /// Replaced count.
    pub replaced: i32,
    /// Unchanged count.
    pub unchanged: i32,
    /// Skipped count.
    pub skipped: i32,
    /// Failed count.
    pub failed: i32,
    /// Needs-review count.
    pub needs_review: i32,
    /// Nightly date (server local date text).
    pub night_date: Option<String>,
    /// Error code.
    pub error_code: Option<String>,
    /// Created epoch milliseconds.
    pub created_at_ms: i64,
    /// Started epoch milliseconds.
    pub started_at_ms: Option<i64>,
    /// Finished epoch milliseconds.
    pub finished_at_ms: Option<i64>,
    /// Cancelled epoch milliseconds.
    pub cancelled_at_ms: Option<i64>,
}

#[derive(sqlx::FromRow)]
struct RawBatch {
    public_id: Uuid,
    requested_by: String,
    trigger: String,
    scope_kind: String,
    artist_public_id: Option<Uuid>,
    purpose: String,
    preview: bool,
    status: String,
    total_targets: i32,
    processed: i32,
    filled: i32,
    replaced: i32,
    unchanged: i32,
    skipped: i32,
    failed: i32,
    needs_review: i32,
    night_date: Option<String>,
    error_code: Option<String>,
    created_at_ms: i64,
    started_at_ms: Option<i64>,
    finished_at_ms: Option<i64>,
    cancelled_at_ms: Option<i64>,
}

impl From<RawBatch> for SearchBatch {
    fn from(row: RawBatch) -> Self {
        Self {
            public_id: row.public_id,
            requested_by: row.requested_by,
            trigger: row.trigger,
            scope_kind: row.scope_kind,
            artist_public_id: row.artist_public_id,
            purpose: row.purpose,
            preview: row.preview,
            status: row.status,
            total_targets: row.total_targets,
            processed: row.processed,
            filled: row.filled,
            replaced: row.replaced,
            unchanged: row.unchanged,
            skipped: row.skipped,
            failed: row.failed,
            needs_review: row.needs_review,
            night_date: row.night_date,
            error_code: row.error_code,
            created_at_ms: row.created_at_ms,
            started_at_ms: row.started_at_ms,
            finished_at_ms: row.finished_at_ms,
            cancelled_at_ms: row.cancelled_at_ms,
        }
    }
}

const BATCH_SELECT: &str = "SELECT public_id, requested_by, trigger, scope_kind, \
        artist_public_id, purpose, preview, status, total_targets, processed, filled, \
        replaced, unchanged, skipped, failed, needs_review, night_date::text AS night_date, \
        error_code, \
        (EXTRACT(EPOCH FROM created_at) * 1000)::bigint AS created_at_ms, \
        (EXTRACT(EPOCH FROM started_at) * 1000)::bigint AS started_at_ms, \
        (EXTRACT(EPOCH FROM finished_at) * 1000)::bigint AS finished_at_ms, \
        (EXTRACT(EPOCH FROM cancelled_at) * 1000)::bigint AS cancelled_at_ms \
   FROM artwork_search_batch";

/// A persisted target.
#[derive(Debug, Clone)]
pub struct SearchTarget {
    /// Public target id.
    pub public_id: Uuid,
    /// Batch public id.
    pub batch_public_id: Uuid,
    /// Batch trigger (`manual`, `nightly`, `ingest`, ...).
    pub trigger: String,
    /// Owner kind.
    pub owner_kind: String,
    /// Owner public id.
    pub owner_public_id: Uuid,
    /// Purpose.
    pub purpose: String,
    /// Intent.
    pub intent: String,
    /// Expected primary public id.
    pub expected_artwork_public_id: Option<Uuid>,
    /// Expected primary revision.
    pub expected_revision: Option<i32>,
    /// Expected additional public id.
    pub expected_additional_public_id: Option<Uuid>,
    /// Expected additional revision.
    pub expected_additional_revision: Option<i32>,
    /// Operator reason.
    pub reason: Option<String>,
    /// Current state.
    pub state: String,
    /// Attempts.
    pub attempts: i32,
    /// Outcome code.
    pub outcome_code: Option<String>,
    /// Human-readable rejection or validation detail, when available.
    pub outcome_detail: Option<String>,
    /// Winning provider or origin.
    pub provider: Option<String>,
    /// Result artwork public id.
    pub result_artwork_public_id: Option<Uuid>,
    /// Result revision.
    pub result_revision: Option<i32>,
    /// Next retry time.
    pub next_attempt_at_ms: Option<i64>,
}

#[derive(sqlx::FromRow)]
struct RawTarget {
    public_id: Uuid,
    batch_public_id: Uuid,
    trigger: String,
    owner_kind: String,
    owner_public_id: Uuid,
    purpose: String,
    intent: String,
    expected_artwork_public_id: Option<Uuid>,
    expected_revision: Option<i32>,
    expected_additional_public_id: Option<Uuid>,
    expected_additional_revision: Option<i32>,
    reason: Option<String>,
    state: String,
    attempts: i32,
    outcome_code: Option<String>,
    outcome_detail: Option<String>,
    provider: Option<String>,
    result_artwork_public_id: Option<Uuid>,
    result_revision: Option<i32>,
    next_attempt_at_ms: Option<i64>,
}

impl From<RawTarget> for SearchTarget {
    fn from(row: RawTarget) -> Self {
        Self {
            public_id: row.public_id,
            batch_public_id: row.batch_public_id,
            trigger: row.trigger,
            owner_kind: row.owner_kind,
            owner_public_id: row.owner_public_id,
            purpose: row.purpose,
            intent: row.intent,
            expected_artwork_public_id: row.expected_artwork_public_id,
            expected_revision: row.expected_revision,
            expected_additional_public_id: row.expected_additional_public_id,
            expected_additional_revision: row.expected_additional_revision,
            reason: row.reason,
            state: row.state,
            attempts: row.attempts,
            outcome_code: row.outcome_code,
            outcome_detail: row.outcome_detail,
            provider: row.provider,
            result_artwork_public_id: row.result_artwork_public_id,
            result_revision: row.result_revision,
            next_attempt_at_ms: row.next_attempt_at_ms,
        }
    }
}

const TARGET_SELECT: &str = "SELECT t.public_id, b.public_id AS batch_public_id, b.trigger, \
        t.owner_kind, t.owner_public_id, t.purpose, t.intent, t.expected_artwork_public_id, \
        t.expected_revision, t.expected_additional_public_id, t.expected_additional_revision, \
        t.reason, t.state, t.attempts, t.outcome_code, t.outcome_detail, t.provider, \
        t.result_artwork_public_id, t.result_revision, \
        (EXTRACT(EPOCH FROM t.next_attempt_at) * 1000)::bigint AS next_attempt_at_ms \
   FROM artwork_search_target t JOIN artwork_search_batch b ON b.id = t.batch_id";

/// Fetch one batch.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn get_batch(pool: &PgPool, public_id: Uuid) -> Result<Option<SearchBatch>, StoreError> {
    let sql = format!("{BATCH_SELECT} WHERE public_id = $1");
    let row: Option<RawBatch> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(public_id)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(SearchBatch::from))
}

/// Find the one nightly batch for a server-local date.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn find_nightly_batch(
    pool: &PgPool,
    night_date: &str,
) -> Result<Option<SearchBatch>, StoreError> {
    let sql = format!("{BATCH_SELECT} WHERE trigger = 'nightly' AND night_date = $1::date");
    let row: Option<RawBatch> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(night_date)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(SearchBatch::from))
}

/// List recent batches.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list_batches(pool: &PgPool, limit: i64) -> Result<Vec<SearchBatch>, StoreError> {
    let sql = format!("{BATCH_SELECT} ORDER BY created_at DESC, id DESC LIMIT $1");
    let rows: Vec<RawBatch> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(limit.clamp(1, 100))
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().map(SearchBatch::from).collect())
}

/// List targets for one batch, cursor-paged by target public id.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list_targets(
    pool: &PgPool,
    batch_public_id: Uuid,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<SearchTarget>, StoreError> {
    let sql = format!(
        "{TARGET_SELECT} WHERE b.public_id = $1 \
         AND ($2::uuid IS NULL OR t.id > (SELECT id FROM artwork_search_target WHERE public_id = $2)) \
         ORDER BY t.id LIMIT $3"
    );
    let rows: Vec<RawTarget> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(batch_public_id)
        .bind(after)
        .bind(limit.clamp(1, 201))
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().map(SearchTarget::from).collect())
}

/// Durable owner/purpose pairing shared by search and review selection.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] when the pair is not supported.
pub fn validate_owner_purpose(
    owner_kind: OwnerKind,
    purpose: ArtworkPurpose,
) -> Result<(), StoreError> {
    let valid = matches!(
        (owner_kind, purpose),
        (OwnerKind::Release, ArtworkPurpose::Front)
            | (
                OwnerKind::Artist,
                ArtworkPurpose::ArtistPortrait | ArtworkPurpose::ArtistLogo
            )
    );
    if !valid {
        return Err(StoreError::InvalidInput(
            "owner kind and image purpose do not match".to_owned(),
        ));
    }
    Ok(())
}

async fn validate_artist_scope(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    artist_scope: Option<Uuid>,
    targets: &[NewTarget],
) -> Result<(), StoreError> {
    let Some(artist) = artist_scope else {
        return Ok(());
    };
    let row: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM artist WHERE public_id = $1 AND retired_at IS NULL \
           AND kind <> 'system'",
    )
    .bind(artist)
    .fetch_optional(&mut **tx)
    .await?;
    if row.is_none() {
        return Err(StoreError::NotFound);
    }
    for target in targets {
        let member: Option<(i32,)> = match target.owner_kind {
            OwnerKind::Artist => {
                sqlx::query_as("SELECT 1 WHERE $1 = $2")
                    .bind(artist)
                    .bind(target.owner_public_id)
                    .fetch_optional(&mut **tx)
                    .await?
            }
            OwnerKind::Release => {
                sqlx::query_as(
                    "SELECT 1 FROM release r WHERE r.public_id = $1 AND r.retired_at IS NULL \
                   AND (r.main_artist_id = (SELECT id FROM artist WHERE public_id = $2) \
                   OR EXISTS (SELECT 1 FROM release_credit c WHERE c.release_id = r.id \
                       AND c.artist_id = (SELECT id FROM artist WHERE public_id = $2)))",
                )
                .bind(target.owner_public_id)
                .bind(artist)
                .fetch_optional(&mut **tx)
                .await?
            }
            _ => None,
        };
        if member.is_none() {
            return Err(StoreError::InvalidInput(
                "a selected Release is not in this Artist's discography".to_owned(),
            ));
        }
    }
    Ok(())
}

fn validate_target(target: &NewTarget) -> Result<(), StoreError> {
    validate_owner_purpose(target.owner_kind, target.purpose)?;
    if target.expected_primary.is_some() && target.expected_additional.is_some() {
        return Err(StoreError::InvalidInput(
            "a target cannot mix primary and additional expectations".to_owned(),
        ));
    }
    if target.intent == SearchIntent::Replace
        && target.expected_primary.is_none()
        && target.expected_additional.is_none()
    {
        return Err(StoreError::InvalidInput(
            "a replacement requires the expected image id and revision".to_owned(),
        ));
    }
    if target.intent == SearchIntent::Fill
        && (target.expected_primary.is_some() || target.expected_additional.is_some())
    {
        return Err(StoreError::InvalidInput(
            "a fill must not carry an expected image".to_owned(),
        ));
    }
    Ok(())
}

async fn target_owner_is_valid(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    target: &NewTarget,
) -> Result<bool, StoreError> {
    match target.owner_kind {
        OwnerKind::Artist => {
            let row: Option<(i32,)> = sqlx::query_as(
                "SELECT 1 FROM artist WHERE public_id = $1 AND retired_at IS NULL \
                   AND kind <> 'system'",
            )
            .bind(target.owner_public_id)
            .fetch_optional(&mut **tx)
            .await?;
            Ok(row.is_some())
        }
        OwnerKind::Release => {
            let row: Option<(i32,)> =
                sqlx::query_as("SELECT 1 FROM release WHERE public_id = $1 AND retired_at IS NULL")
                    .bind(target.owner_public_id)
                    .fetch_optional(&mut **tx)
                    .await?;
            Ok(row.is_some())
        }
        _ => Ok(false),
    }
}

/// Validate that a target's expected replace image is still the current one.
///
/// # Errors
/// Returns [`StoreError::RevisionConflict`] when the image moved.
async fn validate_expected_target(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    target: &NewTarget,
) -> Result<(), StoreError> {
    if target.intent != SearchIntent::Replace {
        return Ok(());
    }
    if let Some((public_id, revision)) = target.expected_primary {
        let current: Option<(Uuid, i32)> = sqlx::query_as(
            "SELECT public_id, revision FROM artwork WHERE owner_kind = $1 \
               AND owner_public_id = $2 AND role = 'primary' AND purpose = $3 \
               AND retired_at IS NULL",
        )
        .bind(target.owner_kind.as_str())
        .bind(target.owner_public_id)
        .bind(target.purpose.as_str())
        .fetch_optional(&mut **tx)
        .await?;
        if current != Some((public_id, revision)) {
            return Err(StoreError::RevisionConflict {
                scope: "artwork.target.changed".to_owned(),
            });
        }
    }
    if let Some((public_id, revision)) = target.expected_additional {
        let found: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM artwork WHERE public_id = $1 AND revision = $2 \
               AND owner_kind = $3 AND owner_public_id = $4 AND role = 'additional' \
               AND purpose = $5 AND retired_at IS NULL",
        )
        .bind(public_id)
        .bind(revision)
        .bind(target.owner_kind.as_str())
        .bind(target.owner_public_id)
        .bind(target.purpose.as_str())
        .fetch_optional(&mut **tx)
        .await?;
        if found.is_none() {
            return Err(StoreError::RevisionConflict {
                scope: "artwork.target.changed".to_owned(),
            });
        }
    }
    Ok(())
}

/// Confirmation counts for a proposed explicit target set. No provider calls,
/// no work rows and no artwork changes are made.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PreviewCounts {
    /// Total distinct requested targets.
    pub total: i64,
    /// Targets currently missing a primary.
    pub missing: i64,
    /// Targets with an existing primary (fill no-op or selected replacement).
    pub existing: i64,
    /// Targets whose current image was supplied by an operator upload.
    pub manual: i64,
    /// Targets with an active owner/purpose lock.
    pub locked: i64,
}

/// Compute confirmation counts for explicit targets without creating work.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn preview_targets(
    pool: &PgPool,
    targets: &[NewTarget],
    artist_scope: Option<Uuid>,
) -> Result<PreviewCounts, StoreError> {
    if targets.len() > 10_000 {
        return Err(StoreError::InvalidInput(
            "one batch may contain at most 10,000 targets".to_owned(),
        ));
    }
    for target in targets {
        validate_target(target)?;
    }
    let mut tx = pool.begin().await?;
    validate_artist_scope(&mut tx, artist_scope, targets).await?;
    for target in targets {
        if !target_owner_is_valid(&mut tx, target).await? {
            return Err(StoreError::InvalidInput(
                "an artwork target owner does not exist or is not eligible".to_owned(),
            ));
        }
    }
    tx.commit().await?;
    let mut counts = PreviewCounts::default();
    let mut seen = std::collections::BTreeSet::new();
    for target in targets {
        let key = (
            target.owner_kind.as_str().to_owned(),
            target.owner_public_id,
            target.purpose.as_str().to_owned(),
            target.expected_primary,
            target.expected_additional,
        );
        if !seen.insert(key) {
            continue;
        }
        counts.total += 1;
        if is_locked(
            pool,
            target.owner_kind,
            target.owner_public_id,
            target.purpose,
        )
        .await?
        {
            counts.locked += 1;
        }
        if target.intent == SearchIntent::Fill {
            match current_primary(
                pool,
                target.owner_kind,
                target.owner_public_id,
                target.purpose,
            )
            .await?
            {
                Some((_, _, _, source_kind)) => {
                    counts.existing += 1;
                    if source_kind == "upload" {
                        counts.manual += 1;
                    }
                }
                None => counts.missing += 1,
            }
        } else {
            counts.existing += 1;
            let current = if let Some((public_id, revision)) = target.expected_primary {
                current_primary(
                    pool,
                    target.owner_kind,
                    target.owner_public_id,
                    target.purpose,
                )
                .await?
                .filter(|(id, rev, _, _)| *id == public_id && *rev == revision)
            } else if let Some((public_id, revision)) = target.expected_additional {
                let row: Option<(Uuid, i32, String)> = sqlx::query_as(
                    "SELECT public_id, revision, source_kind FROM artwork WHERE public_id = $1 \
                       AND revision = $2 AND owner_kind = $3 AND owner_public_id = $4 \
                       AND role = 'additional' AND purpose = $5 AND retired_at IS NULL",
                )
                .bind(public_id)
                .bind(revision)
                .bind(target.owner_kind.as_str())
                .bind(target.owner_public_id)
                .bind(target.purpose.as_str())
                .fetch_optional(pool)
                .await?;
                row.map(|(id, revision, source_kind)| (id, revision, String::new(), source_kind))
            } else {
                None
            };
            if current
                .as_ref()
                .is_some_and(|(_, _, _, source_kind)| source_kind == "upload")
            {
                counts.manual += 1;
            }
        }
    }
    Ok(counts)
}

/// Create one batch and its targets atomically.
///
/// Returns the existing batch when a nightly occurrence for the same server
/// local date already exists, so scheduler retries are idempotent.
///
/// # Errors
/// Returns [`StoreError`] for invalid input or database failure. Stale expected
/// targets are retained as skipped receipts rather than aborting the batch.
#[allow(clippy::too_many_arguments)] // explicit branch order and input breadth
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
pub async fn create_batch(
    pool: &PgPool,
    requested_by: &str,
    trigger: &str,
    scope_kind: &str,
    artist_public_id: Option<Uuid>,
    purpose: ArtworkPurpose,
    artist_scope: Option<Uuid>,
    targets: &[NewTarget],
    night_date: Option<&str>,
    preview: bool,
    now_ms: i64,
) -> Result<SearchBatch, StoreError> {
    create_batch_with_public_id(
        pool,
        requested_by,
        trigger,
        scope_kind,
        artist_public_id,
        purpose,
        artist_scope,
        targets,
        night_date,
        preview,
        now_ms,
        None,
    )
    .await
}

/// Create a batch with an optional caller-supplied public id for idempotent
/// replay handling.
///
/// # Errors
/// Returns [`StoreError`] for invalid input, stale targets or database failure.
#[allow(clippy::too_many_arguments)] // explicit branch order and input breadth
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
pub async fn create_batch_with_public_id(
    pool: &PgPool,
    requested_by: &str,
    trigger: &str,
    scope_kind: &str,
    artist_public_id: Option<Uuid>,
    purpose: ArtworkPurpose,
    artist_scope: Option<Uuid>,
    targets: &[NewTarget],
    night_date: Option<&str>,
    preview: bool,
    now_ms: i64,
    public_id: Option<Uuid>,
) -> Result<SearchBatch, StoreError> {
    if targets.len() > 10_000 {
        return Err(StoreError::InvalidInput(
            "one batch may contain at most 10,000 targets".to_owned(),
        ));
    }
    for target in targets {
        validate_target(target)?;
    }
    // Repeated clicks and overlapping selections may submit the same intent
    // more than once. Keep one durable target per owner/purpose/expected pair.
    let mut seen = std::collections::BTreeSet::new();
    let mut unique: Vec<NewTarget> = Vec::with_capacity(targets.len());
    for target in targets {
        let key = (
            target.owner_kind.as_str().to_owned(),
            target.owner_public_id,
            target.purpose.as_str().to_owned(),
            target.expected_primary,
            target.expected_additional,
        );
        if seen.insert(key) {
            unique.push(target.clone());
        }
    }
    let targets = unique.as_slice();
    let mut tx = pool.begin().await?;
    validate_artist_scope(&mut tx, artist_scope, targets).await?;
    let mut stale = std::collections::BTreeSet::new();
    for (index, target) in targets.iter().enumerate() {
        if !target_owner_is_valid(&mut tx, target).await? {
            return Err(StoreError::InvalidInput(
                "an artwork target owner does not exist or is not eligible".to_owned(),
            ));
        }
        match validate_expected_target(&mut tx, target).await {
            Ok(()) => {}
            Err(StoreError::RevisionConflict { .. }) => {
                stale.insert(index);
            }
            Err(error) => return Err(error),
        }
    }
    let public_id = public_id.map_or_else(
        PublicId::generate,
        PublicId::<kind::ArtworkSearch>::from_uuid,
    );
    let inserted = sqlx::query_as::<_, (i64,)>(
        "INSERT INTO artwork_search_batch \
         (public_id, requested_by, trigger, scope_kind, artist_public_id, purpose, preview, \
          status, total_targets, night_date, finished_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 0, $9::date, \
             CASE WHEN $7 THEN to_timestamp($10::bigint / 1000.0) ELSE NULL END) \
         ON CONFLICT DO NOTHING RETURNING id",
    )
    .bind(public_id.as_uuid())
    .bind(requested_by)
    .bind(trigger)
    .bind(scope_kind)
    .bind(artist_public_id)
    .bind(purpose.as_str())
    .bind(preview)
    .bind(if preview { "completed" } else { "pending" })
    .bind(night_date)
    .bind(now_ms)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((batch_id,)) = inserted else {
        let existing: Option<(Uuid,)> = if trigger == "nightly" {
            let active: Option<(Uuid,)> = sqlx::query_as(
                "SELECT public_id FROM artwork_search_batch \
                 WHERE trigger = 'nightly' AND status IN ('pending', 'running') \
                   AND cancelled_at IS NULL ORDER BY id LIMIT 1",
            )
            .fetch_optional(&mut *tx)
            .await?;
            if active.is_some() {
                active
            } else if let Some(night_date) = night_date {
                sqlx::query_as(
                    "SELECT public_id FROM artwork_search_batch \
                     WHERE night_date = $1::date AND trigger = 'nightly'",
                )
                .bind(night_date)
                .fetch_optional(&mut *tx)
                .await?
            } else {
                None
            }
        } else {
            sqlx::query_as("SELECT public_id FROM artwork_search_batch WHERE public_id = $1")
                .bind(public_id.as_uuid())
                .fetch_optional(&mut *tx)
                .await?
        };
        tx.commit().await?;
        let Some((existing,)) = existing else {
            return Err(StoreError::NotFound);
        };
        return get_batch(pool, existing).await?.ok_or(StoreError::NotFound);
    };
    if !preview {
        for (index, target) in targets.iter().enumerate() {
            let target_public = PublicId::<kind::ArtworkSearch>::generate();
            let skipped = stale.contains(&index);
            sqlx::query(
                "INSERT INTO artwork_search_target \
                 (public_id, batch_id, owner_kind, owner_public_id, purpose, intent, \
                  expected_artwork_public_id, expected_revision, expected_additional_public_id, \
                  expected_additional_revision, reason, state, outcome_code) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, \
                  CASE WHEN $12 THEN 'skipped' ELSE 'pending' END, \
                  CASE WHEN $12 THEN 'artwork.target.changed' ELSE NULL END)",
            )
            .bind(target_public.as_uuid())
            .bind(batch_id)
            .bind(target.owner_kind.as_str())
            .bind(target.owner_public_id)
            .bind(target.purpose.as_str())
            .bind(target.intent.as_str())
            .bind(target.expected_primary.map(|(id, _)| id))
            .bind(target.expected_primary.map(|(_, revision)| revision))
            .bind(target.expected_additional.map(|(id, _)| id))
            .bind(target.expected_additional.map(|(_, revision)| revision))
            .bind(target.reason.as_deref())
            .bind(skipped)
            .execute(&mut *tx)
            .await?;
        }
        let total = i32::try_from(targets.len()).unwrap_or(i32::MAX);
        let skipped = i32::try_from(stale.len()).unwrap_or(i32::MAX);
        sqlx::query(
            "UPDATE artwork_search_batch SET total_targets = $2, processed = $3, skipped = $4 \
             WHERE id = $1",
        )
        .bind(batch_id)
        .bind(total)
        .bind(skipped)
        .bind(skipped)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    if preview {
        // A preview is not retained as work, but the caller still gets a stable
        // receipt-like record explaining what would have been admitted.
        let batch = get_batch(pool, public_id.as_uuid())
            .await?
            .ok_or(StoreError::NotFound)?;
        return Ok(SearchBatch {
            total_targets: i32::try_from(targets.len().saturating_sub(stale.len()))
                .unwrap_or(i32::MAX),
            ..batch
        });
    }
    let _ = audit(
        pool,
        requested_by,
        "artwork.search.create",
        &public_id.to_hyphenated(),
        &format!(
            "scope={scope_kind} targets={} stale={}",
            targets.len(),
            stale.len()
        ),
    )
    .await;
    get_batch(pool, public_id.as_uuid())
        .await?
        .ok_or(StoreError::NotFound)
}

/// Build the current missing-primary target list for an Artist's entire
/// discography, including explicit Release credits once.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn artist_missing_targets(
    pool: &PgPool,
    artist_public: Uuid,
    purpose: ArtworkPurpose,
) -> Result<Vec<NewTarget>, StoreError> {
    let rows: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT r.public_id FROM release r \
         WHERE r.retired_at IS NULL \
           AND (r.main_artist_id = (SELECT id FROM artist WHERE public_id = $1) \
             OR EXISTS (SELECT 1 FROM release_credit c WHERE c.release_id = r.id \
                  AND c.artist_id = (SELECT id FROM artist WHERE public_id = $1))) \
           AND NOT EXISTS (SELECT 1 FROM artwork w WHERE w.owner_kind = 'release' \
                  AND w.owner_public_id = r.public_id AND w.role = 'primary' \
                  AND w.purpose = $2 AND w.retired_at IS NULL) \
         ORDER BY r.id",
    )
    .bind(artist_public)
    .bind(purpose.as_str())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(release,)| NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release,
            purpose,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        })
        .collect())
}

/// Missing art totals and selection counts for an Artist Overview.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArtistArtworkSummary {
    /// All Releases in the Artist's membership scope.
    pub release_count: i64,
    /// Releases with no current primary of the requested purpose.
    pub missing_count: i64,
    /// Releases with a current primary supplied by an operator upload.
    pub manual_count: i64,
    /// Releases with a locked requested purpose.
    pub locked_count: i64,
    /// Whether the Artist portrait itself is missing.
    pub artist_portrait_missing: bool,
    /// Whether the Artist portrait is locked.
    pub artist_portrait_locked: bool,
}

/// Compute server-side counts for selection confirmation and all-missing work.
///
/// # Errors
/// Returns [`StoreError`] for database failure or a missing Artist.
pub async fn artist_summary(
    pool: &PgPool,
    artist_public: Uuid,
    purpose: ArtworkPurpose,
) -> Result<ArtistArtworkSummary, StoreError> {
    let artist: Option<(String,)> =
        sqlx::query_as("SELECT kind FROM artist WHERE public_id = $1 AND retired_at IS NULL")
            .bind(artist_public)
            .fetch_optional(pool)
            .await?;
    let Some((artist_kind,)) = artist else {
        return Err(StoreError::NotFound);
    };
    if artist_kind == "system" {
        return Err(StoreError::InvalidInput(
            "reserved system Artists do not carry artwork".to_owned(),
        ));
    }
    let (release_count, missing_count, manual_count, locked_count): (i64, i64, i64, i64) =
        sqlx::query_as(
            "SELECT count(*)::bigint, \
                    count(*) FILTER (WHERE NOT EXISTS (SELECT 1 FROM artwork w \
                        WHERE w.owner_kind = 'release' AND w.owner_public_id = r.public_id \
                          AND w.role = 'primary' AND w.purpose = $2 AND w.retired_at IS NULL))::bigint, \
                    count(*) FILTER (WHERE EXISTS (SELECT 1 FROM artwork w \
                        WHERE w.owner_kind = 'release' AND w.owner_public_id = r.public_id \
                          AND w.role = 'primary' AND w.purpose = $2 AND w.retired_at IS NULL \
                          AND w.source_kind = 'upload'))::bigint, \
                    count(*) FILTER (WHERE EXISTS (SELECT 1 FROM artwork_lock l \
                        WHERE l.owner_kind = 'release' AND l.owner_public_id = r.public_id \
                          AND l.purpose = $2 AND l.released_at IS NULL))::bigint \
             FROM release r WHERE r.retired_at IS NULL \
               AND (r.main_artist_id = (SELECT id FROM artist WHERE public_id = $1) \
                 OR EXISTS (SELECT 1 FROM release_credit c WHERE c.release_id = r.id \
                      AND c.artist_id = (SELECT id FROM artist WHERE public_id = $1)))",
        )
        .bind(artist_public)
        .bind(purpose.as_str())
        .fetch_one(pool)
        .await?;
    let (portrait_missing, portrait_locked): (bool, bool) = sqlx::query_as(
        "SELECT NOT EXISTS (SELECT 1 FROM artwork w WHERE w.owner_kind = 'artist' \
            AND w.owner_public_id = $1 AND w.role = 'primary' \
            AND w.purpose = 'artist_portrait' AND w.retired_at IS NULL), \
            EXISTS (SELECT 1 FROM artwork_lock l WHERE l.owner_kind = 'artist' \
            AND l.owner_public_id = $1 AND l.purpose = 'artist_portrait' \
            AND l.released_at IS NULL)",
    )
    .bind(artist_public)
    .fetch_one(pool)
    .await?;
    Ok(ArtistArtworkSummary {
        release_count,
        missing_count,
        manual_count,
        locked_count,
        artist_portrait_missing: portrait_missing,
        artist_portrait_locked: portrait_locked,
    })
}

/// Server local date and time for the nightly guard.
///
/// The database session timezone is the configured server local timezone. Using
/// it keeps the nightly decision independent of the browser and consistent
/// across workers.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn local_date_and_minutes(pool: &PgPool) -> Result<(String, String, i64), StoreError> {
    let row: (String, String, i64) = sqlx::query_as(
        "SELECT CURRENT_DATE::text, (CURRENT_DATE - 1)::text, \
            (EXTRACT(HOUR FROM CURRENT_TIME) * 60 \
             + EXTRACT(MINUTE FROM CURRENT_TIME))::bigint",
    )
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// Fetch up to `limit` missing owners using resumable keyset cursors.
///
/// Artists and Releases are reserved separate capacity so neither kind starves.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
pub async fn nightly_targets(
    pool: &PgPool,
    limit: usize,
) -> Result<(Vec<NewTarget>, Option<Uuid>, Option<Uuid>, usize), StoreError> {
    nightly_targets_with_cache(pool, limit, None, None, None, None).await
}

/// Fetch nightly owners excluding conclusive no-match rows whose evidence key
/// matches the current provider configuration.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
pub async fn nightly_targets_with_cache(
    pool: &PgPool,
    limit: usize,
    artist_evidence_key: Option<&str>,
    release_evidence_key: Option<&str>,
    artist_cache_prefix: Option<&str>,
    release_cache_prefix: Option<&str>,
) -> Result<(Vec<NewTarget>, Option<Uuid>, Option<Uuid>, usize), StoreError> {
    let per_kind = (limit / 2).max(1);
    let mut tx = pool.begin().await?;
    let artist_after: Option<Uuid> = sqlx::query_scalar(
        "SELECT after_public_id FROM artwork_nightly_cursor WHERE owner_kind = 'artist'",
    )
    .fetch_optional(&mut *tx)
    .await?
    .flatten();
    let release_after: Option<Uuid> = sqlx::query_scalar(
        "SELECT after_public_id FROM artwork_nightly_cursor WHERE owner_kind = 'release'",
    )
    .fetch_optional(&mut *tx)
    .await?
    .flatten();
    let artists: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT a.public_id FROM artist a WHERE a.retired_at IS NULL AND a.kind <> 'system' \
           AND NOT EXISTS (SELECT 1 FROM artwork w WHERE w.owner_kind = 'artist' \
                AND w.owner_public_id = a.public_id AND w.role = 'primary' \
                AND w.purpose = 'artist_portrait' AND w.retired_at IS NULL) \
           AND NOT EXISTS (SELECT 1 FROM artwork_lock l WHERE l.owner_kind = 'artist' \
                AND l.owner_public_id = a.public_id AND l.purpose = 'artist_portrait' \
                AND l.released_at IS NULL) \
           AND NOT EXISTS (SELECT 1 FROM artwork_search_target t \
                JOIN artwork_search_batch b ON b.id = t.batch_id \
                WHERE t.owner_kind = 'artist' AND t.owner_public_id = a.public_id \
                  AND t.purpose = 'artist_portrait' \
                  AND t.state IN ('pending', 'running') AND b.cancelled_at IS NULL) \
           AND ($3::text IS NULL OR NOT EXISTS (SELECT 1 FROM artwork_lookup_cache c \
                WHERE c.owner_kind = 'artist' AND c.owner_public_id = a.public_id \
                  AND c.purpose = 'artist_portrait' AND c.outcome = 'no_match' \
                  AND c.expires_at > now() AND c.evidence_key = $3)) \
           AND ($4::text IS NULL OR NOT EXISTS (SELECT 1 FROM artwork_lookup_cache c \
                LEFT JOIN artwork_identity_resolution ir \
                  ON ir.owner_kind = c.owner_kind AND ir.owner_public_id = c.owner_public_id \
                WHERE c.owner_kind = 'artist' AND c.owner_public_id = a.public_id \
                  AND c.purpose = 'artist_portrait' AND c.outcome = 'no_match' \
                  AND c.expires_at > now() \
                  AND left(c.evidence_key, char_length($4::text)) = $4::text \
                  AND c.updated_at >= COALESCE(ir.updated_at, '-infinity'::timestamptz))) \
           AND ($1::uuid IS NULL OR (a.name_key, a.id) > \
                (SELECT name_key, id FROM artist WHERE public_id = $1)) \
         ORDER BY a.name_key, a.id LIMIT $2",
    )
    .bind(artist_after)
    .bind(i64::try_from(limit).unwrap_or(i64::MAX))
    .bind(artist_evidence_key)
    .bind(artist_cache_prefix)
    .fetch_all(&mut *tx)
    .await?;
    let releases: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT r.public_id FROM release r WHERE r.retired_at IS NULL \
           AND NOT EXISTS (SELECT 1 FROM artwork w WHERE w.owner_kind = 'release' \
                AND w.owner_public_id = r.public_id AND w.role = 'primary' \
                AND w.purpose = 'front' AND w.retired_at IS NULL) \
           AND NOT EXISTS (SELECT 1 FROM artwork_lock l WHERE l.owner_kind = 'release' \
                AND l.owner_public_id = r.public_id AND l.purpose = 'front' \
                AND l.released_at IS NULL) \
           AND NOT EXISTS (SELECT 1 FROM artwork_search_target t \
                JOIN artwork_search_batch b ON b.id = t.batch_id \
                WHERE t.owner_kind = 'release' AND t.owner_public_id = r.public_id \
                  AND t.purpose = 'front' \
                  AND t.state IN ('pending', 'running') AND b.cancelled_at IS NULL) \
           AND ($3::text IS NULL OR NOT EXISTS (SELECT 1 FROM artwork_lookup_cache c \
                WHERE c.owner_kind = 'release' AND c.owner_public_id = r.public_id \
                  AND c.purpose = 'front' AND c.outcome = 'no_match' \
                  AND c.expires_at > now() AND c.evidence_key = $3)) \
           AND ($4::text IS NULL OR NOT EXISTS (SELECT 1 FROM artwork_lookup_cache c \
                LEFT JOIN artwork_identity_resolution ir \
                  ON ir.owner_kind = c.owner_kind AND ir.owner_public_id = c.owner_public_id \
                WHERE c.owner_kind = 'release' AND c.owner_public_id = r.public_id \
                  AND c.purpose = 'front' AND c.outcome = 'no_match' \
                  AND c.expires_at > now() \
                  AND left(c.evidence_key, char_length($4::text)) = $4::text \
                  AND c.updated_at >= COALESCE(ir.updated_at, '-infinity'::timestamptz))) \
           AND ($1::uuid IS NULL OR (r.title_key, r.id) > \
                (SELECT title_key, id FROM release WHERE public_id = $1)) \
         ORDER BY r.title_key, r.id LIMIT $2",
    )
    .bind(release_after)
    .bind(i64::try_from(limit).unwrap_or(i64::MAX))
    .bind(release_evidence_key)
    .bind(release_cache_prefix)
    .fetch_all(&mut *tx)
    .await?;
    let artist_cap = per_kind.min(artists.len());
    let release_cap = per_kind
        .min(releases.len())
        .min(limit.saturating_sub(artist_cap));
    let mut artist_take = artist_cap;
    let mut release_take = release_cap;
    let mut remaining = limit.saturating_sub(artist_take + release_take);
    if remaining > 0 {
        let artist_extra = artists.len().saturating_sub(artist_take).min(remaining);
        artist_take += artist_extra;
        remaining -= artist_extra;
        let release_extra = releases.len().saturating_sub(release_take).min(remaining);
        release_take += release_extra;
    }
    let mut targets = Vec::new();
    for (artist,) in &artists[..artist_take] {
        targets.push(NewTarget {
            owner_kind: OwnerKind::Artist,
            owner_public_id: *artist,
            purpose: ArtworkPurpose::ArtistPortrait,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        });
    }
    for (release,) in &releases[..release_take] {
        targets.push(NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: *release,
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        });
    }
    let next_artist = if artists.is_empty() {
        None
    } else if artist_take == 0 {
        artist_after
    } else if artist_take < artists.len() || artists.len() >= limit {
        Some(artists[artist_take - 1].0)
    } else {
        None
    };
    let next_release = if releases.is_empty() {
        None
    } else if release_take == 0 {
        release_after
    } else if release_take < releases.len() || releases.len() >= limit {
        Some(releases[release_take - 1].0)
    } else {
        None
    };
    let total = targets.len();
    // Persist cursors only after the caller has successfully created the batch;
    // returning them lets that decision stay with the caller's transaction.
    tx.rollback().await?;
    Ok((targets, next_artist, next_release, total))
}

/// Bounded preview of current missing-owner eligibility. Reads indexed catalog
/// counts only; performs no provider call, work insertion or artwork change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NightlyPreview {
    /// Missing non-system Artists without a portrait.
    pub artists: i64,
    /// Missing Releases without a front cover.
    pub releases: i64,
    /// Missing owners eligible for nightly admission: neither locked, pending
    /// nor conclusively cached; deferred owners are reported separately but
    /// remain eligible for retry.
    pub eligible: i64,
    /// Missing owners with an active owner/purpose lock.
    pub locked: i64,
    /// Missing owners with an active pending/running fill target.
    pub already_pending: i64,
    /// Missing owners with an unexpired deferred/needs-review cache entry.
    pub deferred: i64,
    /// Missing owners with an unexpired conclusive no-match cache entry.
    pub cached: i64,
    /// Breakdown by owner type.
    pub owners: Vec<NightlyOwnerPreview>,
}

/// Nightly backlog and eligibility for one owner type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NightlyOwnerPreview {
    /// Owner kind.
    pub owner_kind: String,
    /// Missing owners of this kind.
    pub missing: i64,
    /// Eligible owners of this kind.
    pub eligible: i64,
    /// Locked owners of this kind.
    pub locked: i64,
    /// Already pending owners of this kind.
    pub already_pending: i64,
    /// Deferred owners of this kind.
    pub deferred: i64,
    /// Conclusively cached owners of this kind.
    pub cached: i64,
}

/// Count the current nightly backlog.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn nightly_preview_counts(pool: &PgPool) -> Result<NightlyPreview, StoreError> {
    nightly_preview_counts_with_cache(pool, None, None, None, None).await
}

/// Count the nightly backlog using the same evidence-key and prefix cache filter
/// as admission.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
pub async fn nightly_preview_counts_with_cache(
    pool: &PgPool,
    artist_evidence_key: Option<&str>,
    release_evidence_key: Option<&str>,
    artist_cache_prefix: Option<&str>,
    release_cache_prefix: Option<&str>,
) -> Result<NightlyPreview, StoreError> {
    let rows: Vec<(String, i64, i64, i64, i64, i64, i64)> = sqlx::query_as(
        "WITH missing AS ( \
             SELECT 'artist'::text AS owner_kind, a.public_id AS owner_public_id, \
                    'artist_portrait'::text AS purpose \
             FROM artist a WHERE a.retired_at IS NULL AND a.kind <> 'system' \
               AND NOT EXISTS (SELECT 1 FROM artwork w WHERE w.owner_kind = 'artist' \
                 AND w.owner_public_id = a.public_id AND w.role = 'primary' \
                 AND w.purpose = 'artist_portrait' AND w.retired_at IS NULL) \
             UNION ALL \
             SELECT 'release'::text, r.public_id, 'front'::text \
             FROM release r WHERE r.retired_at IS NULL \
               AND NOT EXISTS (SELECT 1 FROM artwork w WHERE w.owner_kind = 'release' \
                 AND w.owner_public_id = r.public_id AND w.role = 'primary' \
                 AND w.purpose = 'front' AND w.retired_at IS NULL) \
         ), classified AS ( \
             SELECT m.*, \
               EXISTS (SELECT 1 FROM artwork_lock l WHERE l.owner_kind = m.owner_kind \
                 AND l.owner_public_id = m.owner_public_id AND l.purpose = m.purpose \
                 AND l.released_at IS NULL) AS locked, \
               EXISTS (SELECT 1 FROM artwork_search_target t \
                 JOIN artwork_search_batch b ON b.id = t.batch_id \
                 WHERE t.owner_kind = m.owner_kind AND t.owner_public_id = m.owner_public_id \
                   AND t.purpose = m.purpose \
                   AND t.state IN ('pending', 'running') AND b.cancelled_at IS NULL) AS already_pending, \
               EXISTS (SELECT 1 FROM artwork_lookup_cache c WHERE c.owner_kind = m.owner_kind \
                 AND c.owner_public_id = m.owner_public_id AND c.purpose = m.purpose \
                 AND c.outcome IN ('deferred', 'needs_review') AND c.expires_at > now()) AS deferred, \
               EXISTS (SELECT 1 FROM artwork_lookup_cache c \
                 LEFT JOIN artwork_identity_resolution ir \
                   ON ir.owner_kind = c.owner_kind AND ir.owner_public_id = c.owner_public_id \
                 WHERE c.owner_kind = m.owner_kind AND c.owner_public_id = m.owner_public_id \
                   AND c.purpose = m.purpose AND c.outcome = 'no_match' \
                   AND c.expires_at > now() \
                   AND ((m.owner_kind = 'artist' AND $1::text IS NOT NULL AND c.evidence_key = $1) \
                     OR (m.owner_kind = 'release' AND $2::text IS NOT NULL AND c.evidence_key = $2) \
                     OR (m.owner_kind = 'artist' AND $3::text IS NOT NULL \
                       AND left(c.evidence_key, char_length($3)) = $3 \
                       AND c.updated_at >= COALESCE(ir.updated_at, '-infinity'::timestamptz)) \
                     OR (m.owner_kind = 'release' AND $4::text IS NOT NULL \
                       AND left(c.evidence_key, char_length($4)) = $4 \
                       AND c.updated_at >= COALESCE(ir.updated_at, '-infinity'::timestamptz)))) AS cached \
             FROM missing m \
         ) \
         SELECT owner_kind, count(*)::bigint, \
                count(*) FILTER (WHERE NOT locked AND NOT already_pending AND NOT cached)::bigint, \
                count(*) FILTER (WHERE locked)::bigint, \
                count(*) FILTER (WHERE already_pending)::bigint, \
                count(*) FILTER (WHERE deferred)::bigint, \
                count(*) FILTER (WHERE cached)::bigint \
         FROM classified GROUP BY owner_kind ORDER BY owner_kind",
    )
    .bind(artist_evidence_key)
    .bind(release_evidence_key)
    .bind(artist_cache_prefix)
    .bind(release_cache_prefix)
    .fetch_all(pool)
    .await?;
    let mut preview = NightlyPreview::default();
    for (owner_kind, missing, eligible, locked, already_pending, deferred, cached) in rows {
        match owner_kind.as_str() {
            "artist" => preview.artists = missing,
            "release" => preview.releases = missing,
            _ => {}
        }
        preview.eligible += eligible;
        preview.locked += locked;
        preview.already_pending += already_pending;
        preview.deferred += deferred;
        preview.cached += cached;
        preview.owners.push(NightlyOwnerPreview {
            owner_kind,
            missing,
            eligible,
            locked,
            already_pending,
            deferred,
            cached,
        });
    }
    Ok(preview)
}

type BatchOwnerCountRow = (String, i64, i64, i64, i64, i64, i64, i64, i64, i64);
type BatchProviderCountRow = (String, i64, i64, i64, i64, i64, i64, i64, i64);

/// Per-owner-type outcome totals for one batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchOwnerCount {
    /// Owner kind.
    pub owner_kind: String,
    /// Owners enumerated/admitted for this batch.
    pub scanned: i64,
    /// Targets admitted.
    pub admitted: i64,
    /// Filled.
    pub filled: i64,
    /// Replaced.
    pub replaced: i64,
    /// Unchanged.
    pub unchanged: i64,
    /// Skipped.
    pub skipped: i64,
    /// Failed.
    pub failed: i64,
    /// Needs review.
    pub needs_review: i64,
    /// Pending or running.
    pub remaining: i64,
}

/// Per-provider outcome totals for one batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchProviderCount {
    /// Provider id, or `local`.
    pub provider: String,
    /// Filled.
    pub filled: i64,
    /// Replaced.
    pub replaced: i64,
    /// Unchanged.
    pub unchanged: i64,
    /// Skipped.
    pub skipped: i64,
    /// Failed.
    pub failed: i64,
    /// Needs review.
    pub needs_review: i64,
    /// Pending or running.
    pub remaining: i64,
    /// Total targets attributed.
    pub total: i64,
}

/// Outcomes grouped by owner type for a batch.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn batch_owner_counts(
    pool: &PgPool,
    batch_public: Uuid,
) -> Result<Vec<BatchOwnerCount>, StoreError> {
    let rows: Vec<BatchOwnerCountRow> = sqlx::query_as(
        "SELECT t.owner_kind, count(DISTINCT t.owner_public_id), count(*), \
                count(*) FILTER (WHERE t.outcome_code = 'artwork.filled'), \
                count(*) FILTER (WHERE t.outcome_code = 'artwork.replaced'), \
                count(*) FILTER (WHERE t.outcome_code IN ('artwork.current.present', 'artwork.no_suitable_image')), \
                count(*) FILTER (WHERE t.state = 'skipped' \
                  AND t.outcome_code NOT IN ('artwork.current.present', 'artwork.no_suitable_image')), \
                count(*) FILTER (WHERE t.state = 'failed'), \
                count(*) FILTER (WHERE t.state = 'needs_review'), \
                count(*) FILTER (WHERE t.state IN ('pending', 'running')) \
         FROM artwork_search_target t JOIN artwork_search_batch b ON b.id = t.batch_id \
         WHERE b.public_id = $1 GROUP BY t.owner_kind ORDER BY t.owner_kind",
    )
    .bind(batch_public)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| BatchOwnerCount {
            owner_kind: row.0,
            scanned: row.1,
            admitted: row.2,
            filled: row.3,
            replaced: row.4,
            unchanged: row.5,
            skipped: row.6,
            failed: row.7,
            needs_review: row.8,
            remaining: row.9,
        })
        .collect())
}

/// Outcomes grouped by provider for a batch.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn batch_provider_counts(
    pool: &PgPool,
    batch_public: Uuid,
) -> Result<Vec<BatchProviderCount>, StoreError> {
    let rows: Vec<BatchProviderCountRow> = sqlx::query_as(
        "SELECT COALESCE(t.provider, (SELECT a.provider FROM artwork_provider_attempt a \
             WHERE a.target_id = t.id ORDER BY a.id DESC LIMIT 1), 'local'), count(*), \
                count(*) FILTER (WHERE t.outcome_code = 'artwork.filled'), \
                count(*) FILTER (WHERE t.outcome_code = 'artwork.replaced'), \
                count(*) FILTER (WHERE t.outcome_code IN ('artwork.current.present', 'artwork.no_suitable_image')), \
                count(*) FILTER (WHERE t.state = 'skipped' \
                  AND t.outcome_code NOT IN ('artwork.current.present', 'artwork.no_suitable_image')), \
                count(*) FILTER (WHERE t.state = 'failed'), \
                count(*) FILTER (WHERE t.state = 'needs_review'), \
                count(*) FILTER (WHERE t.state IN ('pending', 'running')) \
         FROM artwork_search_target t JOIN artwork_search_batch b ON b.id = t.batch_id \
         WHERE b.public_id = $1 GROUP BY 1 ORDER BY 1",
    )
    .bind(batch_public)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| BatchProviderCount {
            provider: row.0,
            total: row.1,
            filled: row.2,
            replaced: row.3,
            unchanged: row.4,
            skipped: row.5,
            failed: row.6,
            needs_review: row.7,
            remaining: row.8,
        })
        .collect())
}

/// Session advisory lock owned by one worker for a batch sweep.
///
/// The lock is released asynchronously when the guard drops; no database
/// transaction is held across provider network work.
pub struct BatchLock {
    connection: Option<sqlx::pool::PoolConnection<sqlx::Postgres>>,
    key: String,
}

impl Drop for BatchLock {
    fn drop(&mut self) {
        let Some(mut connection) = self.connection.take() else {
            return;
        };
        let key = self.key.clone();
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let _ = sqlx::query_scalar::<_, bool>(
                    "SELECT pg_advisory_unlock(hashtextextended($1, 0))",
                )
                .bind(&key)
                .fetch_one(&mut *connection)
                .await;
            });
        }
    }
}

/// Try to own the batch execution lock for one worker.
///
/// A session advisory lock serializes batch sweeps across worker processes on a
/// dedicated connection; a worker that cannot acquire it yields to the owner.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn try_lock_batch(
    pool: &PgPool,
    batch_public: Uuid,
) -> Result<Option<BatchLock>, StoreError> {
    let mut connection = pool.acquire().await?;
    let key = format!("artwork_batch:{batch_public}");
    let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock(hashtextextended($1, 0))")
        .bind(&key)
        .fetch_one(&mut *connection)
        .await?;
    if locked {
        Ok(Some(BatchLock {
            connection: Some(connection),
            key,
        }))
    } else {
        Ok(None)
    }
}

/// Return any still-active nightly batch so a new sweep cannot overlap it.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn active_nightly_batch(pool: &PgPool) -> Result<Option<Uuid>, StoreError> {
    let row: Option<(Uuid,)> = sqlx::query_as(
        "SELECT public_id FROM artwork_search_batch \
         WHERE trigger = 'nightly' AND status IN ('pending', 'running') \
           AND cancelled_at IS NULL \
         ORDER BY night_date NULLS LAST, id LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(public_id,)| public_id))
}

/// Persist resumable nightly cursors.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn save_nightly_cursors(
    pool: &PgPool,
    artist_after: Option<Uuid>,
    release_after: Option<Uuid>,
) -> Result<(), StoreError> {
    for (kind, after) in [("artist", artist_after), ("release", release_after)] {
        sqlx::query(
            "INSERT INTO artwork_nightly_cursor (owner_kind, after_public_id) VALUES ($1, $2) \
             ON CONFLICT (owner_kind) DO UPDATE SET after_public_id = EXCLUDED.after_public_id, \
               updated_at = now()",
        )
        .bind(kind)
        .bind(after)
        .execute(pool)
        .await?;
    }
    Ok(())
}

fn lookup_lock_key(owner_kind: &str, owner_public_id: Uuid, purpose: &str) -> String {
    format!(
        "artwork-lookup:{owner_kind}:{}:{purpose}",
        owner_public_id.hyphenated()
    )
}

/// Whether another live batch has higher-priority explicit refresh work for
/// the same owner and purpose.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn explicit_refresh_waiting(
    pool: &PgPool,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    purpose: ArtworkPurpose,
    exclude_batch_public: Uuid,
) -> Result<bool, StoreError> {
    let waiting: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM artwork_search_target r \
         JOIN artwork_search_batch rb ON rb.id = r.batch_id \
         JOIN artwork_search_batch b ON b.public_id = $4 \
         WHERE rb.id <> b.id AND rb.cancelled_at IS NULL \
           AND r.owner_kind = $1 AND r.owner_public_id = $2 AND r.purpose = $3 \
           AND r.state IN ('pending', 'running') \
           AND r.intent = 'replace')",
    )
    .bind(owner_kind.as_str())
    .bind(owner_public)
    .bind(purpose.as_str())
    .bind(exclude_batch_public)
    .fetch_one(pool)
    .await?;
    Ok(waiting)
}

/// Claim the next pending target for a batch.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn claim_next_target(
    pool: &PgPool,
    batch_public: Uuid,
) -> Result<Option<SearchTarget>, StoreError> {
    let mut tx = pool.begin().await?;
    let candidates: Vec<(i64, String, Uuid, String)> = sqlx::query_as(
        "SELECT t.id, t.owner_kind, t.owner_public_id, t.purpose \
         FROM artwork_search_target t JOIN artwork_search_batch b ON b.id = t.batch_id \
         WHERE b.public_id = $1 AND t.state = 'pending' AND b.cancelled_at IS NULL \
           AND (t.next_attempt_at IS NULL OR t.next_attempt_at <= now()) \
           AND (t.intent = 'replace' OR b.trigger IN ('manual', 'replacement') \
             OR NOT EXISTS (SELECT 1 FROM artwork_search_target r \
                  JOIN artwork_search_batch rb ON rb.id = r.batch_id \
                  WHERE rb.id <> b.id AND rb.cancelled_at IS NULL \
                    AND r.owner_kind = t.owner_kind \
                    AND r.owner_public_id = t.owner_public_id \
                    AND r.purpose = t.purpose \
                    AND r.state IN ('pending', 'running') \
                    AND r.intent = 'replace')) \
         ORDER BY CASE WHEN t.intent = 'replace' OR b.trigger IN ('manual', 'replacement') \
             THEN 0 ELSE 1 END, t.id \
         FOR UPDATE OF t SKIP LOCKED LIMIT 20",
    )
    .bind(batch_public)
    .fetch_all(&mut *tx)
    .await?;
    let sql = "UPDATE artwork_search_target SET state = 'running', attempts = attempts + 1, \
                updated_at = now() \
         WHERE id = $1 AND state = 'pending' \
         RETURNING public_id, (SELECT public_id FROM artwork_search_batch WHERE id = batch_id) AS batch_public_id, \
           (SELECT trigger FROM artwork_search_batch WHERE id = batch_id) AS trigger, \
           owner_kind, owner_public_id, purpose, intent, expected_artwork_public_id, \
           expected_revision, expected_additional_public_id, expected_additional_revision, \
           reason, state, attempts, outcome_code, outcome_detail, provider, result_artwork_public_id, \
           result_revision, (EXTRACT(EPOCH FROM next_attempt_at) * 1000)::bigint AS next_attempt_at_ms";
    for (id, owner_kind, owner_public_id, purpose) in candidates {
        let key = lookup_lock_key(&owner_kind, owner_public_id, &purpose);
        let locked: bool =
            sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(hashtextextended($1, 0))")
                .bind(&key)
                .fetch_one(&mut *tx)
                .await?;
        if !locked {
            continue;
        }
        let busy: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM artwork_search_target \
             WHERE owner_kind = $1 AND owner_public_id = $2 AND purpose = $3 \
               AND state = 'running')",
        )
        .bind(&owner_kind)
        .bind(owner_public_id)
        .bind(&purpose)
        .fetch_one(&mut *tx)
        .await?;
        if busy {
            continue;
        }
        let rows: Vec<RawTarget> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
        if let Some(row) = rows.into_iter().next() {
            tx.commit().await?;
            return Ok(Some(SearchTarget::from(row)));
        }
    }
    tx.rollback().await?;
    Ok(None)
}

/// Reset stale running targets after a worker crash so another attempt can
/// resume them. Attempt-bound targets are marked failed.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn recover_stale_targets(
    pool: &PgPool,
    batch_public: Uuid,
    older_than_ms: i64,
) -> Result<u64, StoreError> {
    let now_ms = clock::now_millis();
    let cutoff = now_ms.saturating_sub(older_than_ms);
    let failed: Vec<(i64,)> = sqlx::query_as(
        "UPDATE artwork_search_target t SET state = 'failed', outcome_code = 'artwork.worker.lost', \
                updated_at = now() \
         WHERE t.state = 'running' AND t.attempts >= 3 \
           AND t.batch_id = (SELECT id FROM artwork_search_batch WHERE public_id = $1) \
         RETURNING t.id",
    )
    .bind(batch_public)
    .fetch_all(pool)
    .await?;
    let reset = sqlx::query(
        "UPDATE artwork_search_target SET state = 'pending', updated_at = now() \
         WHERE state = 'running' AND attempts < 3 \
           AND (EXTRACT(EPOCH FROM updated_at) * 1000)::bigint < $2 \
           AND batch_id = (SELECT id FROM artwork_search_batch WHERE public_id = $1)",
    )
    .bind(batch_public)
    .bind(cutoff)
    .execute(pool)
    .await?
    .rows_affected();
    if !failed.is_empty() {
        let count = i64::try_from(failed.len()).unwrap_or(i64::MAX);
        sqlx::query(
            "UPDATE artwork_search_batch SET processed = processed + $2, failed = failed + $2 \
             WHERE public_id = $1",
        )
        .bind(batch_public)
        .bind(count)
        .execute(pool)
        .await?;
    }
    Ok(reset)
}

/// Mark a batch running and clear terminal timestamps.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn mark_batch_running(pool: &PgPool, batch_public: Uuid) -> Result<(), StoreError> {
    sqlx::query(
        "UPDATE artwork_search_batch SET status = 'running', \
                started_at = COALESCE(started_at, now()), finished_at = NULL, error_code = NULL \
         WHERE public_id = $1 AND status <> 'cancelled' AND status <> 'completed'",
    )
    .bind(batch_public)
    .execute(pool)
    .await?;
    Ok(())
}

/// Result of processing one target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetResult {
    /// A new primary was published by a fill.
    Filled,
    /// A current primary/additional was replaced.
    Replaced,
    /// The target was already satisfied or no change was warranted.
    Unchanged,
    /// The target was skipped for a specific reason.
    Skipped,
    /// The source could not be used; it may be retried.
    Failed,
    /// The target needs operator review.
    NeedsReview,
    /// Cancellation or an invalidated batch stopped the target.
    Cancelled,
}

/// Complete one target and update committed batch counts atomically.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::too_many_arguments)]
pub async fn complete_target(
    pool: &PgPool,
    target_public: Uuid,
    result: TargetResult,
    outcome_code: &str,
    outcome_detail: Option<&str>,
    provider: Option<&str>,
    result_artwork: Option<(Uuid, i32)>,
    next_attempt_at_ms: Option<i64>,
) -> Result<(), StoreError> {
    let (state, count_column) = match result {
        TargetResult::Filled => ("succeeded", Some("filled")),
        TargetResult::Replaced => ("succeeded", Some("replaced")),
        TargetResult::Unchanged => ("skipped", Some("unchanged")),
        TargetResult::Skipped => ("skipped", Some("skipped")),
        TargetResult::Failed => ("failed", Some("failed")),
        TargetResult::NeedsReview => ("needs_review", Some("needs_review")),
        TargetResult::Cancelled => ("cancelled", None),
    };
    let mut tx = pool.begin().await?;
    let row: Option<(i64, i64, String)> = sqlx::query_as(
        "UPDATE artwork_search_target SET \
                state = CASE WHEN $2 = 'failed' AND $7::bigint IS NOT NULL AND attempts < 3 \
                    THEN 'pending' ELSE $2 END, \
                outcome_code = $3, outcome_detail = $8, provider = $4, result_artwork_public_id = $5, \
                result_revision = $6, \
                next_attempt_at = CASE WHEN $2 = 'failed' AND $7::bigint IS NOT NULL \
                    AND attempts < 3 THEN to_timestamp($7::bigint / 1000.0) ELSE NULL END, \
                updated_at = now() \
         WHERE public_id = $1 AND state = 'running' \
         RETURNING batch_id, id, state",
    )
    .bind(target_public)
    .bind(state)
    .bind(outcome_code)
    .bind(provider)
    .bind(result_artwork.map(|(id, _)| id))
    .bind(result_artwork.map(|(_, revision)| revision))
    .bind(next_attempt_at_ms)
    .bind(outcome_detail)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((batch_id, _, new_state)) = row
        && new_state != "pending"
    {
        let update = match count_column {
            Some(column) => format!(
                "UPDATE artwork_search_batch SET processed = processed + 1, {column} = {column} + 1 \
                 WHERE id = $1"
            ),
            None => {
                "UPDATE artwork_search_batch SET processed = processed + 1 WHERE id = $1".to_owned()
            }
        };
        sqlx::query(sqlx::AssertSqlSafe(update))
            .bind(batch_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Earliest future retry time among pending targets in one batch.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn next_pending_attempt_ms(
    pool: &PgPool,
    batch_public: Uuid,
) -> Result<Option<i64>, StoreError> {
    let row: Option<(i64,)> = sqlx::query_as(
        "SELECT (EXTRACT(EPOCH FROM min(COALESCE(t.next_attempt_at, now() + interval '30 seconds'))) * 1000)::bigint \
         FROM artwork_search_target t JOIN artwork_search_batch b ON b.id = t.batch_id \
         WHERE b.public_id = $1 AND b.cancelled_at IS NULL AND t.state = 'pending' \
         HAVING count(*) > 0",
    )
    .bind(batch_public)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(value,)| value))
}

/// Defer all pending targets in a batch until the supplied epoch time.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn defer_pending_targets(
    pool: &PgPool,
    batch_public: Uuid,
    next_attempt_ms: i64,
) -> Result<u64, StoreError> {
    let result = sqlx::query(
        "UPDATE artwork_search_target t \
         SET next_attempt_at = to_timestamp($2::bigint / 1000.0), updated_at = now() \
         FROM artwork_search_batch b \
         WHERE b.id = t.batch_id AND b.public_id = $1 AND b.cancelled_at IS NULL \
           AND t.state = 'pending'",
    )
    .bind(batch_public)
    .bind(next_attempt_ms)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// Whether another live job is already queued/running for this batch.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn other_active_batch_job(
    pool: &PgPool,
    batch_public: Uuid,
    current_job_internal_id: i64,
) -> Result<bool, StoreError> {
    let row: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM job j JOIN job_argument a ON a.job_id = j.id \
         WHERE j.kind = 'artwork_search' AND j.state IN ('queued', 'running') \
           AND j.id <> $2 AND a.payload_json LIKE $1 LIMIT 1",
    )
    .bind(format!("%\"batchId\":\"{}\"%", batch_public.hyphenated()))
    .bind(current_job_internal_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

/// Finish a batch when no pending or running targets remain.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn finish_batch_if_done(pool: &PgPool, batch_public: Uuid) -> Result<bool, StoreError> {
    let row: Option<(i64,)> = sqlx::query_as(
        "UPDATE artwork_search_batch SET status = 'completed', finished_at = now() \
         WHERE public_id = $1 AND status = 'running' AND cancelled_at IS NULL \
           AND NOT EXISTS (SELECT 1 FROM artwork_search_target t \
                WHERE t.batch_id = artwork_search_batch.id \
                  AND t.state IN ('pending', 'running')) \
         RETURNING id",
    )
    .bind(batch_public)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

/// Cancel a batch: pending and running targets stop, completed work is kept.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn cancel_batch(
    pool: &PgPool,
    batch_public: Uuid,
    actor: &str,
) -> Result<Option<SearchBatch>, StoreError> {
    let mut tx = pool.begin().await?;
    let row: Option<(i64, String)> = sqlx::query_as(
        "SELECT id, status FROM artwork_search_batch WHERE public_id = $1 FOR UPDATE",
    )
    .bind(batch_public)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((batch_id, status)) = row else {
        return Ok(None);
    };
    if !matches!(status.as_str(), "completed" | "cancelled") {
        sqlx::query(
            "UPDATE artwork_search_target SET state = 'cancelled', outcome_code = 'artwork.cancelled', \
                    updated_at = now() \
             WHERE batch_id = $1 AND state IN ('pending', 'running')",
        )
        .bind(batch_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE artwork_search_batch SET status = 'cancelled', cancelled_at = now(), \
                    finished_at = now() WHERE id = $1",
        )
        .bind(batch_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    let _ = audit(
        pool,
        actor,
        "artwork.search.cancel",
        &batch_public.hyphenated().to_string(),
        "batch cancelled",
    )
    .await;
    get_batch(pool, batch_public).await
}

/// Whether a batch requested cancellation.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn batch_cancelled(pool: &PgPool, batch_public: Uuid) -> Result<bool, StoreError> {
    let row: Option<(bool,)> = sqlx::query_as(
        "SELECT cancelled_at IS NOT NULL FROM artwork_search_batch WHERE public_id = $1",
    )
    .bind(batch_public)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some_and(|(cancelled,)| cancelled))
}

/// Current primary identity for an owner and purpose.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn current_primary(
    pool: &PgPool,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    purpose: ArtworkPurpose,
) -> Result<Option<(Uuid, i32, String, String)>, StoreError> {
    let row: Option<(Uuid, i32, String, String)> = sqlx::query_as(
        "SELECT public_id, revision, content_digest, source_kind FROM artwork \
         WHERE owner_kind = $1 AND owner_public_id = $2 AND role = 'primary' \
           AND purpose = $3 AND retired_at IS NULL",
    )
    .bind(owner_kind.as_str())
    .bind(owner_public)
    .bind(purpose.as_str())
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

/// Find an active missing-fill target for coalescing an ingest trigger.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn active_fill_target(
    pool: &PgPool,
    owner_kind: OwnerKind,
    owner_public_id: Uuid,
    purpose: ArtworkPurpose,
) -> Result<Option<Uuid>, StoreError> {
    let row: Option<(Uuid,)> = sqlx::query_as(
        "SELECT b.public_id FROM artwork_search_target t          JOIN artwork_search_batch b ON b.id = t.batch_id          WHERE t.owner_kind = $1 AND t.owner_public_id = $2 AND t.purpose = $3            AND t.intent = 'fill' AND t.state IN ('pending', 'running')            AND b.cancelled_at IS NULL LIMIT 1",
    )
    .bind(owner_kind.as_str())
    .bind(owner_public_id)
    .bind(purpose.as_str())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(batch,)| batch))
}

/// Whether an active lock exists for an owner and purpose.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn is_locked(
    pool: &PgPool,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    purpose: ArtworkPurpose,
) -> Result<bool, StoreError> {
    let row: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM artwork_lock WHERE owner_kind = $1 AND owner_public_id = $2 \
           AND purpose = $3 AND released_at IS NULL",
    )
    .bind(owner_kind.as_str())
    .bind(owner_public)
    .bind(purpose.as_str())
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

/// Set an owner/purpose operator lock.
///
/// # Errors
/// Returns [`StoreError`] for database failure or invalid input.
pub async fn lock_artwork(
    pool: &PgPool,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    purpose: ArtworkPurpose,
    actor: &str,
    reason: &str,
) -> Result<(), StoreError> {
    if reason.trim().is_empty() || reason.len() > 500 {
        return Err(StoreError::InvalidInput(
            "lock reason must be 1..500 bytes".to_owned(),
        ));
    }
    let mut tx = pool.begin().await?;
    let key = format!("artwork:{}:{}", owner_kind.as_str(), owner_public);
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(&key)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO artwork_lock (owner_kind, owner_public_id, purpose, locked_by, reason) \
         VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (owner_kind, owner_public_id, purpose) WHERE released_at IS NULL \
         DO NOTHING",
    )
    .bind(owner_kind.as_str())
    .bind(owner_public)
    .bind(purpose.as_str())
    .bind(actor)
    .bind(reason.trim())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Release an owner/purpose operator lock.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn unlock_artwork(
    pool: &PgPool,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    purpose: ArtworkPurpose,
    actor: &str,
) -> Result<(), StoreError> {
    sqlx::query(
        "UPDATE artwork_lock SET released_at = now(), released_by = $4 \
         WHERE owner_kind = $1 AND owner_public_id = $2 AND purpose = $3 \
           AND released_at IS NULL",
    )
    .bind(owner_kind.as_str())
    .bind(owner_public)
    .bind(purpose.as_str())
    .bind(actor)
    .execute(pool)
    .await?;
    Ok(())
}

/// Record a reversible, owner/purpose-scoped exclusion.
///
/// # Errors
/// Returns [`StoreError`] for database failure or invalid input.
#[allow(clippy::too_many_arguments)] // explicit branch order and input breadth
pub async fn add_exclusion(
    pool: &PgPool,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    purpose: ArtworkPurpose,
    content_digest: Option<&str>,
    visual_fingerprint: Option<&str>,
    reason: &str,
    request_public: Option<Uuid>,
    actor: &str,
) -> Result<(), StoreError> {
    if !matches!(reason, "incorrect" | "poor_quality" | "different_image") {
        return Err(StoreError::InvalidInput(
            "exclusion reason must be incorrect, poor_quality or different_image".to_owned(),
        ));
    }
    if content_digest.is_none() && visual_fingerprint.is_none() {
        return Err(StoreError::InvalidInput(
            "an exclusion needs a digest or visual fingerprint".to_owned(),
        ));
    }
    let public_id = PublicId::<kind::ArtworkSearch>::generate();
    sqlx::query(
        "INSERT INTO artwork_exclusion \
         (public_id, owner_kind, owner_public_id, purpose, content_digest, \
          visual_fingerprint, reason, request_public_id, created_by) \
         SELECT $1, $2, $3, $4, $5, $6, $7, $8, $9 \
         WHERE NOT EXISTS (SELECT 1 FROM artwork_exclusion WHERE owner_kind = $2 \
             AND owner_public_id = $3 AND purpose = $4 \
             AND content_digest IS NOT DISTINCT FROM $5 \
             AND visual_fingerprint IS NOT DISTINCT FROM $6 \
             AND reason = $7 AND revoked_at IS NULL)",
    )
    .bind(public_id.as_uuid())
    .bind(owner_kind.as_str())
    .bind(owner_public)
    .bind(purpose.as_str())
    .bind(content_digest)
    .bind(visual_fingerprint)
    .bind(reason)
    .bind(request_public)
    .bind(actor)
    .execute(pool)
    .await?;
    Ok(())
}

/// Owner-scoped active and revoked artwork exclusions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtworkExclusion {
    /// Public exclusion id.
    pub public_id: Uuid,
    /// Purpose.
    pub purpose: String,
    /// Original digest, when available.
    pub content_digest: Option<String>,
    /// Visual fingerprint, when available.
    pub visual_fingerprint: Option<String>,
    /// Reason.
    pub reason: String,
    /// Created epoch ms.
    pub created_at_ms: i64,
    /// Revoked epoch ms.
    pub revoked_at_ms: Option<i64>,
}

/// List exclusions for one owner.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list_exclusions(
    pool: &PgPool,
    owner_kind: OwnerKind,
    owner_public: Uuid,
) -> Result<Vec<ArtworkExclusion>, StoreError> {
    type Raw = (
        Uuid,
        String,
        Option<String>,
        Option<String>,
        String,
        i64,
        Option<i64>,
    );
    let rows: Vec<Raw> = sqlx::query_as(
        "SELECT public_id, purpose, content_digest, visual_fingerprint, reason, \
                (EXTRACT(EPOCH FROM created_at) * 1000)::bigint, \
                (EXTRACT(EPOCH FROM revoked_at) * 1000)::bigint \
         FROM artwork_exclusion WHERE owner_kind = $1 AND owner_public_id = $2 \
         ORDER BY id DESC",
    )
    .bind(owner_kind.as_str())
    .bind(owner_public)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                public_id,
                purpose,
                content_digest,
                visual_fingerprint,
                reason,
                created_at_ms,
                revoked_at_ms,
            )| ArtworkExclusion {
                public_id,
                purpose,
                content_digest,
                visual_fingerprint,
                reason,
                created_at_ms,
                revoked_at_ms,
            },
        )
        .collect())
}

/// Revoke one active exclusion.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn revoke_exclusion(
    pool: &PgPool,
    exclusion_public: Uuid,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    actor: &str,
) -> Result<bool, StoreError> {
    let mut tx = pool.begin().await?;
    let rows = sqlx::query(
        "UPDATE artwork_exclusion SET revoked_at = now(), revoked_by = $4 \
         WHERE public_id = $1 AND owner_kind = $2 AND owner_public_id = $3 \
           AND revoked_at IS NULL",
    )
    .bind(exclusion_public)
    .bind(owner_kind.as_str())
    .bind(owner_public)
    .bind(actor)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if rows > 0 {
        sqlx::query(
            "DELETE FROM artwork_lookup_cache c USING artwork_exclusion e \
             WHERE e.public_id = $1 AND e.owner_kind = $2 AND e.owner_public_id = $3 \
               AND c.owner_kind = e.owner_kind AND c.owner_public_id = e.owner_public_id \
               AND c.purpose = e.purpose",
        )
        .bind(exclusion_public)
        .bind(owner_kind.as_str())
        .bind(owner_public)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(rows > 0)
}

/// Active exclusions relevant to one candidate.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn active_exclusions(
    pool: &PgPool,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    purpose: ArtworkPurpose,
) -> Result<Vec<(i64, Option<String>, Option<String>, String)>, StoreError> {
    let rows: Vec<(i64, Option<String>, Option<String>, String)> = sqlx::query_as(
        "SELECT id, content_digest, visual_fingerprint, reason FROM artwork_exclusion \
         WHERE owner_kind = $1 AND owner_public_id = $2 AND purpose = $3 \
           AND revoked_at IS NULL",
    )
    .bind(owner_kind.as_str())
    .bind(owner_public)
    .bind(purpose.as_str())
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// Whether a provider's credentials are blocked for all owners.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn provider_credentials_blocked(
    pool: &PgPool,
    provider: &str,
    now_ms: i64,
) -> Result<bool, StoreError> {
    let row: Option<(bool,)> = sqlx::query_as(
        "SELECT credential_failed_until IS NOT NULL \
                AND credential_failed_until > to_timestamp($2::bigint / 1000.0) \
         FROM artwork_provider_throttle WHERE provider = $1",
    )
    .bind(provider)
    .bind(now_ms)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some_and(|(blocked,)| blocked))
}

/// Record a provider credential failure shared across owners and workers.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn record_provider_credential_failure(
    pool: &PgPool,
    provider: &str,
    until_ms: i64,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO artwork_provider_throttle \
             (provider, next_request_at, credential_failed_until) \
         VALUES ($1, now(), to_timestamp($2::bigint / 1000.0)) \
         ON CONFLICT (provider) DO UPDATE SET \
             credential_failed_until = EXCLUDED.credential_failed_until",
    )
    .bind(provider)
    .bind(until_ms)
    .execute(pool)
    .await?;
    Ok(())
}

/// Reserve the next provider request slot and return its epoch milliseconds.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn reserve_provider_slot(pool: &PgPool, provider: &str) -> Result<i64, StoreError> {
    let scheduled: (i64,) = sqlx::query_as(
        "INSERT INTO artwork_provider_throttle (provider, next_request_at) \
         VALUES ($1, now()) \
         ON CONFLICT (provider) DO UPDATE SET next_request_at = \
           GREATEST(artwork_provider_throttle.next_request_at, now()) + interval '1 second' \
         RETURNING (EXTRACT(EPOCH FROM next_request_at) * 1000)::bigint",
    )
    .bind(provider)
    .fetch_one(pool)
    .await?;
    Ok(scheduled.0)
}

/// Read a provider budget row for the local day and enforce a limit.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn consume_provider_budget(
    pool: &PgPool,
    provider: &str,
    daily_limit: i64,
    cost_micros: i64,
    max_spend_micros: i64,
) -> Result<bool, StoreError> {
    if daily_limit < 0 || (provider == "brave" && daily_limit == 0) {
        return Ok(false);
    }
    let mut tx = pool.begin().await?;
    let (requests, spend): (i32, i64) = sqlx::query_as(
        "SELECT requests, spend_micros FROM artwork_provider_budget \
         WHERE provider = $1 AND budget_day = CURRENT_DATE FOR UPDATE",
    )
    .bind(provider)
    .fetch_optional(&mut *tx)
    .await?
    .unwrap_or((0, 0));
    if (daily_limit > 0 && i64::from(requests) >= daily_limit)
        || (max_spend_micros > 0 && spend.saturating_add(cost_micros.max(0)) > max_spend_micros)
    {
        tx.rollback().await?;
        return Ok(false);
    }
    sqlx::query(
        "INSERT INTO artwork_provider_budget (provider, budget_day, requests, spend_micros) \
         VALUES ($1, CURRENT_DATE, 1, $2) \
         ON CONFLICT (provider, budget_day) DO UPDATE SET requests = artwork_provider_budget.requests + 1, \
           spend_micros = artwork_provider_budget.spend_micros + EXCLUDED.spend_micros, updated_at = now()",
    )
    .bind(provider)
    .bind(cost_micros.max(0))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

/// Read a negative-cache decision.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn cached_lookup(
    pool: &PgPool,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    purpose: ArtworkPurpose,
    provider: &str,
    evidence_key: &str,
) -> Result<Option<String>, StoreError> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT outcome FROM artwork_lookup_cache \
         WHERE owner_kind = $1 AND owner_public_id = $2 AND purpose = $3 \
           AND provider = $4 AND evidence_key = $5 AND expires_at > now()",
    )
    .bind(owner_kind.as_str())
    .bind(owner_public)
    .bind(purpose.as_str())
    .bind(provider)
    .bind(evidence_key)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(outcome,)| outcome))
}

/// Persist a bounded negative/decision cache entry.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::too_many_arguments)] // explicit branch order and input breadth
pub async fn cache_lookup(
    pool: &PgPool,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    purpose: ArtworkPurpose,
    provider: &str,
    evidence_key: &str,
    outcome: &str,
    reason: &str,
    expires_in_days: i64,
) -> Result<(), StoreError> {
    let previous: Option<(String,)> = sqlx::query_as(
        "SELECT outcome FROM artwork_lookup_cache \
         WHERE owner_kind = $1 AND owner_public_id = $2 AND purpose = $3 \
           AND provider = $4 AND evidence_key = $5",
    )
    .bind(owner_kind.as_str())
    .bind(owner_public)
    .bind(purpose.as_str())
    .bind(provider)
    .bind(evidence_key)
    .fetch_optional(pool)
    .await?;
    let expires_in_days = if outcome == "no_match"
        && previous.as_ref().map(|(value,)| value.as_str()) == Some("no_match")
    {
        30
    } else {
        expires_in_days
    };
    sqlx::query(
        "INSERT INTO artwork_lookup_cache \
         (owner_kind, owner_public_id, purpose, provider, evidence_key, outcome, reason_code, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, now() + ($8::bigint * interval '1 day')) \
         ON CONFLICT (owner_kind, owner_public_id, purpose, provider, evidence_key) DO UPDATE \
           SET outcome = EXCLUDED.outcome, reason_code = EXCLUDED.reason_code, \
               expires_at = EXCLUDED.expires_at, updated_at = now()",
    )
    .bind(owner_kind.as_str())
    .bind(owner_public)
    .bind(purpose.as_str())
    .bind(provider)
    .bind(evidence_key)
    .bind(outcome)
    .bind(reason)
    .bind(expires_in_days)
    .execute(pool)
    .await?;
    Ok(())
}

mod clock {
    pub fn now_millis() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| {
                i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
            })
    }
}

/// Record one per-provider reason for a durable target.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn record_provider_attempt(
    pool: &PgPool,
    target_public_id: Uuid,
    provider: &str,
    outcome: &str,
    code: Option<&str>,
    retry_after_ms: Option<i64>,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO artwork_provider_attempt \
             (target_id, provider, outcome, code, retry_after_ms) \
         SELECT id, $2, $3, $4, $5 FROM artwork_search_target WHERE public_id = $1",
    )
    .bind(target_public_id)
    .bind(provider)
    .bind(outcome)
    .bind(code)
    .bind(retry_after_ms)
    .execute(pool)
    .await?;
    Ok(())
}
