//! Typed definition validation, lifecycle operations and metadata reads.

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;

use super::authorization::{
    Actor, DefinitionAccess, DefinitionPermissions, ResolvedDefinition, access_for, permissions_for,
};
use crate::mql::{MAX_QUERY_BYTES, MQL_VERSION, MqlError, Program};
use crate::store::StoreError;
use crate::store::playlists::{
    self, DefinitionFilter, DefinitionPage, DefinitionView, ManagementScope, NewPlaylist,
    PlaylistKind, PlaylistPatch, PlaylistSummary, ResultPolicy, Visibility,
};

/// Stable failure for a definition operation after HTTP/DTO validation.
#[derive(Debug)]
pub enum DefinitionError {
    /// Request content failed normalization or validation.
    Invalid {
        /// Stable code.
        code: &'static str,
        /// Bounded message.
        message: String,
    },
    /// MQL parse/validation errors with positioned diagnostics.
    Mql(Vec<MqlError>),
    /// The definition is not discoverable by this actor.
    NotFound,
    /// The resource is readable but the actor lacks the mutation authority.
    Forbidden,
    /// Revision/no-op conflict.
    RevisionConflict,
    /// A bounded policy is required for this operation.
    PolicyRequired,
    /// The saved definition is inactive.
    Inactive,
    /// Persistence failure.
    Store(StoreError),
}

impl From<StoreError> for DefinitionError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::NotFound => Self::NotFound,
            StoreError::RevisionConflict { .. } => Self::RevisionConflict,
            other => Self::Store(other),
        }
    }
}

/// Editable definition fields supplied by a definition operation.
#[derive(Debug, Clone)]
pub struct DefinitionInput {
    /// Title.
    pub title: String,
    /// Description; `None` clears on the new definition operations.
    pub description: Option<String>,
    /// Visibility.
    pub visibility: Visibility,
    /// MQL version claimed by the caller.
    pub mql_version: String,
    /// MQL source.
    pub mql_query: String,
    /// Explicit bounded policy.
    pub result_policy: ResultPolicy,
}

/// Pure validation facts returned with a successful check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinitionValidation {
    /// Inferred scope requirements, ordered and de-duplicated.
    pub inferred_scopes: Vec<&'static str>,
    /// Inferred cost class.
    pub cost: &'static str,
    /// Parsed program (not serialized).
    pub(crate) program: Program,
}

/// Metadata read result.
#[derive(Debug, Clone)]
pub struct DefinitionMetadata {
    /// Persistence summary.
    pub summary: PlaylistSummary,
    /// Server-derived permissions.
    pub permissions: DefinitionPermissions,
}

impl DefinitionMetadata {
    /// Convert to the shared resolved shape.
    #[must_use]
    pub fn resolved(self, actor: &Actor) -> ResolvedDefinition {
        let access = access_for(actor, &self.summary);
        ResolvedDefinition {
            summary: self.summary,
            access,
            permissions: self.permissions,
        }
    }
}

fn invalid(code: &'static str, message: impl Into<String>) -> DefinitionError {
    DefinitionError::Invalid {
        code,
        message: message.into(),
    }
}

/// Normalize and validate an editable definition.
///
/// # Errors
/// Returns positioned MQL errors or field validation failures.
pub fn validate_definition(
    input: &DefinitionInput,
) -> Result<DefinitionValidation, DefinitionError> {
    let title = input.title.trim();
    if title.is_empty() || title.chars().count() > 200 {
        return Err(invalid(
            "invalid_title",
            "title must be 1-200 Unicode characters",
        ));
    }
    if input
        .description
        .as_deref()
        .is_some_and(|description| description.chars().count() > 2_000)
    {
        return Err(invalid(
            "invalid_description",
            "description must be at most 2000 Unicode characters",
        ));
    }
    if input.mql_version != MQL_VERSION {
        return Err(invalid(
            "unsupported_mql_version",
            "mqlVersion must be mql/1",
        ));
    }
    let query = input.mql_query.trim();
    if query.is_empty() {
        return Err(invalid("invalid_mql", "mqlQuery must not be empty"));
    }
    if query.len() > MAX_QUERY_BYTES {
        return Err(invalid(
            "invalid_mql",
            format!("mqlQuery must be at most {MAX_QUERY_BYTES} UTF-8 bytes"),
        ));
    }
    let program = crate::mql::parse(query).map_err(DefinitionError::Mql)?;
    let (scopes, cost) = crate::mql::dependency_profile(&program);
    ResultPolicy::parse(
        input.result_policy.order.as_str(),
        i64::from(input.result_policy.max_tracks),
    )
    .map_err(DefinitionError::Store)?;
    Ok(DefinitionValidation {
        inferred_scopes: scopes,
        cost,
        program,
    })
}

fn require_catalog(actor: &Actor) -> Result<(), DefinitionError> {
    if actor.admin_catalog && actor.scope_allows("catalog.admin.write") {
        Ok(())
    } else {
        Err(DefinitionError::Forbidden)
    }
}

/// Create a definition under the route-fixed scope.
///
/// # Errors
/// Returns validation, authority or persistence failures.
pub async fn create(
    pool: &sqlx::PgPool,
    actor: &Actor,
    now: Timestamp,
    scope: ManagementScope,
    input: &DefinitionInput,
    is_active: bool,
) -> Result<PlaylistSummary, DefinitionError> {
    if scope == ManagementScope::Catalog {
        require_catalog(actor)?;
    }
    validate_definition(input)?;
    let created = playlists::create(
        pool,
        actor.account.as_uuid(),
        now,
        &NewPlaylist {
            title: input.title.trim().to_owned(),
            description: input.description.clone(),
            kind: PlaylistKind::Dynamic,
            visibility: input.visibility,
            mql_query: Some(input.mql_query.trim().to_owned()),
            concert: crate::store::playlists::ConcertInfo::default(),
            management_scope: scope,
            is_active,
            result_policy: Some(input.result_policy),
        },
    )
    .await?;
    if scope == ManagementScope::Catalog {
        playlists::audit_definition_create(
            pool,
            actor.account.as_uuid(),
            created.public_id,
            created.revision,
            &[
                "title",
                "description",
                "visibility",
                "mqlQuery",
                "resultPolicy",
                "isActive",
            ],
        )
        .await?;
    }
    Ok(created)
}

/// Replace the editable fields of a catalog definition.
///
/// # Errors
/// Returns authority, validation, revision or persistence failures.
pub async fn update_catalog(
    pool: &sqlx::PgPool,
    actor: &Actor,
    now: Timestamp,
    playlist: PublicId<kind::Playlist>,
    revision: i64,
    input: &DefinitionInput,
) -> Result<PlaylistSummary, DefinitionError> {
    require_catalog(actor)?;
    validate_definition(input)?;
    playlists::update_catalog_definition(
        pool,
        actor.account.as_uuid(),
        now,
        playlist,
        revision,
        &input.title,
        input.description.as_deref(),
        input.visibility,
        input.mql_query.trim(),
        input.result_policy,
    )
    .await
    .map_err(DefinitionError::from)
}

/// Apply a full editable-field update to a personal definition.
///
/// # Errors
/// Returns authority, validation, revision or persistence failures.
pub async fn update_personal(
    pool: &sqlx::PgPool,
    actor: &Actor,
    now: Timestamp,
    playlist: PublicId<kind::Playlist>,
    revision: i64,
    input: &DefinitionInput,
) -> Result<PlaylistSummary, DefinitionError> {
    validate_definition(input)?;
    let current = read(pool, actor, playlist).await?;
    if current.summary.management_scope != ManagementScope::Personal {
        return Err(DefinitionError::NotFound);
    }
    if current.access != DefinitionAccess::Manage {
        return Err(DefinitionError::NotFound);
    }
    playlists::update(
        pool,
        actor.account.as_uuid(),
        now,
        playlist,
        revision,
        &PlaylistPatch {
            title: Some(input.title.clone()),
            description: Some(input.description.clone()),
            visibility: Some(input.visibility),
            mql_query: Some(input.mql_query.trim().to_owned()),
            concert: None,
            result_policy: Some(input.result_policy),
        },
    )
    .await
    .map_err(DefinitionError::from)
}

/// Set the explicit active state of a definition.
///
/// # Errors
/// Returns authority, revision or persistence failures.
pub async fn set_active(
    pool: &sqlx::PgPool,
    actor: &Actor,
    now: Timestamp,
    playlist: PublicId<kind::Playlist>,
    revision: i64,
    is_active: bool,
) -> Result<i64, DefinitionError> {
    let current = read(pool, actor, playlist).await?;
    if current.access != DefinitionAccess::Manage {
        return Err(DefinitionError::NotFound);
    }
    if current.summary.management_scope == ManagementScope::Catalog {
        require_catalog(actor)?;
    }
    playlists::set_active(
        pool,
        actor.account.as_uuid(),
        now,
        playlist,
        revision,
        is_active,
        actor.admin_catalog,
    )
    .await
    .map_err(DefinitionError::from)
}

/// Retire a definition under a revision guard.
///
/// # Errors
/// Returns authority, revision or persistence failures.
pub async fn retire(
    pool: &sqlx::PgPool,
    actor: &Actor,
    now: Timestamp,
    playlist: PublicId<kind::Playlist>,
    revision: i64,
) -> Result<(), DefinitionError> {
    let current = read(pool, actor, playlist).await?;
    if current.access != DefinitionAccess::Manage {
        return Err(DefinitionError::NotFound);
    }
    if current.summary.management_scope == ManagementScope::Catalog {
        require_catalog(actor)?;
    }
    playlists::retire_definition(
        pool,
        actor.account.as_uuid(),
        now,
        playlist,
        revision,
        actor.admin_catalog,
    )
    .await
    .map_err(DefinitionError::from)
}

/// Read definition metadata without evaluating the query.
///
/// # Errors
/// Returns [`DefinitionError::NotFound`] for a definition the actor cannot
/// discover and persistence failures otherwise.
pub async fn read(
    pool: &sqlx::PgPool,
    actor: &Actor,
    playlist: PublicId<kind::Playlist>,
) -> Result<ResolvedDefinition, DefinitionError> {
    let Some(summary) =
        playlists::fetch_definition(pool, actor.account.as_uuid(), playlist).await?
    else {
        return Err(DefinitionError::NotFound);
    };
    let access = access_for(actor, &summary);
    if access == DefinitionAccess::None {
        return Err(DefinitionError::NotFound);
    }
    let permissions = permissions_for(actor, &summary);
    Ok(ResolvedDefinition {
        summary,
        access,
        permissions,
    })
}

/// List definitions for one audience without evaluating them.
///
/// # Errors
/// Returns authority or persistence failures.
pub async fn list(
    pool: &sqlx::PgPool,
    actor: &Actor,
    filter: &DefinitionFilter<'_>,
) -> Result<DefinitionPage, DefinitionError> {
    match filter.view {
        DefinitionView::Catalog if !actor.admin_catalog => Err(DefinitionError::Forbidden),
        _ => Ok(playlists::list_definitions(pool, actor.account.as_uuid(), filter).await?),
    }
}

/// Pure access decision exposed for tests and adapters.
#[must_use]
pub fn access(actor: &Actor, summary: &PlaylistSummary) -> DefinitionAccess {
    access_for(actor, summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::playlists::{PlaylistKind, ResultOrder};
    use melodee_domain::public_id::PublicId;

    fn input(query: &str) -> DefinitionInput {
        DefinitionInput {
            title: "  A definition  ".to_owned(),
            description: Some("content".to_owned()),
            visibility: Visibility::Private,
            mql_version: "mql/1".to_owned(),
            mql_query: query.to_owned(),
            result_policy: ResultPolicy {
                order: ResultOrder::Random,
                max_tracks: 100,
            },
        }
    }

    #[test]
    fn policy_rejects_unknown_orders_and_out_of_range_caps() {
        for order in [
            "title_asc",
            "title_desc",
            "random",
            "play_count_desc",
            "last_played_desc",
            "rating_desc",
        ] {
            assert!(ResultPolicy::parse(order, 1).is_ok(), "{order}");
            assert!(ResultPolicy::parse(order, 1_000).is_ok(), "{order}");
        }
        assert!(ResultPolicy::parse("popular", 100).is_err());
        assert!(ResultPolicy::parse("random", 0).is_err());
        assert!(ResultPolicy::parse("random", -1).is_err());
        assert!(ResultPolicy::parse("random", 1_001).is_err());
    }

    #[test]
    fn validation_preserves_unicode_and_distinguishes_absent_description() {
        let validation =
            validate_definition(&input("track.title contains 'Björk'")).expect("valid");
        assert_eq!(validation.cost, "indexed");
        assert_eq!(validation.inferred_scopes, vec!["catalog"]);
        let mut clear = input("preference.favorite = true");
        clear.description = None;
        let validation = validate_definition(&clear).expect("valid");
        assert_eq!(validation.inferred_scopes, vec!["current_listener"]);
        let mut long = input("preference.favorite = true");
        long.title = "a".repeat(201);
        assert!(validate_definition(&long).is_err());
        let mut version = input("preference.favorite = true");
        version.mql_version = "mql/2".to_owned();
        assert!(matches!(
            validate_definition(&version),
            Err(DefinitionError::Invalid {
                code: "unsupported_mql_version",
                ..
            })
        ));
    }

    #[test]
    fn community_validation_infers_community_scope_and_aggregate_cost() {
        let validation = validate_definition(&input("community.has_rating = true")).expect("valid");
        assert_eq!(validation.inferred_scopes, vec!["community"]);
        assert_eq!(validation.cost, "aggregate");
    }

    fn summary(scope: ManagementScope, visibility: Visibility, active: bool) -> PlaylistSummary {
        PlaylistSummary {
            public_id: PublicId::<kind::Playlist>::generate(),
            owner: PublicId::<kind::Account>::generate(),
            title: "T".to_owned(),
            description: None,
            kind: PlaylistKind::Dynamic,
            visibility,
            mql_query: Some("preference.favorite = true".to_owned()),
            management_scope: scope,
            is_active: active,
            result_policy: Some(ResultPolicy {
                order: ResultOrder::Random,
                max_tracks: 100,
            }),
            concert: crate::store::playlists::ConcertInfo::default(),
            revision: 1,
            entry_count: 0,
            updated_at_ms: 0,
            owned: false,
            artwork: None,
        }
    }

    fn actor(account: PublicId<kind::Account>, admin: bool) -> Actor {
        Actor {
            account,
            account_key: 1,
            admin_catalog: admin,
            scopes: None,
        }
    }

    #[test]
    fn access_matrix_keeps_private_personal_and_inactive_definitions_hidden() {
        let owner = PublicId::<kind::Account>::generate();
        let stranger = PublicId::<kind::Account>::generate();
        let admin = PublicId::<kind::Account>::generate();
        let mut private = summary(ManagementScope::Personal, Visibility::Private, true);
        private.owner = owner;
        assert_eq!(
            access_for(&actor(owner, false), &private),
            DefinitionAccess::Manage
        );
        assert_eq!(
            access_for(&actor(stranger, false), &private),
            DefinitionAccess::None
        );
        assert_eq!(
            access_for(&actor(admin, true), &private),
            DefinitionAccess::None,
            "admin capability never exposes another user's private personal definition"
        );
        let mut inactive = summary(ManagementScope::Personal, Visibility::Public, false);
        inactive.owner = owner;
        assert_eq!(
            access_for(&actor(stranger, false), &inactive),
            DefinitionAccess::None
        );
        let mut catalog = summary(ManagementScope::Catalog, Visibility::Private, true);
        catalog.owner = owner;
        assert_eq!(
            access_for(&actor(owner, false), &catalog),
            DefinitionAccess::None
        );
        assert_eq!(
            access_for(&actor(admin, true), &catalog),
            DefinitionAccess::Manage
        );
        let public = summary(ManagementScope::Personal, Visibility::Public, true);
        assert_eq!(
            access_for(&actor(stranger, false), &public),
            DefinitionAccess::ReadOnly
        );
        let permissions = permissions_for(&actor(stranger, false), &public);
        assert!(permissions.can_copy);
        assert!(!permissions.can_edit);
    }

    #[test]
    fn legacy_policy_null_does_not_authorize_bounded_evaluation_or_export() {
        let owner = PublicId::<kind::Account>::generate();
        let mut legacy = summary(ManagementScope::Personal, Visibility::Private, true);
        legacy.owner = owner;
        legacy.result_policy = None;
        let permissions = permissions_for(&actor(owner, false), &legacy);
        assert!(!permissions.can_evaluate);
        assert!(!permissions.can_export_definition);
        assert!(!permissions.can_export_snapshot);
        assert!(permissions.can_edit);
    }
}
