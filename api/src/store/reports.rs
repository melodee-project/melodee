//! Idempotent reporting rollups and live summaries (S2-06).
//!
//! Ingestion rollups are recomputed from durable effects/attempts/reviews for a
//! bounded UTC day range in one transaction: the bucket rows for that range are
//! replaced, not appended, so a retry or a late correction produces the same or a
//! corrected value rather than a duplicate. Each row carries the dictionary
//! version, coverage and source watermark. Catalog/storage summaries are live
//! counts with an explicit generation instant and unknowns reported separately.
//!
//! No per-request rows are written here; reports read durable business facts.

use std::collections::BTreeMap;

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use serde::Serialize;
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;

/// Dictionary version used for the rollups (mirrors the domain dictionary).
pub const REPORT_DICTIONARY_VERSION: u16 = 1;
/// Inclusive maximum report range in days.
pub const MAX_REPORT_DAYS: i64 = 366;
/// How long a materialized ingestion range may be served without recomputing.
///
/// Reports are derived data with an explicit freshness policy: an unchanged
/// range is served from `report_rollup` for this window, then recomputed. The
/// window also bounds the visibility of a source row whose transaction was still
/// in flight when the rollup was computed. The response always carries
/// `generatedAt`/`sourceWatermark`, so a caller can see the age.
pub const REPORT_FRESHNESS_MS: u64 = 30_000;

/// Ingestion metric ids recorded per day.
pub const INGESTION_METRICS: [&str; 9] = [
    "ingestion.committedEffects",
    "ingestion.assetsCreated",
    "ingestion.assetsReused",
    "ingestion.tracksCreated",
    "ingestion.tracksReused",
    "ingestion.membershipsAdded",
    "ingestion.metadataFieldsUpdated",
    "ingestion.attempts",
    "ingestion.reviewCases",
];

const COVERAGE_METRIC: &str = "ingestion.coverageDay";

type RawRollup = (String, String, i64, String, Option<String>, Option<String>);

/// One daily ingestion bucket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestionDay {
    /// UTC day (`YYYY-MM-DD`).
    pub day: String,
    /// Metric values, zero-filled for a scanned day with no occurrences.
    pub metrics: BTreeMap<String, i64>,
    /// Coverage for this day.
    pub coverage: String,
}

/// Aggregated ingestion report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestionReport {
    /// First UTC day.
    pub from_day: String,
    /// Last reporting-timezone day.
    pub to_day: String,
    /// Reporting timezone name.
    pub timezone: String,
    /// Dictionary version.
    pub dictionary_version: u16,
    /// Latest rollup computation instant (text, UTC).
    pub generated_at: Option<String>,
    /// Latest source instant contributing to the report.
    pub source_watermark: Option<String>,
    /// Overall coverage.
    pub coverage: String,
    /// Per-day buckets.
    pub days: Vec<IngestionDay>,
    /// Sum across the range.
    pub totals: BTreeMap<String, i64>,
}

/// Live Catalog summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogSummary {
    /// Active canonical Artists (including the reserved system identity).
    pub artists: i64,
    /// Reserved system Artists (subset of `artists`).
    pub system_artists: i64,
    /// Active Releases.
    pub releases: i64,
    /// Active Tracks.
    pub tracks: i64,
    /// Release membership occurrences.
    pub memberships: i64,
    /// Tracks whose preferred asset is available with a verified location.
    pub playable_tracks: i64,
    /// Tracks with a preferred asset and no known duration.
    pub unknown_duration_tracks: i64,
    /// Tracks with no preferred asset at all (independent of duration).
    pub tracks_without_preferred_asset: i64,
    /// Sum of known preferred durations.
    pub total_duration_ms: i64,
    /// Dictionary version.
    pub dictionary_version: u16,
    /// Generation instant (text).
    pub generated_at: String,
}

/// Live storage summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageSummary {
    /// Volumes by status.
    pub volumes: BTreeMap<String, i64>,
    /// Assets by lifecycle state.
    pub assets_by_lifecycle: BTreeMap<String, i64>,
    /// Locations by state.
    pub locations_by_state: BTreeMap<String, i64>,
    /// Recorded bytes of available assets.
    pub available_bytes: i64,
    /// Bytes recorded on retired/reclaimed locations (not double-counted from assets).
    pub retired_location_bytes: i64,
    /// Dictionary version.
    pub dictionary_version: u16,
    /// Generation instant.
    pub generated_at: String,
}

fn bounded_days(from: Timestamp, to: Timestamp) -> Result<i64, StoreError> {
    if from.as_millis() > to.as_millis() {
        return Err(StoreError::InvalidInput(
            "report range start is after its end".to_owned(),
        ));
    }
    let days = i64::try_from((to.as_millis().saturating_sub(from.as_millis())) / 86_400_000)
        .unwrap_or(i64::MAX);
    if days > MAX_REPORT_DAYS {
        return Err(StoreError::InvalidInput(format!(
            "report range exceeds {MAX_REPORT_DAYS} days"
        )));
    }
    Ok(days)
}

async fn known_timezone(pool: &PgPool, timezone: &str) -> Result<(), StoreError> {
    let timezone = timezone.trim();
    let known: Option<(i32,)> = sqlx::query_as("SELECT 1 FROM pg_timezone_names WHERE name = $1")
        .bind(timezone)
        .fetch_optional(pool)
        .await?;
    if known.is_none() {
        return Err(StoreError::InvalidInput(format!(
            "unknown report timezone {timezone:?}"
        )));
    }
    Ok(())
}

/// Whether the requested range is fully materialized, current for this process
/// version, and younger than [`REPORT_FRESHNESS_MS`].
async fn rollup_is_fresh(
    pool: &PgPool,
    from_ms: i64,
    to_ms: i64,
    timezone: &str,
) -> Result<bool, StoreError> {
    let expected: (i64,) = sqlx::query_as(
        "SELECT count(*)::bigint FROM generate_series( \
           (to_timestamp($1::bigint / 1000.0) AT TIME ZONE $3)::date, \
           (to_timestamp($2::bigint / 1000.0) AT TIME ZONE $3)::date, interval '1 day') d",
    )
    .bind(from_ms)
    .bind(to_ms)
    .bind(timezone)
    .fetch_one(pool)
    .await?;
    if expected.0 <= 0 {
        return Ok(false);
    }
    let row: (i64, bool, bool) = sqlx::query_as(
        "SELECT count(*)::bigint, \
                COALESCE(min(computed_at) >= now() - make_interval(secs => $6), false), \
                COALESCE(min(dictionary_version) = $5, false) \
         FROM report_rollup \
         WHERE metric_id = $1 AND timezone = $2 \
           AND bucket_start BETWEEN (to_timestamp($3::bigint / 1000.0) AT TIME ZONE $2)::date \
                               AND (to_timestamp($4::bigint / 1000.0) AT TIME ZONE $2)::date",
    )
    .bind(COVERAGE_METRIC)
    .bind(timezone)
    .bind(from_ms)
    .bind(to_ms)
    .bind(i32::from(REPORT_DICTIONARY_VERSION))
    .bind(i64::try_from(REPORT_FRESHNESS_MS / 1_000).unwrap_or(30))
    .fetch_one(pool)
    .await?;
    Ok(row.0 == expected.0 && row.1 && row.2)
}

/// Recompute ingestion rollups for an inclusive UTC day range.
///
/// `from`/`to` are day boundary instants; the SQL uses their UTC dates. Returns the
/// number of rollup rows written.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for an inverted/over-long range and
/// [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)] // one transactional recompute pass
pub async fn recompute_ingestion(
    pool: &PgPool,
    from: Timestamp,
    to: Timestamp,
    timezone: &str,
    attempt: Option<super::jobs::AttemptFence>,
) -> Result<u64, StoreError> {
    let _ = bounded_days(from, to)?;
    let timezone = timezone.trim();
    known_timezone(pool, timezone).await?;
    let from_ms = i64::try_from(from.as_millis()).unwrap_or(i64::MAX);
    let to_ms = i64::try_from(to.as_millis()).unwrap_or(i64::MAX);
    let mut tx = pool.begin().await?;
    sqlx::query(
        "DELETE FROM report_rollup WHERE metric_id LIKE 'ingestion.%' AND timezone = $3 \
         AND bucket_start BETWEEN (to_timestamp($1::bigint / 1000.0) AT TIME ZONE $3)::date \
                             AND (to_timestamp($2::bigint / 1000.0) AT TIME ZONE $3)::date",
    )
    .bind(from_ms)
    .bind(to_ms)
    .bind(timezone)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO report_rollup \
         (metric_id, bucket_start, scope, timezone, value, sample_count, \
          dictionary_version, coverage, computed_at, source_watermark) \
         SELECT $3, d::date, 'all', $4, 1, 1, $5, 'complete', now(), NULL \
         FROM generate_series((to_timestamp($1::bigint / 1000.0) AT TIME ZONE $4)::date, \
                              (to_timestamp($2::bigint / 1000.0) AT TIME ZONE $4)::date, \
                              interval '1 day') d",
    )
    .bind(from_ms)
    .bind(to_ms)
    .bind(COVERAGE_METRIC)
    .bind(timezone)
    .bind(i32::from(REPORT_DICTIONARY_VERSION))
    .execute(&mut *tx)
    .await?;

    let mut written = 0_u64;
    let sources: [(&str, &str, &str); 9] = [
        ("ingestion.committedEffects", "count(*)", "committed_at"),
        (
            "ingestion.assetsCreated",
            "COALESCE(SUM(assets_created), 0)",
            "committed_at",
        ),
        (
            "ingestion.assetsReused",
            "COALESCE(SUM(assets_reused), 0)",
            "committed_at",
        ),
        (
            "ingestion.tracksCreated",
            "COALESCE(SUM(tracks_created), 0)",
            "committed_at",
        ),
        (
            "ingestion.tracksReused",
            "COALESCE(SUM(tracks_reused), 0)",
            "committed_at",
        ),
        (
            "ingestion.membershipsAdded",
            "COALESCE(SUM(memberships_added), 0)",
            "committed_at",
        ),
        (
            "ingestion.metadataFieldsUpdated",
            "COALESCE(SUM(metadata_fields_updated), 0)",
            "committed_at",
        ),
        ("ingestion.attempts", "count(*)", "started_at"),
        ("ingestion.reviewCases", "count(*)", "created_at"),
    ];
    for (metric, aggregate, timestamp_column) in sources {
        let table = if metric == "ingestion.attempts" {
            "ingestion_attempt"
        } else if metric == "ingestion.reviewCases" {
            "ingestion_review"
        } else {
            "ingestion_effect"
        };
        let query = format!(
            "INSERT INTO report_rollup \
             (metric_id, bucket_start, scope, timezone, value, sample_count, \
              dictionary_version, coverage, computed_at, source_watermark) \
             SELECT $3, ({timestamp_column} AT TIME ZONE $4)::date, 'all', $4, \
                    {aggregate}, count(*), $5, 'complete', now(), max({timestamp_column}) \
             FROM {table} \
             WHERE ({timestamp_column} AT TIME ZONE $4)::date \
                   BETWEEN (to_timestamp($1::bigint / 1000.0) AT TIME ZONE $4)::date \
                       AND (to_timestamp($2::bigint / 1000.0) AT TIME ZONE $4)::date \
             GROUP BY 2"
        );
        let result = sqlx::query(sqlx::AssertSqlSafe(query))
            .bind(from_ms)
            .bind(to_ms)
            .bind(metric)
            .bind(timezone)
            .bind(i32::from(REPORT_DICTIONARY_VERSION))
            .execute(&mut *tx)
            .await?;
        written = written.saturating_add(result.rows_affected());
    }
    if let Some(fence) = attempt {
        fence.verify_running(&mut tx).await?;
    }
    tx.commit().await?;
    Ok(written)
}

/// Read an ingestion report in one explicit timezone.
///
/// The first read of a changed range materializes the idempotent rollup; a
/// repeat read within [`REPORT_FRESHNESS_MS`] serves the same durable rows
/// without scanning the ingestion event tables again.
///
/// # Errors
/// Returns [`StoreError`] for an invalid range/timezone or database failure.
pub async fn ingestion_report(
    pool: &PgPool,
    from: Timestamp,
    to: Timestamp,
    timezone: &str,
) -> Result<IngestionReport, StoreError> {
    let _ = bounded_days(from, to)?;
    let timezone = timezone.trim();
    known_timezone(pool, timezone).await?;
    let from_ms = i64::try_from(from.as_millis()).unwrap_or(i64::MAX);
    let to_ms = i64::try_from(to.as_millis()).unwrap_or(i64::MAX);
    if !rollup_is_fresh(pool, from_ms, to_ms, timezone).await? {
        recompute_ingestion(pool, from, to, timezone, None).await?;
    }
    let rows: Vec<RawRollup> = sqlx::query_as(
        "SELECT metric_id, to_char(bucket_start, 'YYYY-MM-DD'), value, coverage, \
                to_char(computed_at, 'YYYY-MM-DD\"T\"HH24:MI:SSOF'), \
                to_char(source_watermark, 'YYYY-MM-DD\"T\"HH24:MI:SSOF') \
         FROM report_rollup WHERE metric_id LIKE 'ingestion.%' AND timezone = $3 \
           AND bucket_start BETWEEN (to_timestamp($1::bigint / 1000.0) AT TIME ZONE $3)::date \
                               AND (to_timestamp($2::bigint / 1000.0) AT TIME ZONE $3)::date \
         ORDER BY bucket_start, metric_id",
    )
    .bind(from_ms)
    .bind(to_ms)
    .bind(timezone)
    .fetch_all(pool)
    .await?;
    let day_rows: Vec<(String,)> = sqlx::query_as(
        "SELECT to_char(d, 'YYYY-MM-DD') FROM generate_series( \
           (to_timestamp($1::bigint / 1000.0) AT TIME ZONE $3)::date, \
           (to_timestamp($2::bigint / 1000.0) AT TIME ZONE $3)::date, interval '1 day') d \
         ORDER BY d",
    )
    .bind(from_ms)
    .bind(to_ms)
    .bind(timezone)
    .fetch_all(pool)
    .await?;
    let mut days: BTreeMap<String, IngestionDay> = BTreeMap::new();
    for (day,) in day_rows {
        days.insert(
            day.clone(),
            IngestionDay {
                day,
                metrics: BTreeMap::new(),
                coverage: "missing".to_owned(),
            },
        );
    }
    let mut generated_at: Option<String> = None;
    let mut watermark: Option<String> = None;
    for (metric, day, value, coverage, computed, source) in rows {
        if let Some(day) = days.get_mut(&day) {
            if metric == COVERAGE_METRIC {
                day.coverage = coverage;
            } else {
                day.metrics.insert(metric, value);
            }
        }
        if computed > generated_at {
            generated_at = computed;
        }
        if source > watermark {
            watermark = source;
        }
    }
    let mut totals: BTreeMap<String, i64> = BTreeMap::new();
    let mut overall = "complete";
    for day in days.values() {
        if day.coverage != "complete" {
            overall = "partial";
        }
        for (metric, value) in &day.metrics {
            *totals.entry(metric.clone()).or_default() += *value;
        }
    }
    if days.is_empty() {
        overall = "missing";
    }
    let days: Vec<IngestionDay> = days.into_values().collect();
    Ok(IngestionReport {
        from_day: days.first().map_or_else(String::new, |day| day.day.clone()),
        to_day: days.last().map_or_else(String::new, |day| day.day.clone()),
        timezone: timezone.to_owned(),
        dictionary_version: REPORT_DICTIONARY_VERSION,
        generated_at,
        source_watermark: watermark,
        coverage: overall.to_owned(),
        days,
        totals,
    })
}

/// Live Catalog summary.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn catalog_summary(pool: &PgPool) -> Result<CatalogSummary, StoreError> {
    let (artists, system): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE retired_at IS NULL), \
                count(*) FILTER (WHERE retired_at IS NULL AND system_key IS NOT NULL) \
         FROM artist",
    )
    .fetch_one(pool)
    .await?;
    let releases: i64 = sqlx::query_scalar("SELECT count(*) FROM release WHERE retired_at IS NULL")
        .fetch_one(pool)
        .await?;
    let (tracks, tracks_without_preferred_asset): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE retired_at IS NULL), \
                count(*) FILTER (WHERE retired_at IS NULL AND preferred_asset_id IS NULL) \
         FROM track",
    )
    .fetch_one(pool)
    .await?;
    let memberships: i64 = sqlx::query_scalar("SELECT count(*) FROM release_membership")
        .fetch_one(pool)
        .await?;
    let playable: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM track t \
         JOIN media_asset a ON a.id = t.preferred_asset_id AND a.lifecycle_state = 'available' \
         WHERE t.retired_at IS NULL \
           AND EXISTS (SELECT 1 FROM asset_location l \
                       WHERE l.asset_id = a.id AND l.state IN ('published', 'verified'))",
    )
    .fetch_one(pool)
    .await?;
    let (total_duration, unknown_duration): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(a.duration_ms), 0)::bigint, \
                count(*) FILTER (WHERE a.duration_ms IS NULL) \
         FROM track t JOIN media_asset a ON a.id = t.preferred_asset_id \
         WHERE t.retired_at IS NULL",
    )
    .fetch_one(pool)
    .await?;
    let generated_at: String =
        sqlx::query_scalar("SELECT to_char(now(), 'YYYY-MM-DD\"T\"HH24:MI:SSOF')")
            .fetch_one(pool)
            .await?;
    Ok(CatalogSummary {
        artists,
        system_artists: system,
        releases,
        tracks,
        memberships,
        playable_tracks: playable,
        unknown_duration_tracks: unknown_duration,
        tracks_without_preferred_asset,
        total_duration_ms: total_duration,
        dictionary_version: REPORT_DICTIONARY_VERSION,
        generated_at,
    })
}

/// API-wide Catalog and qualified-play totals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceSummary {
    /// Qualified live plays across every account.
    pub plays: i64,
    /// Active canonical Artists (including the reserved system identity).
    pub artists: i64,
    /// Active Releases.
    pub releases: i64,
    /// Active Tracks.
    pub tracks: i64,
    /// Sum of known preferred durations.
    pub total_duration_ms: i64,
}

/// Instance-wide Catalog totals plus the qualified live play count.
///
/// Play counts come from `listening_event` only: an imported summary or a legacy
/// cumulative count is not a play recorded by this API. The Catalog fields reuse
/// [`catalog_summary`] so the dashboard and the administrative report cannot
/// disagree.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn instance_summary(pool: &PgPool) -> Result<InstanceSummary, StoreError> {
    let catalog = catalog_summary(pool).await?;
    let plays: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint FROM listening_event WHERE qualification = 'qualified'",
    )
    .fetch_one(pool)
    .await?;
    Ok(InstanceSummary {
        plays,
        artists: catalog.artists,
        releases: catalog.releases,
        tracks: catalog.tracks,
        total_duration_ms: catalog.total_duration_ms,
    })
}

/// Live storage summary.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn storage_summary(pool: &PgPool) -> Result<StorageSummary, StoreError> {
    let volumes: Vec<(String, i64)> = sqlx::query_as(
        "SELECT status, count(*) FROM storage_volume GROUP BY status ORDER BY status",
    )
    .fetch_all(pool)
    .await?;
    let lifecycle: Vec<(String, i64)> = sqlx::query_as(
        "SELECT lifecycle_state, count(*) FROM media_asset GROUP BY lifecycle_state ORDER BY lifecycle_state",
    )
    .fetch_all(pool)
    .await?;
    let locations: Vec<(String, i64)> =
        sqlx::query_as("SELECT state, count(*) FROM asset_location GROUP BY state ORDER BY state")
            .fetch_all(pool)
            .await?;
    // Distinct reviewed Tracks may share one physical object; count each stored
    // object once rather than summing per-association byte sizes.
    let available_bytes: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(byte_size), 0)::bigint FROM ( \
           SELECT DISTINCT ON (l.volume_id, l.relative_path) l.byte_size \
             FROM asset_location l JOIN media_asset a ON a.id = l.asset_id \
            WHERE a.lifecycle_state = 'available' AND l.state IN ('published', 'verified') \
         ) stored",
    )
    .fetch_one(pool)
    .await?;
    let retired_bytes: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(byte_size), 0)::bigint FROM asset_location WHERE state IN ('retired', 'reclaimed')",
    )
    .fetch_one(pool)
    .await?;
    let generated_at: String =
        sqlx::query_scalar("SELECT to_char(now(), 'YYYY-MM-DD\"T\"HH24:MI:SSOF')")
            .fetch_one(pool)
            .await?;
    Ok(StorageSummary {
        volumes: volumes.into_iter().collect(),
        assets_by_lifecycle: lifecycle.into_iter().collect(),
        locations_by_state: locations.into_iter().collect(),
        available_bytes,
        retired_location_bytes: retired_bytes,
        dictionary_version: REPORT_DICTIONARY_VERSION,
        generated_at,
    })
}

/// Render an ingestion report as bounded, formula-safe CSV.
#[must_use]
pub fn ingestion_csv(report: &IngestionReport) -> String {
    use std::fmt::Write;
    let mut out = String::from("metric,day,value,coverage\n");
    for day in &report.days {
        for metric in INGESTION_METRICS {
            let value = day.metrics.get(metric).copied().unwrap_or(0);
            let _ = writeln!(
                out,
                "{},{},{},{}",
                csv_cell(metric),
                csv_cell(&day.day),
                value,
                csv_cell(&day.coverage)
            );
        }
    }
    out
}

/// Live provider/metadata summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSummary {
    /// Snapshots by status.
    pub snapshots_by_status: BTreeMap<String, i64>,
    /// Snapshots by provider.
    pub snapshots_by_provider: BTreeMap<String, i64>,
    /// Cached candidate rows.
    pub cache_entries: i64,
    /// Negative cached rows.
    pub negative_cache_entries: i64,
    /// Expired cached rows still retained.
    pub expired_cache_entries: i64,
    /// Budget windows retained.
    pub budget_windows: i64,
    /// Provider circuit rows.
    pub circuits: i64,
    /// Provider circuits currently open.
    pub open_circuits: i64,
    /// Dictionary version.
    pub dictionary_version: u16,
    /// Generation instant.
    pub generated_at: String,
}

/// Live job/operations summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobSummary {
    /// Jobs by state.
    pub by_state: BTreeMap<String, i64>,
    /// Jobs by kind.
    pub by_kind: BTreeMap<String, i64>,
    /// Attempt outcomes in the last 24 hours.
    pub recent_attempt_outcomes: BTreeMap<String, i64>,
    /// Age of the oldest queued job in milliseconds.
    pub oldest_queued_age_ms: Option<i64>,
    /// Jobs currently retrying (attempts > 0 and queued).
    pub retrying: i64,
    /// Failed jobs.
    pub failed: i64,
    /// Cancellation requests still recorded.
    pub cancel_requested: i64,
    /// Dictionary version.
    pub dictionary_version: u16,
    /// Generation instant.
    pub generated_at: String,
}

/// Live provider summary.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn provider_summary(pool: &PgPool) -> Result<ProviderSummary, StoreError> {
    let snapshots: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT provider, status, count(*) FROM provider_snapshot \
         GROUP BY provider, status ORDER BY provider, status",
    )
    .fetch_all(pool)
    .await?;
    let mut snapshots_by_status = BTreeMap::new();
    let mut snapshots_by_provider = BTreeMap::new();
    for (provider, status, count) in snapshots {
        *snapshots_by_status.entry(status).or_default() += count;
        *snapshots_by_provider.entry(provider).or_default() += count;
    }
    let (cache_entries, negative, expired): (i64, i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE negative), \
                count(*) FILTER (WHERE expires_at <= now()) FROM provider_cache",
    )
    .fetch_one(pool)
    .await?;
    let budget_windows: i64 = sqlx::query_scalar("SELECT count(*) FROM provider_budget")
        .fetch_one(pool)
        .await?;
    let (circuits, open_circuits): (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE opened_until > now()) FROM provider_circuit",
    )
    .fetch_one(pool)
    .await?;
    let generated_at = now_text(pool).await?;
    Ok(ProviderSummary {
        snapshots_by_status,
        snapshots_by_provider,
        cache_entries,
        negative_cache_entries: negative,
        expired_cache_entries: expired,
        budget_windows,
        circuits,
        open_circuits,
        dictionary_version: REPORT_DICTIONARY_VERSION,
        generated_at,
    })
}

/// Live job/operations summary.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn job_summary(pool: &PgPool) -> Result<JobSummary, StoreError> {
    let states: Vec<(String, i64)> =
        sqlx::query_as("SELECT state, count(*) FROM job GROUP BY state ORDER BY state")
            .fetch_all(pool)
            .await?;
    let kinds: Vec<(String, i64)> =
        sqlx::query_as("SELECT kind, count(*) FROM job GROUP BY kind ORDER BY kind")
            .fetch_all(pool)
            .await?;
    let outcomes: Vec<(String, i64)> = sqlx::query_as(
        "SELECT outcome, count(*) FROM job_attempt \
         WHERE finished_at > now() - interval '24 hours' AND outcome IS NOT NULL \
         GROUP BY outcome ORDER BY outcome",
    )
    .fetch_all(pool)
    .await?;
    let oldest: Option<i64> = sqlx::query_scalar(
        "SELECT (EXTRACT(EPOCH FROM (now() - min(created_at))) * 1000)::bigint \
         FROM job WHERE state = 'queued'",
    )
    .fetch_one(pool)
    .await?;
    let retrying: i64 =
        sqlx::query_scalar("SELECT count(*) FROM job WHERE state = 'queued' AND attempts > 0")
            .fetch_one(pool)
            .await?;
    let failed: i64 = sqlx::query_scalar("SELECT count(*) FROM job WHERE state = 'failed'")
        .fetch_one(pool)
        .await?;
    let cancel_requested: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM job WHERE cancel_requested_at IS NOT NULL AND state IN ('queued', 'running')",
    )
    .fetch_one(pool)
    .await?;
    let generated_at = now_text(pool).await?;
    Ok(JobSummary {
        by_state: states.into_iter().collect(),
        by_kind: kinds.into_iter().collect(),
        recent_attempt_outcomes: outcomes.into_iter().collect(),
        oldest_queued_age_ms: oldest,
        retrying,
        failed,
        cancel_requested,
        dictionary_version: REPORT_DICTIONARY_VERSION,
        generated_at,
    })
}

async fn now_text(pool: &PgPool) -> Result<String, StoreError> {
    Ok(
        sqlx::query_scalar("SELECT to_char(now(), 'YYYY-MM-DD\"T\"HH24:MI:SSOF')")
            .fetch_one(pool)
            .await?,
    )
}

/// Live quality/admission summary.
///
/// This report covers review cases and committed ingestion outcomes. It does not
/// claim MQS/AQS assessment coverage: V24 assessment persistence is not implemented,
/// so `assessment_coverage` is explicitly `missing`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QualitySummary {
    /// Review cases by state.
    pub review_by_state: BTreeMap<String, i64>,
    /// Open review cases by reason code.
    pub open_review_by_reason: BTreeMap<String, i64>,
    /// Open review cases.
    pub open_reviews: i64,
    /// Age of the oldest open review in milliseconds.
    pub oldest_open_review_age_ms: Option<i64>,
    /// Attempt terminal outcomes in the last 24 hours.
    pub attempt_outcomes_24h: BTreeMap<String, i64>,
    /// Committed effect terminal outcomes (all time).
    pub effect_outcomes: BTreeMap<String, i64>,
    /// MQS/AQS assessment coverage: `current`, `partial` or `missing`.
    pub assessment_coverage: String,
    /// Dictionary version.
    pub dictionary_version: u16,
    /// Generation instant.
    pub generated_at: String,
}

/// Live quality/admission summary.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn quality_summary(pool: &PgPool) -> Result<QualitySummary, StoreError> {
    let states: Vec<(String, i64)> = sqlx::query_as(
        "SELECT state, count(*) FROM ingestion_review GROUP BY state ORDER BY state",
    )
    .fetch_all(pool)
    .await?;
    let reasons: Vec<(String, i64)> = sqlx::query_as(
        "SELECT reason_code, count(*) FROM ingestion_review WHERE state = 'open' \
         GROUP BY reason_code ORDER BY reason_code",
    )
    .fetch_all(pool)
    .await?;
    let open_reviews: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ingestion_review WHERE state = 'open'")
            .fetch_one(pool)
            .await?;
    let oldest_open: Option<i64> = sqlx::query_scalar(
        "SELECT (EXTRACT(EPOCH FROM (now() - min(created_at))) * 1000)::bigint \
         FROM ingestion_review WHERE state = 'open'",
    )
    .fetch_one(pool)
    .await?;
    let attempts: Vec<(String, i64)> = sqlx::query_as(
        "SELECT terminal_outcome, count(*) FROM ingestion_attempt \
         WHERE finished_at > now() - interval '24 hours' AND terminal_outcome IS NOT NULL \
         GROUP BY terminal_outcome ORDER BY terminal_outcome",
    )
    .fetch_all(pool)
    .await?;
    let effects: Vec<(String, i64)> = sqlx::query_as(
        "SELECT terminal_outcome, count(*) FROM ingestion_effect \
         GROUP BY terminal_outcome ORDER BY terminal_outcome",
    )
    .fetch_all(pool)
    .await?;
    let (tracks, assessed): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM track WHERE retired_at IS NULL), count(*)          FROM quality_assessment WHERE retired_at IS NULL",
    )
    .fetch_one(pool)
    .await?;
    let assessment_coverage = if assessed == 0 {
        "missing"
    } else if assessed >= tracks {
        "current"
    } else {
        "partial"
    };
    let generated_at = now_text(pool).await?;
    Ok(QualitySummary {
        review_by_state: states.into_iter().collect(),
        open_review_by_reason: reasons.into_iter().collect(),
        open_reviews,
        oldest_open_review_age_ms: oldest_open,
        attempt_outcomes_24h: attempts.into_iter().collect(),
        effect_outcomes: effects.into_iter().collect(),
        assessment_coverage: assessment_coverage.to_owned(),
        dictionary_version: REPORT_DICTIONARY_VERSION,
        generated_at,
    })
}

/// Delete rollup rows older than the retention window.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for an out-of-range window and
/// [`StoreError`] for database failure.
pub async fn cleanup_rollups(pool: &PgPool, keep_days: i64) -> Result<u64, StoreError> {
    if !(30..=3_650).contains(&keep_days) {
        return Err(StoreError::InvalidInput(
            "rollup retention must be between 30 and 3650 days".to_owned(),
        ));
    }
    let deleted =
        sqlx::query("DELETE FROM report_rollup WHERE bucket_start < (CURRENT_DATE - $1::integer)")
            .bind(i32::try_from(keep_days).unwrap_or(730))
            .execute(pool)
            .await?
            .rows_affected();
    Ok(deleted)
}

/// Report kinds that can be snapshotted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotKind {
    /// Catalog summary.
    Catalog,
    /// Storage summary.
    Storage,
    /// Quality/admission summary.
    Quality,
    /// Job/operations summary.
    Jobs,
    /// Provider summary.
    Providers,
}

impl SnapshotKind {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Catalog => "catalog",
            Self::Storage => "storage",
            Self::Quality => "quality",
            Self::Jobs => "jobs",
            Self::Providers => "providers",
        }
    }

    /// Parse a stable name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "catalog" => Some(Self::Catalog),
            "storage" => Some(Self::Storage),
            "quality" => Some(Self::Quality),
            "jobs" => Some(Self::Jobs),
            "providers" => Some(Self::Providers),
            _ => None,
        }
    }
}

/// Snapshot metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotMeta {
    /// Public id.
    pub id: String,
    /// Kind.
    pub kind: String,
    /// Generated instant.
    pub generated_at: String,
    /// Dictionary version.
    pub dictionary_version: u16,
}

/// Store a bounded report snapshot.
///
/// # Errors
/// Returns [`StoreError`] for oversized payloads or database failure.
pub async fn capture_snapshot(
    pool: &PgPool,
    kind: SnapshotKind,
    payload: &serde_json::Value,
    dictionary_version: u16,
    now: Timestamp,
) -> Result<String, StoreError> {
    capture_named_snapshot(pool, kind.as_str(), payload, dictionary_version, now).await
}

/// Store a bounded report snapshot under an explicit kind name.
///
/// This is the internal writer used by report producers whose kind is not part
/// of the public snapshot-capture request (the drop-janitor dry-run report,
/// ADR-0067). Reading uses the existing report-snapshot endpoints unchanged.
///
/// # Errors
/// Returns [`StoreError`] for oversized payloads or database failure.
pub async fn capture_named_snapshot(
    pool: &PgPool,
    kind: &str,
    payload: &serde_json::Value,
    dictionary_version: u16,
    now: Timestamp,
) -> Result<String, StoreError> {
    if kind.trim().is_empty() || kind.len() > 64 || kind.contains('\0') {
        return Err(StoreError::InvalidInput("invalid snapshot kind".to_owned()));
    }
    let encoded = serde_json::to_string(payload)
        .map_err(|error| StoreError::InvalidInput(error.to_string()))?;
    if encoded.len() > 2 * 1024 * 1024 {
        return Err(StoreError::InvalidInput(
            "report snapshot exceeds 2 MiB".to_owned(),
        ));
    }
    let public_id = PublicId::<kind::ReportSnapshot>::generate();
    sqlx::query(
        "INSERT INTO report_snapshot \
         (public_id, kind, generated_at, dictionary_version, payload) \
         VALUES ($1, $2, to_timestamp($3::bigint / 1000.0), $4, $5::jsonb)",
    )
    .bind(public_id.as_uuid())
    .bind(kind)
    .bind(i64::try_from(now.as_millis()).unwrap_or(i64::MAX))
    .bind(i32::from(dictionary_version))
    .bind(encoded)
    .execute(pool)
    .await?;
    Ok(public_id.to_hyphenated())
}

/// List snapshot metadata, newest first.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn list_snapshots(pool: &PgPool, limit: i64) -> Result<Vec<SnapshotMeta>, StoreError> {
    let limit = limit.clamp(1, 100);
    let rows: Vec<(Uuid, String, String, i32)> = sqlx::query_as(
        "SELECT public_id, kind, to_char(generated_at, 'YYYY-MM-DD\"T\"HH24:MI:SSOF'), \
                dictionary_version \
         FROM report_snapshot ORDER BY generated_at DESC, id DESC LIMIT $1",
    )
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, kind, generated_at, version)| SnapshotMeta {
            id: PublicId::<kind::ReportSnapshot>::from_uuid(id).to_hyphenated(),
            kind,
            generated_at,
            dictionary_version: u16::try_from(version).unwrap_or(1),
        })
        .collect())
}

/// Read one snapshot payload.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn get_snapshot(
    pool: &PgPool,
    id: PublicId<kind::ReportSnapshot>,
) -> Result<Option<serde_json::Value>, StoreError> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT payload::text FROM report_snapshot WHERE public_id = $1")
            .bind(id.as_uuid())
            .fetch_optional(pool)
            .await?;
    match row {
        Some((payload,)) => serde_json::from_str(&payload)
            .map(Some)
            .map_err(|error| StoreError::InvalidInput(error.to_string())),
        None => Ok(None),
    }
}

/// Delete snapshots older than the retention window.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for an out-of-range window and
/// [`StoreError`] for database failure.
pub async fn cleanup_snapshots(pool: &PgPool, keep_days: i64) -> Result<u64, StoreError> {
    if !(30..=3_650).contains(&keep_days) {
        return Err(StoreError::InvalidInput(
            "snapshot retention must be between 30 and 3650 days".to_owned(),
        ));
    }
    let deleted = sqlx::query(
        "DELETE FROM report_snapshot WHERE generated_at < now() - ($1::integer * interval '1 day')",
    )
    .bind(i32::try_from(keep_days).unwrap_or(730))
    .execute(pool)
    .await?
    .rows_affected();
    Ok(deleted)
}

/// Append one formula-safe CSV row (metric, key, value) to a buffer.
pub fn push_metric_row(out: &mut String, metric: &str, key: &str, value: impl std::fmt::Display) {
    use std::fmt::Write;
    let _ = writeln!(
        out,
        "{},{},{}",
        csv_cell(metric),
        csv_cell(key),
        csv_cell(&value.to_string())
    );
}

/// Formula-safe CSV cell.
#[must_use]
pub fn csv_cell(value: &str) -> String {
    let safe = if value.starts_with(['=', '+', '-', '@']) {
        format!("'{value}")
    } else {
        value.to_owned()
    };
    if safe.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

/// ADR-0053: one completeness row for a release whose source intended more
/// tracks than the catalog committed, or that carries open review cases.
#[derive(Debug, Clone)]
pub struct CompletenessItem {
    /// Release public identifier.
    pub public_id: Uuid,
    /// Release title.
    pub title: String,
    /// Main artist display name.
    pub artist: String,
    /// Original year.
    pub year: i16,
    /// Committed membership count.
    pub committed: i64,
    /// Latest observed intended track count, when known.
    pub observed: Option<i32>,
    /// `observed - committed`, bounded at zero.
    pub missing: i64,
    /// Open review cases naming the source.
    pub open_reviews: i64,
}

/// ADR-0053: incomplete releases, ordered by title, with a public-id cursor.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn completeness_page(
    pool: &PgPool,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<CompletenessItem>, StoreError> {
    type CompletenessRow = (Uuid, String, String, i16, i64, Option<i32>, i64, i64);
    let rows: Vec<CompletenessRow> = sqlx::query_as(
        "WITH obs AS (
            SELECT DISTINCT ON (release_id) release_id, source_path, observed_track_count
            FROM source_observation
            WHERE release_id IS NOT NULL
            ORDER BY release_id, observed_at DESC
         ),
         mem AS (
            SELECT release_id, count(*) AS committed FROM release_membership GROUP BY release_id
         ),
         rev AS (
            SELECT o.release_id, count(rv.id) AS open_reviews
            FROM obs o
            LEFT JOIN ingestion_review rv
              ON rv.state = 'open'
             AND (rv.source_path = o.source_path OR rv.source_path LIKE o.source_path || '/%')
            GROUP BY o.release_id
         )
         SELECT r.public_id, r.title, a.display_name, r.original_year,
                COALESCE(m.committed, 0),
                o.observed_track_count,
                GREATEST(o.observed_track_count - COALESCE(m.committed, 0), 0),
                COALESCE(v.open_reviews, 0)
         FROM release r
         JOIN artist a ON a.id = r.main_artist_id
         JOIN obs o ON o.release_id = r.id
         LEFT JOIN mem m ON m.release_id = r.id
         LEFT JOIN rev v ON v.release_id = r.id
         WHERE r.retired_at IS NULL
           AND (COALESCE(v.open_reviews, 0) > 0 OR o.observed_track_count > COALESCE(m.committed, 0))
           AND ($1::uuid IS NULL OR r.id > (SELECT id FROM release WHERE public_id = $1))
         ORDER BY r.title, r.id
         LIMIT $2",
    )
    .bind(after)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(public_id, title, artist, year, committed, observed, missing, open_reviews)| {
                CompletenessItem {
                    public_id,
                    title,
                    artist,
                    year,
                    committed,
                    observed,
                    missing,
                    open_reviews,
                }
            },
        )
        .collect())
}

/// One release with no current primary artwork.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingReleaseArtworkItem {
    /// Release public identifier.
    pub public_id: Uuid,
    /// Release title.
    pub title: String,
    /// Main Artist display name.
    pub artist: String,
    /// Main Artist public identifier.
    pub artist_id: Uuid,
    /// Original year.
    pub year: i16,
    /// `real` or `virtual`.
    pub release_kind: String,
    /// Release membership count.
    pub track_count: i64,
    /// Whether the release still carries non-retired additional artwork.
    pub has_additional_artwork: bool,
}

/// One artist with no current primary artwork.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingArtistArtworkItem {
    /// Artist public identifier.
    pub public_id: Uuid,
    /// Artist display name.
    pub display_name: String,
    /// Artist kind.
    pub kind: String,
    /// Active releases whose main Artist is this artist.
    pub release_count: i64,
    /// Whether the artist still carries non-retired additional artwork.
    pub has_additional_artwork: bool,
}

const MISSING_RELEASE_ARTWORK_PREDICATE: &str = "r.retired_at IS NULL \
     AND NOT EXISTS (SELECT 1 FROM artwork w \
                     WHERE w.owner_kind = 'release' \
                       AND w.owner_public_id = r.public_id \
                       AND w.role = 'primary' AND w.purpose = 'front'
                       AND w.retired_at IS NULL)";

const MISSING_ARTIST_ARTWORK_PREDICATE: &str = "a.retired_at IS NULL \
     AND a.kind <> 'system' \
     AND NOT EXISTS (SELECT 1 FROM artwork w \
                     WHERE w.owner_kind = 'artist' \
                       AND w.owner_public_id = a.public_id \
                       AND w.role = 'primary' AND w.purpose = 'artist_portrait'
                       AND w.retired_at IS NULL)";

/// Releases with no current primary artwork, ordered by `(title_key, id)`.
///
/// The keyset cursor is the release public id of the previous page's last row;
/// the row comparison keeps the scan on the `(title_key, id)` order even when
/// several releases share a title key.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn missing_release_artwork_page(
    pool: &PgPool,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<MissingReleaseArtworkItem>, StoreError> {
    type MissingReleaseArtworkRow = (Uuid, String, String, Uuid, i16, String, i64, bool);
    let query = format!(
        "SELECT r.public_id, r.title, a.display_name, a.public_id, r.original_year, \
                r.release_kind, \
                (SELECT count(*)::bigint FROM release_membership m WHERE m.release_id = r.id), \
                EXISTS (SELECT 1 FROM artwork w \
                        WHERE w.owner_kind = 'release' \
                          AND w.owner_public_id = r.public_id \
                          AND w.role = 'additional' AND w.retired_at IS NULL) \
         FROM release r JOIN artist a ON a.id = r.main_artist_id \
         WHERE {MISSING_RELEASE_ARTWORK_PREDICATE} \
           AND ($1::uuid IS NULL OR (r.title_key, r.id) > \
                (SELECT title_key, id FROM release WHERE public_id = $1)) \
         ORDER BY r.title_key, r.id LIMIT $2"
    );
    let rows: Vec<MissingReleaseArtworkRow> = sqlx::query_as(sqlx::AssertSqlSafe(query))
        .bind(after)
        .bind(limit)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                public_id,
                title,
                artist,
                artist_id,
                year,
                release_kind,
                track_count,
                has_additional_artwork,
            )| {
                MissingReleaseArtworkItem {
                    public_id,
                    title,
                    artist,
                    artist_id,
                    year,
                    release_kind,
                    track_count,
                    has_additional_artwork,
                }
            },
        )
        .collect())
}

/// Count releases with no current primary artwork.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn missing_release_artwork_total(pool: &PgPool) -> Result<i64, StoreError> {
    let query =
        format!("SELECT count(*)::bigint FROM release r WHERE {MISSING_RELEASE_ARTWORK_PREDICATE}");
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(query))
        .fetch_one(pool)
        .await?;
    Ok(total)
}

/// Artists with no current primary artwork, ordered by `(name_key, id)`.
///
/// Reserved system Artists are excluded: they never carry owner artwork and
/// would otherwise dominate the report.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn missing_artist_artwork_page(
    pool: &PgPool,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<MissingArtistArtworkItem>, StoreError> {
    type MissingArtistArtworkRow = (Uuid, String, String, i64, bool);
    let query = format!(
        "SELECT a.public_id, a.display_name, a.kind, \
                (SELECT count(*)::bigint FROM release r \
                 WHERE r.main_artist_id = a.id AND r.retired_at IS NULL), \
                EXISTS (SELECT 1 FROM artwork w \
                        WHERE w.owner_kind = 'artist' \
                          AND w.owner_public_id = a.public_id \
                          AND w.role = 'additional' AND w.retired_at IS NULL) \
         FROM artist a \
         WHERE {MISSING_ARTIST_ARTWORK_PREDICATE} \
           AND ($1::uuid IS NULL OR (a.name_key, a.id) > \
                (SELECT name_key, id FROM artist WHERE public_id = $1)) \
         ORDER BY a.name_key, a.id LIMIT $2"
    );
    let rows: Vec<MissingArtistArtworkRow> = sqlx::query_as(sqlx::AssertSqlSafe(query))
        .bind(after)
        .bind(limit)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(
            |(public_id, display_name, kind, release_count, has_additional_artwork)| {
                MissingArtistArtworkItem {
                    public_id,
                    display_name,
                    kind,
                    release_count,
                    has_additional_artwork,
                }
            },
        )
        .collect())
}

/// Count artists with no current primary artwork, excluding system Artists.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn missing_artist_artwork_total(pool: &PgPool) -> Result<i64, StoreError> {
    let query =
        format!("SELECT count(*)::bigint FROM artist a WHERE {MISSING_ARTIST_ARTWORK_PREDICATE}");
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(query))
        .fetch_one(pool)
        .await?;
    Ok(total)
}

/// Artist highlight record.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistHighlight {
    /// Artist public id.
    pub artist_id: String,
    /// Artist display name.
    pub artist_name: String,
    /// Release count (when applicable).
    pub release_count: i64,
    /// Track count (when applicable).
    pub track_count: i64,
    /// Qualified play count (when applicable).
    pub play_count: i64,
}

/// Release highlight record.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseHighlight {
    /// Release public id.
    pub release_id: String,
    /// Release title.
    pub release_title: String,
    /// Main Artist public id.
    pub artist_id: String,
    /// Main Artist display name.
    pub artist_name: String,
    /// Original release year.
    pub original_year: i32,
    /// Track count.
    pub track_count: i64,
    /// Total known duration in milliseconds.
    pub total_duration_ms: i64,
    /// Qualified play count (when applicable).
    pub play_count: i64,
}

/// Track highlight record.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackHighlight {
    /// Track public id.
    pub track_id: String,
    /// Track title.
    pub track_title: String,
    /// Representative Release public id, when available.
    pub release_id: Option<String>,
    /// Representative Release title, when available.
    pub release_title: Option<String>,
    /// Representative Artist public id, when available.
    pub artist_id: Option<String>,
    /// Representative Artist display name, when available.
    pub artist_name: Option<String>,
    /// Duration in milliseconds (when applicable).
    pub duration_ms: i64,
    /// Qualified play count (when applicable).
    pub play_count: i64,
}

/// Library records and listening highlights across the catalog.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HighlightsReport {
    /// Artist with the most active Releases (excluding system Artists).
    pub artist_most_releases: Option<ArtistHighlight>,
    /// Artist with the most active Tracks (excluding system Artists).
    pub artist_most_tracks: Option<ArtistHighlight>,
    /// Release with the most active Tracks.
    pub release_most_tracks: Option<ReleaseHighlight>,
    /// Release with the longest total known audio duration.
    pub longest_release: Option<ReleaseHighlight>,
    /// Track with the longest known audio duration.
    pub longest_track: Option<TrackHighlight>,
    /// Oldest active Release by original year.
    pub oldest_release: Option<ReleaseHighlight>,
    /// Newest active Release by original year (up to current year + 1).
    pub newest_release: Option<ReleaseHighlight>,
    /// Artist with the most qualified live plays (excluding system Artists).
    pub most_played_artist: Option<ArtistHighlight>,
    /// Release with the most qualified live plays.
    pub most_played_release: Option<ReleaseHighlight>,
    /// Track with the most qualified live plays.
    pub most_played_track: Option<TrackHighlight>,
    /// Generation timestamp.
    pub generated_at: String,
}

/// Compute library records and listening highlights (read-only).
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)]
pub async fn highlights_report(pool: &PgPool) -> Result<HighlightsReport, StoreError> {
    type TrackHighlightRow = (
        Uuid,
        String,
        i64,
        Option<Uuid>,
        Option<String>,
        Option<Uuid>,
        Option<String>,
    );

    let artist_most_releases: Option<(Uuid, String, i64, i64)> = sqlx::query_as(
        "SELECT a.public_id, a.display_name, \
                count(DISTINCT r.id)::bigint AS release_count, \
                count(DISTINCT m.track_id)::bigint AS track_count \
         FROM artist a \
         JOIN release r ON r.main_artist_id = a.id AND r.retired_at IS NULL \
         LEFT JOIN release_membership m ON m.release_id = r.id \
         WHERE a.retired_at IS NULL AND a.kind <> 'system' \
         GROUP BY a.id \
         ORDER BY release_count DESC, track_count DESC, a.display_name ASC \
         LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    let artist_most_tracks: Option<(Uuid, String, i64, i64)> = sqlx::query_as(
        "SELECT a.public_id, a.display_name, \
                count(DISTINCT r.id)::bigint AS release_count, \
                count(DISTINCT m.track_id)::bigint AS track_count \
         FROM artist a \
         JOIN release r ON r.main_artist_id = a.id AND r.retired_at IS NULL \
         LEFT JOIN release_membership m ON m.release_id = r.id \
         WHERE a.retired_at IS NULL AND a.kind <> 'system' \
         GROUP BY a.id \
         ORDER BY track_count DESC, release_count DESC, a.display_name ASC \
         LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    let release_most_tracks: Option<(Uuid, String, Uuid, String, i32, i64, i64)> = sqlx::query_as(
        "SELECT r.public_id, r.title, a.public_id, a.display_name, r.original_year::integer, \
                count(m.id)::bigint AS track_count, \
                COALESCE(SUM(ma.duration_ms), 0)::bigint AS total_duration_ms \
         FROM release r \
         JOIN artist a ON a.id = r.main_artist_id \
         JOIN release_membership m ON m.release_id = r.id \
         JOIN track t ON t.id = m.track_id AND t.retired_at IS NULL \
         LEFT JOIN media_asset ma ON ma.id = t.preferred_asset_id AND ma.lifecycle_state = 'available' \
         WHERE r.retired_at IS NULL \
         GROUP BY r.id, a.id \
         ORDER BY track_count DESC, total_duration_ms DESC, r.title ASC \
         LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    let longest_release: Option<(Uuid, String, Uuid, String, i32, i64, i64)> = sqlx::query_as(
        "SELECT r.public_id, r.title, a.public_id, a.display_name, r.original_year::integer, \
                count(m.id)::bigint AS track_count, \
                COALESCE(SUM(ma.duration_ms), 0)::bigint AS total_duration_ms \
         FROM release r \
         JOIN artist a ON a.id = r.main_artist_id \
         JOIN release_membership m ON m.release_id = r.id \
         JOIN track t ON t.id = m.track_id AND t.retired_at IS NULL \
         JOIN media_asset ma ON ma.id = t.preferred_asset_id AND ma.lifecycle_state = 'available' \
         WHERE r.retired_at IS NULL AND ma.duration_ms IS NOT NULL \
         GROUP BY r.id, a.id \
         HAVING COALESCE(SUM(ma.duration_ms), 0) > 0 \
         ORDER BY total_duration_ms DESC, track_count DESC, r.title ASC \
         LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    let longest_track: Option<TrackHighlightRow> = sqlx::query_as(
        "SELECT t.public_id, t.title, ma.duration_ms::bigint, \
                rel.release_id, rel.release_title, rel.artist_id, rel.artist_name \
         FROM track t \
         JOIN media_asset ma ON ma.id = t.preferred_asset_id AND ma.lifecycle_state = 'available' \
         LEFT JOIN LATERAL ( \
             SELECT r2.public_id AS release_id, r2.title AS release_title, \
                    a2.public_id AS artist_id, a2.display_name AS artist_name \
             FROM release_membership m2 \
             JOIN release r2 ON r2.id = m2.release_id AND r2.retired_at IS NULL \
             JOIN artist a2 ON a2.id = r2.main_artist_id \
             WHERE m2.track_id = t.id \
             ORDER BY r2.original_year ASC, m2.id ASC \
             LIMIT 1 \
         ) rel ON true \
         WHERE t.retired_at IS NULL AND ma.duration_ms IS NOT NULL AND ma.duration_ms > 0 \
         ORDER BY ma.duration_ms DESC, t.title ASC \
         LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    let oldest_release: Option<(Uuid, String, Uuid, String, i32, i64)> = sqlx::query_as(
        "SELECT r.public_id, r.title, a.public_id, a.display_name, r.original_year::integer, \
                (SELECT count(*)::bigint FROM release_membership m WHERE m.release_id = r.id) \
         FROM release r \
         JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.retired_at IS NULL \
         ORDER BY r.original_year ASC, r.title ASC \
         LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    let newest_release: Option<(Uuid, String, Uuid, String, i32, i64)> = sqlx::query_as(
        "SELECT r.public_id, r.title, a.public_id, a.display_name, r.original_year::integer, \
                (SELECT count(*)::bigint FROM release_membership m WHERE m.release_id = r.id) \
         FROM release r \
         JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.retired_at IS NULL \
           AND r.original_year <= EXTRACT(YEAR FROM now())::int + 1 \
         ORDER BY r.original_year DESC, r.title ASC \
         LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    let most_played_artist: Option<(Uuid, String, i64)> = sqlx::query_as(
        "SELECT a.public_id, a.display_name, count(*)::bigint AS play_count \
         FROM listening_event le \
         JOIN track t ON t.id = le.track_id AND t.retired_at IS NULL \
         JOIN LATERAL ( \
             SELECT r2.main_artist_id \
             FROM release_membership m2 \
             JOIN release r2 ON r2.id = m2.release_id AND r2.retired_at IS NULL \
             WHERE m2.id = le.membership_id \
                OR (le.membership_id IS NULL AND m2.track_id = le.track_id) \
             ORDER BY (m2.id = le.membership_id) DESC NULLS LAST, m2.id ASC \
             LIMIT 1 \
         ) rel ON true \
         JOIN artist a ON a.id = rel.main_artist_id AND a.retired_at IS NULL AND a.kind <> 'system' \
         WHERE le.qualification = 'qualified' \
         GROUP BY a.id \
         ORDER BY play_count DESC, a.display_name ASC \
         LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    let most_played_release: Option<(Uuid, String, Uuid, String, i32, i64)> = sqlx::query_as(
        "SELECT r.public_id, r.title, a.public_id, a.display_name, r.original_year::integer, \
                count(*)::bigint AS play_count \
         FROM listening_event le \
         JOIN track t ON t.id = le.track_id AND t.retired_at IS NULL \
         JOIN LATERAL ( \
             SELECT r2.id AS release_id \
             FROM release_membership m2 \
             JOIN release r2 ON r2.id = m2.release_id AND r2.retired_at IS NULL \
             WHERE m2.id = le.membership_id \
                OR (le.membership_id IS NULL AND m2.track_id = le.track_id) \
             ORDER BY (m2.id = le.membership_id) DESC NULLS LAST, m2.id ASC \
             LIMIT 1 \
         ) rel ON true \
         JOIN release r ON r.id = rel.release_id \
         JOIN artist a ON a.id = r.main_artist_id \
         WHERE le.qualification = 'qualified' \
         GROUP BY r.id, a.id \
         ORDER BY play_count DESC, r.title ASC \
         LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    let most_played_track: Option<TrackHighlightRow> = sqlx::query_as(
        "SELECT t.public_id, t.title, count(*)::bigint AS play_count, \
                rel.release_id, rel.release_title, rel.artist_id, rel.artist_name \
         FROM listening_event le \
         JOIN track t ON t.id = le.track_id AND t.retired_at IS NULL \
         LEFT JOIN LATERAL ( \
             SELECT r2.public_id AS release_id, r2.title AS release_title, \
                    a2.public_id AS artist_id, a2.display_name AS artist_name \
             FROM release_membership m2 \
             JOIN release r2 ON r2.id = m2.release_id AND r2.retired_at IS NULL \
             JOIN artist a2 ON a2.id = r2.main_artist_id \
             WHERE m2.track_id = t.id \
             ORDER BY r2.original_year ASC, m2.id ASC \
             LIMIT 1 \
         ) rel ON true \
         WHERE le.qualification = 'qualified' \
         GROUP BY t.id, rel.release_id, rel.release_title, rel.artist_id, rel.artist_name \
         ORDER BY play_count DESC, t.title ASC \
         LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    let generated_at: String = sqlx::query_scalar(
        "SELECT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')",
    )
    .fetch_one(pool)
    .await?;

    Ok(HighlightsReport {
        artist_most_releases: artist_most_releases.map(
            |(artist_id, artist_name, release_count, track_count)| ArtistHighlight {
                artist_id: artist_id.hyphenated().to_string(),
                artist_name,
                release_count,
                track_count,
                play_count: 0,
            },
        ),
        artist_most_tracks: artist_most_tracks.map(
            |(artist_id, artist_name, release_count, track_count)| ArtistHighlight {
                artist_id: artist_id.hyphenated().to_string(),
                artist_name,
                release_count,
                track_count,
                play_count: 0,
            },
        ),
        release_most_tracks: release_most_tracks.map(
            |(
                release_id,
                release_title,
                artist_id,
                artist_name,
                original_year,
                track_count,
                total_duration_ms,
            )| ReleaseHighlight {
                release_id: release_id.hyphenated().to_string(),
                release_title,
                artist_id: artist_id.hyphenated().to_string(),
                artist_name,
                original_year,
                track_count,
                total_duration_ms,
                play_count: 0,
            },
        ),
        longest_release: longest_release.map(
            |(
                release_id,
                release_title,
                artist_id,
                artist_name,
                original_year,
                track_count,
                total_duration_ms,
            )| ReleaseHighlight {
                release_id: release_id.hyphenated().to_string(),
                release_title,
                artist_id: artist_id.hyphenated().to_string(),
                artist_name,
                original_year,
                track_count,
                total_duration_ms,
                play_count: 0,
            },
        ),
        longest_track: longest_track.map(
            |(
                track_id,
                track_title,
                duration_ms,
                release_id,
                release_title,
                artist_id,
                artist_name,
            )| TrackHighlight {
                track_id: track_id.hyphenated().to_string(),
                track_title,
                release_id: release_id.map(|id| id.hyphenated().to_string()),
                release_title,
                artist_id: artist_id.map(|id| id.hyphenated().to_string()),
                artist_name,
                duration_ms,
                play_count: 0,
            },
        ),
        oldest_release: oldest_release.map(
            |(release_id, release_title, artist_id, artist_name, original_year, track_count)| {
                ReleaseHighlight {
                    release_id: release_id.hyphenated().to_string(),
                    release_title,
                    artist_id: artist_id.hyphenated().to_string(),
                    artist_name,
                    original_year,
                    track_count,
                    total_duration_ms: 0,
                    play_count: 0,
                }
            },
        ),
        newest_release: newest_release.map(
            |(release_id, release_title, artist_id, artist_name, original_year, track_count)| {
                ReleaseHighlight {
                    release_id: release_id.hyphenated().to_string(),
                    release_title,
                    artist_id: artist_id.hyphenated().to_string(),
                    artist_name,
                    original_year,
                    track_count,
                    total_duration_ms: 0,
                    play_count: 0,
                }
            },
        ),
        most_played_artist: most_played_artist.map(|(artist_id, artist_name, play_count)| {
            ArtistHighlight {
                artist_id: artist_id.hyphenated().to_string(),
                artist_name,
                release_count: 0,
                track_count: 0,
                play_count,
            }
        }),
        most_played_release: most_played_release.map(
            |(release_id, release_title, artist_id, artist_name, original_year, play_count)| {
                ReleaseHighlight {
                    release_id: release_id.hyphenated().to_string(),
                    release_title,
                    artist_id: artist_id.hyphenated().to_string(),
                    artist_name,
                    original_year,
                    track_count: 0,
                    total_duration_ms: 0,
                    play_count,
                }
            },
        ),
        most_played_track: most_played_track.map(
            |(
                track_id,
                track_title,
                play_count,
                release_id,
                release_title,
                artist_id,
                artist_name,
            )| TrackHighlight {
                track_id: track_id.hyphenated().to_string(),
                track_title,
                release_id: release_id.map(|id| id.hyphenated().to_string()),
                release_title,
                artist_id: artist_id.map(|id| id.hyphenated().to_string()),
                artist_name,
                duration_ms: 0,
                play_count,
            },
        ),
        generated_at,
    })
}
