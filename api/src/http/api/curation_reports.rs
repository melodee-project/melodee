//! Curation reports, Acclaim explanation, membership cards and repair routes.
//!
//! Reads accept the Curation read policy; mutations use the write policy. All
//! numeric Acclaim output comes from stored exact micro-points.

use std::collections::{HashMap, HashSet};

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use serde::{Deserialize, Serialize};
use sqlx::types::Uuid;
use sqlx::{AssertSqlSafe, PgPool, Row};

use super::curations::{authorized, read_api, report_api, write_api};
use super::{ApiError, Authenticated, path_id};
use crate::http::AppState;

fn sql_err(error: sqlx::Error) -> ApiError {
    ApiError::from_store(crate::store::StoreError::Database(error))
}

fn params(pairs: &[(String, String)], name: &str) -> Vec<String> {
    pairs
        .iter()
        .filter(|(key, _)| key == name)
        .flat_map(|(_, value)| {
            value
                .split(',')
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect()
}

fn param<'a>(pairs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

fn bool_param(pairs: &[(String, String)], name: &str) -> Result<bool, ApiError> {
    match param(pairs, name) {
        Some("true" | "1" | "yes") => Ok(true),
        None | Some("false" | "0" | "no") => Ok(false),
        Some(_) => Err(ApiError::bad_request(
            "invalid_query",
            format!("{name} must be true or false"),
        )),
    }
}

fn limit_param(pairs: &[(String, String)], default: i64, max: i64) -> Result<i64, ApiError> {
    match param(pairs, "limit") {
        None => Ok(default),
        Some(value) => value
            .parse::<i64>()
            .ok()
            .filter(|value| (1..=max).contains(value))
            .ok_or_else(|| {
                ApiError::bad_request("invalid_limit", format!("limit must be 1..{max}"))
            }),
    }
}

fn generation_sql() -> &'static str {
    "SELECT id, public_id::text AS public_id, profile_version \
     FROM curation_score_generation WHERE status = 'active' ORDER BY id DESC LIMIT 1"
}

async fn active_generation(pool: &PgPool) -> Result<Option<(i64, String, String)>, ApiError> {
    let row = sqlx::query(generation_sql())
        .fetch_optional(pool)
        .await
        .map_err(sql_err)?;
    Ok(row.map(|row| {
        (
            row.get("id"),
            row.get("public_id"),
            row.get("profile_version"),
        )
    }))
}

const STATUS_SQL: &str = "\
CASE \
 WHEN EXISTS (SELECT 1 FROM curation_collection_observation o JOIN curation c ON c.id=o.curation_id \
   WHERE o.reference_id=r.id AND o.edition_id=c.active_edition_id AND c.state='active' AND o.state='in_library') THEN 'in_library' \
 WHEN EXISTS (SELECT 1 FROM curation_collection_observation o JOIN curation c ON c.id=o.curation_id \
   WHERE o.reference_id=r.id AND o.edition_id=c.active_edition_id AND c.state='active' AND o.state='partial') THEN 'partial' \
 WHEN EXISTS (SELECT 1 FROM curation_collection_observation o JOIN curation c ON c.id=o.curation_id \
   WHERE o.reference_id=r.id AND o.edition_id=c.active_edition_id AND c.state='active' AND o.state='unavailable') THEN 'unavailable' \
 WHEN EXISTS (SELECT 1 FROM curation_collection_observation o JOIN curation c ON c.id=o.curation_id \
   WHERE o.reference_id=r.id AND o.edition_id=c.active_edition_id AND c.state='active' AND o.state='unresolved') THEN 'unresolved' \
 WHEN EXISTS (SELECT 1 FROM curation_collection_observation o JOIN curation c ON c.id=o.curation_id \
   WHERE o.reference_id=r.id AND o.edition_id=c.active_edition_id AND c.state='active' AND o.state='ambiguous') THEN 'ambiguous' \
 ELSE 'missing' END";

const MISSING_SQL: &str = "\
EXISTS (SELECT 1 FROM curation_collection_observation o JOIN curation c ON c.id=o.curation_id \
 WHERE o.reference_id=r.id AND o.edition_id=c.active_edition_id AND c.state='active' AND o.state='missing')";

/// One ranked Acclaim row.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AcclaimItem {
    /// Reference public id.
    pub reference_id: String,
    /// Preferred Artist credit.
    pub artist: String,
    /// Release title.
    pub title: String,
    /// Verified original year, when known.
    pub year: Option<i16>,
    /// Exact score in micro-points as a decimal string.
    pub score_micros: String,
    /// Six-decimal score.
    pub score: String,
    /// Two-decimal display score.
    pub display_score: String,
    /// Competition rank, absent when unscored.
    pub rank: Option<i32>,
    /// Distinct active Curation memberships.
    pub curation_count: i64,
    /// Eligible scored memberships.
    pub scoring_count: i64,
    /// Distinct source publishers.
    pub publisher_count: i64,
    /// Number of first-place memberships.
    pub first_places: i64,
    /// Number of top-ten memberships.
    pub top_ten_count: i64,
    /// Best known eligible rank.
    pub best_rank: Option<i32>,
    /// Effective collection status.
    pub status: String,
    /// Explainable distinctions for this row.
    pub accolades: Vec<String>,
}

/// Acclaim report envelope.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AcclaimReport {
    /// Active score generation.
    pub generation_id: String,
    /// Scoring profile version.
    pub profile_version: String,
    /// `global` or `selected`.
    pub score_scope: String,
    /// Cohort size used for percentage distinctions.
    pub cohort_size: i64,
    /// Total matching references before the page limit.
    pub total: i64,
    /// Whether boundary ties were included.
    pub include_boundary_ties: bool,
    /// Rows.
    pub items: Vec<AcclaimItem>,
}

fn acclaim_item(row: &sqlx::postgres::PgRow, rank: Option<i32>, cohort_size: i64) -> AcclaimItem {
    let score_micros: i64 = row.get("score_micros");
    let mut accolades = Vec::new();
    let first_places: i64 = row.get("first_places");
    let top_ten_count: i64 = row.get("top_ten_count");
    if first_places > 0 {
        accolades.push("First place".to_owned());
    }
    if top_ten_count > 0 {
        accolades.push("Top 10".to_owned());
    }
    if let Some(rank) = rank
        && cohort_size >= 100
        && melodee_domain::acclaim::qualifies_for_top_percent(
            u32::try_from(rank).unwrap_or(0),
            u32::try_from(cohort_size).unwrap_or(0),
        )
    {
        accolades.push("Top 1%".to_owned());
    }
    AcclaimItem {
        reference_id: row.get("reference_id"),
        artist: row.get("preferred_artist"),
        title: row.get("title"),
        year: row.get("original_year"),
        score_micros: score_micros.to_string(),
        score: melodee_domain::acclaim::format_micros(score_micros),
        display_score: melodee_domain::acclaim::format_two_decimals(score_micros),
        rank,
        curation_count: row.get("curation_count"),
        scoring_count: row.get("scoring_count"),
        publisher_count: row.get("publisher_count"),
        first_places,
        top_ten_count,
        best_rank: row.get("best_rank"),
        status: row.get("status"),
        accolades,
    }
}

fn sort_items(items: &mut [AcclaimItem]) {
    items.sort_by(|left, right| {
        left.rank
            .unwrap_or(i32::MAX)
            .cmp(&right.rank.unwrap_or(i32::MAX))
            .then_with(|| right.score_micros.len().cmp(&left.score_micros.len()))
            .then_with(|| right.score_micros.cmp(&left.score_micros))
            .then_with(|| right.curation_count.cmp(&left.curation_count))
            .then_with(|| {
                left.best_rank
                    .unwrap_or(i32::MAX)
                    .cmp(&right.best_rank.unwrap_or(i32::MAX))
            })
            .then_with(|| left.reference_id.cmp(&right.reference_id))
    });
}

fn boundary_extend(mut items: Vec<AcclaimItem>, limit: usize, include: bool) -> Vec<AcclaimItem> {
    if items.len() <= limit {
        return items;
    }
    if !include {
        items.truncate(limit);
        return items;
    }
    let boundary = items[limit - 1].score_micros.clone();
    items
        .into_iter()
        .enumerate()
        .filter(|(index, item)| *index < limit || item.score_micros == boundary)
        .map(|(_, item)| item)
        .collect()
}

/// `GET /api/v1/admin/reports/acclaim`
#[allow(clippy::too_many_lines)]
pub async fn acclaim(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(pairs): Query<Vec<(String, String)>>,
) -> Result<Json<AcclaimReport>, ApiError> {
    let api = report_api(&state, &authenticated).await?;
    let generation = active_generation(api.pool())
        .await?
        .ok_or_else(|| ApiError::not_found("score generation"))?;
    let (generation_id, generation_public_id, profile_version) = generation;
    let scope = param(&pairs, "scoreScope").unwrap_or("global");
    if !matches!(scope, "global" | "selected") {
        return Err(ApiError::bad_request(
            "invalid_scope",
            "scoreScope must be global or selected",
        ));
    }
    let selected_values = params(&pairs, "curationId");
    let mut selected = Vec::new();
    for value in &selected_values {
        let id = path_id::<melodee_domain::public_id::kind::Curation>(value, "curation")?;
        selected.push(id.as_uuid());
    }
    if scope == "selected" && selected.is_empty() {
        return Err(ApiError::bad_request(
            "missing_curation",
            "selected scoring requires at least one curationId",
        ));
    }
    let genre = param(&pairs, "genre")
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let missing = bool_param(&pairs, "missing")?;
    let include_boundary = bool_param(&pairs, "includeBoundaryTies")?;
    let min_support = param(&pairs, "minSupport")
        .map(str::parse::<i64>)
        .transpose()
        .ok()
        .flatten()
        .unwrap_or(0)
        .max(0);
    let limit = usize::try_from(limit_param(&pairs, 10, 100)?).unwrap_or(10);

    let (mut items, total) = if scope == "global" {
        let limit_clause = if include_boundary {
            String::new()
        } else {
            format!(" LIMIT {limit}")
        };
        let sql = format!(
            "SELECT r.public_id::text AS reference_id, r.preferred_artist, r.title, r.original_year, \
                    gs.score_micros, gs.rank, gs.curation_count::bigint AS curation_count, \
                    gs.scoring_count::bigint AS scoring_count, gs.publisher_count::bigint AS publisher_count, \
                    gs.first_places::bigint AS first_places, gs.top_ten_count::bigint AS top_ten_count, gs.best_rank, \
                    ({STATUS_SQL}) AS status \
             FROM curation_global_summary gs JOIN curation_reference r ON r.id = gs.reference_id \
             WHERE gs.generation_id = $1 AND gs.score_micros > 0 \
               AND (cardinality($2::uuid[]) = 0 OR EXISTS ( \
                    SELECT 1 FROM curation_contribution cc JOIN curation c ON c.id = cc.curation_id \
                    WHERE cc.generation_id = gs.generation_id AND cc.reference_id = gs.reference_id \
                      AND c.public_id = ANY($2::uuid[]))) \
               AND ($3::text IS NULL OR EXISTS ( \
                    SELECT 1 FROM curation_contribution cc JOIN curation c ON c.id = cc.curation_id \
                    WHERE cc.generation_id = gs.generation_id AND cc.reference_id = gs.reference_id \
                      AND lower(c.genre) = lower($3))) \
               AND (NOT $4 OR ({MISSING_SQL})) \
               AND gs.curation_count >= $5 \
             ORDER BY gs.rank ASC NULLS LAST, gs.score_micros DESC, gs.curation_count DESC, \
                      gs.best_rank ASC NULLS LAST, r.public_id{limit_clause}"
        );
        let count_sql = format!(
            "SELECT count(*)::bigint FROM curation_global_summary gs \
             JOIN curation_reference r ON r.id = gs.reference_id \
             WHERE gs.generation_id = $1 AND gs.score_micros > 0 \
               AND (cardinality($2::uuid[]) = 0 OR EXISTS ( \
                    SELECT 1 FROM curation_contribution cc JOIN curation c ON c.id = cc.curation_id \
                    WHERE cc.generation_id = gs.generation_id AND cc.reference_id = gs.reference_id \
                      AND c.public_id = ANY($2::uuid[]))) \
               AND ($3::text IS NULL OR EXISTS ( \
                    SELECT 1 FROM curation_contribution cc JOIN curation c ON c.id = cc.curation_id \
                    WHERE cc.generation_id = gs.generation_id AND cc.reference_id = gs.reference_id \
                      AND lower(c.genre) = lower($3))) \
               AND (NOT $4 OR ({MISSING_SQL})) \
               AND gs.curation_count >= $5"
        );
        let total: i64 = if selected.is_empty() && genre.is_none() && !missing && min_support == 0 {
            sqlx::query_scalar(
                "SELECT count(*)::bigint FROM curation_global_summary \
                 WHERE generation_id = $1 AND score_micros > 0",
            )
            .bind(generation_id)
            .fetch_one(api.pool())
            .await
            .map_err(sql_err)?
        } else {
            sqlx::query_scalar(AssertSqlSafe(count_sql))
                .bind(generation_id)
                .bind(&selected)
                .bind(genre)
                .bind(missing)
                .bind(min_support)
                .fetch_one(api.pool())
                .await
                .map_err(sql_err)?
        };
        let items = sqlx::query(AssertSqlSafe(sql))
            .bind(generation_id)
            .bind(&selected)
            .bind(genre)
            .bind(missing)
            .bind(min_support)
            .fetch_all(api.pool())
            .await
            .map_err(sql_err)?
            .iter()
            .map(|row| {
                let rank: Option<i32> = row.get("rank");
                acclaim_item(row, rank, 0)
            })
            .collect::<Vec<_>>();
        (items, total)
    } else {
        let sql = format!(
            "WITH agg AS ( \
                SELECT cc.reference_id, SUM(cc.score_micros)::bigint AS score_micros, \
                       COUNT(*)::bigint AS curation_count, \
                       COUNT(*) FILTER (WHERE cc.inclusion_state = 'scored')::bigint AS scoring_count, \
                       COUNT(DISTINCT cc.source_id)::bigint AS publisher_count, \
                       COUNT(*) FILTER (WHERE cc.inclusion_state = 'scored' AND cc.eligible_rank = 1)::bigint AS first_places, \
                       COUNT(*) FILTER (WHERE cc.inclusion_state = 'scored' AND cc.eligible_rank <= 10)::bigint AS top_ten_count, \
                       MIN(cc.eligible_rank) FILTER (WHERE cc.inclusion_state = 'scored') AS best_rank \
                FROM curation_contribution cc JOIN curation c ON c.id = cc.curation_id \
                WHERE cc.generation_id = $1 AND c.public_id = ANY($2::uuid[]) \
                GROUP BY cc.reference_id HAVING SUM(cc.score_micros) > 0 \
             ) \
             SELECT r.public_id::text AS reference_id, r.preferred_artist, r.title, r.original_year, \
                    agg.score_micros, agg.curation_count, agg.scoring_count, agg.publisher_count, \
                    agg.first_places, agg.top_ten_count, agg.best_rank, \
                    ({STATUS_SQL}) AS status, \
                    ({MISSING_SQL}) AS missing, \
                    ($3::text IS NULL OR EXISTS ( \
                        SELECT 1 FROM curation_contribution cc2 JOIN curation c2 ON c2.id = cc2.curation_id \
                        WHERE cc2.generation_id = $1 AND cc2.reference_id = r.id \
                          AND c2.public_id = ANY($2::uuid[]) AND lower(c2.genre) = lower($3))) AS genre_match \
             FROM agg JOIN curation_reference r ON r.id = agg.reference_id"
        );
        let rows = sqlx::query(AssertSqlSafe(sql))
            .bind(generation_id)
            .bind(&selected)
            .bind(genre)
            .fetch_all(api.pool())
            .await
            .map_err(sql_err)?;
        let mut rank_inputs = Vec::new();
        for row in &rows {
            let reference: String = row.get("reference_id");
            rank_inputs.push(melodee_domain::acclaim::RankInput {
                reference_id: Uuid::parse_str(&reference)
                    .map_err(|_| ApiError::internal("invalid reference identity"))?,
                score_micros: row.get("score_micros"),
                curation_count: u32::try_from(row.get::<i64, _>("curation_count")).unwrap_or(0),
                best_rank: row
                    .get::<Option<i32>, _>("best_rank")
                    .and_then(|value| u32::try_from(value).ok()),
            });
        }
        let ranks: HashMap<Uuid, u32> = melodee_domain::acclaim::competition_ranks(rank_inputs)
            .into_iter()
            .map(|row| (row.reference_id, row.rank))
            .collect();
        let items = rows
            .iter()
            .filter_map(|row| {
                let missing_flag: bool = row.get("missing");
                let genre_match: bool = row.get("genre_match");
                if (missing && !missing_flag)
                    || (genre.is_some() && !genre_match)
                    || row.get::<i64, _>("curation_count") < min_support
                {
                    return None;
                }
                let reference: String = row.get("reference_id");
                let reference_uuid = Uuid::parse_str(&reference).ok()?;
                let rank = ranks
                    .get(&reference_uuid)
                    .and_then(|value| i32::try_from(*value).ok());
                Some(acclaim_item(row, rank, 0))
            })
            .collect::<Vec<_>>();
        let total = i64::try_from(items.len()).unwrap_or(i64::MAX);
        (items, total)
    };
    sort_items(&mut items);
    let cohort_size = total;
    for item in &mut items {
        let rank = item.rank.unwrap_or(0);
        if rank > 0
            && cohort_size >= 100
            && melodee_domain::acclaim::qualifies_for_top_percent(
                u32::try_from(rank).unwrap_or(0),
                u32::try_from(cohort_size).unwrap_or(0),
            )
            && !item.accolades.iter().any(|value| value == "Top 1%")
        {
            item.accolades.push("Top 1%".to_owned());
        }
    }
    items = boundary_extend(items, limit, include_boundary);
    Ok(Json(AcclaimReport {
        generation_id: generation_public_id,
        profile_version,
        score_scope: scope.to_owned(),
        cohort_size,
        total,
        include_boundary_ties: include_boundary,
        items,
    }))
}

/// `GET /api/v1/admin/reports/acclaim/{reference_id}`
#[allow(clippy::too_many_lines)]
pub async fn explain(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(reference_id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = report_api(&state, &authenticated).await?;
    let reference =
        path_id::<melodee_domain::public_id::kind::CurationReference>(&reference_id, "reference")?;
    let generation = active_generation(api.pool())
        .await?
        .ok_or_else(|| ApiError::not_found("score generation"))?;
    let (generation_id, generation_public_id, profile_version) = generation;
    let summary = sqlx::query(
        "SELECT r.id, r.public_id::text AS reference_id, r.preferred_artist, r.title, r.original_year, \
                gs.score_micros, gs.rank, gs.curation_count::bigint AS curation_count, \
                gs.scoring_count::bigint AS scoring_count, gs.publisher_count::bigint AS publisher_count, \
                gs.first_places::bigint AS first_places, gs.top_ten_count::bigint AS top_ten_count, gs.best_rank \
         FROM curation_global_summary gs JOIN curation_reference r ON r.id = gs.reference_id \
         WHERE gs.generation_id = $1 AND r.public_id = $2",
    )
    .bind(generation_id)
    .bind(reference.as_uuid())
    .fetch_optional(api.pool())
    .await
    .map_err(sql_err)?
    .ok_or_else(|| ApiError::not_found("reference"))?;
    let reference_internal: i64 = summary.get("id");
    let contributions = sqlx::query(
        "SELECT c.public_id::text AS curation_id, c.title AS curation_title, \
                s.public_id::text AS source_id, s.display_name AS source_name, \
                e.public_id::text AS edition_id, e.edition_key, \
                cc.eligible_rank, cc.inclusion_state, cc.score_micros, cc.reason, \
                cc.curation_weight_scaled, cc.source_weight_scaled, \
                en.public_id::text AS entry_id, en.position, en.published_rank, en.tier \
         FROM curation_contribution cc \
         JOIN curation c ON c.id = cc.curation_id \
         JOIN curation_source s ON s.id = c.source_id \
         LEFT JOIN curation_entry en ON en.id = cc.entry_id \
         LEFT JOIN curation_edition e ON e.id = en.edition_id \
         WHERE cc.generation_id = $1 AND cc.reference_id = $2 \
         ORDER BY cc.score_micros DESC, c.title",
    )
    .bind(generation_id)
    .bind(reference_internal)
    .fetch_all(api.pool())
    .await
    .map_err(sql_err)?;
    let contribution_json: Vec<serde_json::Value> = contributions
        .iter()
        .map(|row| {
            let score_micros: i64 = row.get("score_micros");
            serde_json::json!({
                "curationId": row.get::<String, _>("curation_id"),
                "curationTitle": row.get::<String, _>("curation_title"),
                "sourceId": row.get::<String, _>("source_id"),
                "sourceName": row.get::<String, _>("source_name"),
                "editionId": row.get::<Option<String>, _>("edition_id"),
                "editionKey": row.get::<Option<String>, _>("edition_key"),
                "entryId": row.get::<Option<String>, _>("entry_id"),
                "position": row.get::<Option<i32>, _>("position"),
                "rank": row.get::<Option<i32>, _>("eligible_rank"),
                "publishedRank": row.get::<Option<i32>, _>("published_rank"),
                "tier": row.get::<Option<String>, _>("tier"),
                "inclusionState": row.get::<String, _>("inclusion_state"),
                "scoreMicros": score_micros.to_string(),
                "score": melodee_domain::acclaim::format_micros(score_micros),
                "curationWeight": weight_text(row.get("curation_weight_scaled")),
                "sourceWeight": weight_text(row.get("source_weight_scaled")),
                "reason": row.get::<Option<String>, _>("reason"),
            })
        })
        .collect();
    let rank: Option<i32> = summary.get("rank");
    let score_micros: i64 = summary.get("score_micros");
    let first_places: i64 = summary.get("first_places");
    let top_ten_count: i64 = summary.get("top_ten_count");
    let mut accolades = Vec::new();
    if first_places > 0 {
        accolades.push("First place");
    }
    if top_ten_count > 0 {
        accolades.push("Top 10");
    }
    Ok(Json(serde_json::json!({
        "referenceId": summary.get::<String, _>("reference_id"),
        "artist": summary.get::<String, _>("preferred_artist"),
        "title": summary.get::<String, _>("title"),
        "year": summary.get::<Option<i16>, _>("original_year"),
        "generationId": generation_public_id,
        "profileVersion": profile_version,
        "scoreMicros": score_micros.to_string(),
        "score": melodee_domain::acclaim::format_micros(score_micros),
        "displayScore": melodee_domain::acclaim::format_two_decimals(score_micros),
        "rank": rank,
        "curationCount": summary.get::<i64, _>("curation_count"),
        "scoringCount": summary.get::<i64, _>("scoring_count"),
        "publisherCount": summary.get::<i64, _>("publisher_count"),
        "firstPlaces": first_places,
        "topTenCount": top_ten_count,
        "bestRank": summary.get::<Option<i32>, _>("best_rank"),
        "accolades": accolades,
        "contributions": contribution_json,
    })))
}

fn weight_text(scaled: i32) -> String {
    melodee_domain::acclaim::Weight::from_scaled(u32::try_from(scaled).unwrap_or(0)).map_or_else(
        |_| "0.0000".to_owned(),
        |weight| {
            let value = weight.scaled();
            format!("{}.{:04}", value / 10_000, value % 10_000)
        },
    )
}

/// Membership card.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CurationCard {
    /// Curation public id.
    pub curation_id: String,
    /// Curation title.
    pub curation_title: String,
    /// Source public id.
    pub source_id: String,
    /// Source display name.
    pub source_name: String,
    /// Edition public id.
    pub edition_id: String,
    /// Edition key.
    pub edition_key: String,
    /// Entry public id.
    pub entry_id: String,
    /// Source position.
    pub position: i32,
    /// Published rank.
    pub rank: Option<i32>,
    /// Tier label.
    pub tier: Option<String>,
    /// Reference public id.
    pub reference_id: String,
    /// Catalog Release public id, when linked.
    pub release_id: Option<String>,
    /// Catalog Release title, when linked.
    pub release_title: Option<String>,
    /// Collection status.
    pub status: String,
    /// Shared preference.
    pub preference: String,
    /// Scored contribution.
    pub score_micros: Option<String>,
    /// Six-decimal contribution score.
    pub score: Option<String>,
    /// Two-decimal contribution score.
    pub display_score: Option<String>,
    /// Global Acclaim rank.
    pub global_rank: Option<i32>,
    /// Global Acclaim score.
    pub global_score: Option<String>,
    /// Whether the membership is from an active edition.
    pub historical: bool,
}

/// Membership card page.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurationCardPage {
    /// Total memberships before paging.
    pub total: i64,
    /// Whether more cards exist.
    pub has_more: bool,
    /// Cards.
    pub items: Vec<CurationCard>,
}

const CARD_SELECT: &str = "\
SELECT DISTINCT ON (c.id) c.public_id::text AS curation_id, c.title AS curation_title, \
       s.public_id::text AS source_id, s.display_name AS source_name, \
       e.public_id::text AS edition_id, e.edition_key, en.public_id::text AS entry_id, \
       en.position, en.published_rank, en.tier, r.public_id::text AS reference_id, \
       rel.public_id::text AS release_id, rel.title AS release_title, \
       COALESCE(o.state, 'missing') AS status, COALESCE(p.preference, 'neutral') AS preference, \
       cc.score_micros, gs.rank AS global_rank, gs.score_micros AS global_score_micros, \
       (e.id = c.active_edition_id AND c.state = 'active') AS historical \
FROM curation c \
JOIN curation_source s ON s.id = c.source_id \
JOIN curation_edition e ON e.curation_id = c.id \
JOIN curation_entry en ON en.edition_id = e.id AND en.excluded_reason IS NULL \
JOIN curation_entry_target t ON t.entry_id = en.id AND t.review_state IN ('confirmed', 'auto_linked') \
JOIN curation_reference r ON r.id = t.reference_id \
LEFT JOIN curation_catalog_link l ON l.reference_id = r.id \
LEFT JOIN release rel ON rel.id = l.release_id \
LEFT JOIN curation_collection_observation o ON o.curation_id = c.id AND o.edition_id = e.id AND o.reference_id = r.id \
LEFT JOIN curation_preference p ON p.reference_id = r.id \
LEFT JOIN curation_contribution cc ON cc.generation_id = $2 AND cc.curation_id = c.id AND cc.reference_id = r.id \
LEFT JOIN curation_global_summary gs ON gs.generation_id = $2 AND gs.reference_id = r.id";

fn card(row: &sqlx::postgres::PgRow) -> CurationCard {
    let score_micros: Option<i64> = row.get("score_micros");
    let global_score: Option<i64> = row.get("global_score_micros");
    CurationCard {
        curation_id: row.get("curation_id"),
        curation_title: row.get("curation_title"),
        source_id: row.get("source_id"),
        source_name: row.get("source_name"),
        edition_id: row.get("edition_id"),
        edition_key: row.get("edition_key"),
        entry_id: row.get("entry_id"),
        position: row.get("position"),
        rank: row.get("published_rank"),
        tier: row.get("tier"),
        reference_id: row.get("reference_id"),
        release_id: row.get("release_id"),
        release_title: row.get("release_title"),
        status: row.get("status"),
        preference: row.get("preference"),
        score_micros: score_micros.map(|value| value.to_string()),
        score: score_micros.map(melodee_domain::acclaim::format_micros),
        display_score: score_micros.map(melodee_domain::acclaim::format_two_decimals),
        global_rank: row.get("global_rank"),
        global_score: global_score.map(melodee_domain::acclaim::format_micros),
        historical: row.get("historical"),
    }
}

fn card_page(mut rows: Vec<CurationCard>, limit: i64) -> CurationCardPage {
    rows.sort_by(|left, right| {
        left.curation_title
            .cmp(&right.curation_title)
            .then_with(|| left.curation_id.cmp(&right.curation_id))
    });
    let total = i64::try_from(rows.len()).unwrap_or(i64::MAX);
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let has_more = rows.len() > limit;
    rows.truncate(limit);
    CurationCardPage {
        total,
        has_more,
        items: rows,
    }
}

async fn cards_for_release(
    pool: &PgPool,
    release: Uuid,
    generation: Option<i64>,
    include_historical: bool,
) -> Result<Vec<CurationCard>, ApiError> {
    let sql = format!(
        "{CARD_SELECT} \
         WHERE rel.public_id = $1 AND ($3 OR (c.state = 'active' AND e.id = c.active_edition_id)) \
         ORDER BY c.id, e.published_at DESC, en.position, t.subposition"
    );
    let rows = sqlx::query(AssertSqlSafe(sql))
        .bind(release)
        .bind(generation)
        .bind(include_historical)
        .fetch_all(pool)
        .await
        .map_err(sql_err)?;
    Ok(rows.iter().map(card).collect())
}

/// `GET /api/v1/admin/releases/{release_id}/curations`
pub async fn release_cards(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(release_id): Path<String>,
    Query(pairs): Query<Vec<(String, String)>>,
) -> Result<Json<CurationCardPage>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let release = path_id::<melodee_domain::public_id::kind::Release>(&release_id, "release")?;
    let generation = active_generation(api.pool()).await?.map(|(id, _, _)| id);
    let include_historical = bool_param(&pairs, "includeHistorical")?;
    let limit = limit_param(&pairs, 9, 1000)?;
    let exists: Option<i64> = sqlx::query_scalar("SELECT id FROM release WHERE public_id = $1")
        .bind(release.as_uuid())
        .fetch_optional(api.pool())
        .await
        .map_err(sql_err)?;
    if exists.is_none() {
        return Err(ApiError::not_found("release"));
    }
    let rows = cards_for_release(
        api.pool(),
        release.as_uuid(),
        generation,
        include_historical,
    )
    .await?;
    Ok(Json(card_page(rows, limit)))
}

/// `GET /api/v1/admin/curation-references/{reference_id}/curations`
pub async fn reference_cards(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(reference_id): Path<String>,
    Query(pairs): Query<Vec<(String, String)>>,
) -> Result<Json<CurationCardPage>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let reference =
        path_id::<melodee_domain::public_id::kind::CurationReference>(&reference_id, "reference")?;
    let generation = active_generation(api.pool()).await?.map(|(id, _, _)| id);
    let include_historical = bool_param(&pairs, "includeHistorical")?;
    let limit = limit_param(&pairs, 9, 1000)?;
    let sql = format!(
        "{CARD_SELECT} \
         WHERE r.public_id = $1 AND ($3 OR (c.state = 'active' AND e.id = c.active_edition_id)) \
         ORDER BY c.id, e.published_at DESC, en.position, t.subposition"
    );
    let rows = sqlx::query(AssertSqlSafe(sql))
        .bind(reference.as_uuid())
        .bind(generation)
        .bind(include_historical)
        .fetch_all(api.pool())
        .await
        .map_err(sql_err)?;
    Ok(Json(card_page(rows.iter().map(card).collect(), limit)))
}

/// `GET /api/v1/admin/artists/{artist_id}/curations`
pub async fn artist_cards(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(artist_id): Path<String>,
    Query(pairs): Query<Vec<(String, String)>>,
) -> Result<Json<CurationCardPage>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let artist = path_id::<melodee_domain::public_id::kind::Artist>(&artist_id, "artist")?;
    let generation = active_generation(api.pool()).await?.map(|(id, _, _)| id);
    let include_historical = bool_param(&pairs, "includeHistorical")?;
    let limit = limit_param(&pairs, 9, 1000)?;
    let sql = format!(
        "{CARD_SELECT} \
         WHERE (r.canonical_artist_id = (SELECT id FROM artist WHERE public_id = $1) \
                OR rel.main_artist_id = (SELECT id FROM artist WHERE public_id = $1)) \
           AND ($3 OR (c.state = 'active' AND e.id = c.active_edition_id)) \
         ORDER BY c.id, e.published_at DESC, en.position, t.subposition"
    );
    let rows = sqlx::query(AssertSqlSafe(sql))
        .bind(artist.as_uuid())
        .bind(generation)
        .bind(include_historical)
        .fetch_all(api.pool())
        .await
        .map_err(sql_err)?;
    Ok(Json(card_page(rows.iter().map(card).collect(), limit)))
}

// Extended reports, saved views, planner and repair are implemented below.

/// Overview counts.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    /// Active Curations.
    pub active_curations: i64,
    /// Distinct recognized references with active requirements.
    pub distinct_releases: i64,
    /// References whose active requirements are all in library.
    pub fully_satisfied: i64,
    /// References with at least one non-satisfied requirement.
    pub outstanding: i64,
    /// Confirmed targets still awaiting identity review.
    pub pending_identities: i64,
    /// Active Curations with no remaining gaps.
    pub completed_curations: i64,
    /// Unfulfilled Wanted preferences.
    pub wanted: i64,
}

/// `GET /api/v1/admin/reports/curations/overview`
pub async fn overview(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Overview>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let active_curations = sqlx::query_scalar::<_, i64>(
        "SELECT count(*)::bigint FROM curation WHERE state = 'active'",
    )
    .fetch_one(api.pool())
    .await
    .map_err(sql_err)?;
    let distinct_releases = sqlx::query_scalar::<_, i64>(
        "SELECT count(DISTINCT t.reference_id)::bigint FROM curation_entry_target t \
         JOIN curation_entry en ON en.id = t.entry_id JOIN curation_edition ed ON ed.id = en.edition_id \
         JOIN curation c ON c.id = ed.curation_id \
         WHERE t.review_state IN ('confirmed', 'auto_linked') AND en.excluded_reason IS NULL \
           AND c.state = 'active' AND en.edition_id = c.active_edition_id",
    )
    .fetch_one(api.pool())
    .await
    .map_err(sql_err)?;
    let fully_satisfied = sqlx::query_scalar::<_, i64>(
        "SELECT count(*)::bigint FROM ( \
            SELECT t.reference_id FROM curation_entry_target t \
            JOIN curation_entry en ON en.id = t.entry_id JOIN curation_edition ed ON ed.id = en.edition_id \
            JOIN curation c ON c.id = ed.curation_id \
            LEFT JOIN curation_collection_observation o ON o.curation_id = c.id \
              AND o.edition_id = en.edition_id AND o.reference_id = t.reference_id \
            WHERE t.review_state IN ('confirmed', 'auto_linked') AND en.excluded_reason IS NULL \
              AND c.state = 'active' AND en.edition_id = c.active_edition_id \
            GROUP BY t.reference_id HAVING COALESCE(bool_and(o.state = 'in_library'), false) \
        ) q",
    )
    .fetch_one(api.pool())
    .await
    .map_err(sql_err)?;
    let pending_identities = sqlx::query_scalar::<_, i64>(
        "SELECT count(*)::bigint FROM curation_entry_target t \
         JOIN curation_entry en ON en.id = t.entry_id JOIN curation_edition ed ON ed.id = en.edition_id \
         JOIN curation c ON c.id = ed.curation_id \
         WHERE t.review_state IN ('unresolved', 'ambiguous') AND c.state = 'active' \
           AND en.edition_id = c.active_edition_id",
    )
    .fetch_one(api.pool())
    .await
    .map_err(sql_err)?;
    let completed_curations = sqlx::query_scalar::<_, i64>(
        "SELECT count(*)::bigint FROM curation c \
         WHERE c.state = 'active' AND c.active_edition_id IS NOT NULL \
           AND NOT EXISTS (SELECT 1 FROM curation_collection_observation o \
                WHERE o.curation_id = c.id AND o.edition_id = c.active_edition_id \
                  AND o.state IN ('missing', 'partial', 'unavailable')) \
           AND EXISTS (SELECT 1 FROM curation_entry_target t \
                JOIN curation_entry en ON en.id = t.entry_id \
                WHERE en.edition_id = c.active_edition_id \
                  AND t.review_state IN ('confirmed', 'auto_linked'))",
    )
    .fetch_one(api.pool())
    .await
    .map_err(sql_err)?;
    let wanted = sqlx::query_scalar::<_, i64>(
        "SELECT count(*)::bigint FROM curation_preference \
         WHERE preference = 'wanted' AND fulfilled_at IS NULL",
    )
    .fetch_one(api.pool())
    .await
    .map_err(sql_err)?;
    Ok(Json(Overview {
        active_curations,
        distinct_releases,
        fully_satisfied,
        outstanding: distinct_releases.saturating_sub(fully_satisfied),
        pending_identities,
        completed_curations,
        wanted,
    }))
}

/// Completion row.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletionRow {
    /// Curation public id.
    pub id: String,
    /// Title.
    pub title: String,
    /// Source id.
    pub source_id: String,
    /// Source name.
    pub source_name: String,
    /// Targets in the active edition.
    pub targets: i64,
    /// Available targets.
    pub in_library: i64,
    /// Partial targets.
    pub partial: i64,
    /// Missing targets.
    pub missing: i64,
    /// Unavailable targets.
    pub unavailable: i64,
    /// Unresolved targets.
    pub unresolved: i64,
    /// Ambiguous targets.
    pub ambiguous: i64,
    /// Targets explicitly ignored by preference.
    pub ignored: i64,
    /// Actual completion percent.
    pub actual_percent: Option<f64>,
    /// Adjusted completion percent including partial targets and excluding ignored.
    pub adjusted_percent: Option<f64>,
}

#[allow(clippy::cast_precision_loss)] // display-only percentage, not Acclaim arithmetic
fn percent(part: i64, total: i64) -> Option<f64> {
    if total <= 0 {
        None
    } else {
        Some((part as f64 * 100.0 / total as f64 * 10.0).round() / 10.0)
    }
}

/// `GET /api/v1/admin/reports/curations/completion`
pub async fn completion(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Vec<CompletionRow>>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let rows = super::curations::load_curations(api.pool(), None, None, Some("active"), None)
        .await
        .map_err(sql_err)?;
    Ok(Json(
        rows.into_iter()
            .map(|row| {
                let total = row.target_count;
                CompletionRow {
                    id: row.id,
                    title: row.title,
                    source_id: row.source_id,
                    source_name: row.source_name,
                    targets: total,
                    in_library: row.in_library,
                    partial: row.partial,
                    missing: row.missing,
                    unavailable: row.unavailable,
                    unresolved: row.unresolved,
                    ambiguous: row.ambiguous,
                    ignored: row.ignored,
                    actual_percent: percent(row.in_library, total),
                    adjusted_percent: percent(row.in_library + row.partial, total - row.ignored),
                }
            })
            .collect(),
    ))
}

/// Appearance row.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceRow {
    /// Reference public id.
    pub reference_id: String,
    /// Artist.
    pub artist: String,
    /// Release.
    pub title: String,
    /// Year.
    pub year: Option<i16>,
    /// Distinct active appearances.
    pub curation_count: i64,
    /// Distinct publishers.
    pub publisher_count: i64,
    /// Best known rank.
    pub best_rank: Option<i32>,
    /// Exact Acclaim.
    pub score_micros: String,
    /// Six-decimal Acclaim.
    pub score: String,
    /// Competition rank.
    pub rank: Option<i32>,
}

/// `GET /api/v1/admin/reports/curations/appearances`
pub async fn appearances(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(pairs): Query<Vec<(String, String)>>,
) -> Result<Json<Vec<AppearanceRow>>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let Some((generation_id, _, _)) = active_generation(api.pool()).await? else {
        return Ok(Json(Vec::new()));
    };
    let limit = limit_param(&pairs, 50, 500)?;
    let rows = sqlx::query(
        "SELECT r.public_id::text AS reference_id, r.preferred_artist, r.title, r.original_year, \
                gs.curation_count::bigint AS curation_count, gs.publisher_count::bigint AS publisher_count, \
                gs.best_rank, gs.score_micros, gs.rank \
         FROM curation_global_summary gs JOIN curation_reference r ON r.id = gs.reference_id \
         WHERE gs.generation_id = $1 \
         ORDER BY gs.curation_count DESC, gs.score_micros DESC, r.preferred_artist, r.title, r.id \
         LIMIT $2",
    )
    .bind(generation_id)
    .bind(limit)
    .fetch_all(api.pool())
    .await
    .map_err(sql_err)?;
    Ok(Json(
        rows.iter()
            .map(|row| {
                let score_micros: i64 = row.get("score_micros");
                AppearanceRow {
                    reference_id: row.get("reference_id"),
                    artist: row.get("preferred_artist"),
                    title: row.get("title"),
                    year: row.get("original_year"),
                    curation_count: row.get("curation_count"),
                    publisher_count: row.get("publisher_count"),
                    best_rank: row.get("best_rank"),
                    score_micros: score_micros.to_string(),
                    score: melodee_domain::acclaim::format_micros(score_micros),
                    rank: row.get("rank"),
                }
            })
            .collect(),
    ))
}

/// Missing Artist row.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingArtistRow {
    /// Preferred Artist text.
    pub artist: String,
    /// Distinct missing Releases.
    pub missing_releases: i64,
    /// Best missing Release Acclaim in micro-points.
    pub best_score_micros: String,
}

/// `GET /api/v1/admin/reports/curations/missing-artists`
pub async fn missing_artists(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Vec<MissingArtistRow>>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let generation = active_generation(api.pool()).await?.map(|(id, _, _)| id);
    let rows = sqlx::query(
        "SELECT r.preferred_artist, count(DISTINCT r.id)::bigint AS missing_releases, \
                COALESCE(max(gs.score_micros), 0)::bigint AS best_score_micros \
         FROM curation_reference r \
         JOIN curation_collection_observation o ON o.reference_id = r.id AND o.state = 'missing' \
         JOIN curation c ON c.id = o.curation_id AND c.state = 'active' AND c.active_edition_id = o.edition_id \
         LEFT JOIN curation_global_summary gs ON gs.generation_id = $1 AND gs.reference_id = r.id \
         WHERE r.canonical_artist_id IS NULL AND r.retired_at IS NULL \
         GROUP BY r.artist_key, r.preferred_artist \
         ORDER BY missing_releases DESC, best_score_micros DESC, r.preferred_artist",
    )
    .bind(generation)
    .fetch_all(api.pool())
    .await
    .map_err(sql_err)?;
    Ok(Json(
        rows.iter()
            .map(|row| {
                let best: i64 = row.get("best_score_micros");
                MissingArtistRow {
                    artist: row.get("preferred_artist"),
                    missing_releases: row.get("missing_releases"),
                    best_score_micros: best.to_string(),
                }
            })
            .collect(),
    ))
}

/// By-Artist row.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ByArtistRow {
    /// Canonical Artist public id, when matched.
    pub artist_id: Option<String>,
    /// Artist label.
    pub artist: String,
    /// Distinct Releases.
    pub releases: i64,
    /// Total Acclaim in micro-points.
    pub total_score_micros: String,
    /// Mean Acclaim in micro-points.
    pub mean_score_micros: String,
    /// Peak Acclaim in micro-points.
    pub peak_score_micros: String,
}

/// `GET /api/v1/admin/reports/curations/by-artist`
pub async fn by_artist(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Vec<ByArtistRow>>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let Some((generation_id, _, _)) = active_generation(api.pool()).await? else {
        return Ok(Json(Vec::new()));
    };
    let rows = sqlx::query(
        "SELECT a.public_id::text AS artist_id, COALESCE(a.display_name, r.preferred_artist) AS artist, \
                count(DISTINCT r.id)::bigint AS releases, \
                COALESCE(sum(gs.score_micros), 0)::bigint AS total_score_micros, \
                COALESCE(avg(gs.score_micros), 0)::bigint AS mean_score_micros, \
                COALESCE(max(gs.score_micros), 0)::bigint AS peak_score_micros \
         FROM curation_global_summary gs JOIN curation_reference r ON r.id = gs.reference_id \
         LEFT JOIN artist a ON a.id = r.canonical_artist_id \
         WHERE gs.generation_id = $1 \
         GROUP BY a.id, a.display_name, r.preferred_artist \
         ORDER BY total_score_micros DESC, artist",
    )
    .bind(generation_id)
    .fetch_all(api.pool())
    .await
    .map_err(sql_err)?;
    Ok(Json(
        rows.iter()
            .map(|row| ByArtistRow {
                artist_id: row.get("artist_id"),
                artist: row.get("artist"),
                releases: row.get("releases"),
                total_score_micros: row.get::<i64, _>("total_score_micros").to_string(),
                mean_score_micros: row.get::<i64, _>("mean_score_micros").to_string(),
                peak_score_micros: row.get::<i64, _>("peak_score_micros").to_string(),
            })
            .collect(),
    ))
}

/// Decade/genre row.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecadeGenreRow {
    /// Decade start year; absent for unknown years.
    pub decade: Option<i16>,
    /// Genre, absent when unknown.
    pub genre: Option<String>,
    /// Distinct Releases.
    pub releases: i64,
    /// Median Release Acclaim in micro-points.
    pub median_score_micros: String,
    /// Releases with at least one in-library membership.
    pub in_library: i64,
}

/// `GET /api/v1/admin/reports/curations/decade-genre`
pub async fn decade_genre(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Vec<DecadeGenreRow>>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let Some((generation_id, _, _)) = active_generation(api.pool()).await? else {
        return Ok(Json(Vec::new()));
    };
    let rows = sqlx::query(
        "SELECT CASE WHEN r.original_year IS NULL THEN NULL \
                     ELSE ((r.original_year / 10) * 10)::smallint END AS decade, c.genre, \
                count(DISTINCT r.id)::bigint AS releases, \
                COALESCE(percentile_cont(0.5) WITHIN GROUP (ORDER BY gs.score_micros), 0)::bigint AS median_score_micros, \
                count(DISTINCT r.id) FILTER (WHERE EXISTS ( \
                    SELECT 1 FROM curation_collection_observation o \
                    WHERE o.reference_id = r.id AND o.state = 'in_library'))::bigint AS in_library \
         FROM curation_contribution cc \
         JOIN curation c ON c.id = cc.curation_id \
         JOIN curation_reference r ON r.id = cc.reference_id \
         JOIN curation_global_summary gs ON gs.generation_id = cc.generation_id AND gs.reference_id = r.id \
         WHERE cc.generation_id = $1 \
         GROUP BY decade, c.genre \
         ORDER BY decade NULLS LAST, c.genre NULLS LAST",
    )
    .bind(generation_id)
    .fetch_all(api.pool())
    .await
    .map_err(sql_err)?;
    Ok(Json(
        rows.iter()
            .map(|row| DecadeGenreRow {
                decade: row.get("decade"),
                genre: row.get("genre"),
                releases: row.get("releases"),
                median_score_micros: row.get::<i64, _>("median_score_micros").to_string(),
                in_library: row.get("in_library"),
            })
            .collect(),
    ))
}

/// Overlap pair.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlapRow {
    /// Left Curation public id.
    pub left_id: String,
    /// Left Curation title.
    pub left_title: String,
    /// Right Curation public id.
    pub right_id: String,
    /// Right Curation title.
    pub right_title: String,
    /// Shared references.
    pub intersection: i64,
    /// Union references.
    pub union: i64,
    /// Jaccard similarity; absent when the union is empty.
    pub jaccard: Option<f64>,
}

/// `GET /api/v1/admin/reports/curations/overlap`
#[allow(clippy::cast_precision_loss)] // display-only Jaccard ratio, not Acclaim arithmetic
pub async fn overlap(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Vec<OverlapRow>>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let rows = sqlx::query(
        "SELECT c.public_id::text AS id, c.title, \
                COALESCE(array_agg(DISTINCT t.reference_id) FILTER (WHERE t.reference_id IS NOT NULL), '{}') AS refs \
         FROM curation c \
         JOIN curation_edition e ON e.id = c.active_edition_id \
         JOIN curation_entry en ON en.edition_id = e.id AND en.excluded_reason IS NULL \
         JOIN curation_entry_target t ON t.entry_id = en.id AND t.review_state IN ('confirmed', 'auto_linked') \
         WHERE c.state = 'active' \
         GROUP BY c.id, c.public_id, c.title \
         ORDER BY c.title, c.id",
    )
    .fetch_all(api.pool())
    .await
    .map_err(sql_err)?;
    let sets: Vec<(String, String, HashSet<i64>)> = rows
        .iter()
        .map(|row| {
            (
                row.get("id"),
                row.get("title"),
                row.get::<Vec<i64>, _>("refs").into_iter().collect(),
            )
        })
        .collect();
    let mut result = Vec::new();
    for left in 0..sets.len() {
        for right in (left + 1)..sets.len() {
            let intersection = sets[left].2.intersection(&sets[right].2).count();
            let union = sets[left].2.union(&sets[right].2).count();
            result.push(OverlapRow {
                left_id: sets[left].0.clone(),
                left_title: sets[left].1.clone(),
                right_id: sets[right].0.clone(),
                right_title: sets[right].1.clone(),
                intersection: i64::try_from(intersection).unwrap_or(i64::MAX),
                union: i64::try_from(union).unwrap_or(i64::MAX),
                jaccard: if union == 0 {
                    None
                } else {
                    Some(intersection as f64 / union as f64)
                },
            });
        }
    }
    Ok(Json(result))
}

/// Source analysis row.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceRow {
    /// Source public id.
    pub source_id: String,
    /// Display name.
    pub source_name: String,
    /// Source weight.
    pub weight: String,
    /// Active Curations.
    pub curations: i64,
    /// Contributions in the active generation.
    pub memberships: i64,
    /// Scored contributions.
    pub scored_memberships: i64,
    /// Contributed score in micro-points.
    pub score_micros: String,
    /// Share of contributed score, as a percent.
    pub score_share_percent: Option<f64>,
}

/// `GET /api/v1/admin/reports/curations/sources`
#[allow(clippy::cast_precision_loss)] // display-only score share, not Acclaim arithmetic
pub async fn sources(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Vec<SourceRow>>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let generation = active_generation(api.pool()).await?.map(|(id, _, _)| id);
    let rows = sqlx::query(
        "SELECT s.public_id::text AS source_id, s.display_name, s.weight_scaled, \
                count(DISTINCT c.id) FILTER (WHERE c.state = 'active')::bigint AS curations, \
                count(cc.id)::bigint AS memberships, \
                count(cc.id) FILTER (WHERE cc.inclusion_state = 'scored')::bigint AS scored_memberships, \
                COALESCE(sum(cc.score_micros), 0)::bigint AS score_micros \
         FROM curation_source s \
         LEFT JOIN curation c ON c.source_id = s.id \
         LEFT JOIN curation_contribution cc ON cc.curation_id = c.id AND cc.generation_id = $1 \
         WHERE s.archived_at IS NULL \
         GROUP BY s.id, s.public_id, s.display_name, s.weight_scaled \
         ORDER BY s.display_name",
    )
    .bind(generation)
    .fetch_all(api.pool())
    .await
    .map_err(sql_err)?;
    let total: i64 = rows
        .iter()
        .map(|row| row.get::<i64, _>("score_micros"))
        .sum();
    Ok(Json(
        rows.iter()
            .map(|row| {
                let score: i64 = row.get("score_micros");
                SourceRow {
                    source_id: row.get("source_id"),
                    source_name: row.get("display_name"),
                    weight: weight_text(row.get("weight_scaled")),
                    curations: row.get("curations"),
                    memberships: row.get("memberships"),
                    scored_memberships: row.get("scored_memberships"),
                    score_micros: score.to_string(),
                    score_share_percent: if total <= 0 {
                        None
                    } else {
                        Some((score as f64 * 100.0 / total as f64 * 10.0).round() / 10.0)
                    },
                }
            })
            .collect(),
    ))
}

/// Progress row.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressRow {
    /// Curation public id.
    pub curation_id: String,
    /// Title.
    pub title: String,
    /// Edition public id.
    pub edition_id: String,
    /// Day.
    pub day: String,
    /// Targets.
    pub target_count: i32,
    /// Available.
    pub available_count: i32,
    /// Partial.
    pub partial_count: i32,
    /// Missing.
    pub missing_count: i32,
    /// Unavailable.
    pub unavailable_count: i32,
    /// Wanted.
    pub wanted_count: i32,
}

/// Fulfillment event.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    /// Event kind.
    pub event_kind: String,
    /// Actor/cause.
    pub cause: Option<String>,
    /// Reference public id.
    pub reference_id: String,
    /// Artist.
    pub artist: String,
    /// Release.
    pub title: String,
    /// Day recorded.
    pub created_at: String,
}

/// `GET /api/v1/admin/reports/curations/progress`
pub async fn progress(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let rows = sqlx::query(
        "SELECT c.public_id::text AS curation_id, c.title, e.public_id::text AS edition_id, \
                p.day::text AS day, p.target_count, p.available_count, p.partial_count, \
                p.missing_count, p.unavailable_count, p.wanted_count \
         FROM curation_daily_progress p \
         JOIN curation c ON c.id = p.curation_id \
         JOIN curation_edition e ON e.id = p.edition_id \
         ORDER BY p.day DESC, c.title LIMIT 500",
    )
    .fetch_all(api.pool())
    .await
    .map_err(sql_err)?;
    let progress_json: Vec<ProgressRow> = rows
        .iter()
        .map(|row| ProgressRow {
            curation_id: row.get("curation_id"),
            title: row.get("title"),
            edition_id: row.get("edition_id"),
            day: row.get("day"),
            target_count: row.get("target_count"),
            available_count: row.get("available_count"),
            partial_count: row.get("partial_count"),
            missing_count: row.get("missing_count"),
            unavailable_count: row.get("unavailable_count"),
            wanted_count: row.get("wanted_count"),
        })
        .collect();
    let events = sqlx::query(
        "SELECT e.event_kind, e.cause, r.public_id::text AS reference_id, \
                r.preferred_artist, r.title, e.created_at::text AS created_at \
         FROM curation_fulfillment_event e JOIN curation_reference r ON r.id = e.reference_id \
         ORDER BY e.created_at DESC, e.id DESC LIMIT 200",
    )
    .fetch_all(api.pool())
    .await
    .map_err(sql_err)?;
    let events_json: Vec<ProgressEvent> = events
        .iter()
        .map(|row| ProgressEvent {
            event_kind: row.get("event_kind"),
            cause: row.get("cause"),
            reference_id: row.get("reference_id"),
            artist: row.get("preferred_artist"),
            title: row.get("title"),
            created_at: row.get("created_at"),
        })
        .collect();
    Ok(Json(serde_json::json!({
        "items": progress_json,
        "events": events_json,
    })))
}

/// Saved view request.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedViewRequest {
    /// View name.
    pub name: String,
    /// Surface identifier.
    pub surface: String,
    /// Saved filter/column/sort definition.
    pub definition: serde_json::Value,
}

/// Saved view.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedView {
    /// Public id.
    pub id: String,
    /// Name.
    pub name: String,
    /// Surface.
    pub surface: String,
    /// Definition.
    pub definition: serde_json::Value,
    /// Creation time.
    pub created_at: String,
    /// Update time.
    pub updated_at: String,
}

fn saved_view(row: &sqlx::postgres::PgRow) -> SavedView {
    SavedView {
        id: row.get("public_id"),
        name: row.get("name"),
        surface: row.get("surface"),
        definition: row.get("definition"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }
}

/// `GET /api/v1/admin/reports/curations/views`
pub async fn list_views(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Vec<SavedView>>, ApiError> {
    let api = report_api(&state, &authenticated).await?;
    let rows = sqlx::query(
        "SELECT public_id::text AS public_id, name, surface, definition, \
                created_at::text AS created_at, updated_at::text AS updated_at \
         FROM curation_saved_view WHERE account_id = $1 ORDER BY updated_at DESC, name",
    )
    .bind(authenticated.account_key)
    .fetch_all(api.pool())
    .await
    .map_err(sql_err)?;
    Ok(Json(rows.iter().map(saved_view).collect()))
}

/// `POST /api/v1/admin/reports/curations/views`
pub async fn create_view(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<SavedViewRequest>,
) -> Result<Json<SavedView>, ApiError> {
    let api = write_api(&state, &authenticated).await?;
    let name = body.name.trim();
    let surface = body.surface.trim();
    if name.is_empty() || surface.is_empty() {
        return Err(ApiError::bad_request(
            "invalid_view",
            "name and surface are required",
        ));
    }
    if name.chars().count() > 200 || surface.chars().count() > 100 {
        return Err(ApiError::bad_request(
            "invalid_view",
            "name or surface exceeds the accepted length",
        ));
    }
    let id = melodee_domain::public_id::PublicId::<
        melodee_domain::public_id::kind::CurationSavedView,
    >::generate()
    .as_uuid();
    let row = sqlx::query(
        "INSERT INTO curation_saved_view (public_id, account_id, name, surface, definition) \
         VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (account_id, surface, name) DO UPDATE \
         SET definition = EXCLUDED.definition, updated_at = now() \
         RETURNING public_id::text AS public_id, name, surface, definition, \
                   created_at::text AS created_at, updated_at::text AS updated_at",
    )
    .bind(id)
    .bind(authenticated.account_key)
    .bind(name)
    .bind(surface)
    .bind(&body.definition)
    .fetch_one(api.pool())
    .await
    .map_err(sql_err)?;
    Ok(Json(saved_view(&row)))
}

/// `DELETE /api/v1/admin/reports/curations/views/{view_id}`
pub async fn delete_view(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(view_id): Path<String>,
) -> Result<axum::http::StatusCode, ApiError> {
    let api = write_api(&state, &authenticated).await?;
    let id = path_id::<melodee_domain::public_id::kind::CurationSavedView>(&view_id, "view")?;
    let result =
        sqlx::query("DELETE FROM curation_saved_view WHERE public_id = $1 AND account_id = $2")
            .bind(id.as_uuid())
            .bind(authenticated.account_key)
            .execute(api.pool())
            .await
            .map_err(sql_err)?;
    if result.rows_affected() == 0 {
        return Err(ApiError::not_found("saved view"));
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}

/// Acquisition plan request.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannerRequest {
    /// Distinct references the budget may acquire.
    pub budget: Option<i64>,
    /// Strategy name.
    pub strategy: Option<String>,
    /// Include explicitly Ignored references.
    pub include_ignored: Option<bool>,
}

#[derive(Debug, Clone)]
struct Candidate {
    id: i64,
    reference_id: String,
    artist: String,
    title: String,
    year: Option<i16>,
    score_micros: i64,
    rank: Option<i32>,
    canonical_artist_id: Option<i64>,
    preference: String,
    curation_ids: Vec<i64>,
}

#[derive(Debug, Clone, Copy, Default)]
struct Metrics {
    score: i64,
    affected: i64,
    completable: i64,
    min_remaining: i64,
    new_artist: bool,
    existing_artist: bool,
    wanted: bool,
}

fn plan_metrics(candidate: &Candidate, remaining: &HashMap<i64, HashSet<i64>>) -> Metrics {
    let affected = i64::try_from(candidate.curation_ids.len()).unwrap_or(i64::MAX);
    let completable = candidate
        .curation_ids
        .iter()
        .filter(|curation| {
            remaining
                .get(curation)
                .is_some_and(|set| set.len() == 1 && set.contains(&candidate.id))
        })
        .count();
    let min_remaining = candidate
        .curation_ids
        .iter()
        .filter_map(|curation| remaining.get(curation).map(HashSet::len))
        .min()
        .unwrap_or(0);
    Metrics {
        score: candidate.score_micros,
        affected,
        completable: i64::try_from(completable).unwrap_or(i64::MAX),
        min_remaining: i64::try_from(min_remaining).unwrap_or(i64::MAX),
        new_artist: candidate.canonical_artist_id.is_none(),
        existing_artist: candidate.canonical_artist_id.is_some(),
        wanted: candidate.preference == "wanted",
    }
}

fn strategy_compare(strategy: &str, left: &Metrics, right: &Metrics) -> std::cmp::Ordering {
    match strategy {
        "most-covered-curations" => right
            .affected
            .cmp(&left.affected)
            .then_with(|| right.score.cmp(&left.score)),
        "most-completions" => right
            .completable
            .cmp(&left.completable)
            .then_with(|| right.affected.cmp(&left.affected))
            .then_with(|| right.score.cmp(&left.score)),
        "smallest-gaps" => left
            .min_remaining
            .cmp(&right.min_remaining)
            .then_with(|| right.score.cmp(&left.score)),
        "new-artists" => right
            .new_artist
            .cmp(&left.new_artist)
            .then_with(|| right.score.cmp(&left.score)),
        "existing-artist-discographies" => right
            .existing_artist
            .cmp(&left.existing_artist)
            .then_with(|| right.score.cmp(&left.score)),
        "wanted-first" => right
            .wanted
            .cmp(&left.wanted)
            .then_with(|| right.score.cmp(&left.score)),
        _ => right.score.cmp(&left.score),
    }
}

fn candidate_better(
    strategy: &str,
    left: &Candidate,
    left_metrics: &Metrics,
    right: &Candidate,
    right_metrics: &Metrics,
) -> bool {
    strategy_compare(strategy, left_metrics, right_metrics)
        .then_with(|| right_metrics.score.cmp(&left_metrics.score))
        .then_with(|| left.reference_id.cmp(&right.reference_id))
        == std::cmp::Ordering::Less
}

/// One planned acquisition.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanItem {
    /// Reference public id.
    pub reference_id: String,
    /// Artist.
    pub artist: String,
    /// Release.
    pub title: String,
    /// Year.
    pub year: Option<i16>,
    /// Exact Acclaim.
    pub score_micros: String,
    /// Six-decimal Acclaim.
    pub score: String,
    /// Two-decimal Acclaim.
    pub display_score: String,
    /// Global rank.
    pub rank: Option<i32>,
    /// Curation public ids covered by this acquisition.
    pub curation_ids: Vec<String>,
    /// Curation titles covered by this acquisition.
    pub curation_titles: Vec<String>,
    /// Curations completed by this acquisition.
    pub completes: Vec<String>,
}

/// Acquisition plan response.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannerResult {
    /// Strategy used.
    pub strategy: String,
    /// Budget.
    pub budget: i64,
    /// Distinct lists advanced by the selected set.
    pub lists_advanced: i64,
    /// Distinct lists completed by the selected set.
    pub lists_completed: i64,
    /// Distinct references selected.
    pub requirements_satisfied: i64,
    /// Distinct new Artists introduced by the selected set.
    pub new_artists: i64,
    /// Deterministic recommendations; never a mathematical optimum claim.
    pub items: Vec<PlanItem>,
}

/// `POST /api/v1/admin/reports/curations/acquisition-plan`
#[allow(clippy::too_many_lines)]
pub async fn acquisition_plan(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<PlannerRequest>,
) -> Result<Json<PlannerResult>, ApiError> {
    let api = report_api(&state, &authenticated).await?;
    let strategy = body
        .strategy
        .as_deref()
        .unwrap_or("highest-acclaim")
        .replace('_', "-");
    if !matches!(
        strategy.as_str(),
        "highest-acclaim"
            | "most-covered-curations"
            | "most-completions"
            | "smallest-gaps"
            | "new-artists"
            | "existing-artist-discographies"
            | "wanted-first"
    ) {
        return Err(ApiError::bad_request(
            "invalid_strategy",
            "unknown acquisition planning strategy",
        ));
    }
    let budget = body.budget.unwrap_or(10).clamp(0, 1000);
    let include_ignored = body.include_ignored.unwrap_or(false);
    let generation = active_generation(api.pool()).await?.map(|(id, _, _)| id);
    let rows = sqlx::query(
        "SELECT r.id, r.public_id::text AS reference_id, r.preferred_artist, r.title, r.original_year, \
                COALESCE(gs.score_micros, 0)::bigint AS score_micros, gs.rank, \
                r.canonical_artist_id, COALESCE(p.preference, 'neutral') AS preference, \
                array_agg(DISTINCT c.id) AS curation_ids \
         FROM curation_reference r \
         JOIN curation_collection_observation o ON o.reference_id = r.id AND o.state = 'missing' \
         JOIN curation c ON c.id = o.curation_id AND c.state = 'active' AND c.active_edition_id = o.edition_id \
         LEFT JOIN curation_global_summary gs ON gs.generation_id = $1 AND gs.reference_id = r.id \
         LEFT JOIN curation_preference p ON p.reference_id = r.id \
         WHERE r.retired_at IS NULL AND ($2 OR COALESCE(p.preference, 'neutral') <> 'ignored') \
         GROUP BY r.id, gs.score_micros, gs.rank, p.preference \
         ORDER BY r.id",
    )
    .bind(generation)
    .bind(include_ignored)
    .fetch_all(api.pool())
    .await
    .map_err(sql_err)?;
    let candidates: Vec<Candidate> = rows
        .iter()
        .map(|row| Candidate {
            id: row.get("id"),
            reference_id: row.get("reference_id"),
            artist: row.get("preferred_artist"),
            title: row.get("title"),
            year: row.get("original_year"),
            score_micros: row.get("score_micros"),
            rank: row.get("rank"),
            canonical_artist_id: row.get("canonical_artist_id"),
            preference: row.get("preference"),
            curation_ids: row.get("curation_ids"),
        })
        .collect();
    let mut remaining: HashMap<i64, HashSet<i64>> = HashMap::new();
    for candidate in &candidates {
        for curation in &candidate.curation_ids {
            remaining.entry(*curation).or_default().insert(candidate.id);
        }
    }
    let mut chosen: HashSet<i64> = HashSet::new();
    let mut selected: Vec<(usize, Vec<i64>)> = Vec::new();
    for _ in 0..budget {
        let mut best: Option<(usize, Metrics)> = None;
        for (index, candidate) in candidates.iter().enumerate() {
            if chosen.contains(&candidate.id) {
                continue;
            }
            let metrics = plan_metrics(candidate, &remaining);
            let replace = best.as_ref().is_none_or(|(best_index, best_metrics)| {
                candidate_better(
                    &strategy,
                    candidate,
                    &metrics,
                    &candidates[*best_index],
                    best_metrics,
                )
            });
            if replace {
                best = Some((index, metrics));
            }
        }
        let Some((index, _)) = best else {
            break;
        };
        let candidate = &candidates[index];
        let completed: Vec<i64> = candidate
            .curation_ids
            .iter()
            .copied()
            .filter(|curation| {
                remaining
                    .get(curation)
                    .is_some_and(|set| set.len() == 1 && set.contains(&candidate.id))
            })
            .collect();
        for curation in &candidate.curation_ids {
            if let Some(set) = remaining.get_mut(curation) {
                set.remove(&candidate.id);
            }
        }
        chosen.insert(candidate.id);
        selected.push((index, completed));
    }
    let curation_ids: Vec<i64> = selected
        .iter()
        .flat_map(|(index, _)| candidates[*index].curation_ids.iter().copied())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let titles: HashMap<i64, (String, String)> = if curation_ids.is_empty() {
        HashMap::new()
    } else {
        sqlx::query(
            "SELECT id, public_id::text AS public_id, title FROM curation WHERE id = ANY($1)",
        )
        .bind(&curation_ids)
        .fetch_all(api.pool())
        .await
        .map_err(sql_err)?
        .iter()
        .map(|row| {
            (
                row.get::<i64, _>("id"),
                (
                    row.get::<String, _>("public_id"),
                    row.get::<String, _>("title"),
                ),
            )
        })
        .collect()
    };
    let mut advanced = HashSet::new();
    let mut new_artists = HashSet::new();
    let items = selected
        .iter()
        .map(|(index, completed)| {
            let candidate = &candidates[*index];
            let mut public_ids = Vec::new();
            let mut titles_for_item = Vec::new();
            for curation in &candidate.curation_ids {
                advanced.insert(*curation);
                if let Some((id, title)) = titles.get(curation) {
                    public_ids.push(id.clone());
                    titles_for_item.push(title.clone());
                }
            }
            if candidate.canonical_artist_id.is_none() {
                new_artists.insert(candidate.artist.to_ascii_lowercase());
            }
            PlanItem {
                reference_id: candidate.reference_id.clone(),
                artist: candidate.artist.clone(),
                title: candidate.title.clone(),
                year: candidate.year,
                score_micros: candidate.score_micros.to_string(),
                score: melodee_domain::acclaim::format_micros(candidate.score_micros),
                display_score: melodee_domain::acclaim::format_two_decimals(candidate.score_micros),
                rank: candidate.rank,
                curation_ids: public_ids,
                curation_titles: titles_for_item,
                completes: completed
                    .iter()
                    .filter_map(|curation| titles.get(curation).map(|(id, _)| id.clone()))
                    .collect(),
            }
        })
        .collect::<Vec<_>>();
    let lists_completed = remaining.values().filter(|set| set.is_empty()).count();
    Ok(Json(PlannerResult {
        strategy,
        budget,
        lists_advanced: i64::try_from(advanced.len()).unwrap_or(i64::MAX),
        lists_completed: i64::try_from(lists_completed).unwrap_or(i64::MAX),
        requirements_satisfied: i64::try_from(items.len()).unwrap_or(i64::MAX),
        new_artists: i64::try_from(new_artists.len()).unwrap_or(i64::MAX),
        items,
    }))
}

/// Repair request.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RepairRequest {
    /// Return counts without enqueueing.
    pub preview: Option<bool>,
}

async fn repair(
    state: &AppState,
    authenticated: &Authenticated,
    mode: &str,
    preview: bool,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = authorized(
        state,
        authenticated,
        &["admin_catalog", "admin_jobs"],
        &["catalog.admin.write", "operations.write"],
    )
    .await?;
    let pending: Option<String> = sqlx::query_scalar(
        "SELECT public_id::text FROM job WHERE kind = 'curation_reconcile' \
         AND state IN ('queued', 'running') ORDER BY id LIMIT 1",
    )
    .fetch_optional(api.pool())
    .await
    .map_err(sql_err)?;
    let active: i64 =
        sqlx::query_scalar("SELECT count(*)::bigint FROM curation WHERE state = 'active'")
            .fetch_one(api.pool())
            .await
            .map_err(sql_err)?;
    if preview {
        return Ok(Json(serde_json::json!({
            "mode": mode,
            "preview": true,
            "activeCurations": active,
            "pendingJobId": pending,
        })));
    }
    let job = crate::store::curation_collection::enqueue_reconcile(
        api.pool(),
        &authenticated.account_public(),
    )
    .await
    .map_err(ApiError::from_store)?;
    let job_public = job.to_string();
    Ok(Json(serde_json::json!({
        "mode": mode,
        "preview": false,
        "activeCurations": active,
        "jobId": job_public,
    })))
}

/// `POST /api/v1/admin/curations/reconcile`
pub async fn reconcile(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<RepairRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    repair(
        &state,
        &authenticated,
        "reconcile",
        body.preview.unwrap_or(false),
    )
    .await
}

/// `POST /api/v1/admin/curations/recalculate`
pub async fn recalculate(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<RepairRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    repair(
        &state,
        &authenticated,
        "recalculate",
        body.preview.unwrap_or(false),
    )
    .await
}
