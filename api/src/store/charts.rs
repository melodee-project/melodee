//! Curated release charts (read-only).
//!
//! A chart is an ordered editorial collection of Releases. An item may be
//! linked to a canonical Release or remain unlinked (the printed artist and
//! album are preserved either way). Hidden charts are never listed or read.

use sqlx::types::Uuid;
use sqlx::{AssertSqlSafe, PgPool};

use super::StoreError;

/// Largest page of charts a caller may request.
pub const MAX_CHART_PAGE: i64 = 200;

/// One visible chart summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartSummary {
    /// URL slug (the public identifier).
    pub slug: String,
    /// Display title.
    pub title: String,
    /// Publishing source name.
    pub source_name: Option<String>,
    /// Publishing source URL.
    pub source_url: Option<String>,
    /// Chart year, when known.
    pub year: Option<i16>,
    /// Description.
    pub description: Option<String>,
    /// Pipe-separated tags, split for the caller.
    pub tags: Vec<String>,
    /// Whether a generated playlist is enabled.
    pub is_generated_playlist_enabled: bool,
    /// Number of ranked items.
    pub item_count: i64,
}

/// One ranked chart item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartItem {
    /// Rank (1 is the top).
    pub rank: i32,
    /// Printed artist name.
    pub artist_name: String,
    /// Printed album title.
    pub album_title: String,
    /// Printed release year.
    pub release_year: Option<i16>,
    /// Linked Release public id, when the item is linked.
    pub release_public_id: Option<Uuid>,
    /// Linked Release title.
    pub release_title: Option<String>,
    /// Linked Release main Artist.
    pub release_artist: Option<String>,
    /// Linked Release original year.
    pub linked_year: Option<i16>,
}

/// A chart with its ordered items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartDetail {
    /// Chart summary.
    pub summary: ChartSummary,
    /// Items ordered by rank.
    pub items: Vec<ChartItem>,
}

type ItemTuple = (
    i32,
    String,
    String,
    Option<i16>,
    Option<Uuid>,
    Option<String>,
    Option<String>,
    Option<i16>,
);

type SummaryTuple = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<i16>,
    Option<String>,
    Option<String>,
    bool,
    i64,
);

fn summary_from(row: SummaryTuple) -> ChartSummary {
    let (
        slug,
        title,
        source_name,
        source_url,
        year,
        description,
        tags,
        is_generated_playlist_enabled,
        item_count,
    ) = row;
    ChartSummary {
        slug,
        title,
        source_name,
        source_url,
        year,
        description,
        tags: tags.map_or_default(|value| {
            value
                .split('|')
                .map(str::trim)
                .filter(|tag| !tag.is_empty())
                .map(str::to_owned)
                .collect()
        }),
        is_generated_playlist_enabled,
        item_count,
    }
}

const SUMMARY_SELECT: &str = "SELECT c.slug, c.title, c.source_name, c.source_url, c.year, \
     c.description, c.tags, c.is_generated_playlist_enabled, count(ci.id)::bigint \
     FROM chart c LEFT JOIN chart_item ci ON ci.chart_id = c.id";

/// Visible charts, ordered by title.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list(pool: &PgPool, limit: i64) -> Result<Vec<ChartSummary>, StoreError> {
    let sql = format!(
        "{SUMMARY_SELECT} WHERE c.is_visible GROUP BY c.id ORDER BY lower(c.title), c.slug LIMIT $1"
    );
    let rows: Vec<SummaryTuple> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(limit)
        .fetch_all(pool)
        .await
        .map_err(StoreError::Database)?;
    Ok(rows.into_iter().map(summary_from).collect())
}

/// One visible chart by slug, with its ranked items.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn detail(pool: &PgPool, slug: &str) -> Result<Option<ChartDetail>, StoreError> {
    let sql = format!("{SUMMARY_SELECT} WHERE c.is_visible AND c.slug = $1 GROUP BY c.id");
    let summary: Option<SummaryTuple> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(slug)
        .fetch_optional(pool)
        .await
        .map_err(StoreError::Database)?;
    let Some(summary) = summary else {
        return Ok(None);
    };

    let rows: Vec<ItemTuple> = sqlx::query_as(
        "SELECT ci.rank, ci.artist_name, ci.album_title, ci.release_year, \
         r.public_id, r.title, a.display_name, r.original_year \
         FROM chart_item ci JOIN chart c ON c.id = ci.chart_id \
         LEFT JOIN release r ON r.id = ci.linked_release_id AND r.retired_at IS NULL \
         LEFT JOIN artist a ON a.id = r.main_artist_id \
         WHERE c.slug = $1 AND c.is_visible ORDER BY ci.rank",
    )
    .bind(slug)
    .fetch_all(pool)
    .await
    .map_err(StoreError::Database)?;

    let items = rows
        .into_iter()
        .map(
            |(
                rank,
                artist_name,
                album_title,
                release_year,
                release_public_id,
                release_title,
                release_artist,
                linked_year,
            )| ChartItem {
                rank,
                artist_name,
                album_title,
                release_year,
                release_public_id,
                release_title,
                release_artist,
                linked_year,
            },
        )
        .collect();

    Ok(Some(ChartDetail {
        summary: summary_from(summary),
        items,
    }))
}
