//! Administrative Artist alias management (list, update, delete).

use melodee_domain::artist::ArtistAlias;
use melodee_domain::ids::ArtistId;
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::{StoreError, constraints, is_constraint};

/// One stored Artist alias with its stable administrative public identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistAliasRow {
    /// Stable public alias id.
    pub public_id: Uuid,
    /// Alias display text.
    pub name: String,
    /// Alias scope.
    pub scope: String,
}

fn map_write_error(error: sqlx::Error) -> StoreError {
    if is_constraint(&error, &[constraints::ARTIST_ALIAS_SCOPED_UNIQUE]) {
        StoreError::AliasAlreadyExists
    } else {
        StoreError::Database(error)
    }
}

/// Replace the name and scope of an alias owned by an Artist.
///
/// # Errors
/// Returns [`StoreError::AliasAlreadyExists`] for a duplicate scoped alias.
pub async fn update(
    pool: &PgPool,
    artist: ArtistId,
    alias_public_id: Uuid,
    alias: &ArtistAlias,
) -> Result<Option<ArtistAliasRow>, StoreError> {
    let row: Option<(Uuid, String, String)> = sqlx::query_as(
        "UPDATE artist_alias SET name = $1, name_key = $2, scope = $3 \
         WHERE public_id = $4 AND artist_id = $5 \
         RETURNING public_id, name, scope",
    )
    .bind(alias.name().as_str())
    .bind(alias.name_key().as_str())
    .bind(alias.scope())
    .bind(alias_public_id)
    .bind(artist.raw())
    .fetch_optional(pool)
    .await
    .map_err(map_write_error)?;
    Ok(row.map(|(public_id, name, scope)| ArtistAliasRow {
        public_id,
        name,
        scope,
    }))
}

/// Remove one alias owned by an Artist.
///
/// # Errors
/// Returns a database failure when the delete cannot be executed.
pub async fn delete(
    pool: &PgPool,
    artist: ArtistId,
    alias_public_id: Uuid,
) -> Result<bool, StoreError> {
    let result = sqlx::query("DELETE FROM artist_alias WHERE public_id = $1 AND artist_id = $2")
        .bind(alias_public_id)
        .bind(artist.raw())
        .execute(pool)
        .await?;
    Ok(result.rows_affected() == 1)
}

/// List aliases for one Artist, ordered by public identity.
///
/// # Errors
/// Returns a database failure when the page cannot be read.
pub async fn list(
    pool: &PgPool,
    artist: ArtistId,
    limit: i64,
    after: Option<Uuid>,
) -> Result<Vec<ArtistAliasRow>, StoreError> {
    let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT public_id, name, scope FROM artist_alias \
         WHERE artist_id = $1 AND ($2::uuid IS NULL OR public_id > $2) \
         ORDER BY public_id LIMIT $3",
    )
    .bind(artist.raw())
    .bind(after)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(public_id, name, scope)| ArtistAliasRow {
            public_id,
            name,
            scope,
        })
        .collect())
}
