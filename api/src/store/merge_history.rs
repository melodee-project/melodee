//! Bounded merge-journal read model (PROD-06).
//!
//! Read-only view over the existing `track_merge` journal and its recorded
//! reference/lock journal tables. Merge semantics and writes stay in
//! [`super::correction`]; this module never applies, reverses or reinterprets a
//! merge. It reports exactly what was recorded and whether a supported reversal
//! is still possible, so history never falsely implies reversibility.

use melodee_domain::public_id::{PublicId, kind};
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;

/// Supported window in which an applied merge can still be reversed.
pub const MERGE_REVERSAL_WINDOW_DAYS: i64 = 30;

/// One merge-journal row with explicit reversibility.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeJournalEntry {
    /// Merge public id.
    pub public_id: PublicId<kind::Merge>,
    /// Source Track public id.
    pub from_track: PublicId<kind::Track>,
    /// Source Track title as currently recorded.
    pub from_title: String,
    /// Surviving Track public id.
    pub to_track: PublicId<kind::Track>,
    /// Surviving Track title.
    pub to_title: String,
    /// Administrator actor.
    pub actor: String,
    /// Recorded reason.
    pub reason: String,
    /// Merge epoch milliseconds.
    pub merged_at_ms: i64,
    /// Reversal epoch milliseconds.
    pub reversed_at_ms: Option<i64>,
    /// Reversal actor.
    pub reversed_by: Option<String>,
    /// Reversal reason.
    pub reversed_reason: Option<String>,
    /// Canonical references moved.
    pub moved_references: i64,
    /// Source credits coalesced into the survivor.
    pub dropped_credits: i64,
    /// Favorites represented in the journal.
    pub favorite_records: i64,
    /// Listener history summaries represented in the journal.
    pub history_summary_records: i64,
    /// Whether a supported reversal is still possible. A reversed merge is never
    /// presented as reversible again.
    pub reversible: bool,
}

/// One merge-detail projection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeDetailEntry {
    /// Journal summary.
    pub merge: MergeJournalEntry,
    /// Moved references by kind.
    pub references_by_kind: Vec<(String, i64)>,
    /// Dropped source credits (Artist, role, position, billing text).
    pub dropped_credit_rows: Vec<(PublicId<kind::Artist>, String, i16, Option<String>)>,
    /// Whether the journal records a dropped asset lock.
    pub dropped_asset_lock: bool,
    /// Dropped field-lock names.
    pub dropped_field_locks: Vec<String>,
}

type RawMergeJournal = (
    Uuid,
    Uuid,
    String,
    Uuid,
    String,
    String,
    String,
    i64,
    Option<i64>,
    Option<String>,
    Option<String>,
    i64,
    i64,
    i64,
    i64,
    bool,
);

fn merge_journal_from(row: RawMergeJournal) -> MergeJournalEntry {
    let (
        public_id,
        from_track,
        from_title,
        to_track,
        to_title,
        actor,
        reason,
        merged_at_ms,
        reversed_at_ms,
        reversed_by,
        reversed_reason,
        moved_references,
        dropped_credits,
        favorite_records,
        history_records,
        reversible,
    ) = row;
    MergeJournalEntry {
        public_id: PublicId::from_uuid(public_id),
        from_track: PublicId::from_uuid(from_track),
        from_title,
        to_track: PublicId::from_uuid(to_track),
        to_title,
        actor,
        reason,
        merged_at_ms,
        reversed_at_ms,
        reversed_by,
        reversed_reason,
        moved_references,
        dropped_credits,
        favorite_records,
        history_summary_records: history_records,
        reversible,
    }
}

const MERGE_JOURNAL_SELECT: &str = "SELECT tm.public_id, ft.public_id, ft.title, tt.public_id, \
        tt.title, tm.actor, tm.reason, \
        (EXTRACT(EPOCH FROM tm.merged_at) * 1000)::bigint, \
        (EXTRACT(EPOCH FROM tm.reversed_at) * 1000)::bigint, \
        tm.reversed_by, tm.reversed_reason, \
        (SELECT count(*) FROM track_merge_reference r WHERE r.merge_id = tm.id)::bigint, \
        (SELECT count(*) FROM track_merge_dropped_credit c WHERE c.merge_id = tm.id)::bigint, \
        (SELECT count(*) FROM track_merge_favorite f WHERE f.merge_id = tm.id)::bigint, \
        (SELECT count(*) FROM track_merge_history_summary h WHERE h.merge_id = tm.id)::bigint, \
        (tm.reversed_at IS NULL \
          AND tm.merged_at > now() - make_interval(days => ";

/// List the merge journal in reverse merge order with a public-id cursor.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn merge_journal_page(
    pool: &PgPool,
    limit: i64,
    after: Option<PublicId<kind::Merge>>,
) -> Result<Vec<MergeJournalEntry>, StoreError> {
    let sql = format!(
        "{MERGE_JOURNAL_SELECT}{MERGE_REVERSAL_WINDOW_DAYS})) AS reversible \
         FROM track_merge tm \
         JOIN track ft ON ft.id = tm.from_track_id \
         JOIN track tt ON tt.id = tm.to_track_id \
         WHERE ($1::uuid IS NULL OR tm.id < (SELECT id FROM track_merge WHERE public_id = $1)) \
         ORDER BY tm.id DESC LIMIT $2"
    );
    let rows: Vec<RawMergeJournal> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(after.map(PublicId::as_uuid))
        .bind(limit)
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().map(merge_journal_from).collect())
}

/// Read one merge-journal entry with moved-reference and lock detail.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn merge_journal_detail(
    pool: &PgPool,
    merge: PublicId<kind::Merge>,
) -> Result<Option<MergeDetailEntry>, StoreError> {
    let sql = format!(
        "{MERGE_JOURNAL_SELECT}{MERGE_REVERSAL_WINDOW_DAYS})) AS reversible \
         FROM track_merge tm \
         JOIN track ft ON ft.id = tm.from_track_id \
         JOIN track tt ON tt.id = tm.to_track_id \
         WHERE tm.public_id = $1"
    );
    let row: Option<RawMergeJournal> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(merge.as_uuid())
        .fetch_optional(pool)
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let merge_key: (i64,) = sqlx::query_as("SELECT id FROM track_merge WHERE public_id = $1")
        .bind(merge.as_uuid())
        .fetch_one(pool)
        .await?;
    let references: Vec<(String, i64)> = sqlx::query_as(
        "SELECT kind, count(*)::bigint FROM track_merge_reference WHERE merge_id = $1 \
         GROUP BY kind ORDER BY kind",
    )
    .bind(merge_key.0)
    .fetch_all(pool)
    .await?;
    let credits: Vec<(Uuid, String, i16, Option<String>)> = sqlx::query_as(
        "SELECT a.public_id, c.role, c.position, c.billing_text \
         FROM track_merge_dropped_credit c JOIN artist a ON a.id = c.artist_id \
         WHERE c.merge_id = $1 ORDER BY c.role, c.position",
    )
    .bind(merge_key.0)
    .fetch_all(pool)
    .await?;
    let dropped_asset_lock: (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM track_merge_dropped_asset_lock WHERE merge_id = $1)",
    )
    .bind(merge_key.0)
    .fetch_one(pool)
    .await?;
    let field_locks: Vec<(String,)> = sqlx::query_as(
        "SELECT field FROM track_merge_dropped_field_lock WHERE merge_id = $1 ORDER BY field",
    )
    .bind(merge_key.0)
    .fetch_all(pool)
    .await?;
    Ok(Some(MergeDetailEntry {
        merge: merge_journal_from(row),
        references_by_kind: references,
        dropped_credit_rows: credits
            .into_iter()
            .map(|(artist, role, position, billing)| {
                (PublicId::from_uuid(artist), role, position, billing)
            })
            .collect(),
        dropped_asset_lock: dropped_asset_lock.0,
        dropped_field_locks: field_locks.into_iter().map(|(field,)| field).collect(),
    }))
}
