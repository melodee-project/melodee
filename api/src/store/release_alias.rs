//! Administrative Release aliases.
//!
//! Aliases are discovery metadata only. They never participate in canonical
//! identity resolution or ingestion matching.

use melodee_domain::ids::ReleaseId;
use melodee_domain::release::ReleaseAlias;
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::{StoreError, constraints, is_constraint};

/// One stored Release alias.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAliasRow {
    /// Stable public alias id.
    pub public_id: Uuid,
    /// Alias display text.
    pub name: String,
    /// Alias scope.
    pub scope: String,
}

fn map_write_error(error: sqlx::Error) -> StoreError {
    if is_constraint(&error, &[constraints::RELEASE_ALIAS_SCOPED_UNIQUE]) {
        StoreError::ReleaseAliasAlreadyExists
    } else {
        StoreError::Database(error)
    }
}

/// Add an alias to a Release.
///
/// # Errors
/// Returns [`StoreError::ReleaseAliasAlreadyExists`] for a duplicate scoped alias.
pub async fn create(pool: &PgPool, alias: &ReleaseAlias) -> Result<ReleaseAliasRow, StoreError> {
    let public_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO release_alias (public_id, release_id, name, name_key, scope) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(public_id)
    .bind(alias.release_id().raw())
    .bind(alias.name().as_str())
    .bind(alias.name_key().as_str())
    .bind(alias.scope())
    .execute(pool)
    .await
    .map_err(map_write_error)?;
    Ok(ReleaseAliasRow {
        public_id,
        name: alias.name().as_str().to_owned(),
        scope: alias.scope().to_owned(),
    })
}

/// Replace the name and scope of an alias owned by a Release.
///
/// # Errors
/// Returns [`StoreError::ReleaseAliasAlreadyExists`] for a duplicate scoped alias.
pub async fn update(
    pool: &PgPool,
    release: ReleaseId,
    alias_public_id: Uuid,
    alias: &ReleaseAlias,
) -> Result<Option<ReleaseAliasRow>, StoreError> {
    let row: Option<(Uuid, String, String)> = sqlx::query_as(
        "UPDATE release_alias SET name = $1, name_key = $2, scope = $3 \
         WHERE public_id = $4 AND release_id = $5 \
         RETURNING public_id, name, scope",
    )
    .bind(alias.name().as_str())
    .bind(alias.name_key().as_str())
    .bind(alias.scope())
    .bind(alias_public_id)
    .bind(release.raw())
    .fetch_optional(pool)
    .await
    .map_err(map_write_error)?;
    Ok(row.map(|(public_id, name, scope)| ReleaseAliasRow {
        public_id,
        name,
        scope,
    }))
}

/// Remove one alias owned by a Release.
///
/// # Errors
/// Returns a database failure when the delete cannot be executed.
pub async fn delete(
    pool: &PgPool,
    release: ReleaseId,
    alias_public_id: Uuid,
) -> Result<bool, StoreError> {
    let result = sqlx::query("DELETE FROM release_alias WHERE public_id = $1 AND release_id = $2")
        .bind(alias_public_id)
        .bind(release.raw())
        .execute(pool)
        .await?;
    Ok(result.rows_affected() == 1)
}

/// List aliases for one Release, ordered by public identity.
///
/// # Errors
/// Returns a database failure when the page cannot be read.
pub async fn list(
    pool: &PgPool,
    release: ReleaseId,
    limit: i64,
    after: Option<Uuid>,
) -> Result<Vec<ReleaseAliasRow>, StoreError> {
    let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT public_id, name, scope FROM release_alias \
         WHERE release_id = $1 AND ($2::uuid IS NULL OR public_id > $2) \
         ORDER BY public_id LIMIT $3",
    )
    .bind(release.raw())
    .bind(after)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(public_id, name, scope)| ReleaseAliasRow {
            public_id,
            name,
            scope,
        })
        .collect())
}
