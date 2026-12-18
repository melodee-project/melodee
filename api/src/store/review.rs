//! Persistence for the bounded ingestion review queue (S1-04).
//!
//! A review case records *why* an input is outstanding and which required fields
//! are missing. It is not a second copy of the source and it never stores binary
//! evidence. Replaying the same operation generation and subject returns the
//! existing case instead of opening a duplicate.

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::{OperationId, SourceGeneration};
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;
use super::reporting::RecordOutcome;

/// Input for [`record_review`].
#[derive(Debug, Clone, Copy)]
pub struct NewReview<'a> {
    /// Operation that produced the failure.
    pub operation: OperationId,
    /// Source generation processed by the operation.
    pub generation: SourceGeneration,
    /// Review scope/subject, e.g. `track 3: Title`.
    pub subject: &'a str,
    /// Observed source path, when applicable.
    pub source_path: Option<&'a str>,
    /// Stable reason code.
    pub reason_code: &'a str,
    /// Missing required field names from [`melodee_domain::quality::FieldName`].
    pub missing_fields: &'a [&'a str],
}

/// A stored review case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewItem {
    /// Internal key.
    pub id: i64,
    /// Public identifier.
    pub public_id: PublicId<melodee_domain::kind::Review>,
    /// Subject string.
    pub subject: String,
    /// Stable reason.
    pub reason_code: String,
    /// Missing required fields, ordered.
    pub missing_fields: Vec<String>,
    /// Lifecycle state.
    pub state: String,
}

/// Open or replay a review case for one operation generation.
///
/// Missing-field rows are appended idempotently, so a retry cannot duplicate them.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for an unknown reason/field or a blank
/// subject and [`StoreError::NotFound`] when the operation row is absent.
#[allow(clippy::too_many_lines)] // idempotent open-case reuse + concurrent unique-index race handling
pub async fn record_review(
    pool: &PgPool,
    input: &NewReview<'_>,
) -> Result<RecordOutcome<i64>, StoreError> {
    if input.subject.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "review subject must not be blank".to_owned(),
        ));
    }
    if input.reason_code.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "review reason_code must not be blank".to_owned(),
        ));
    }
    for field in input.missing_fields {
        if !KNOWN_FIELDS.contains(field) {
            return Err(StoreError::InvalidInput(format!(
                "unknown review field {field:?}"
            )));
        }
    }
    let generation = i32::try_from(input.generation.0)
        .map_err(|_| StoreError::InvalidInput("generation out of range".to_owned()))?;
    let public_id = PublicId::<melodee_domain::kind::Review>::generate();

    let mut transaction = pool.begin().await?;
    // ADR-0094: one current open case per source path/subject/reason. A retry
    // or a newer operation reuses the existing open row (appending newly observed
    // missing fields) instead of opening a duplicate; the migration adds the
    // matching partial unique index as a backstop.
    let existing_open: Option<(i64,)> = if let Some(source_path) = input
        .source_path
        .map(str::trim)
        .filter(|path| !path.is_empty())
    {
        sqlx::query_as(
            "SELECT id FROM ingestion_review \
             WHERE state = 'open' AND source_path = $1 AND subject = $2 AND reason_code = $3 \
             ORDER BY created_at DESC, id DESC LIMIT 1",
        )
        .bind(source_path)
        .bind(input.subject)
        .bind(input.reason_code)
        .fetch_optional(&mut *transaction)
        .await?
    } else {
        None
    };
    let inserted: Option<(i64,)> = if existing_open.is_some() {
        None
    } else {
        let result = sqlx::query_as(
            "INSERT INTO ingestion_review \
             (public_id, operation_id, source_generation, subject, source_path, reason_code) \
             SELECT $1, id, $3, $4, $5, $6 FROM ingestion_operation WHERE public_id = $2 \
             ON CONFLICT (operation_id, source_generation, subject, reason_code) DO NOTHING \
             RETURNING id",
        )
        .bind(public_id.as_uuid())
        .bind(input.operation.public_id().as_uuid())
        .bind(generation)
        .bind(input.subject)
        .bind(input.source_path)
        .bind(input.reason_code)
        .fetch_optional(&mut *transaction)
        .await;
        match result {
            Ok(row) => row,
            // Concurrent race on the partial unique open-case index: reuse the
            // winner's row instead of surfacing a duplicate-key failure.
            Err(sqlx::Error::Database(error))
                if error.code().as_deref() == Some("23505")
                    && input
                        .source_path
                        .is_some_and(|path| !path.trim().is_empty()) =>
            {
                sqlx::query_as(
                    "SELECT id FROM ingestion_review \
                     WHERE state = 'open' AND source_path = $1 AND subject = $2 \
                       AND reason_code = $3 ORDER BY created_at DESC, id DESC LIMIT 1",
                )
                .bind(input.source_path)
                .bind(input.subject)
                .bind(input.reason_code)
                .fetch_optional(&mut *transaction)
                .await?
            }
            Err(error) => return Err(error.into()),
        }
    };

    let (id, created) = if let Some((id,)) = existing_open {
        (id, false)
    } else if let Some((id,)) = inserted {
        (id, true)
    } else {
        let existing: Option<(i64,)> = sqlx::query_as(
            "SELECT r.id FROM ingestion_review r \
             JOIN ingestion_operation o ON o.id = r.operation_id \
             WHERE o.public_id = $1 AND r.source_generation = $2 \
               AND r.subject = $3 AND r.reason_code = $4",
        )
        .bind(input.operation.public_id().as_uuid())
        .bind(generation)
        .bind(input.subject)
        .bind(input.reason_code)
        .fetch_optional(&mut *transaction)
        .await?;
        (existing.ok_or(StoreError::NotFound)?.0, false)
    };

    for field in input.missing_fields {
        sqlx::query(
            "INSERT INTO ingestion_review_field (review_id, field) VALUES ($1, $2) \
             ON CONFLICT (review_id, field) DO NOTHING",
        )
        .bind(id)
        .bind(*field)
        .execute(&mut *transaction)
        .await?;
    }
    transaction.commit().await?;
    if created {
        Ok(RecordOutcome::Recorded(id))
    } else {
        Ok(RecordOutcome::AlreadyRecorded(id))
    }
}

/// Open review cases for one operation, oldest first.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn open_reviews(
    pool: &PgPool,
    operation: OperationId,
) -> Result<Vec<ReviewItem>, StoreError> {
    let rows: Vec<(i64, Uuid, String, String, String)> = sqlx::query_as(
        "SELECT r.id, r.public_id, r.subject, r.reason_code, r.state \
         FROM ingestion_review r JOIN ingestion_operation o ON o.id = r.operation_id \
         WHERE o.public_id = $1 AND r.state = 'open' ORDER BY r.created_at, r.id",
    )
    .bind(operation.public_id().as_uuid())
    .fetch_all(pool)
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for (id, public_id, subject, reason_code, state) in rows {
        let fields: Vec<(String,)> = sqlx::query_as(
            "SELECT field FROM ingestion_review_field WHERE review_id = $1 ORDER BY field",
        )
        .bind(id)
        .fetch_all(pool)
        .await?;
        items.push(ReviewItem {
            id,
            public_id: PublicId::from_uuid(public_id),
            subject,
            reason_code,
            missing_fields: fields.into_iter().map(|(field,)| field).collect(),
            state,
        });
    }
    Ok(items)
}

/// Resolve or reject one open review case.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for an unknown state,
/// [`StoreError::NotFound`] when the case is not open, and [`StoreError`] for
/// database failure.
pub async fn resolve_review(
    pool: &PgPool,
    id: i64,
    state: &str,
    note: &str,
) -> Result<(), StoreError> {
    if !matches!(state, "resolved" | "rejected") {
        return Err(StoreError::InvalidInput(format!(
            "review state must be 'resolved' or 'rejected', got {state:?}"
        )));
    }
    let updated = sqlx::query(
        "UPDATE ingestion_review SET state = $2, resolved_at = now(), resolution_note = $3 \
         WHERE id = $1 AND state = 'open'",
    )
    .bind(id)
    .bind(state)
    .bind(note)
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(StoreError::NotFound);
    }
    Ok(())
}

const KNOWN_FIELDS: [&str; 9] = [
    "track_title",
    "track_number",
    "release_title",
    "release_year",
    "main_artist",
    "track_credits",
    "audio",
    "duration",
    "fingerprint",
];

/// One open review case for the administrative queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewPageItem {
    /// Internal key.
    pub id: i64,
    /// Review public id.
    pub public_id: PublicId<kind::Review>,
    /// Originating operation.
    pub operation: PublicId<kind::Operation>,
    /// Source generation.
    pub generation: i32,
    /// Subject.
    pub subject: String,
    /// Stable reason.
    pub reason_code: String,
    /// Missing fields.
    pub missing_fields: Vec<String>,
    /// State.
    pub state: String,
    /// Canonical Track linked to this case, when one was committed.
    pub track: Option<PublicId<kind::Track>>,
    /// Canonical Release the linked Track belongs to, when known.
    pub release: Option<PublicId<kind::Release>>,
}

/// One open review reason and its queue-wide count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewReasonCount {
    /// Stable reason code.
    pub reason_code: String,
    /// Number of open cases with this reason.
    pub count: i64,
}

/// Count open review cases grouped by reason, independent of any page/filter.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn open_review_reason_counts(
    pool: &PgPool,
) -> Result<Vec<ReviewReasonCount>, StoreError> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT reason_code, count(*)::bigint FROM ingestion_review \
         WHERE state = 'open' GROUP BY reason_code ORDER BY count(*) DESC, reason_code",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(reason_code, count)| ReviewReasonCount { reason_code, count })
        .collect())
}

/// Count every open review case in the queue.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn open_review_total(pool: &PgPool) -> Result<i64, StoreError> {
    let total: i64 =
        sqlx::query_scalar("SELECT count(*)::bigint FROM ingestion_review WHERE state = 'open'")
            .fetch_one(pool)
            .await?;
    Ok(total)
}

/// List open review cases across operations with a public-id cursor.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn open_reviews_page(
    pool: &PgPool,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<ReviewPageItem>, StoreError> {
    type ReviewPageRow = (
        i64,
        Uuid,
        Uuid,
        i32,
        String,
        String,
        String,
        Option<Uuid>,
        Option<Uuid>,
    );
    let rows: Vec<ReviewPageRow> =
        sqlx::query_as(
            "SELECT r.id, r.public_id, o.public_id, r.source_generation, r.subject, \
                    r.reason_code, r.state, t.public_id, rel.public_id \
             FROM ingestion_review r JOIN ingestion_operation o ON o.id = r.operation_id \
             LEFT JOIN track t ON t.id = r.track_id \
             LEFT JOIN release rel ON rel.id = r.release_id \
             WHERE r.state = 'open' \
               AND ($1::uuid IS NULL OR r.id > (SELECT id FROM ingestion_review WHERE public_id = $1)) \
             ORDER BY r.id LIMIT $2",
        )
    .bind(after)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for (id, public_id, operation, generation, subject, reason_code, state, track, release) in rows
    {
        let fields: Vec<(String,)> = sqlx::query_as(
            "SELECT field FROM ingestion_review_field WHERE review_id = $1 ORDER BY field",
        )
        .bind(id)
        .fetch_all(pool)
        .await?;
        items.push(ReviewPageItem {
            id,
            public_id: PublicId::from_uuid(public_id),
            operation: PublicId::from_uuid(operation),
            generation,
            subject,
            reason_code,
            missing_fields: fields.into_iter().map(|(field,)| field).collect(),
            state,
            track: track.map(PublicId::from_uuid),
            release: release.map(PublicId::from_uuid),
        });
    }
    Ok(items)
}

/// Link every open review case for one source to the Track just committed.
///
/// A review is normally opened before the Track exists. When a valid Track is
/// committed for the same operation, generation and source path, the queue row
/// gains an evidence link so an administrator can see (and optionally delete) the
/// offending Track. Linking never changes the review state and never fails an
/// ingest: the caller logs a warning and continues.
///
/// Minimum age before an open review whose source path vanished is reaped
/// (ADR-0083). A review is only closed when nothing can ever resolve it.
pub const REAP_MIN_AGE_DAYS: i64 = 7;

/// Upper bound on distinct source paths examined per reaper run.
pub const REAP_BATCH: i64 = 500;

/// Distinct source paths of open reviews old enough to consider reaping.
///
/// Only paths are returned: the caller owns the filesystem and decides which are
/// genuinely gone, so a database role never needs mount access.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn reaper_candidates(
    pool: &PgPool,
    min_age_days: i64,
    limit: i64,
) -> Result<Vec<String>, StoreError> {
    let rows: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT source_path FROM ingestion_review \
         WHERE state = 'open' AND source_path IS NOT NULL AND source_path <> '' \
           AND created_at < now() - ($1 * interval '1 day') \
         ORDER BY 1 LIMIT $2",
    )
    .bind(min_age_days)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// Close open reviews whose source path no longer exists (ADR-0083).
///
/// The review is rejected (not resolved): no operator decision was made, and the
/// audit trail records that the evidence disappeared.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn reap_unresolvable(
    pool: &PgPool,
    missing_paths: &[&str],
    note: &str,
) -> Result<u64, StoreError> {
    if missing_paths.is_empty() {
        return Ok(0);
    }
    let result = sqlx::query(
        "UPDATE ingestion_review SET state = 'rejected', resolved_at = now(), \
         resolution_note = $1 \
         WHERE state = 'open' AND source_path = ANY($2)",
    )
    .bind(note)
    .bind(missing_paths)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// Close every open review case for one source path after a successful ingest.
///
/// ADR-0089 close-on-success primitive. When ingestion commits a Track for a
/// source, any review still open for that source is stale: the case that opened
/// it was judged against older ingestion code or older source content. The case
/// is closed as `rejected` with an explanatory note (never `resolved`, which is
/// reserved for an operator decision) and retained as history, mirroring the
/// ADR-0056 and ADR-0083 automatic-closure convention. Keyed on `source_path`,
/// not the originating operation, so a newer successful ingest closes a review
/// opened by an older operation.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn close_reviews_for_source(
    pool: &PgPool,
    source_path: &str,
    note: &str,
) -> Result<u64, StoreError> {
    if source_path.trim().is_empty() {
        return Ok(0);
    }
    let result = sqlx::query(
        "UPDATE ingestion_review SET state = 'rejected', resolved_at = now(), \
         resolution_note = $1 \
         WHERE state = 'open' AND source_path = $2",
    )
    .bind(note)
    .bind(source_path)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// Close all but the newest open review for one source path (ADR-0089).
///
/// A re-evaluation that fails again opens a fresh case under a new operation.
/// To keep the reconciliation queue from accumulating duplicate open cases for
/// the same source, the older cases are closed as superseded; the newest open
/// case remains as the current, accurate record of the outstanding source.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn supersede_older_reviews_for_source(
    pool: &PgPool,
    source_path: &str,
    note: &str,
) -> Result<u64, StoreError> {
    if source_path.trim().is_empty() {
        return Ok(0);
    }
    let result = sqlx::query(
        "UPDATE ingestion_review SET state = 'rejected', resolved_at = now(), \
         resolution_note = $1 \
         WHERE state = 'open' AND source_path = $2 AND id NOT IN (
             SELECT id FROM ingestion_review \
             WHERE state = 'open' AND source_path = $2 \
             ORDER BY created_at DESC, id DESC LIMIT 1
         )",
    )
    .bind(note)
    .bind(source_path)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// Open review context used by the Inbound Storage diagnostics view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenReviewContext {
    /// Review public id.
    pub public_id: PublicId<kind::Review>,
    /// Originating operation public id.
    pub operation: PublicId<kind::Operation>,
    /// Source generation.
    pub generation: i32,
    /// Review subject.
    pub subject: String,
    /// Raw recorded source path (directory-relative or absolute file path).
    pub source_path: String,
    /// Stable reason code.
    pub reason_code: String,
    /// Lifecycle state (open for this query).
    pub state: String,
    /// Creation time in epoch milliseconds.
    pub created_at_ms: i64,
    /// Missing required metadata fields.
    pub missing_fields: Vec<String>,
}

type OpenReviewRow = (
    Uuid,
    Uuid,
    i32,
    String,
    String,
    String,
    String,
    i64,
    Vec<String>,
);

/// Every open review case with its source path and missing-field list.
///
/// Used by the path-scoped inbound diagnostics endpoint so the browser can show
/// review counts and reasons without fetching each review detail individually.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn open_review_context(pool: &PgPool) -> Result<Vec<OpenReviewContext>, StoreError> {
    let rows: Vec<OpenReviewRow> = sqlx::query_as(
        "SELECT r.public_id, o.public_id, r.source_generation, r.subject, r.source_path, \
                    r.reason_code, r.state, \
                    (EXTRACT(EPOCH FROM r.created_at) * 1000)::bigint, \
                    COALESCE(array_agg(f.field::text ORDER BY f.field) \
                             FILTER (WHERE f.field IS NOT NULL), ARRAY[]::text[]) \
             FROM ingestion_review r \
             JOIN ingestion_operation o ON o.id = r.operation_id \
             LEFT JOIN ingestion_review_field f ON f.review_id = r.id \
             WHERE r.state = 'open' AND r.source_path IS NOT NULL AND r.source_path <> '' \
             GROUP BY r.id, o.public_id \
             ORDER BY r.created_at DESC, r.id DESC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                public_id,
                operation,
                generation,
                subject,
                source_path,
                reason_code,
                state,
                created_at_ms,
                missing_fields,
            )| OpenReviewContext {
                public_id: PublicId::from_uuid(public_id),
                operation: PublicId::from_uuid(operation),
                generation,
                subject,
                source_path,
                reason_code,
                state,
                created_at_ms,
                missing_fields,
            },
        )
        .collect())
}

/// A source that still carries an open review and is a re-evaluation candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconciliationCandidate {
    /// Source path relative to the volume's inbound root (the review identity).
    pub source_path: String,
    /// Source generation recorded on the oldest open review for this source.
    pub source_generation: i32,
    /// Content signature at the last evaluation, when one was recorded.
    pub last_signature: Option<String>,
    /// Whether the source is due: never evaluated, or its backoff has elapsed.
    /// A changed source is re-evaluated immediately regardless of this flag.
    pub due: bool,
}

/// Select a bounded batch of open-review sources for re-evaluation (ADR-0089).
///
/// One candidate per distinct `source_path` (the oldest open review carries the
/// source identity). Due candidates — never evaluated, or past their exponential
/// backoff — sort first so a stale backlog drains before unchanged failures are
/// revisited. The `due` flag folds the backoff schedule into SQL so the handler
/// never has to read raw timestamps; change detection happens in the handler,
/// which recomputes each source's current signature.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn reconciliation_candidates(
    pool: &PgPool,
    limit: i64,
) -> Result<Vec<ReconciliationCandidate>, StoreError> {
    let rows: Vec<(String, i32, Option<String>, bool)> = sqlx::query_as(
        "SELECT source_path, source_generation, last_signature, due FROM (
            SELECT DISTINCT ON (r.source_path)
                   r.source_path AS source_path,
                   r.source_generation AS source_generation,
                   s.last_signature AS last_signature,
                   (s.source_path IS NULL OR s.last_attempt_at + (
                      CASE s.reevaluation_count
                        WHEN 0 THEN interval '0'
                        WHEN 1 THEN interval '1 hour'
                        WHEN 2 THEN interval '6 hours'
                        WHEN 3 THEN interval '24 hours'
                        ELSE interval '1 day'
                      END) <= now()) AS due
            FROM ingestion_review r
            LEFT JOIN review_reconciliation_state s ON s.source_path = r.source_path
            WHERE r.state = 'open' AND r.source_path IS NOT NULL AND r.source_path <> ''
              AND NOT EXISTS (
                  SELECT 1 FROM job j
                  JOIN job_argument a ON a.job_id = j.id
                  WHERE j.kind = 'ingest'
                    AND j.state IN ('queued', 'running')
                    AND a.payload_json::jsonb ->> 'sourcePath' = r.source_path
              )
              AND NOT EXISTS (
                  SELECT 1 FROM auto_ingest_album_state a
                  WHERE a.source_path = r.source_path AND a.ignored_at IS NOT NULL
              )
            ORDER BY r.source_path, r.created_at, r.id
        ) candidates
        ORDER BY due DESC, source_path
        LIMIT $1",
    )
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(source_path, source_generation, last_signature, due)| ReconciliationCandidate {
                source_path,
                source_generation,
                last_signature,
                due,
            },
        )
        .collect())
}

/// Record a reconciliation attempt for a source that could not be resolved to
/// an active volume inbound tree (ADR-0089).
///
/// Missing sources are skipped rather than re-ingested, but recording the
/// attempt with a cleared signature and incremented backoff count prevents the
/// same missing paths from occupying every bounded batch forever. If the path
/// later appears, the cleared signature makes the source immediately eligible
/// for change-detected re-evaluation regardless of the backoff window.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn record_reconciliation_unresolved(
    pool: &PgPool,
    source_path: &str,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO review_reconciliation_state \
         (source_path, last_signature, last_attempt_at, reevaluation_count, updated_at) \
         VALUES ($1, NULL, now(), 1, now()) \
         ON CONFLICT (source_path) DO UPDATE SET \
           last_signature = NULL, \
           last_attempt_at = now(), \
           reevaluation_count = review_reconciliation_state.reevaluation_count + 1, \
           updated_at = now()",
    )
    .bind(source_path)
    .execute(pool)
    .await?;
    Ok(())
}

/// Record a reconciliation re-enqueue for one source (ADR-0089).
///
/// Upserts the durable per-source state: the signature observed at this
/// attempt, the attempt time, and the consecutive re-evaluation count that
/// drives backoff. A source whose content changed since its last evaluation is
/// re-enqueued with a reset count (`reset_count = true`) so a user edit starts a
/// fresh backoff schedule instead of inheriting the failures that preceded it.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn record_reconciliation_attempt(
    pool: &PgPool,
    source_path: &str,
    signature: &str,
    reset_count: bool,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO review_reconciliation_state \
         (source_path, last_signature, last_attempt_at, reevaluation_count, updated_at) \
         VALUES ($1, $2, now(), 1, now()) \
         ON CONFLICT (source_path) DO UPDATE SET \
           last_signature = EXCLUDED.last_signature, \
           last_attempt_at = now(), \
           reevaluation_count = CASE WHEN $3 THEN 1 \
                                 ELSE review_reconciliation_state.reevaluation_count + 1 END, \
           updated_at = now()",
    )
    .bind(source_path)
    .bind(signature)
    .bind(reset_count)
    .execute(pool)
    .await?;
    Ok(())
}

/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn link_open_to_track(
    pool: &PgPool,
    operation: OperationId,
    generation: SourceGeneration,
    source_path: &str,
    track_id: i64,
    release_id: i64,
) -> Result<u64, StoreError> {
    let generation = i32::try_from(generation.0)
        .map_err(|_| StoreError::InvalidInput("generation out of range".to_owned()))?;
    let updated = sqlx::query(
        "UPDATE ingestion_review r \
         SET track_id = $3, release_id = $4 \
         FROM ingestion_operation o \
         WHERE o.id = r.operation_id AND o.public_id = $1 \
           AND r.source_generation = $2 AND r.state = 'open' AND r.source_path = $5",
    )
    .bind(operation.public_id().as_uuid())
    .bind(generation)
    .bind(track_id)
    .bind(release_id)
    .bind(source_path)
    .execute(pool)
    .await?;
    Ok(updated.rows_affected())
}

/// Track/Release evidence linked to one open review case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewTrackLink {
    /// Linked Track, when committed.
    pub track: Option<PublicId<kind::Track>>,
    /// Linked Release, when known.
    pub release: Option<PublicId<kind::Release>>,
    /// Internal review key.
    pub review_id: i64,
}

/// Read the Track/Release link for one open review public id.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn open_track_link(
    pool: &PgPool,
    public_id: PublicId<kind::Review>,
) -> Result<Option<ReviewTrackLink>, StoreError> {
    let row: Option<(i64, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT r.id, t.public_id, rel.public_id \
         FROM ingestion_review r \
         LEFT JOIN track t ON t.id = r.track_id \
         LEFT JOIN release rel ON rel.id = r.release_id \
         WHERE r.public_id = $1 AND r.state = 'open'",
    )
    .bind(public_id.as_uuid())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(review_id, track, release)| ReviewTrackLink {
        review_id,
        track: track.map(PublicId::from_uuid),
        release: release.map(PublicId::from_uuid),
    }))
}

/// Close one open review case as intentionally deleted from the queue.
///
/// The row is retained as `rejected` evidence with an audit entry; it no longer
/// appears in the open queue.
///
/// # Errors
/// Returns [`StoreError::NotFound`] when the case is not open and
/// [`StoreError`] for database failure.
pub async fn close_deleted_audited(
    pool: &PgPool,
    public_id: PublicId<kind::Review>,
    actor: &str,
) -> Result<bool, StoreError> {
    if actor.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "actor must not be blank".to_owned(),
        ));
    }
    let updated = sqlx::query(
        "UPDATE ingestion_review SET state = 'rejected', resolved_at = now(), \
         resolution_note = $2 \
         WHERE public_id = $1 AND state = 'open'",
    )
    .bind(public_id.as_uuid())
    .bind("deleted from the review queue by an administrator")
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Ok(false);
    }
    super::operations::record_audit(
        pool,
        actor,
        "review.delete",
        &format!("ingestion_review:{}", public_id.to_hyphenated()),
        "state=rejected reason=queue-delete",
    )
    .await?;
    Ok(true)
}

/// Whether a Release is currently incomplete by the ADR-0053 definition.
///
/// Returns `None` when no source observation exists, because without an intended
/// track count the catalog cannot claim the Release is short.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn release_incomplete(
    pool: &PgPool,
    release: PublicId<kind::Release>,
) -> Result<Option<bool>, StoreError> {
    let row: Option<(i32, i64)> = sqlx::query_as(
        "WITH obs AS ( \
             SELECT o.observed_track_count \
             FROM source_observation o JOIN release r ON r.id = o.release_id \
             WHERE r.public_id = $1 \
             ORDER BY o.observed_at DESC LIMIT 1 \
         ) \
         SELECT o.observed_track_count, \
                (SELECT count(*)::bigint FROM release_membership m \
                  JOIN release r ON r.id = m.release_id WHERE r.public_id = $1) \
         FROM obs o",
    )
    .bind(release.as_uuid())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(observed, committed)| i64::from(observed) > committed))
}

/// Resolve a review case and record the administrative audit entry.
///
/// # Errors
/// Returns [`StoreError::NotFound`] when the case is not open and
/// [`StoreError`] for database failure.
pub async fn resolve_review_audited(
    pool: &PgPool,
    id: i64,
    state: &str,
    note: &str,
    actor: &str,
) -> Result<(), StoreError> {
    if actor.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "actor must not be blank".to_owned(),
        ));
    }
    resolve_review(pool, id, state, note).await?;
    super::operations::record_audit(
        pool,
        actor,
        "review.resolve",
        &format!("ingestion_review:{id}"),
        &format!("state={state} note={note}"),
    )
    .await?;
    Ok(())
}

/// Whether an operator explicitly accepted a distinct Track for this conflict.
///
/// The review state is the recorded decision: `resolved` means the reviewer
/// accepted the conflicting observation as a distinct canonical Track that may
/// reference the same verified bytes; `rejected` (or an open case) keeps the
/// source blocked. The caller never infers acceptance from the existence of a
/// review row alone.
///
/// ADR-0056: close open review cases for a source path that the pipeline has
/// just auto-resolved, so a resolved variant never lingers in the queue.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn close_open_for_source(
    pool: &PgPool,
    reason_code: &str,
    sources: &[&str],
    note: &str,
) -> Result<u64, StoreError> {
    let result = sqlx::query(
        "UPDATE ingestion_review SET state = 'rejected', resolved_at = now(), \
         resolution_note = $1 \
         WHERE state = 'open' AND reason_code = $2 AND source_path = ANY($3)",
    )
    .bind(note)
    .bind(reason_code)
    .bind(sources)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn resolved_distinct_decision(
    pool: &PgPool,
    operation: OperationId,
    subject: &str,
    reason_code: &str,
) -> Result<bool, StoreError> {
    if subject.trim().is_empty() || reason_code.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "review decision lookup requires a subject and reason code".to_owned(),
        ));
    }
    let resolved: (bool,) = sqlx::query_as(
        "SELECT EXISTS (\
           SELECT 1 FROM ingestion_review r \
           JOIN ingestion_operation o ON o.id = r.operation_id \
           WHERE o.public_id = $1 AND r.subject = $2 AND r.reason_code = $3 \
             AND r.state = 'resolved')",
    )
    .bind(operation.public_id().as_uuid())
    .bind(subject)
    .bind(reason_code)
    .fetch_one(pool)
    .await?;
    Ok(resolved.0)
}

/// Source path recorded on one review row, when present.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn review_source_path(pool: &PgPool, id: i64) -> Result<Option<String>, StoreError> {
    let row: Option<(Option<String>,)> =
        sqlx::query_as("SELECT source_path FROM ingestion_review WHERE id = $1")
            .bind(id)
            .fetch_optional(pool)
            .await?;
    Ok(row.and_then(|(path,)| path))
}

/// Resolve an open review's internal key from its public id.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn review_key(
    pool: &PgPool,
    public_id: PublicId<kind::Review>,
) -> Result<Option<i64>, StoreError> {
    let row: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM ingestion_review WHERE public_id = $1")
            .bind(public_id.as_uuid())
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(id,)| id))
}

/// Prior administrative decision for one review record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewDecision {
    /// Actor.
    pub actor: String,
    /// Action.
    pub action: String,
    /// Sanitized detail.
    pub detail: String,
    /// Decision time.
    pub at_ms: i64,
}

/// Available evidence and lifecycle for one review record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewDetail {
    /// Review public id.
    pub public_id: PublicId<kind::Review>,
    /// Originating operation public id.
    pub operation: PublicId<kind::Operation>,
    /// Operation kind.
    pub operation_kind: String,
    /// Source namespace.
    pub namespace: String,
    /// Source generation.
    pub generation: i32,
    /// Discovered time.
    pub discovered_at_ms: i64,
    /// Subject.
    pub subject: String,
    /// Source path.
    pub source_path: Option<String>,
    /// Reason code.
    pub reason_code: String,
    /// Missing required fields.
    pub missing_fields: Vec<String>,
    /// Lifecycle state.
    pub state: String,
    /// Creation time.
    pub created_at_ms: i64,
    /// Resolution time.
    pub resolved_at_ms: Option<i64>,
    /// Resolution note.
    pub resolution_note: Option<String>,
    /// Prior audit decisions.
    pub previous_decisions: Vec<ReviewDecision>,
}

/// Load bounded factual review detail and prior administrative decisions.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn review_detail(
    pool: &PgPool,
    public_id: PublicId<kind::Review>,
) -> Result<Option<ReviewDetail>, StoreError> {
    type RawDetail = (
        i64,
        Uuid,
        Uuid,
        String,
        String,
        i32,
        i64,
        String,
        Option<String>,
        String,
        String,
        i64,
        Option<i64>,
        Option<String>,
    );
    let row: Option<RawDetail> = sqlx::query_as(
        "SELECT r.id, r.public_id, o.public_id, o.operation_kind, o.source_namespace, \
                o.source_generation, (EXTRACT(EPOCH FROM o.discovered_at) * 1000)::bigint, \
                r.subject, r.source_path, r.reason_code, r.state, \
                (EXTRACT(EPOCH FROM r.created_at) * 1000)::bigint, \
                (EXTRACT(EPOCH FROM r.resolved_at) * 1000)::bigint, r.resolution_note \
           FROM ingestion_review r JOIN ingestion_operation o ON o.id = r.operation_id \
          WHERE r.public_id = $1",
    )
    .bind(public_id.as_uuid())
    .fetch_optional(pool)
    .await?;
    let Some((
        id,
        review_public,
        operation,
        operation_kind,
        namespace,
        generation,
        discovered_at_ms,
        subject,
        source_path,
        reason_code,
        state,
        created_at_ms,
        resolved_at_ms,
        resolution_note,
    )) = row
    else {
        return Ok(None);
    };
    let fields: Vec<(String,)> = sqlx::query_as(
        "SELECT field FROM ingestion_review_field WHERE review_id = $1 ORDER BY field",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    let decisions: Vec<(String, String, String, i64)> = sqlx::query_as(
        "SELECT actor, action, detail, (EXTRACT(EPOCH FROM created_at) * 1000)::bigint \
           FROM operations_audit WHERE target = $1 ORDER BY id",
    )
    .bind(format!("ingestion_review:{id}"))
    .fetch_all(pool)
    .await?;
    Ok(Some(ReviewDetail {
        public_id: PublicId::from_uuid(review_public),
        operation: PublicId::from_uuid(operation),
        operation_kind,
        namespace,
        generation,
        discovered_at_ms,
        subject,
        source_path,
        reason_code,
        missing_fields: fields.into_iter().map(|(field,)| field).collect(),
        state,
        created_at_ms,
        resolved_at_ms,
        resolution_note,
        previous_decisions: decisions
            .into_iter()
            .map(|(actor, action, detail, at_ms)| ReviewDecision {
                actor,
                action,
                detail,
                at_ms,
            })
            .collect(),
    }))
}

/// One bounded catalog text-match candidate for review context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogCandidate {
    /// Public id.
    pub id: Uuid,
    /// Display label.
    pub label: String,
    /// Entity kind.
    pub kind: &'static str,
}

/// Find catalog entries whose normalized title/name contains the review subject
/// term. These are factual text matches, not identity evidence or confidence.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn catalog_text_candidates(
    pool: &PgPool,
    subject: &str,
) -> Result<Vec<CatalogCandidate>, StoreError> {
    let term = subject
        .rsplit_once(':')
        .map_or(subject, |(_, tail)| tail)
        .trim()
        .to_lowercase();
    if term.is_empty() || term.len() > 200 {
        return Ok(Vec::new());
    }
    let pattern = format!(
        "%{}%",
        term.replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    );
    let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT public_id, label, kind FROM ( \
           SELECT public_id, display_name AS label, 'artist' AS kind, id \
             FROM artist WHERE retired_at IS NULL AND name_key LIKE $1 ESCAPE '\\' \
           UNION ALL \
           SELECT public_id, title AS label, 'release' AS kind, id \
             FROM release WHERE retired_at IS NULL AND title_key LIKE $1 ESCAPE '\\' \
           UNION ALL \
           SELECT public_id, title AS label, 'track' AS kind, id \
             FROM track WHERE retired_at IS NULL AND title_key LIKE $1 ESCAPE '\\' \
         ) candidates ORDER BY kind, id LIMIT 15",
    )
    .bind(pattern)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, label, kind)| CatalogCandidate {
            id,
            label,
            kind: match kind.as_str() {
                "artist" => "artist",
                "release" => "release",
                _ => "track",
            },
        })
        .collect())
}
