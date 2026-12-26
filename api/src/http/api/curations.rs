//! Administrative Curation API (ADR-0106–ADR-0109).
//!
//! Handlers enforce the Curation capability/scope matrix explicitly; reads
//! accept `admin_reports` or `admin_catalog`, while mutations require
//! `admin_catalog` with the equivalent automation scope.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use sqlx::types::Uuid;
use sqlx::{AssertSqlSafe, PgPool, Row};

use super::{ApiError, Authenticated, NativeApi, path_id};
use crate::http::AppState;
use crate::store::curations::PublishOutcome;

fn sql_err(error: sqlx::Error) -> ApiError {
    ApiError::from_store(crate::store::StoreError::Database(error))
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

pub(super) async fn authorized(
    state: &AppState,
    authenticated: &Authenticated,
    capabilities: &[&str],
    scopes: &[&str],
) -> Result<Arc<NativeApi>, ApiError> {
    if let Some(automation_scopes) = &authenticated.automation_scopes
        && !automation_scopes
            .iter()
            .any(|scope| scopes.iter().any(|allowed| allowed == scope))
    {
        return Err(ApiError::forbidden(format!(
            "automation scope {} is required",
            scopes.join(" or ")
        )));
    }
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("native API is not configured"))?
        .clone();
    for capability in capabilities {
        if crate::store::operations::has_capability(
            api.pool(),
            authenticated.account_key,
            capability,
        )
        .await
        .map_err(ApiError::from_store)?
        {
            return Ok(api);
        }
    }
    Err(ApiError::forbidden(format!(
        "{} capability is required",
        capabilities.join(" or ")
    )))
}

pub(super) async fn read_api(
    state: &AppState,
    authenticated: &Authenticated,
) -> Result<Arc<NativeApi>, ApiError> {
    authorized(
        state,
        authenticated,
        &["admin_reports", "admin_catalog"],
        &["reporting.read", "catalog.admin.read"],
    )
    .await
}

pub(super) async fn report_api(
    state: &AppState,
    authenticated: &Authenticated,
) -> Result<Arc<NativeApi>, ApiError> {
    authorized(
        state,
        authenticated,
        &["admin_reports", "admin_catalog"],
        &["reporting.read"],
    )
    .await
}

pub(super) async fn write_api(
    state: &AppState,
    authenticated: &Authenticated,
) -> Result<Arc<NativeApi>, ApiError> {
    authorized(
        state,
        authenticated,
        &["admin_catalog"],
        &["catalog.admin.write"],
    )
    .await
}

/// `GET /api/v1/admin/curations`
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CurationListQuery {
    /// Optional source public id.
    pub source_id: Option<String>,
    /// Optional state filter.
    pub state: Option<String>,
    /// Optional title/source search.
    pub q: Option<String>,
}

/// Curation summary/detail.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurationDto {
    /// Curation public id.
    pub id: String,
    /// Stable portable key.
    pub curation_key: String,
    /// Title.
    pub title: String,
    /// Classification.
    pub classification: String,
    /// Ordering semantics.
    pub ordering: String,
    /// Genre.
    pub genre: Option<String>,
    /// Coverage period.
    pub period: Option<String>,
    /// Market.
    pub market: Option<String>,
    /// Criteria.
    pub criteria: Option<String>,
    /// Description.
    pub description: Option<String>,
    /// Whether scoring is enabled.
    pub scoring_enabled: bool,
    /// Curation weight.
    pub weight: String,
    /// Lifecycle state.
    pub state: String,
    /// Revision.
    pub revision: i64,
    /// Last update time.
    pub updated_at: Option<String>,
    /// Source public id.
    pub source_id: String,
    /// Source name.
    pub source_name: String,
    /// Active edition public id.
    pub active_edition_id: Option<String>,
    /// Active entry count.
    pub entry_count: i64,
    /// Active target count.
    pub target_count: i64,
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
    /// Wanted references in the active edition.
    pub wanted: i64,
    /// Ignored references in the active edition.
    pub ignored: i64,
}

fn curation_dto(row: &sqlx::postgres::PgRow) -> CurationDto {
    CurationDto {
        id: row.get("public_id"),
        curation_key: row.get("curation_key"),
        title: row.get("title"),
        classification: row.get("classification"),
        ordering: row.get("ordering"),
        genre: row.get("genre"),
        period: row.get("period"),
        market: row.get("market"),
        criteria: row.get("criteria"),
        description: row.get("description"),
        scoring_enabled: row.get("scoring_enabled"),
        weight: weight_text(row.get("weight_scaled")),
        state: row.get("state"),
        revision: row.get("revision"),
        updated_at: row.get("updated_at"),
        source_id: row.get("source_id"),
        source_name: row.get("source_name"),
        active_edition_id: row.get("active_edition_id"),
        entry_count: row.get("entry_count"),
        target_count: row.get("target_count"),
        in_library: row.get("in_library"),
        partial: row.get("partial"),
        missing: row.get("missing"),
        unavailable: row.get("unavailable"),
        unresolved: row.get("unresolved"),
        ambiguous: row.get("ambiguous"),
        wanted: row.get("wanted"),
        ignored: row.get("ignored"),
    }
}

const CURATION_SELECT: &str = "\
SELECT c.public_id::text AS public_id, c.curation_key, c.title, c.classification, c.ordering, \
       c.genre, c.period, c.market, c.criteria, c.description, c.scoring_enabled, c.weight_scaled, \
       c.state, c.revision, c.updated_at::text AS updated_at, \
       s.public_id::text AS source_id, s.display_name AS source_name, \
       e.public_id::text AS active_edition_id, \
       COALESCE(e.entry_count, 0)::bigint AS entry_count, \
       COALESCE(e.target_count, 0)::bigint AS target_count, \
       (SELECT count(*)::bigint FROM curation_collection_observation o \
         WHERE o.curation_id = c.id AND o.edition_id = c.active_edition_id \
           AND o.state = 'in_library') AS in_library, \
       (SELECT count(*)::bigint FROM curation_collection_observation o \
         WHERE o.curation_id = c.id AND o.edition_id = c.active_edition_id \
           AND o.state = 'partial') AS partial, \
       (SELECT count(*)::bigint FROM curation_collection_observation o \
         WHERE o.curation_id = c.id AND o.edition_id = c.active_edition_id \
           AND o.state = 'missing') AS missing, \
       (SELECT count(*)::bigint FROM curation_collection_observation o \
         WHERE o.curation_id = c.id AND o.edition_id = c.active_edition_id \
           AND o.state = 'unavailable') AS unavailable, \
       (SELECT count(*)::bigint FROM curation_collection_observation o \
         WHERE o.curation_id = c.id AND o.edition_id = c.active_edition_id \
           AND o.state = 'unresolved') AS unresolved, \
       (SELECT count(*)::bigint FROM curation_collection_observation o \
         WHERE o.curation_id = c.id AND o.edition_id = c.active_edition_id \
           AND o.state = 'ambiguous') AS ambiguous, \
       (SELECT count(*)::bigint FROM curation_collection_observation o \
         JOIN curation_preference p ON p.reference_id = o.reference_id \
         WHERE o.curation_id = c.id AND o.edition_id = c.active_edition_id \
           AND p.preference = 'wanted') AS wanted, \
       (SELECT count(*)::bigint FROM curation_collection_observation o \
         JOIN curation_preference p ON p.reference_id = o.reference_id \
         WHERE o.curation_id = c.id AND o.edition_id = c.active_edition_id \
           AND p.preference = 'ignored') AS ignored \
FROM curation c \
JOIN curation_source s ON s.id = c.source_id \
LEFT JOIN curation_edition e ON e.id = c.active_edition_id";

pub(super) async fn load_curations(
    pool: &PgPool,
    public_id: Option<Uuid>,
    source_id: Option<Uuid>,
    state: Option<&str>,
    query: Option<&str>,
) -> Result<Vec<CurationDto>, sqlx::Error> {
    let sql = format!(
        "{CURATION_SELECT} \
         WHERE ($1::uuid IS NULL OR c.public_id = $1) \
           AND ($2::uuid IS NULL OR s.public_id = $2) \
           AND ($3::text IS NULL OR c.state = $3) \
           AND ($4::text IS NULL OR strpos(lower(c.title || ' ' || s.display_name), lower($4)) > 0) \
         ORDER BY c.title, c.id"
    );
    let rows = sqlx::query(AssertSqlSafe(sql))
        .bind(public_id)
        .bind(source_id)
        .bind(state)
        .bind(query)
        .fetch_all(pool)
        .await?;
    Ok(rows.iter().map(curation_dto).collect())
}

/// `GET /api/v1/admin/curations`
pub async fn list(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<CurationListQuery>,
) -> Result<Json<Vec<CurationDto>>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    if let Some(state_value) = query.state.as_deref()
        && !matches!(state_value, "draft" | "active" | "archived")
    {
        return Err(ApiError::bad_request(
            "invalid_state",
            "unknown Curation state",
        ));
    }
    let source_id = query
        .source_id
        .as_deref()
        .map(|value| path_id::<melodee_domain::public_id::kind::CurationSource>(value, "source"))
        .transpose()?
        .map(melodee_domain::public_id::PublicId::as_uuid);
    let rows = load_curations(
        api.pool(),
        None,
        source_id,
        query.state.as_deref(),
        query
            .q
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty()),
    )
    .await
    .map_err(sql_err)?;
    Ok(Json(rows))
}

/// `GET /api/v1/admin/curations/{curation_id}`
pub async fn detail(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(curation_id): Path<String>,
) -> Result<Json<CurationDto>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let id = path_id::<melodee_domain::public_id::kind::Curation>(&curation_id, "curation")?;
    let rows = load_curations(api.pool(), Some(id.as_uuid()), None, None, None)
        .await
        .map_err(sql_err)?;
    rows.into_iter()
        .next()
        .map(Json)
        .ok_or_else(|| ApiError::not_found("curation"))
}

/// Entry page query.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EntryQuery {
    /// Requested historical or explicit edition.
    pub edition_id: Option<String>,
    /// Requested score generation snapshot.
    pub generation_id: Option<String>,
    /// Maximum published rank.
    pub rank_lte: Option<i32>,
    /// Named tier.
    pub tier: Option<String>,
    /// Lifecycle/collection state filter.
    pub status: Option<String>,
    /// Shared preference filter.
    pub preference: Option<String>,
    /// Selected tab (`all`, `inLibrary`, `missing`, `wanted`).
    pub tab: Option<String>,
    /// Artist/title search.
    pub q: Option<String>,
    /// Sort key.
    pub sort: Option<String>,
    /// Page length.
    pub limit: Option<i64>,
    /// Page offset.
    pub offset: Option<i64>,
}

/// Tab counts over the current non-tab filters.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EntryCounts {
    /// All matching rows.
    pub all: i64,
    /// Available rows.
    pub in_library: i64,
    /// Missing rows.
    pub missing: i64,
    /// Wanted rows.
    pub wanted: i64,
}

/// One Curation entry.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryDto {
    /// Entry public id.
    pub id: String,
    /// Source position.
    pub position: i32,
    /// Published rank.
    pub rank: Option<i32>,
    /// Named tier.
    pub tier: Option<String>,
    /// Printed Artist.
    pub artist: String,
    /// Printed Release.
    pub release: String,
    /// Printed year.
    pub year: Option<i16>,
    /// Minimal evidence.
    pub raw_excerpt: String,
    /// Primary target reference id.
    pub reference_id: Option<String>,
    /// Primary linked Release id.
    pub release_id: Option<String>,
    /// Match review state.
    pub match_state: String,
    /// Effective collection state.
    pub status: String,
    /// Shared preference.
    pub preference: String,
    /// Target count (1 for ordinary entries, more for reviewed splits).
    pub target_count: i64,
    /// Exact score micro-points.
    pub score_micros: Option<String>,
    /// Six-place score.
    pub score: Option<String>,
    /// Global rank.
    pub global_rank: Option<i32>,
    /// Distinct active Curation count.
    pub curation_count: Option<i32>,
    /// Best known rank.
    pub best_rank: Option<i32>,
}

/// Entry page.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryPage {
    /// Edition used for this page.
    pub edition_id: String,
    /// Score generation snapshot.
    pub generation_id: Option<String>,
    /// Filtered total before status/tab restriction.
    pub total: i64,
    /// Tab counts.
    pub counts: EntryCounts,
    /// Page offset.
    pub offset: i64,
    /// Page limit.
    pub limit: i64,
    /// Rows.
    pub entries: Vec<EntryDto>,
}

fn entry_rank(entry: &EntryDto) -> i32 {
    entry.rank.unwrap_or(i32::MAX)
}

/// `GET /api/v1/admin/curations/{curation_id}/entries`
#[allow(clippy::too_many_lines)]
pub async fn entries(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(curation_id): Path<String>,
    Query(query): Query<EntryQuery>,
) -> Result<Json<EntryPage>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let public_id = path_id::<melodee_domain::public_id::kind::Curation>(&curation_id, "curation")?;
    let curation = sqlx::query(
        "SELECT c.id, c.ordering, c.active_edition_id, \
                COALESCE(e.public_id::text, \
                    (SELECT edition.public_id::text FROM curation_edition edition \
                     WHERE edition.curation_id = c.id ORDER BY edition.published_at DESC, edition.id DESC LIMIT 1)) AS edition_id \
         FROM curation c LEFT JOIN curation_edition e ON e.id = c.active_edition_id \
         WHERE c.public_id = $1",
    )
    .bind(public_id.as_uuid())
    .fetch_optional(api.pool())
    .await
    .map_err(sql_err)?
    .ok_or_else(|| ApiError::not_found("curation"))?;
    let curation_internal: i64 = curation.get("id");
    let ordering: String = curation.get("ordering");
    let mut edition_id: Option<Uuid> = curation
        .get::<Option<String>, _>("edition_id")
        .and_then(|value| Uuid::parse_str(&value).ok());
    if let Some(requested) = query.edition_id.as_deref() {
        let parsed = Uuid::parse_str(requested)
            .map_err(|_| ApiError::bad_request("invalid_edition", "editionId is not a UUID"))?;
        let belongs: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM curation_edition WHERE public_id = $1 AND curation_id = $2)",
        )
        .bind(parsed)
        .bind(curation_internal)
        .fetch_one(api.pool())
        .await
        .map_err(sql_err)?;
        if !belongs {
            return Err(ApiError::not_found("curation edition"));
        }
        edition_id = Some(parsed);
    }
    let edition_id = edition_id.ok_or_else(|| ApiError::not_found("curation edition"))?;
    let edition_internal: i64 =
        sqlx::query_scalar("SELECT id FROM curation_edition WHERE public_id = $1")
            .bind(edition_id)
            .fetch_one(api.pool())
            .await
            .map_err(sql_err)?;
    let generation: Option<(i64, String)> = if let Some(requested) = query.generation_id.as_deref()
    {
        let parsed = Uuid::parse_str(requested).map_err(|_| {
            ApiError::bad_request("invalid_generation", "generationId is not a UUID")
        })?;
        let row: Option<(i64, String)> = sqlx::query_as(
            "SELECT id, public_id::text FROM curation_score_generation WHERE public_id = $1",
        )
        .bind(parsed)
        .fetch_optional(api.pool())
        .await
        .map_err(sql_err)?;
        Some(row.ok_or_else(|| ApiError::not_found("score generation"))?)
    } else {
        sqlx::query_as(
            "SELECT id, public_id::text FROM curation_score_generation \
             WHERE status = 'active' LIMIT 1",
        )
        .fetch_optional(api.pool())
        .await
        .map_err(sql_err)?
    };
    let generation_internal = generation.as_ref().map(|(id, _)| *id);
    let rows = sqlx::query(
        "SELECT e.public_id::text AS public_id, e.position, e.published_rank, e.tier, \
                e.printed_artist, e.printed_release, e.printed_year, e.raw_excerpt, e.excluded_reason, \
                COALESCE(t.review_state, 'unresolved') AS review_state, \
                r.public_id::text AS reference_id, r.preferred_artist AS reference_artist, \
                r.title AS reference_title, \
                rel.public_id::text AS release_id, \
                COALESCE(o.state, CASE \
                    WHEN r.id IS NULL OR t.review_state IN ('unresolved', 'combined_review') THEN 'unresolved' \
                    WHEN t.review_state = 'ambiguous' THEN 'ambiguous' \
                    ELSE 'missing' END) AS state, \
                COALESCE(p.preference, 'neutral') AS preference, \
                g.score_micros, g.rank AS global_rank, g.curation_count, g.best_rank, \
                (SELECT count(*)::bigint FROM curation_entry_target t2 WHERE t2.entry_id = e.id) AS target_count \
         FROM curation_entry e \
         LEFT JOIN LATERAL (SELECT * FROM curation_entry_target target WHERE target.entry_id = e.id \
                            ORDER BY target.subposition LIMIT 1) t ON TRUE \
         LEFT JOIN curation_reference r ON r.id = t.reference_id \
         LEFT JOIN curation_catalog_link l ON l.reference_id = r.id \
         LEFT JOIN release rel ON rel.id = l.release_id \
         LEFT JOIN curation_collection_observation o ON o.edition_id = e.edition_id AND o.reference_id = r.id \
         LEFT JOIN curation_preference p ON p.reference_id = r.id \
         LEFT JOIN curation_global_summary g ON g.generation_id = $2 AND g.reference_id = r.id \
         WHERE e.edition_id = $1 \
         ORDER BY e.position, e.id",
    )
    .bind(edition_internal)
    .bind(generation_internal)
    .fetch_all(api.pool())
    .await
    .map_err(sql_err)?;
    let mut entries = rows
        .iter()
        .map(|row| {
            let score_micros: Option<i64> = row.get("score_micros");
            EntryDto {
                id: row.get("public_id"),
                position: row.get("position"),
                rank: row.get("published_rank"),
                tier: row.get("tier"),
                artist: row.get("printed_artist"),
                release: row.get("printed_release"),
                year: row.get("printed_year"),
                raw_excerpt: row.get("raw_excerpt"),
                reference_id: row.get("reference_id"),
                release_id: row.get("release_id"),
                match_state: row.get("review_state"),
                status: row.get("state"),
                preference: row.get("preference"),
                target_count: row.get("target_count"),
                score_micros: score_micros.map(|value| value.to_string()),
                score: score_micros.map(melodee_domain::acclaim::format_micros),
                global_rank: row.get("global_rank"),
                curation_count: row.get("curation_count"),
                best_rank: row.get("best_rank"),
            }
        })
        .collect::<Vec<_>>();
    let search = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    entries.retain(|entry| {
        query
            .rank_lte
            .is_none_or(|limit| entry.rank.is_some_and(|rank| rank <= limit))
            && query.tier.as_deref().is_none_or(|tier| {
                entry
                    .tier
                    .as_deref()
                    .is_some_and(|value| value.eq_ignore_ascii_case(tier))
            })
            && query
                .preference
                .as_deref()
                .is_none_or(|preference| entry.preference == preference)
            && search.is_none_or(|needle| {
                entry.artist.to_lowercase().contains(&needle.to_lowercase())
                    || entry
                        .release
                        .to_lowercase()
                        .contains(&needle.to_lowercase())
            })
    });
    let counts = EntryCounts {
        all: i64::try_from(entries.len()).unwrap_or(i64::MAX),
        in_library: i64::try_from(
            entries
                .iter()
                .filter(|entry| entry.status == "in_library")
                .count(),
        )
        .unwrap_or(i64::MAX),
        missing: i64::try_from(
            entries
                .iter()
                .filter(|entry| entry.status == "missing")
                .count(),
        )
        .unwrap_or(i64::MAX),
        wanted: i64::try_from(
            entries
                .iter()
                .filter(|entry| entry.preference == "wanted")
                .count(),
        )
        .unwrap_or(i64::MAX),
    };
    if let Some(status) = query.status.as_deref() {
        entries.retain(|entry| entry.status == status);
    }
    if query.tab.as_deref() == Some("wanted") {
        entries.retain(|entry| entry.preference == "wanted");
    } else if let Some(tab) = query.tab.as_deref()
        && tab != "all"
    {
        let expected_status = if tab == "inLibrary" {
            "in_library"
        } else {
            tab
        };
        entries.retain(|entry| entry.status == expected_status);
    }
    let sort = query.sort.as_deref().unwrap_or(if ordering == "ranked" {
        "rank"
    } else {
        "position"
    });
    match sort {
        "score" => entries.sort_by(|left, right| {
            right
                .score_micros
                .as_deref()
                .and_then(|value| value.parse::<i64>().ok())
                .cmp(
                    &left
                        .score_micros
                        .as_deref()
                        .and_then(|value| value.parse::<i64>().ok()),
                )
                .then_with(|| left.position.cmp(&right.position))
        }),
        "title" => entries.sort_by(|left, right| {
            left.release
                .to_lowercase()
                .cmp(&right.release.to_lowercase())
                .then_with(|| left.position.cmp(&right.position))
        }),
        "artist" => entries.sort_by(|left, right| {
            left.artist
                .to_lowercase()
                .cmp(&right.artist.to_lowercase())
                .then_with(|| left.position.cmp(&right.position))
        }),
        "year" => entries.sort_by(|left, right| {
            left.year
                .cmp(&right.year)
                .then_with(|| left.position.cmp(&right.position))
        }),
        "position" => entries.sort_by_key(|entry| entry.position),
        _ => entries.sort_by(|left, right| {
            entry_rank(left)
                .cmp(&entry_rank(right))
                .then_with(|| left.position.cmp(&right.position))
        }),
    }
    let total = i64::try_from(entries.len()).unwrap_or(i64::MAX);
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = query.offset.unwrap_or(0).max(0);
    let page = entries
        .into_iter()
        .skip(usize::try_from(offset).unwrap_or(usize::MAX))
        .take(usize::try_from(limit).unwrap_or(usize::MAX))
        .collect();
    Ok(Json(EntryPage {
        edition_id: edition_id.to_string(),
        generation_id: generation.map(|(_, public_id)| public_id),
        total,
        counts,
        offset,
        limit,
        entries: page,
    }))
}

/// Edition list item.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditionDto {
    /// Edition public id.
    pub id: String,
    /// Edition key.
    pub edition_key: String,
    /// Curator.
    pub curator: Option<String>,
    /// Published date.
    pub published_date: Option<String>,
    /// Updated date.
    pub updated_date: Option<String>,
    /// Entry count.
    pub entry_count: i32,
    /// Target count.
    pub target_count: i32,
    /// Partial marker.
    pub is_partial: bool,
    /// Publisher.
    pub published_by: String,
    /// Publication timestamp.
    pub published_at: Option<String>,
    /// Whether this is the active edition.
    pub active: bool,
}

/// `GET /api/v1/admin/curations/{curation_id}/editions`
pub async fn editions(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(curation_id): Path<String>,
) -> Result<Json<Vec<EditionDto>>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let public_id = path_id::<melodee_domain::public_id::kind::Curation>(&curation_id, "curation")?;
    let rows = sqlx::query(
        "SELECT e.public_id::text AS public_id, e.edition_key, e.curator, \
                e.published_date::text AS published_date, e.updated_date::text AS updated_date, \
                e.entry_count, e.target_count, e.is_partial, e.published_by, \
                e.published_at::text AS published_at, (c.active_edition_id = e.id) AS active \
         FROM curation_edition e JOIN curation c ON c.id = e.curation_id \
         WHERE c.public_id = $1 ORDER BY e.published_at DESC, e.id DESC",
    )
    .bind(public_id.as_uuid())
    .fetch_all(api.pool())
    .await
    .map_err(sql_err)?;
    Ok(Json(
        rows.iter()
            .map(|row| EditionDto {
                id: row.get("public_id"),
                edition_key: row.get("edition_key"),
                curator: row.get("curator"),
                published_date: row.get("published_date"),
                updated_date: row.get("updated_date"),
                entry_count: row.get("entry_count"),
                target_count: row.get("target_count"),
                is_partial: row.get("is_partial"),
                published_by: row.get("published_by"),
                published_at: row.get("published_at"),
                active: row.get("active"),
            })
            .collect(),
    ))
}

/// Edition action body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpectedRevisionBody {
    /// Expected Curation revision.
    pub expected_revision: i64,
}

/// `POST /api/v1/admin/curations/{curation_id}/archive`
pub async fn archive(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(curation_id): Path<String>,
    Json(body): Json<ExpectedRevisionBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = write_api(&state, &authenticated).await?;
    let id = path_id::<melodee_domain::public_id::kind::Curation>(&curation_id, "curation")?;
    let result = crate::store::curations::archive_curation(
        api.pool(),
        id.as_uuid(),
        body.expected_revision,
        &authenticated.account_public(),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(
        serde_json::json!({"generationId": result.public_id.to_string()}),
    ))
}

/// `POST /api/v1/admin/curations/{curation_id}/restore`
pub async fn restore(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(curation_id): Path<String>,
    Json(body): Json<ExpectedRevisionBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = write_api(&state, &authenticated).await?;
    let id = path_id::<melodee_domain::public_id::kind::Curation>(&curation_id, "curation")?;
    let result = crate::store::curations::restore_curation(
        api.pool(),
        id.as_uuid(),
        body.expected_revision,
        &authenticated.account_public(),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(
        serde_json::json!({"generationId": result.public_id.to_string()}),
    ))
}

/// `GET /api/v1/admin/curations/{curation_id}/export`
pub async fn export(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(curation_id): Path<String>,
) -> Result<Json<crate::curations::import::PortableCuration>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let id = path_id::<melodee_domain::public_id::kind::Curation>(&curation_id, "curation")?;
    let document = crate::store::curations::export_portable(api.pool(), id.as_uuid())
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(document))
}

/// Curation source summary.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceDto {
    /// Source public id.
    pub id: String,
    /// Stable key.
    pub source_key: String,
    /// Display name.
    pub display_name: String,
    /// Provenance kind.
    pub provenance_kind: String,
    /// Canonical origin.
    pub canonical_origin: Option<String>,
    /// Source weight.
    pub weight: String,
    /// Trusted refresh toggle.
    pub trusted_refresh: bool,
    /// Trusted delta limit.
    pub trusted_max_delta_pct: i16,
    /// Refresh schedule public id.
    pub refresh_schedule_id: Option<String>,
    /// Last check time.
    pub last_checked_at: Option<String>,
    /// Last successful check time.
    pub last_succeeded_at: Option<String>,
    /// Last error code.
    pub last_error_code: Option<String>,
    /// Archived marker.
    pub archived: bool,
    /// Revision.
    pub revision: i64,
    /// Creation time.
    pub created_at: Option<String>,
    /// Last update time.
    pub updated_at: Option<String>,
}

fn source_dto(row: &sqlx::postgres::PgRow) -> SourceDto {
    SourceDto {
        id: row.get("public_id"),
        source_key: row.get("source_key"),
        display_name: row.get("display_name"),
        provenance_kind: row.get("provenance_kind"),
        canonical_origin: row.get("canonical_origin"),
        weight: weight_text(row.get("weight_scaled")),
        trusted_refresh: row.get("trusted_refresh"),
        trusted_max_delta_pct: row.get("trusted_max_delta_pct"),
        refresh_schedule_id: row.get("refresh_schedule_id"),
        last_checked_at: row.get("last_checked_at"),
        last_succeeded_at: row.get("last_succeeded_at"),
        last_error_code: row.get("last_error_code"),
        archived: row.get("archived"),
        revision: row.get("revision"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }
}

const SOURCE_SELECT: &str = "\
SELECT s.public_id::text AS public_id, s.source_key, s.display_name, s.provenance_kind, \
       s.canonical_origin, s.weight_scaled, s.trusted_refresh, s.trusted_max_delta_pct, \
       js.public_id::text AS refresh_schedule_id, s.last_checked_at::text AS last_checked_at, \
       s.last_succeeded_at::text AS last_succeeded_at, s.last_error_code, \
       (s.archived_at IS NOT NULL) AS archived, s.revision, s.created_at::text AS created_at, \
       s.updated_at::text AS updated_at \
FROM curation_source s LEFT JOIN job_schedule js ON js.id = s.refresh_schedule_id";

async fn load_source(pool: &PgPool, public_id: Uuid) -> Result<Option<SourceDto>, sqlx::Error> {
    let sql = format!("{SOURCE_SELECT} WHERE s.public_id = $1");
    let row = sqlx::query(AssertSqlSafe(sql))
        .bind(public_id)
        .fetch_optional(pool)
        .await?;
    Ok(row.as_ref().map(source_dto))
}

fn valid_source_key(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 100
        && value
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-'))
}

fn provenance_known(value: &str) -> bool {
    matches!(
        value,
        "editorial" | "commercial" | "community" | "award" | "aggregate" | "personal"
    )
}

/// Source creation body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateSourceBody {
    /// Stable source key.
    pub source_key: String,
    /// Display name.
    pub display_name: String,
    /// Provenance classification.
    pub provenance_kind: String,
    /// Canonical origin URL.
    pub canonical_origin: Option<String>,
    /// Optional decimal weight (default 1.0).
    pub weight: Option<String>,
    /// Trusted refresh toggle.
    #[serde(default)]
    pub trusted_refresh: bool,
    /// Trusted delta percentage.
    #[serde(default = "default_delta")]
    pub trusted_max_delta_pct: i16,
    /// Optional `curation_refresh_check` schedule public id.
    pub refresh_schedule_id: Option<String>,
}

async fn resolve_refresh_schedule(
    pool: &PgPool,
    value: Option<&str>,
) -> Result<Option<Option<i64>>, ApiError> {
    let Some(value) = value else {
        return Ok(None);
    };
    if value.trim().is_empty() {
        return Ok(Some(None));
    }
    let schedule = path_id::<melodee_domain::public_id::kind::Job>(value, "schedule")?;
    let id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM job_schedule WHERE public_id = $1 AND kind = 'curation_refresh_check'",
    )
    .bind(schedule.as_uuid())
    .fetch_optional(pool)
    .await
    .map_err(sql_err)?;
    id.map_or_else(
        || {
            Err(ApiError::bad_request(
                "invalid_schedule",
                "refreshScheduleId must name a Curation refresh schedule",
            ))
        },
        |id| Ok(Some(Some(id))),
    )
}

fn default_delta() -> i16 {
    10
}

/// Source update body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSourceBody {
    /// Expected revision.
    pub expected_revision: i64,
    /// Optional display name.
    pub display_name: Option<String>,
    /// Optional provenance.
    pub provenance_kind: Option<String>,
    /// Optional canonical origin.
    pub canonical_origin: Option<String>,
    /// Optional decimal weight.
    pub weight: Option<String>,
    /// Optional trusted refresh.
    pub trusted_refresh: Option<bool>,
    /// Optional trusted delta limit.
    pub trusted_max_delta_pct: Option<i16>,
    /// Optional schedule public id; an empty string clears the schedule.
    pub refresh_schedule_id: Option<String>,
}

/// `GET /api/v1/admin/curation-sources`
pub async fn list_sources(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Vec<SourceDto>>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let rows = sqlx::query(AssertSqlSafe(SOURCE_SELECT.to_owned()))
        .fetch_all(api.pool())
        .await
        .map_err(sql_err)?;
    Ok(Json(rows.iter().map(source_dto).collect()))
}

/// `POST /api/v1/admin/curation-sources`
pub async fn create_source(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<CreateSourceBody>,
) -> Result<Json<SourceDto>, ApiError> {
    let api = write_api(&state, &authenticated).await?;
    if !valid_source_key(&body.source_key) {
        return Err(ApiError::bad_request(
            "invalid_source_key",
            "sourceKey is invalid",
        ));
    }
    if body.display_name.trim().is_empty() || body.display_name.chars().count() > 500 {
        return Err(ApiError::bad_request(
            "invalid_source_name",
            "displayName is invalid",
        ));
    }
    if !provenance_known(&body.provenance_kind) {
        return Err(ApiError::bad_request(
            "invalid_provenance",
            "provenanceKind is invalid",
        ));
    }
    if !(0..=100).contains(&body.trusted_max_delta_pct) {
        return Err(ApiError::bad_request(
            "invalid_delta",
            "trustedMaxDeltaPct must be 0-100",
        ));
    }
    let weight = body
        .weight
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(melodee_domain::acclaim::Weight::parse)
        .transpose()
        .map_err(|_| {
            ApiError::bad_request(
                "invalid_weight",
                "weight must be 0-10 with at most 4 decimals",
            )
        })?
        .unwrap_or(melodee_domain::acclaim::Weight::ONE);
    let refresh_schedule =
        resolve_refresh_schedule(api.pool(), body.refresh_schedule_id.as_deref())
            .await?
            .flatten();
    let public_id = melodee_domain::public_id::PublicId::<
        melodee_domain::public_id::kind::CurationSource,
    >::generate()
    .as_uuid();
    let mut tx = api.pool().begin().await.map_err(sql_err)?;
    sqlx::query(
        "INSERT INTO curation_source \
         (public_id, source_key, display_name, provenance_kind, canonical_origin, weight_scaled, \
          trusted_refresh, trusted_max_delta_pct, refresh_schedule_id, revision) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 1)",
    )
    .bind(public_id)
    .bind(&body.source_key)
    .bind(&body.display_name)
    .bind(&body.provenance_kind)
    .bind(body.canonical_origin.as_deref())
    .bind(i32::try_from(weight.scaled()).unwrap_or(10_000))
    .bind(body.trusted_refresh)
    .bind(body.trusted_max_delta_pct)
    .bind(refresh_schedule)
    .execute(&mut *tx)
    .await
    .map_err(sql_err)?;
    crate::store::operations::insert_audit_in_tx(
        &mut tx,
        &authenticated.account_public(),
        "curation.source.create",
        &body.source_key,
        "created Curation source",
    )
    .await
    .map_err(ApiError::from_store)?;
    tx.commit().await.map_err(sql_err)?;
    load_source(api.pool(), public_id)
        .await
        .map_err(sql_err)?
        .map(Json)
        .ok_or_else(|| ApiError::not_found("source"))
}

/// `PATCH /api/v1/admin/curation-sources/{source_id}`
#[allow(clippy::too_many_lines)]
pub async fn update_source(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(source_id): Path<String>,
    Json(body): Json<UpdateSourceBody>,
) -> Result<Json<SourceDto>, ApiError> {
    let api = write_api(&state, &authenticated).await?;
    let public_id =
        path_id::<melodee_domain::public_id::kind::CurationSource>(&source_id, "source")?;
    if body
        .provenance_kind
        .as_deref()
        .is_some_and(|value| !provenance_known(value))
    {
        return Err(ApiError::bad_request(
            "invalid_provenance",
            "provenanceKind is invalid",
        ));
    }
    if body
        .trusted_max_delta_pct
        .is_some_and(|value| !(0..=100).contains(&value))
    {
        return Err(ApiError::bad_request(
            "invalid_delta",
            "trustedMaxDeltaPct must be 0-100",
        ));
    }
    let weight = body
        .weight
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(melodee_domain::acclaim::Weight::parse)
        .transpose()
        .map_err(|_| {
            ApiError::bad_request(
                "invalid_weight",
                "weight must be 0-10 with at most 4 decimals",
            )
        })?
        .map(|weight| i32::try_from(weight.scaled()).unwrap_or(10_000));
    let refresh_schedule =
        resolve_refresh_schedule(api.pool(), body.refresh_schedule_id.as_deref()).await?;
    let mut tx = api.pool().begin().await.map_err(sql_err)?;
    let current =
        sqlx::query("SELECT id, revision FROM curation_source WHERE public_id = $1 FOR UPDATE")
            .bind(public_id.as_uuid())
            .fetch_optional(&mut *tx)
            .await
            .map_err(sql_err)?
            .ok_or_else(|| ApiError::not_found("source"))?;
    if current.get::<i64, _>("revision") != body.expected_revision {
        return Err(ApiError::from_store(
            crate::store::StoreError::RevisionConflict {
                scope: format!("curation_source:{public_id}"),
            },
        ));
    }
    sqlx::query(
        "UPDATE curation_source SET \
             display_name = COALESCE($2, display_name), \
             provenance_kind = COALESCE($3, provenance_kind), \
             canonical_origin = COALESCE($4, canonical_origin), \
             weight_scaled = COALESCE($5, weight_scaled), \
             trusted_refresh = COALESCE($6, trusted_refresh), \
             trusted_max_delta_pct = COALESCE($7, trusted_max_delta_pct), \
             refresh_schedule_id = CASE WHEN $8 THEN $9 ELSE refresh_schedule_id END, \
             revision = revision + 1, updated_at = now() \
         WHERE id = $1",
    )
    .bind(current.get::<i64, _>("id"))
    .bind(body.display_name.as_deref())
    .bind(body.provenance_kind.as_deref())
    .bind(body.canonical_origin.as_deref())
    .bind(weight)
    .bind(body.trusted_refresh)
    .bind(body.trusted_max_delta_pct)
    .bind(refresh_schedule.is_some())
    .bind(refresh_schedule.flatten())
    .execute(&mut *tx)
    .await
    .map_err(sql_err)?;
    crate::store::operations::insert_audit_in_tx(
        &mut tx,
        &authenticated.account_public(),
        "curation.source.update",
        &public_id.to_hyphenated(),
        "updated Curation source policy",
    )
    .await
    .map_err(ApiError::from_store)?;
    tx.commit().await.map_err(sql_err)?;
    load_source(api.pool(), public_id.as_uuid())
        .await
        .map_err(sql_err)?
        .map(Json)
        .ok_or_else(|| ApiError::not_found("source"))
}

fn empty_metadata() -> crate::curations::import::ImportMetadata {
    crate::curations::import::ImportMetadata {
        source_key: String::new(),
        source_name: String::new(),
        curation_key: String::new(),
        edition_key: String::new(),
        title: String::new(),
        classification: String::new(),
        ordering: String::new(),
        scoring_suggested: false,
        curator: None,
        source_url: None,
        period: None,
        market: None,
        criteria: None,
        updated: None,
        published: None,
        genre: None,
        tags: Vec::new(),
        expected_size: None,
        weight_suggested: None,
        description: None,
        exclusions: Vec::new(),
        extensions: None,
    }
}

/// Import creation body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateImportBody {
    /// Input category.
    pub input_kind: String,
    /// URL for a URL import.
    pub url: Option<String>,
    /// Pasted/uploaded UTF-8 text for text imports.
    pub text: Option<String>,
    /// Base64-encoded bounded XLSX bytes; parsed in memory, never stored.
    pub file_base64: Option<String>,
    /// Original file name.
    pub file_name: Option<String>,
    /// Worksheet name for XLSX input.
    pub worksheet: Option<String>,
    /// Curation/source metadata for formats that do not carry it.
    pub metadata: Option<crate::curations::import::ImportMetadata>,
    /// Manual rows.
    pub rows: Option<Vec<crate::curations::import::DraftRow>>,
}

/// Import creation result.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportCreatedDto {
    /// Import public id.
    pub id: String,
    /// Draft revision.
    pub revision: i64,
    /// Current status.
    pub status: String,
    /// Fetch job public id, when queued.
    pub job_id: Option<String>,
}

/// Import detail.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportDetailDto {
    /// Import public id.
    pub id: String,
    /// Draft revision.
    pub revision: i64,
    /// Current status.
    pub status: String,
    /// Metadata.
    pub metadata: crate::curations::import::ImportMetadata,
    /// Candidate rows.
    pub rows: Vec<crate::curations::import::DraftRow>,
    /// Diagnostics.
    pub diagnostics: Vec<crate::curations::import::Diagnostic>,
    /// Curation public id, when already linked.
    pub curation_id: Option<String>,
    /// Current error code.
    pub error_code: Option<String>,
}

/// Import list item.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummaryDto {
    /// Import public id.
    pub id: String,
    /// Input category.
    pub input_kind: String,
    /// Requested URL.
    pub input_url: Option<String>,
    /// Original file name.
    pub input_name: Option<String>,
    /// Current status.
    pub status: String,
    /// Draft revision.
    pub revision: i64,
    /// Row count.
    pub row_count: i64,
    /// Creation time.
    pub created_at: Option<String>,
    /// Completion time.
    pub completed_at: Option<String>,
    /// Error code.
    pub error_code: Option<String>,
}

/// `GET /api/v1/admin/curation-imports`
pub async fn list_imports(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<Vec<ImportSummaryDto>>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let rows = sqlx::query(
        "SELECT i.public_id::text AS public_id, i.input_kind, i.input_url, i.input_name, \
                i.status, i.draft_revision, \
                (SELECT count(*)::bigint FROM curation_import_row r WHERE r.import_id = i.id) AS row_count, \
                i.created_at::text AS created_at, i.completed_at::text AS completed_at, i.error_code \
         FROM curation_import_run i ORDER BY i.created_at DESC, i.id DESC LIMIT 200",
    )
    .fetch_all(api.pool())
    .await
    .map_err(sql_err)?;
    Ok(Json(
        rows.iter()
            .map(|row| ImportSummaryDto {
                id: row.get("public_id"),
                input_kind: row.get("input_kind"),
                input_url: row.get("input_url"),
                input_name: row.get("input_name"),
                status: row.get("status"),
                revision: row.get("draft_revision"),
                row_count: row.get("row_count"),
                created_at: row.get("created_at"),
                completed_at: row.get("completed_at"),
                error_code: row.get("error_code"),
            })
            .collect(),
    ))
}

/// `POST /api/v1/admin/curation-imports`
#[allow(clippy::too_many_lines)]
pub async fn create_import(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<CreateImportBody>,
) -> Result<Json<ImportCreatedDto>, ApiError> {
    use crate::curations::html::{HtmlOptions, parse_html};
    use crate::curations::import::{
        parse_delimited, parse_markdown, parse_paste, parse_portable_json,
    };

    let api = write_api(&state, &authenticated).await?;
    let actor = authenticated.account_public();
    let input_kind = body.input_kind.as_str();
    if !matches!(
        input_kind,
        "url" | "paste" | "manual" | "json" | "csv" | "tsv" | "html" | "markdown" | "xlsx"
    ) {
        return Err(ApiError::bad_request(
            "unsupported_import",
            "this import format is not supported by this endpoint",
        ));
    }
    let mut input_url = None;
    let mut job_id = None;
    let mut metadata = body.metadata.clone();
    let mut rows = body.rows.clone().unwrap_or_default();
    let mut diagnostics = Vec::new();
    if input_kind == "url" {
        let url = body
            .url
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| ApiError::bad_request("missing_url", "url is required"))?;
        let parsed = reqwest::Url::parse(url)
            .map_err(|_| ApiError::bad_request("invalid_url", "url is not valid"))?;
        if !matches!(parsed.scheme(), "http" | "https")
            || parsed.username() != ""
            || parsed.password().is_some()
        {
            return Err(ApiError::bad_request(
                "invalid_url",
                "url must be a credential-free public document URL",
            ));
        }
        input_url = Some(url.to_owned());
        metadata.get_or_insert_with(empty_metadata);
    } else {
        if input_kind != "json" && metadata.is_none() {
            return Err(ApiError::bad_request(
                "metadata_required",
                "metadata is required for this import format",
            ));
        }
        let text = if matches!(input_kind, "manual" | "xlsx") {
            ""
        } else {
            body.text.as_deref().ok_or_else(|| {
                ApiError::bad_request("missing_text", "text is required for this import format")
            })?
        };
        match input_kind {
            "json" => {
                let parsed = parse_portable_json(text.as_bytes())
                    .map_err(|error| ApiError::bad_request("invalid_import", error.to_string()))?;
                if let Some(mut parsed_meta) = parsed.metadata {
                    if let Some(req_meta) = metadata.as_ref()
                        && !req_meta.title.trim().is_empty()
                        && req_meta.title.trim() != "Imported Curation"
                    {
                        req_meta.title.trim().clone_into(&mut parsed_meta.title);
                    }
                    metadata = Some(parsed_meta);
                }
                rows = parsed.rows;
                diagnostics = parsed.diagnostics;
            }
            "csv" | "tsv" => {
                let parsed = parse_delimited(
                    text.as_bytes(),
                    if input_kind == "csv" { b',' } else { b'\t' },
                )
                .map_err(|error| ApiError::bad_request("invalid_import", error.to_string()))?;
                rows = parsed.rows;
                diagnostics = parsed.diagnostics;
            }
            "markdown" => {
                let parsed = parse_markdown(text.as_bytes())
                    .map_err(|error| ApiError::bad_request("invalid_import", error.to_string()))?;
                rows = parsed.rows;
                diagnostics = parsed.diagnostics;
            }
            "paste" => {
                let parsed = parse_paste(text.as_bytes())
                    .map_err(|error| ApiError::bad_request("invalid_import", error.to_string()))?;
                rows = parsed.rows;
                diagnostics = parsed.diagnostics;
            }
            "html" => {
                let document = parse_html(text.as_bytes(), HtmlOptions::default())
                    .map_err(|error| ApiError::bad_request("invalid_import", error.to_string()))?;
                rows = document.parsed.rows;
                diagnostics = document.parsed.diagnostics;
            }
            "xlsx" => {
                use base64::Engine as _;
                let encoded = body.file_base64.as_deref().ok_or_else(|| {
                    ApiError::bad_request("missing_file", "fileBase64 is required for XLSX input")
                })?;
                if encoded.len() > 48 * 1024 * 1024 {
                    return Err(ApiError::bad_request(
                        "import_too_large",
                        "the encoded XLSX input exceeds the configured bound",
                    ));
                }
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .map_err(|_| {
                        ApiError::bad_request("invalid_file", "fileBase64 is not valid base64")
                    })?;
                let document =
                    crate::curations::import::parse_workbook(&bytes, body.worksheet.as_deref())
                        .map_err(|error| {
                            ApiError::bad_request("invalid_import", error.to_string())
                        })?;
                rows = document.rows;
                diagnostics = document.diagnostics;
            }
            "manual" if rows.is_empty() => {
                return Err(ApiError::bad_request(
                    "missing_rows",
                    "manual imports require at least one review row",
                ));
            }
            _ => {}
        }
    }
    let metadata_value = metadata.ok_or_else(|| {
        ApiError::bad_request("metadata_required", "metadata is required for this import")
    })?;
    let created = crate::store::curations::create_import(
        api.pool(),
        crate::store::curations::NewImport {
            metadata: metadata_value,
            rows,
            diagnostics,
            input_kind: input_kind.to_owned(),
            input_url: input_url.clone(),
            input_name: body.file_name.clone(),
            content_digest: None,
            requested_by: actor.clone(),
        },
    )
    .await
    .map_err(ApiError::from_store)?;
    if input_kind == "url" {
        use melodee_domain::jobs::{JobId, ResourceClass};
        use melodee_domain::reporting::Timestamp;
        let job = JobId::generate();
        let now = Timestamp::from_millis(super::system_now_ms());
        let payload = format!("{{\"importId\":\"{}\"}}", created.public_id);
        crate::store::jobs::enqueue_with_argument(
            api.pool(),
            job,
            melodee_domain::jobs::JobKind::CurationImport,
            0,
            &[ResourceClass::Network, ResourceClass::Cpu],
            now,
            &payload,
        )
        .await
        .map_err(ApiError::from_store)?;
        let internal_job: Option<i64> =
            sqlx::query_scalar("SELECT id FROM job WHERE public_id = $1")
                .bind(job.public_id().as_uuid())
                .fetch_optional(api.pool())
                .await
                .map_err(sql_err)?;
        if let Some(internal_job) = internal_job {
            sqlx::query("UPDATE curation_import_run SET job_id = $2 WHERE public_id = $1")
                .bind(created.public_id)
                .bind(internal_job)
                .execute(api.pool())
                .await
                .map_err(sql_err)?;
        }
        job_id = Some(job.public_id().to_hyphenated());
    }
    if let Some(ref job) = job_id {
        crate::store::operations::record_audit(
            api.pool(),
            &actor,
            "curation.import.request",
            &created.public_id.to_string(),
            &format!("queued fetch job {job}"),
        )
        .await
        .map_err(ApiError::from_store)?;
    }
    Ok(Json(ImportCreatedDto {
        id: created.public_id.to_string(),
        revision: created.revision,
        status: created.status,
        job_id,
    }))
}

/// `GET /api/v1/admin/curation-imports/{import_id}`
pub async fn import_detail(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(import_id): Path<String>,
) -> Result<Json<ImportDetailDto>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let id = path_id::<melodee_domain::public_id::kind::CurationImport>(&import_id, "import")?;
    let record = crate::store::curations::get_import(api.pool(), id.as_uuid())
        .await
        .map_err(ApiError::from_store)?;
    Ok(Json(ImportDetailDto {
        id: record.public_id.to_string(),
        revision: record.revision,
        status: record.status,
        metadata: record.metadata,
        rows: record.rows,
        diagnostics: record.diagnostics,
        curation_id: record.curation_public_id.map(|value| value.to_string()),
        error_code: record.error_code,
    }))
}

/// Apply body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyImportBody {
    /// Expected reviewed draft revision.
    pub expected_revision: i64,
}

/// `POST /api/v1/admin/curation-imports/{import_id}/apply`
pub async fn apply_import(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(import_id): Path<String>,
    Json(body): Json<ApplyImportBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = write_api(&state, &authenticated).await?;
    let id = path_id::<melodee_domain::public_id::kind::CurationImport>(&import_id, "import")?;
    let outcome = crate::store::curations::publish_import(
        api.pool(),
        id.as_uuid(),
        body.expected_revision,
        &authenticated.account_public(),
    )
    .await
    .map_err(ApiError::from_store)?;
    let value = match outcome {
        PublishOutcome::Published {
            curation_public_id,
            edition_public_id,
            generation_public_id,
        } => serde_json::json!({
            "curationId": curation_public_id.to_string(),
            "editionId": edition_public_id.to_string(),
            "generationId": generation_public_id.to_string(),
            "unchanged": false
        }),
        PublishOutcome::Unchanged {
            curation_public_id,
            edition_public_id,
        } => serde_json::json!({
            "curationId": curation_public_id.to_string(),
            "editionId": edition_public_id.to_string(),
            "unchanged": true
        }),
    };
    Ok(Json(value))
}

/// `POST /api/v1/admin/curation-imports/{import_id}/cancel`
pub async fn cancel_import(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(import_id): Path<String>,
) -> Result<Json<ImportDetailDto>, ApiError> {
    let api = write_api(&state, &authenticated).await?;
    let id = path_id::<melodee_domain::public_id::kind::CurationImport>(&import_id, "import")?;
    let updated = sqlx::query(
        "UPDATE curation_import_run SET status = 'cancelled', updated_at = now(), completed_at = now() \
         WHERE public_id = $1 AND status NOT IN ('published', 'applying') RETURNING public_id",
    )
    .bind(id.as_uuid())
    .fetch_optional(api.pool())
    .await
    .map_err(sql_err)?;
    if updated.is_none() {
        return Err(ApiError::not_found("cancellable import"));
    }
    crate::store::operations::record_audit(
        api.pool(),
        &authenticated.account_public(),
        "curation.import.cancel",
        &id.to_hyphenated(),
        "cancelled staged import",
    )
    .await
    .map_err(ApiError::from_store)?;
    import_detail(State(state), Extension(authenticated), Path(import_id)).await
}

/// `GET /api/v1/admin/curation-sources/{source_id}`
pub async fn source_detail(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(source_id): Path<String>,
) -> Result<Json<SourceDto>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let id = path_id::<melodee_domain::public_id::kind::CurationSource>(&source_id, "source")?;
    load_source(api.pool(), id.as_uuid())
        .await
        .map_err(sql_err)?
        .map(Json)
        .ok_or_else(|| ApiError::not_found("source"))
}

/// Missing report query.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MissingQuery {
    /// Minimum distinct Curation count.
    pub min_curations: Option<i64>,
    /// Include explicitly Ignored references.
    pub include_ignored: Option<bool>,
    /// `json` (default) or `csv`.
    pub format: Option<String>,
    /// Optional JSON page size. CSV export is always complete.
    pub limit: Option<i64>,
    /// Optional JSON page offset.
    pub offset: Option<i64>,
}

/// One consolidated missing reference.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingRowDto {
    /// Reference public id.
    pub reference_id: String,
    /// Preferred Artist credit.
    pub artist: String,
    /// Preferred Release title.
    pub release: String,
    /// Original year, or null.
    pub year: Option<i16>,
    /// Distinct active Curation count.
    pub curation_count: i64,
    /// Best exact published rank.
    pub best_rank: Option<i32>,
    /// Linked Release, when one exists.
    pub release_id: Option<String>,
    /// Shared preference.
    pub preference: String,
    /// Total source occurrences of this missing reference.
    pub occurrences: i64,
    /// Editions whose requirements are unmet.
    pub edition_ids: Vec<String>,
    /// Exact score micro-points.
    pub score_micros: Option<String>,
}

/// Missing report JSON envelope.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingReportDto {
    /// Number of distinct rows.
    pub total: i64,
    /// Rows in deterministic report order.
    pub rows: Vec<MissingRowDto>,
}

fn csv_text(value: &str) -> String {
    let trimmed = value
        .trim_start_matches(|character: char| character.is_whitespace() || character.is_control());
    let mut safe = if trimmed.starts_with(['=', '+', '-', '@']) {
        format!("'{value}")
    } else {
        value.to_owned()
    };
    if safe.contains([',', '"', '\n', '\r']) {
        safe = format!("\"{}\"", safe.replace('"', "\"\""));
    }
    safe
}

/// `GET /api/v1/admin/reports/curation-missing`
#[allow(clippy::too_many_lines)]
pub async fn missing_report(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<MissingQuery>,
) -> Result<Response, ApiError> {
    let api = report_api(&state, &authenticated).await?;
    let format = query.format.as_deref().unwrap_or("json");
    if !matches!(format, "json" | "csv") {
        return Err(ApiError::bad_request(
            "invalid_format",
            "format must be json or csv",
        ));
    }
    let minimum = query.min_curations.unwrap_or(1).clamp(1, 100_000);
    let include_ignored = query.include_ignored.unwrap_or(false);
    if format == "csv" {
        use futures_util::StreamExt;
        let rows = sqlx::query(
            "WITH gen AS (SELECT id FROM curation_score_generation WHERE status = 'active' LIMIT 1), \
             missing AS ( \
                 SELECT p.reference_id, COUNT(DISTINCT p.curation_id)::bigint AS curation_count \
                 FROM curation_missing_summary p \
                 JOIN curation c ON c.id = p.curation_id \
                  AND c.active_edition_id = p.edition_id AND c.state = 'active' \
                 GROUP BY p.reference_id \
             ) \
             SELECT r.preferred_artist, r.title, r.original_year, m.curation_count, g.score_micros \
             FROM missing m \
             JOIN curation_reference r ON r.id = m.reference_id \
             LEFT JOIN curation_preference p ON p.reference_id = r.id \
             LEFT JOIN gen ON TRUE \
             LEFT JOIN curation_global_summary g ON g.generation_id = gen.id AND g.reference_id = r.id \
             WHERE m.curation_count >= $1 \
               AND ($2::boolean OR COALESCE(p.preference, 'neutral') <> 'ignored') \
             ORDER BY m.curation_count DESC, g.score_micros DESC NULLS LAST, \
                      r.preferred_artist, r.title, r.original_year NULLS LAST, r.public_id",
        )
        .bind(minimum)
        .bind(include_ignored)
        .fetch(api.pool());
        let header = futures_util::stream::once(async {
            Ok::<axum::body::Bytes, std::io::Error>(axum::body::Bytes::from_static(
                b"Artist,Release,Year,CurationCount\n",
            ))
        });
        let body = futures_util::stream::unfold(rows, |mut rows| async move {
            rows.next().await.map(|row| {
                let line = row
                    .map(|row| {
                        let artist: String = row.get("preferred_artist");
                        let release: String = row.get("title");
                        let year: Option<i16> = row.get("original_year");
                        let count: i64 = row.get("curation_count");
                        let mut line = String::new();
                        line.push_str(&csv_text(&artist));
                        line.push(',');
                        line.push_str(&csv_text(&release));
                        line.push(',');
                        if let Some(year) = year {
                            line.push_str(&year.to_string());
                        }
                        line.push(',');
                        line.push_str(&count.to_string());
                        line.push('\n');
                        axum::body::Bytes::from(line)
                    })
                    .map_err(std::io::Error::other);
                (line, rows)
            })
        });
        let mut response = axum::body::Body::from_stream(header.chain(body)).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            axum::http::HeaderValue::from_static("text/csv; charset=utf-8"),
        );
        response.headers_mut().insert(
            header::CONTENT_DISPOSITION,
            axum::http::HeaderValue::from_static("attachment; filename=curation-missing.csv"),
        );
        return Ok(response);
    }
    let page_limit = if format == "csv" {
        10_000_000_i64
    } else {
        query.limit.unwrap_or(10_000_000).clamp(0, 10_000_000)
    };
    let page_offset = if format == "csv" {
        0_i64
    } else {
        query.offset.unwrap_or(0).clamp(0, 10_000_000)
    };
    let rows = sqlx::query(
        "WITH gen AS (SELECT id FROM curation_score_generation WHERE status = 'active' LIMIT 1), \
         missing AS ( \
             SELECT p.reference_id, SUM(p.occurrences)::bigint AS occurrences, \
                    COUNT(DISTINCT p.curation_id)::bigint AS curation_count, \
                    MIN(p.best_rank) AS best_rank, \
                    ARRAY_AGG(DISTINCT e.public_id::text ORDER BY e.public_id::text) AS edition_ids \
             FROM curation_missing_summary p \
             JOIN curation c ON c.id = p.curation_id \
              AND c.active_edition_id = p.edition_id AND c.state = 'active' \
             JOIN curation_edition e ON e.id = p.edition_id \
             GROUP BY p.reference_id \
         ) \
         SELECT r.public_id::text AS reference_id, r.preferred_artist, r.title, r.original_year, \
                m.curation_count, m.best_rank, rel.public_id::text AS release_id, \
                COALESCE(p.preference, 'neutral') AS preference, m.occurrences, m.edition_ids, g.score_micros \
         FROM missing m \
         JOIN curation_reference r ON r.id = m.reference_id \
         LEFT JOIN curation_catalog_link l ON l.reference_id = r.id \
         LEFT JOIN release rel ON rel.id = l.release_id \
         LEFT JOIN curation_preference p ON p.reference_id = r.id \
         LEFT JOIN gen ON TRUE \
         LEFT JOIN curation_global_summary g ON g.generation_id = gen.id AND g.reference_id = r.id \
         WHERE m.curation_count >= $1 \
           AND ($2::boolean OR COALESCE(p.preference, 'neutral') <> 'ignored') \
         ORDER BY m.curation_count DESC, g.score_micros DESC NULLS LAST, \
                  r.preferred_artist, r.title, r.original_year NULLS LAST, r.public_id \
         LIMIT $3 OFFSET $4",
    )
    .bind(minimum)
    .bind(include_ignored)
    .bind(page_limit)
    .bind(page_offset)
    .fetch_all(api.pool())
    .await
    .map_err(sql_err)?;
    let total: i64 = if format == "csv" {
        i64::try_from(rows.len()).unwrap_or(i64::MAX)
    } else {
        sqlx::query_scalar(
            "WITH missing AS ( \
                 SELECT p.reference_id, COUNT(DISTINCT p.curation_id)::bigint AS curation_count \
                 FROM curation_missing_summary p \
                 JOIN curation c ON c.id = p.curation_id \
                  AND c.active_edition_id = p.edition_id AND c.state = 'active' \
                 GROUP BY p.reference_id \
             ) \
             SELECT count(*)::bigint FROM missing m \
             JOIN curation_reference r ON r.id = m.reference_id \
             LEFT JOIN curation_preference p ON p.reference_id = r.id \
             WHERE m.curation_count >= $1 \
               AND ($2::boolean OR COALESCE(p.preference, 'neutral') <> 'ignored')",
        )
        .bind(minimum)
        .bind(include_ignored)
        .fetch_one(api.pool())
        .await
        .map_err(sql_err)?
    };
    let rows = rows
        .iter()
        .map(|row| MissingRowDto {
            reference_id: row.get("reference_id"),
            artist: row.get("preferred_artist"),
            release: row.get("title"),
            year: row.get("original_year"),
            curation_count: row.get("curation_count"),
            best_rank: row.get("best_rank"),
            release_id: row.get("release_id"),
            preference: row.get("preference"),
            occurrences: row.get("occurrences"),
            edition_ids: row.get("edition_ids"),
            score_micros: row
                .get::<Option<i64>, _>("score_micros")
                .map(|value| value.to_string()),
        })
        .collect::<Vec<_>>();
    Ok(Json(MissingReportDto { total, rows }).into_response())
}

/// `POST /api/v1/admin/curations/{curation_id}/editions/{edition_id}/activate`
pub async fn activate_edition(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((curation_id, edition_id)): Path<(String, String)>,
    Json(body): Json<ExpectedRevisionBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = write_api(&state, &authenticated).await?;
    let curation = path_id::<melodee_domain::public_id::kind::Curation>(&curation_id, "curation")?;
    let edition =
        path_id::<melodee_domain::public_id::kind::CurationEdition>(&edition_id, "edition")?;
    let result = crate::store::curations::activate_edition(
        api.pool(),
        curation.as_uuid(),
        edition.as_uuid(),
        body.expected_revision,
        &authenticated.account_public(),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(
        serde_json::json!({"generationId": result.public_id.to_string()}),
    ))
}

/// Curation metadata update body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCurationBody {
    /// Expected Curation revision.
    pub expected_revision: i64,
    /// Optional title.
    pub title: Option<String>,
    /// Optional description.
    pub description: Option<String>,
    /// Optional scoring toggle.
    pub scoring_enabled: Option<bool>,
    /// Optional decimal weight.
    pub weight: Option<String>,
}

/// `PATCH /api/v1/admin/curations/{curation_id}`
pub async fn update_curation(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(curation_id): Path<String>,
    Json(body): Json<UpdateCurationBody>,
) -> Result<Json<CurationDto>, ApiError> {
    let api = write_api(&state, &authenticated).await?;
    let id = path_id::<melodee_domain::public_id::kind::Curation>(&curation_id, "curation")?;
    if body
        .title
        .as_deref()
        .is_some_and(|value| value.trim().is_empty() || value.chars().count() > 500)
    {
        return Err(ApiError::bad_request(
            "invalid_title",
            "title must be 1-500 characters",
        ));
    }
    let weight = body
        .weight
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(melodee_domain::acclaim::Weight::parse)
        .transpose()
        .map_err(|_| {
            ApiError::bad_request(
                "invalid_weight",
                "weight must be 0-10 with at most 4 decimals",
            )
        })?
        .map(|weight| i32::try_from(weight.scaled()).unwrap_or(10_000));
    let mut tx = api.pool().begin().await.map_err(sql_err)?;
    let row = sqlx::query("SELECT id, revision FROM curation WHERE public_id = $1 FOR UPDATE")
        .bind(id.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(sql_err)?
        .ok_or_else(|| ApiError::not_found("curation"))?;
    if row.get::<i64, _>("revision") != body.expected_revision {
        return Err(ApiError::from_store(
            crate::store::StoreError::RevisionConflict {
                scope: format!("curation:{id}"),
            },
        ));
    }
    sqlx::query(
        "UPDATE curation SET title = COALESCE($2, title), \
                description = COALESCE($3, description), \
                scoring_enabled = COALESCE($4, scoring_enabled), \
                weight_scaled = COALESCE($5, weight_scaled), \
                revision = revision + 1, updated_at = now() WHERE id = $1",
    )
    .bind(row.get::<i64, _>("id"))
    .bind(body.title.as_deref())
    .bind(body.description.as_deref())
    .bind(body.scoring_enabled)
    .bind(weight)
    .execute(&mut *tx)
    .await
    .map_err(sql_err)?;
    crate::store::operations::insert_audit_in_tx(
        &mut tx,
        &authenticated.account_public(),
        "curation.update",
        &id.to_hyphenated(),
        "updated Curation metadata",
    )
    .await
    .map_err(ApiError::from_store)?;
    tx.commit().await.map_err(sql_err)?;
    let rows = load_curations(api.pool(), Some(id.as_uuid()), None, None, None)
        .await
        .map_err(sql_err)?;
    rows.into_iter()
        .next()
        .map(Json)
        .ok_or_else(|| ApiError::not_found("curation"))
}

/// Reference membership row.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceMembershipDto {
    /// Curation public id.
    pub curation_id: String,
    /// Curation title.
    pub curation_title: String,
    /// Source position.
    pub position: i32,
    /// Published rank.
    pub rank: Option<i32>,
    /// Entry target review state.
    pub match_state: String,
    /// Collection state.
    pub status: Option<String>,
}

/// Reference detail.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceDto {
    /// Reference public id.
    pub id: String,
    /// Preferred Artist.
    pub artist: String,
    /// Preferred title.
    pub title: String,
    /// Original year.
    pub year: Option<i16>,
    /// Release kind.
    pub release_kind: Option<String>,
    /// Disambiguation.
    pub disambiguation: Option<String>,
    /// Verified missing marker.
    pub verified_missing: bool,
    /// Retired marker.
    pub retired: bool,
    /// Revision.
    pub revision: i64,
    /// Linked canonical Release, when present.
    pub release_id: Option<String>,
    /// Link compatibility state.
    pub link_state: Option<String>,
    /// Shared preference.
    pub preference: String,
    /// Preference revision.
    pub preference_revision: i64,
    /// Source memberships.
    pub memberships: Vec<ReferenceMembershipDto>,
    /// Discovery-only candidate Releases awaiting confirmation.
    pub candidates: Vec<ReferenceCandidateDto>,
}

/// One discovery-only candidate Release.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceCandidateDto {
    /// Candidate Release public id.
    pub release_id: String,
    /// Candidate title.
    pub title: String,
    /// Candidate main Artist.
    pub artist: String,
    /// Candidate original year.
    pub year: Option<i16>,
    /// Discovery reason.
    pub reason: String,
}

/// `GET /api/v1/admin/curation-references/{reference_id}`
pub async fn reference_detail(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(reference_id): Path<String>,
) -> Result<Json<ReferenceDto>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let id = path_id::<melodee_domain::public_id::kind::CurationReference>(
        &reference_id,
        "curation reference",
    )?;
    let row = sqlx::query(
        "SELECT r.public_id::text AS public_id, r.preferred_artist, r.title, r.original_year, \
                r.release_kind, r.disambiguation, r.verified_missing, \
                (r.retired_at IS NOT NULL) AS retired, r.revision, \
                rel.public_id::text AS release_id, l.compatibility_state AS link_state, \
                COALESCE(p.preference, 'neutral') AS preference, COALESCE(p.revision, 0) AS preference_revision \
         FROM curation_reference r \
         LEFT JOIN curation_catalog_link l ON l.reference_id = r.id \
         LEFT JOIN release rel ON rel.id = l.release_id \
         LEFT JOIN curation_preference p ON p.reference_id = r.id \
         WHERE r.public_id = $1",
    )
    .bind(id.as_uuid())
    .fetch_optional(api.pool())
    .await
    .map_err(sql_err)?
    .ok_or_else(|| ApiError::not_found("curation reference"))?;
    let memberships = sqlx::query(
        "SELECT c.public_id::text AS curation_id, c.title AS curation_title, e.position, \
                e.published_rank, t.review_state, o.state \
         FROM curation_entry_target t \
         JOIN curation_entry e ON e.id = t.entry_id \
         JOIN curation_edition ed ON ed.id = e.edition_id \
         JOIN curation c ON c.id = ed.curation_id \
         LEFT JOIN curation_collection_observation o ON o.edition_id = e.edition_id \
              AND o.reference_id = t.reference_id \
         WHERE t.reference_id = (SELECT id FROM curation_reference WHERE public_id = $1) \
         ORDER BY c.title, e.position, t.subposition",
    )
    .bind(id.as_uuid())
    .fetch_all(api.pool())
    .await
    .map_err(sql_err)?;
    Ok(Json(ReferenceDto {
        id: row.get("public_id"),
        artist: row.get("preferred_artist"),
        title: row.get("title"),
        year: row.get("original_year"),
        release_kind: row.get("release_kind"),
        disambiguation: row.get("disambiguation"),
        verified_missing: row.get("verified_missing"),
        retired: row.get("retired"),
        revision: row.get("revision"),
        release_id: row.get("release_id"),
        link_state: row.get("link_state"),
        preference: row.get("preference"),
        preference_revision: row.get("preference_revision"),
        memberships: memberships
            .iter()
            .map(|membership| ReferenceMembershipDto {
                curation_id: membership.get("curation_id"),
                curation_title: membership.get("curation_title"),
                position: membership.get("position"),
                rank: membership.get("published_rank"),
                match_state: membership.get("review_state"),
                status: membership.get("state"),
            })
            .collect(),
        candidates: crate::store::curation_collection::reference_candidates(
            api.pool(),
            id.as_uuid(),
        )
        .await
        .map_err(|error| ApiError::internal(error.reason_code()))?
        .into_iter()
        .map(|candidate| ReferenceCandidateDto {
            release_id: candidate.release_id,
            title: candidate.title,
            artist: candidate.artist,
            year: candidate.year,
            reason: candidate.reason,
        })
        .collect(),
    }))
}

/// Candidate decision body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidateDecisionBody {
    /// Candidate Release public id.
    pub candidate_id: String,
    /// Optional reason.
    pub reason: Option<String>,
}

/// `POST /api/v1/admin/curation-references/{reference_id}/reject-candidate`
pub async fn reject_candidate(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(reference_id): Path<String>,
    Json(body): Json<CandidateDecisionBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = write_api(&state, &authenticated).await?;
    let reference = path_id::<melodee_domain::public_id::kind::CurationReference>(
        &reference_id,
        "curation reference",
    )?;
    let candidate =
        path_id::<melodee_domain::public_id::kind::Release>(&body.candidate_id, "release")?;
    crate::store::curation_collection::reject_reference_candidate(
        api.pool(),
        reference.as_uuid(),
        candidate.as_uuid(),
        body.reason.as_deref(),
        &authenticated.account_public(),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(serde_json::json!({"status": "rejected"})))
}

/// `POST /api/v1/admin/curation-references/{reference_id}/confirm-candidate`
pub async fn confirm_candidate(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(reference_id): Path<String>,
    Json(body): Json<CandidateDecisionBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = write_api(&state, &authenticated).await?;
    let reference = path_id::<melodee_domain::public_id::kind::CurationReference>(
        &reference_id,
        "curation reference",
    )?;
    let candidate =
        path_id::<melodee_domain::public_id::kind::Release>(&body.candidate_id, "release")?;
    crate::store::curation_collection::confirm_reference_candidate(
        api.pool(),
        reference.as_uuid(),
        candidate.as_uuid(),
        &authenticated.account_public(),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(serde_json::json!({"status": "confirmed"})))
}

/// Preference body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreferenceBody {
    /// neutral, wanted or ignored.
    pub preference: String,
    /// Optional reason.
    pub reason: Option<String>,
    /// Expected preference revision.
    pub expected_revision: i64,
}

/// `PUT /api/v1/admin/curation-references/{reference_id}/preference`
pub async fn set_preference(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(reference_id): Path<String>,
    Json(body): Json<PreferenceBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = write_api(&state, &authenticated).await?;
    let id = path_id::<melodee_domain::public_id::kind::CurationReference>(
        &reference_id,
        "curation reference",
    )?;
    let revision = crate::store::curation_collection::set_preference(
        api.pool(),
        id.as_uuid(),
        &body.preference,
        body.reason.as_deref(),
        body.expected_revision,
        &authenticated.account_public(),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(serde_json::json!({"revision": revision})))
}

/// Reference merge body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeReferenceBody {
    /// Surviving reference public id.
    pub target_reference_id: String,
    /// Expected source reference revision.
    pub source_revision: i64,
    /// Expected target reference revision.
    pub target_revision: i64,
    /// Operator reason.
    pub reason: String,
}

/// `POST /api/v1/admin/curation-references/{reference_id}/merge`
pub async fn merge_reference(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(reference_id): Path<String>,
    Json(body): Json<MergeReferenceBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = write_api(&state, &authenticated).await?;
    let source = path_id::<melodee_domain::public_id::kind::CurationReference>(
        &reference_id,
        "curation reference",
    )?;
    let target = path_id::<melodee_domain::public_id::kind::CurationReference>(
        &body.target_reference_id,
        "target reference",
    )?;
    let result = crate::store::curation_collection::merge_references(
        api.pool(),
        source.as_uuid(),
        target.as_uuid(),
        body.source_revision,
        body.target_revision,
        &authenticated.account_public(),
        &body.reason,
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(serde_json::json!({
        "mergeId": result.merge_id,
        "targetReferenceId": result.target_public_id.to_string(),
        "generationId": result.generation.public_id.to_string()
    })))
}

/// Reference split body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitReferenceBody {
    /// Merge journal entry to reverse.
    pub merge_id: i64,
    /// Operator reason.
    pub reason: String,
}

/// `POST /api/v1/admin/curation-references/{reference_id}/split`
pub async fn split_reference(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path(reference_id): Path<String>,
    Json(body): Json<SplitReferenceBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = write_api(&state, &authenticated).await?;
    let _reference = path_id::<melodee_domain::public_id::kind::CurationReference>(
        &reference_id,
        "curation reference",
    )?;
    let result = crate::store::curation_collection::split_merged_reference(
        api.pool(),
        body.merge_id,
        &authenticated.account_public(),
        &body.reason,
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(serde_json::json!({
        "generationId": result.generation.public_id.to_string()
    })))
}

/// Combined-entry split body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitEntryBody {
    /// Expected target revision.
    pub expected_target_revision: i64,
    /// Distinct targets.
    pub targets: Vec<crate::curations::import::PortableTarget>,
    /// Operator reason.
    pub reason: String,
}

/// `POST /api/v1/admin/curations/{curation_id}/entries/{entry_id}/split`
pub async fn split_entry(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Path((curation_id, entry_id)): Path<(String, String)>,
    Json(body): Json<SplitEntryBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = write_api(&state, &authenticated).await?;
    let curation = path_id::<melodee_domain::public_id::kind::Curation>(&curation_id, "curation")?;
    let entry = path_id::<melodee_domain::public_id::kind::CurationEntry>(&entry_id, "entry")?;
    let belongs: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM curation_entry e JOIN curation_edition ed ON ed.id = e.edition_id \
         JOIN curation c ON c.id = ed.curation_id WHERE e.public_id = $1 AND c.public_id = $2)",
    )
    .bind(entry.as_uuid())
    .bind(curation.as_uuid())
    .fetch_one(api.pool())
    .await
    .map_err(sql_err)?;
    if !belongs {
        return Err(ApiError::not_found("curation entry"));
    }
    let result = crate::store::curation_collection::split_combined_entry(
        api.pool(),
        entry.as_uuid(),
        body.expected_target_revision,
        &body.targets,
        &authenticated.account_public(),
        &body.reason,
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(serde_json::json!({
        "generationId": result.generation.public_id.to_string()
    })))
}

async fn resolve_policy_scope(
    pool: &PgPool,
    scope_kind: &str,
    public_id: Option<&str>,
) -> Result<i64, ApiError> {
    match scope_kind {
        "instance" => Ok(0),
        "source" => {
            let id = public_id
                .ok_or_else(|| ApiError::bad_request("missing_scope_id", "scopeId is required"))?;
            let public = path_id::<melodee_domain::public_id::kind::CurationSource>(id, "source")?;
            sqlx::query_scalar("SELECT id FROM curation_source WHERE public_id = $1")
                .bind(public.as_uuid())
                .fetch_optional(pool)
                .await
                .map_err(sql_err)?
                .ok_or_else(|| ApiError::not_found("source"))
        }
        "curation" => {
            let id = public_id
                .ok_or_else(|| ApiError::bad_request("missing_scope_id", "scopeId is required"))?;
            let public = path_id::<melodee_domain::public_id::kind::Curation>(id, "curation")?;
            sqlx::query_scalar("SELECT id FROM curation WHERE public_id = $1")
                .bind(public.as_uuid())
                .fetch_optional(pool)
                .await
                .map_err(sql_err)?
                .ok_or_else(|| ApiError::not_found("curation"))
        }
        _ => Err(ApiError::bad_request(
            "invalid_scope",
            "scopeKind must be instance, source or curation",
        )),
    }
}

/// Policy query.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PolicyQuery {
    /// Scope kind (default instance).
    pub scope_kind: Option<String>,
    /// Source or Curation public id.
    pub scope_id: Option<String>,
}

/// Policy scope body.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicyBody {
    /// Scope kind.
    pub scope_kind: String,
    /// Source or Curation public id.
    pub scope_id: Option<String>,
    /// Policy values.
    pub policy: crate::store::curation_collection::QualificationPolicy,
    /// Expected revision, for writes.
    pub expected_revision: Option<i64>,
}

/// `GET /api/v1/admin/curation-policies`
pub async fn get_policy(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Query(query): Query<PolicyQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let scope_kind = query.scope_kind.as_deref().unwrap_or("instance");
    let scope_id = resolve_policy_scope(api.pool(), scope_kind, query.scope_id.as_deref()).await?;
    let (policy, revision) = crate::store::curation_collection::get_qualification_policy(
        api.pool(),
        scope_kind,
        scope_id,
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(serde_json::json!({
        "scopeKind": scope_kind,
        "scopeId": query.scope_id,
        "revision": revision,
        "policy": policy
    })))
}

/// `PUT /api/v1/admin/curation-policies`
pub async fn set_policy(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<PolicyBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api = write_api(&state, &authenticated).await?;
    let scope_id =
        resolve_policy_scope(api.pool(), &body.scope_kind, body.scope_id.as_deref()).await?;
    let revision = crate::store::curation_collection::set_qualification_policy(
        api.pool(),
        &body.scope_kind,
        scope_id,
        &body.policy,
        body.expected_revision.unwrap_or(0),
        &authenticated.account_public(),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(serde_json::json!({"revision": revision})))
}

/// `POST /api/v1/admin/curation-policies/preview`
pub async fn preview_policy(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<PolicyBody>,
) -> Result<Json<crate::store::curation_collection::PolicyPreview>, ApiError> {
    let api = read_api(&state, &authenticated).await?;
    let scope_id =
        resolve_policy_scope(api.pool(), &body.scope_kind, body.scope_id.as_deref()).await?;
    let preview = crate::store::curation_collection::preview_qualification_policy(
        api.pool(),
        &body.scope_kind,
        scope_id,
        &body.policy,
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(preview))
}
