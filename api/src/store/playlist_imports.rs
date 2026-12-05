//! Definition import plans, durable source mappings and idempotent receipts.
//!
//! Only normalized metadata is stored; uploaded bytes, browser paths and private
//! export payloads are never retained.

use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;

/// A durable idempotent operation receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    /// Normalized semantic digest of the request.
    pub semantic_digest: String,
    /// Result identity.
    pub result_public_id: Uuid,
    /// Applied revision.
    pub applied_revision: i64,
}

/// Receipt retention in milliseconds (seven days).
pub const RECEIPT_RETENTION_MS: i64 = 7 * 24 * 60 * 60 * 1_000;

/// Look up an actor/operation/idempotency-key receipt.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn find_receipt(
    pool: &PgPool,
    account_key: i64,
    operation: &str,
    idempotency_key: &str,
) -> Result<Option<Receipt>, StoreError> {
    let row: Option<(String, Uuid, i64)> = sqlx::query_as(
        "SELECT semantic_digest, result_public_id, applied_revision \
         FROM playlist_definition_receipt \
         WHERE actor_account_id = $1 AND operation = $2 AND idempotency_key = $3",
    )
    .bind(account_key)
    .bind(operation)
    .bind(idempotency_key)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(semantic_digest, result_public_id, applied_revision)| Receipt {
            semantic_digest,
            result_public_id,
            applied_revision,
        },
    ))
}

/// Insert a durable idempotent receipt.
///
/// # Errors
/// Returns [`StoreError`] for database failure or a conflicting key.
pub async fn insert_receipt(
    pool: &PgPool,
    account_key: i64,
    operation: &str,
    idempotency_key: &str,
    semantic_digest: &str,
    result_public_id: Uuid,
    applied_revision: i64,
) -> Result<(), StoreError> {
    if idempotency_key.is_empty() || idempotency_key.len() > 200 {
        return Err(StoreError::InvalidInput(
            "idempotency key must be 1-200 characters".to_owned(),
        ));
    }
    sqlx::query(
        "INSERT INTO playlist_definition_receipt \
         (actor_account_id, operation, idempotency_key, semantic_digest, result_public_id, \
          applied_revision, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, now() + ($7::bigint / 1000.0) * interval '1 second') \
         ON CONFLICT (actor_account_id, operation, idempotency_key) DO NOTHING",
    )
    .bind(account_key)
    .bind(operation)
    .bind(idempotency_key)
    .bind(semantic_digest)
    .bind(result_public_id)
    .bind(applied_revision)
    .bind(RECEIPT_RETENTION_MS)
    .execute(pool)
    .await?;
    Ok(())
}

/// A persisted source-mapping row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceMapping {
    /// Target playlist public id.
    pub target_public_id: Uuid,
    /// Digest of the applied definition.
    pub applied_definition_digest: String,
    /// Whether the target was retired after the mapping was written.
    pub retired_tombstone: bool,
}

/// Look up a source mapping.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn find_source(
    pool: &PgPool,
    scope_key: &str,
    namespace: &str,
    instance: &str,
    reference: &str,
) -> Result<Option<SourceMapping>, StoreError> {
    let row: Option<(Uuid, String, bool)> = sqlx::query_as(
        "SELECT target_public_id, applied_definition_digest, retired_tombstone \
         FROM dynamic_playlist_source_map \
         WHERE scope_key = $1 AND source_namespace = $2 AND source_instance = $3 \
           AND source_reference = $4",
    )
    .bind(scope_key)
    .bind(namespace)
    .bind(instance)
    .bind(reference)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(target_public_id, applied_definition_digest, retired_tombstone)| SourceMapping {
            target_public_id,
            applied_definition_digest,
            retired_tombstone,
        },
    ))
}

/// Insert or refresh a source mapping.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
#[allow(clippy::too_many_arguments)]
pub async fn upsert_source(
    pool: &PgPool,
    scope_key: &str,
    namespace: &str,
    instance: &str,
    reference: &str,
    target_public_id: Uuid,
    digest: &str,
    retired: bool,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO dynamic_playlist_source_map \
         (scope_key, source_namespace, source_instance, source_reference, target_public_id, \
          applied_definition_digest, retired_tombstone) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (scope_key, source_namespace, source_instance, source_reference) \
         DO UPDATE SET target_public_id = EXCLUDED.target_public_id, \
             applied_definition_digest = EXCLUDED.applied_definition_digest, \
             retired_tombstone = EXCLUDED.retired_tombstone, updated_at = now()",
    )
    .bind(scope_key)
    .bind(namespace)
    .bind(instance)
    .bind(reference)
    .bind(target_public_id)
    .bind(digest)
    .bind(retired)
    .execute(pool)
    .await?;
    Ok(())
}

/// Import plan lifetime in milliseconds (ten minutes).
pub const PLAN_TTL_MS: i64 = 10 * 60 * 1_000;
/// Maximum pending plans per actor.
pub const MAX_PENDING_PER_ACTOR: i64 = 5;
/// Maximum pending plans globally.
pub const MAX_PENDING_GLOBAL: i64 = 200;
/// Stored (applied or expired) plans retained per actor.
pub const MAX_STORED_PER_ACTOR: i64 = 20;
/// Stored plans retained globally.
pub const MAX_STORED_GLOBAL: i64 = 1_000;

/// Import plan creation input.
#[derive(Debug, Clone)]
pub struct NewImportPlan<'a> {
    /// Actor account key.
    pub account_key: i64,
    /// `personal` or `catalog`.
    pub destination_scope: &'a str,
    /// `create`, `replace` or `copy`.
    pub mode: &'a str,
    /// Source namespace.
    pub source_namespace: &'a str,
    /// Source instance.
    pub source_instance: &'a str,
    /// Source reference.
    pub source_reference: Option<&'a str>,
    /// Target playlist public id for replace.
    pub target_public_id: Option<Uuid>,
    /// Expected target revision for replace.
    pub expected_revision: Option<i64>,
    /// Normalized title.
    pub title: &'a str,
    /// Normalized description.
    pub description: Option<&'a str>,
    /// Normalized visibility.
    pub visibility: &'a str,
    /// Normalized active state.
    pub is_active: bool,
    /// Normalized MQL version.
    pub mql_version: &'a str,
    /// Normalized MQL source.
    pub mql_query: &'a str,
    /// Normalized order.
    pub result_order: &'a str,
    /// Normalized cap.
    pub result_max_tracks: i32,
    /// Semantic digest.
    pub semantic_digest: &'a str,
    /// Bounded warning codes.
    pub warnings: &'a [&'a str],
    /// Required acknowledgement codes.
    pub acknowledgements: &'a [&'a str],
    /// `create`, `noop`, `conflict`, `replace` or `copy`.
    pub decision: &'a str,
    /// Whether the plan may be applied.
    pub can_apply: bool,
}

/// A stored import plan.
#[derive(Debug, Clone)]
pub struct ImportPlan {
    /// Plan public id.
    pub public_id: Uuid,
    /// Actor account key.
    pub account_key: i64,
    /// Destination scope.
    pub destination_scope: String,
    /// Mode.
    pub mode: String,
    /// Source namespace.
    pub source_namespace: String,
    /// Source instance.
    pub source_instance: String,
    /// Source reference.
    pub source_reference: Option<String>,
    /// Target public id for replace.
    pub target_public_id: Option<Uuid>,
    /// Expected revision for replace.
    pub expected_revision: Option<i64>,
    /// Normalized title.
    pub title: String,
    /// Normalized description.
    pub description: Option<String>,
    /// Normalized visibility.
    pub visibility: String,
    /// Normalized active state.
    pub is_active: bool,
    /// Normalized MQL version.
    pub mql_version: String,
    /// Normalized MQL source.
    pub mql_query: String,
    /// Normalized order.
    pub result_order: String,
    /// Normalized cap.
    pub result_max_tracks: i32,
    /// Semantic digest.
    pub semantic_digest: String,
    /// Warning codes.
    pub warnings: Vec<String>,
    /// Required acknowledgement codes.
    pub acknowledgements: Vec<String>,
    /// Decision.
    pub decision: String,
    /// Whether the plan may be applied.
    pub can_apply: bool,
    /// Expiry epoch milliseconds.
    pub expires_at_ms: i64,
    /// Applied target, when applied.
    pub applied_target_public_id: Option<Uuid>,
    /// Applied revision, when applied.
    pub applied_revision: Option<i64>,
}

/// Apply failure.
#[derive(Debug)]
pub enum ImportApplyError {
    /// Database failure.
    Database(sqlx::Error),
    /// The plan does not exist for this actor.
    NotFound,
    /// The plan expired.
    Expired,
    /// The plan is semantically not applicable.
    Conflict(&'static str),
    /// Target revision conflict.
    RevisionConflict,
}

impl From<sqlx::Error> for ImportApplyError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

fn split_codes(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|code| !code.is_empty())
        .map(str::to_owned)
        .collect()
}

fn join_codes(codes: &[&str]) -> String {
    codes.join(",")
}

#[derive(Debug, sqlx::FromRow)]
struct RawPlan {
    public_id: Uuid,
    account_id: i64,
    destination_scope: String,
    mode: String,
    source_namespace: String,
    source_instance: String,
    source_reference: Option<String>,
    target_playlist_id: Option<Uuid>,
    expected_revision: Option<i64>,
    normalized_title: String,
    normalized_description: Option<String>,
    normalized_visibility: String,
    normalized_is_active: bool,
    normalized_mql_version: String,
    normalized_mql_query: String,
    normalized_result_order: String,
    normalized_result_max_tracks: i32,
    semantic_digest: String,
    warnings: String,
    required_acknowledgements: String,
    decision: String,
    can_apply: bool,
    expires_at_ms: i64,
    applied_target_public_id: Option<Uuid>,
    applied_revision: Option<i64>,
}

const PLAN_SELECT: &str = "SELECT public_id, account_id, destination_scope, mode, source_namespace, \
     source_instance, source_reference, target_playlist_id, expected_revision, normalized_title, \
     normalized_description, normalized_visibility, normalized_is_active, normalized_mql_version, \
     normalized_mql_query, normalized_result_order, normalized_result_max_tracks, semantic_digest, \
     warnings, required_acknowledgements, decision, can_apply, \
     (EXTRACT(EPOCH FROM expires_at) * 1000)::bigint AS expires_at_ms, \
     applied_target_public_id, applied_revision \
     FROM dynamic_playlist_import_plan";

fn plan_from(row: RawPlan) -> ImportPlan {
    ImportPlan {
        public_id: row.public_id,
        account_key: row.account_id,
        destination_scope: row.destination_scope,
        mode: row.mode,
        source_namespace: row.source_namespace,
        source_instance: row.source_instance,
        source_reference: row.source_reference,
        target_public_id: row.target_playlist_id,
        expected_revision: row.expected_revision,
        title: row.normalized_title,
        description: row.normalized_description,
        visibility: row.normalized_visibility,
        is_active: row.normalized_is_active,
        mql_version: row.normalized_mql_version,
        mql_query: row.normalized_mql_query,
        result_order: row.normalized_result_order,
        result_max_tracks: row.normalized_result_max_tracks,
        semantic_digest: row.semantic_digest,
        warnings: split_codes(&row.warnings),
        acknowledgements: split_codes(&row.required_acknowledgements),
        decision: row.decision,
        can_apply: row.can_apply,
        expires_at_ms: row.expires_at_ms,
        applied_target_public_id: row.applied_target_public_id,
        applied_revision: row.applied_revision,
    }
}

/// Create a normalized import plan, enforcing pending/stored bounds.
///
/// # Errors
/// Returns [`ImportApplyError::Conflict`] for saturated storage, or database
/// failure.
pub async fn create_plan(
    pool: &PgPool,
    input: &NewImportPlan<'_>,
    now_ms: i64,
) -> Result<ImportPlan, ImportApplyError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT revision FROM playlist_evaluation_budget WHERE id = 1 FOR UPDATE")
        .execute(&mut *tx)
        .await?;
    // Reclaim expired plans in a bounded batch before enforcing bounds.
    sqlx::query(
        "DELETE FROM dynamic_playlist_import_plan WHERE id IN ( \
             SELECT id FROM dynamic_playlist_import_plan \
             WHERE applied_at IS NULL AND expires_at <= to_timestamp($1::bigint / 1000.0) \
                OR created_at <= to_timestamp($1::bigint / 1000.0) - interval '24 hours' \
             ORDER BY id LIMIT 20)",
    )
    .bind(now_ms)
    .execute(&mut *tx)
    .await?;
    let pending: (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE account_id = $1)::bigint, count(*)::bigint \
         FROM dynamic_playlist_import_plan WHERE applied_at IS NULL",
    )
    .bind(input.account_key)
    .fetch_one(&mut *tx)
    .await?;
    if pending.0 >= MAX_PENDING_PER_ACTOR || pending.1 >= MAX_PENDING_GLOBAL {
        return Err(ImportApplyError::Conflict("import_storage_busy"));
    }
    let stored: (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE account_id = $1)::bigint, count(*)::bigint \
         FROM dynamic_playlist_import_plan",
    )
    .bind(input.account_key)
    .fetch_one(&mut *tx)
    .await?;
    if stored.0 >= MAX_STORED_PER_ACTOR || stored.1 >= MAX_STORED_GLOBAL {
        return Err(ImportApplyError::Conflict("import_storage_busy"));
    }
    let public_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO dynamic_playlist_import_plan \
         (public_id, account_id, destination_scope, mode, source_namespace, source_instance, \
          source_reference, target_playlist_id, expected_revision, normalized_title, \
          normalized_description, normalized_visibility, normalized_is_active, \
          normalized_mql_version, normalized_mql_query, normalized_result_order, \
          normalized_result_max_tracks, semantic_digest, warnings, required_acknowledgements, \
          decision, can_apply, created_at, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, \
                 (SELECT id FROM playlist WHERE public_id = $8::uuid), $9, $10, $11, $12, $13, \
                 $14, $15, $16, $17, $18, $19, $20, $21, $22, \
                 to_timestamp($23::bigint / 1000.0), \
                 to_timestamp(($23::bigint + $24::bigint) / 1000.0))",
    )
    .bind(public_id)
    .bind(input.account_key)
    .bind(input.destination_scope)
    .bind(input.mode)
    .bind(input.source_namespace)
    .bind(input.source_instance)
    .bind(input.source_reference)
    .bind(input.target_public_id)
    .bind(input.expected_revision)
    .bind(input.title)
    .bind(input.description)
    .bind(input.visibility)
    .bind(input.is_active)
    .bind(input.mql_version)
    .bind(input.mql_query)
    .bind(input.result_order)
    .bind(input.result_max_tracks)
    .bind(input.semantic_digest)
    .bind(join_codes(input.warnings))
    .bind(join_codes(input.acknowledgements))
    .bind(input.decision)
    .bind(input.can_apply)
    .bind(now_ms)
    .bind(PLAN_TTL_MS)
    .execute(&mut *tx)
    .await?;
    let row: RawPlan = sqlx::query_as::<_, RawPlan>(sqlx::AssertSqlSafe(format!(
        "{PLAN_SELECT} WHERE public_id = $1"
    )))
    .bind(public_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(plan_from(row))
}

/// Read one actor-owned plan.
///
/// # Errors
/// Returns database failure only.
pub async fn find_plan(
    pool: &PgPool,
    account_key: i64,
    public_id: Uuid,
) -> Result<Option<ImportPlan>, sqlx::Error> {
    let row: Option<RawPlan> = sqlx::query_as::<_, RawPlan>(sqlx::AssertSqlSafe(format!(
        "{PLAN_SELECT} WHERE public_id = $1 AND account_id = $2"
    )))
    .bind(public_id)
    .bind(account_key)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(plan_from))
}

/// Result of applying a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedImport {
    /// Resulting playlist public id.
    pub playlist_id: Uuid,
    /// Applied revision.
    pub revision: i64,
}

/// Apply a normalized plan atomically.
///
/// # Errors
/// Returns expiry, conflict, revision or database failures. The whole effect —
/// definition, source mapping, receipt and plan state — commits together.
#[allow(clippy::too_many_arguments)] // explicit apply contract
#[allow(clippy::too_many_lines)]
pub async fn apply_plan(
    pool: &PgPool,
    account_key: i64,
    public_id: Uuid,
    acknowledgements: &[String],
    idempotency_key: &str,
    now_ms: i64,
) -> Result<AppliedImport, ImportApplyError> {
    let mut tx = pool.begin().await?;
    let row: Option<RawPlan> = sqlx::query_as::<_, RawPlan>(sqlx::AssertSqlSafe(format!(
        "{PLAN_SELECT} WHERE public_id = $1 AND account_id = $2 FOR UPDATE"
    )))
    .bind(public_id)
    .bind(account_key)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        return Err(ImportApplyError::NotFound);
    };
    let plan = plan_from(row);
    if let (Some(target), Some(revision)) = (plan.applied_target_public_id, plan.applied_revision) {
        return Ok(AppliedImport {
            playlist_id: target,
            revision,
        });
    }
    if plan.expires_at_ms <= now_ms {
        return Err(ImportApplyError::Expired);
    }
    if !plan.can_apply {
        return Err(ImportApplyError::Conflict("import_source_conflict"));
    }
    for required in &plan.acknowledgements {
        if !acknowledgements.iter().any(|value| value == required) {
            return Err(ImportApplyError::Conflict(
                "import_acknowledgement_required",
            ));
        }
    }
    if plan.decision == "noop" {
        let target = plan
            .target_public_id
            .ok_or(ImportApplyError::Conflict("import_source_conflict"))?;
        sqlx::query(
            "UPDATE dynamic_playlist_import_plan SET applied_at = to_timestamp($2::bigint / 1000.0), \
                    applied_target_public_id = $3, applied_revision = $4 WHERE public_id = $1",
        )
        .bind(public_id)
        .bind(now_ms)
        .bind(target)
        .bind(plan.expected_revision.unwrap_or(1))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(AppliedImport {
            playlist_id: target,
            revision: plan.expected_revision.unwrap_or(1),
        });
    }
    let scope_key = if plan.destination_scope == "catalog" {
        "catalog".to_owned()
    } else {
        account_key.to_string()
    };
    let result = match plan.mode.as_str() {
        "replace" => {
            let target = plan
                .target_public_id
                .ok_or(ImportApplyError::Conflict("import_source_conflict"))?;
            let expected = plan
                .expected_revision
                .ok_or(ImportApplyError::Conflict("import_source_conflict"))?;
            let current: Option<(i64, i64, String)> = sqlx::query_as(
                "SELECT id, revision, management_scope FROM playlist \
                 WHERE public_id = $1 AND retired_at IS NULL FOR UPDATE",
            )
            .bind(target)
            .fetch_optional(&mut *tx)
            .await?;
            let Some((key, revision, scope)) = current else {
                return Err(ImportApplyError::Conflict("import_source_conflict"));
            };
            if plan.destination_scope == "catalog" && scope != "catalog" {
                return Err(ImportApplyError::Conflict("import_source_conflict"));
            }
            if revision != expected {
                return Err(ImportApplyError::RevisionConflict);
            }
            sqlx::query(
                "UPDATE playlist SET title = $2, title_key = $3, description = $4, \
                        visibility = $5, is_active = $6, mql_query = $7, mql_version = $8, \
                        result_order = $9, result_max_tracks = $10, revision = revision + 1, \
                        updated_at = to_timestamp($11::bigint / 1000.0) \
                 WHERE id = $1",
            )
            .bind(key)
            .bind(&plan.title)
            .bind(crate::store::playlists::title_key(&plan.title))
            .bind(plan.description.as_deref())
            .bind(&plan.visibility)
            .bind(plan.is_active)
            .bind(&plan.mql_query)
            .bind(&plan.mql_version)
            .bind(&plan.result_order)
            .bind(plan.result_max_tracks)
            .bind(now_ms)
            .execute(&mut *tx)
            .await?;
            crate::store::playlists::invalidate_definition_evaluations(
                &mut tx,
                key,
                "evaluation_definition_changed",
            )
            .await
            .map_err(|error| match error {
                StoreError::Database(error) => ImportApplyError::Database(error),
                _ => ImportApplyError::Conflict("import_source_conflict"),
            })?;
            (target, revision + 1)
        }
        "create" | "copy" => {
            let new_public = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO playlist \
                 (public_id, account_id, title, title_key, description, kind, visibility, \
                  mql_query, mql_version, revision, management_scope, is_active, result_order, \
                  result_max_tracks, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, 'dynamic', $6, $7, $8, 1, $9, $10, $11, $12, \
                         to_timestamp($13::bigint / 1000.0), to_timestamp($13::bigint / 1000.0))",
            )
            .bind(new_public)
            .bind(account_key)
            .bind(&plan.title)
            .bind(crate::store::playlists::title_key(&plan.title))
            .bind(plan.description.as_deref())
            .bind(&plan.visibility)
            .bind(&plan.mql_query)
            .bind(&plan.mql_version)
            .bind(&plan.destination_scope)
            .bind(plan.is_active)
            .bind(&plan.result_order)
            .bind(plan.result_max_tracks)
            .bind(now_ms)
            .execute(&mut *tx)
            .await?;
            if plan.mode == "create"
                && let Some(reference) = plan.source_reference.as_deref()
            {
                sqlx::query(
                    "INSERT INTO dynamic_playlist_source_map \
                     (scope_key, source_namespace, source_instance, source_reference, \
                      target_public_id, applied_definition_digest) \
                     VALUES ($1, $2, $3, $4, $5, $6) \
                     ON CONFLICT (scope_key, source_namespace, source_instance, source_reference) \
                     DO UPDATE SET target_public_id = EXCLUDED.target_public_id, \
                         applied_definition_digest = EXCLUDED.applied_definition_digest, \
                         retired_tombstone = false, updated_at = now()",
                )
                .bind(&scope_key)
                .bind(&plan.source_namespace)
                .bind(&plan.source_instance)
                .bind(reference)
                .bind(new_public)
                .bind(&plan.semantic_digest)
                .execute(&mut *tx)
                .await?;
            }
            (new_public, 1)
        }
        _ => return Err(ImportApplyError::Conflict("import_source_conflict")),
    };
    sqlx::query(
        "UPDATE dynamic_playlist_import_plan SET applied_at = to_timestamp($2::bigint / 1000.0), \
                applied_target_public_id = $3, applied_revision = $4 WHERE public_id = $1",
    )
    .bind(public_id)
    .bind(now_ms)
    .bind(result.0)
    .bind(result.1)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO playlist_definition_receipt \
         (actor_account_id, operation, idempotency_key, semantic_digest, result_public_id, \
          applied_revision, acknowledgement_codes, expires_at) \
         VALUES ($1, 'apply_definition_import', $2, $3, $4, $5, $6, \
                 now() + ($7::bigint / 1000.0) * interval '1 second') \
         ON CONFLICT (actor_account_id, operation, idempotency_key) DO NOTHING",
    )
    .bind(account_key)
    .bind(idempotency_key)
    .bind(&plan.semantic_digest)
    .bind(result.0)
    .bind(result.1)
    .bind(join_codes(
        &acknowledgements
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
    ))
    .bind(RECEIPT_RETENTION_MS)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(AppliedImport {
        playlist_id: result.0,
        revision: result.1,
    })
}

/// Delete at most `batch` expired or old plans.
///
/// # Errors
/// Returns database failure.
pub async fn cleanup_plans(pool: &PgPool, now_ms: i64, batch: i64) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "DELETE FROM dynamic_playlist_import_plan WHERE id IN ( \
             SELECT id FROM dynamic_playlist_import_plan \
             WHERE (applied_at IS NULL AND expires_at <= to_timestamp($1::bigint / 1000.0)) \
                OR created_at <= to_timestamp($1::bigint / 1000.0) - interval '24 hours' \
             ORDER BY id LIMIT $2)",
    )
    .bind(now_ms)
    .bind(batch)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}
