//! Centralized resource and credential authority for dynamic playlists.
//!
//! One pure decision function is used by every handler and adapter. Personal
//! definitions stay owner-only; catalog templates require live `admin_catalog`
//! authority. Automation credentials additionally carry a scope ceiling, so the
//! actor records both facts and callers intersect them.

use melodee_domain::public_id::{PublicId, kind};

use crate::store::playlists::{ManagementScope, PlaylistSummary, Visibility};

/// The authenticated actor for a playlist operation.
#[derive(Debug, Clone)]
pub struct Actor {
    /// Account public id.
    pub account: PublicId<kind::Account>,
    /// Provisioned account key.
    pub account_key: i64,
    /// Live `admin_catalog` capability from the account.
    pub admin_catalog: bool,
    /// Automation scopes, or `None` for an interactive session.
    pub scopes: Option<Vec<String>>,
}

impl Actor {
    /// Whether the credential's scope ceiling contains `scope`.
    ///
    /// An interactive browser session is not scope-limited; the server-side
    /// capability and resource checks still apply.
    #[must_use]
    pub fn scope_allows(&self, scope: &str) -> bool {
        self.scopes
            .as_ref()
            .is_none_or(|scopes| scopes.iter().any(|held| held == scope))
    }

    /// Whether the actor may manage catalog templates under both capability and
    /// scope rules.
    #[must_use]
    pub fn catalog_manager(&self) -> bool {
        self.admin_catalog
            && self.scope_allows("catalog.admin.read")
            && self.scope_allows("catalog.admin.write")
    }
}

/// The effective audience decision for one definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefinitionAccess {
    /// Not discoverable; answer 404.
    None,
    /// Read-only audience access (copy/evaluate/export are still evaluated from
    /// the server-derived permission set).
    ReadOnly,
    /// Full management of the definition.
    Manage,
}

/// Server-derived per-resource permissions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct DefinitionPermissions {
    /// Edit metadata and query.
    pub can_edit: bool,
    /// Retire the definition.
    pub can_delete: bool,
    /// Change the explicit active state.
    pub can_activate: bool,
    /// Begin an evaluation of an active saved definition.
    pub can_evaluate: bool,
    /// Evaluate an unsaved/inactive draft under management authority.
    pub can_preview_draft: bool,
    /// Export the portable definition document.
    pub can_export_definition: bool,
    /// Export a snapshot of the caller's own evaluation.
    pub can_export_snapshot: bool,
    /// Copy the definition into a new identity.
    pub can_copy: bool,
    /// Manage cover artwork through the resource authority.
    pub can_manage_artwork: bool,
}

impl DefinitionPermissions {
    const NONE: Self = Self {
        can_edit: false,
        can_delete: false,
        can_activate: false,
        can_evaluate: false,
        can_preview_draft: false,
        can_export_definition: false,
        can_export_snapshot: false,
        can_copy: false,
        can_manage_artwork: false,
    };

    fn manage() -> Self {
        Self {
            can_edit: true,
            can_delete: true,
            can_activate: true,
            can_evaluate: true,
            can_preview_draft: true,
            can_export_definition: true,
            can_export_snapshot: true,
            can_copy: true,
            can_manage_artwork: true,
        }
    }

    fn audience() -> Self {
        Self {
            can_evaluate: true,
            can_export_snapshot: true,
            can_export_definition: true,
            can_copy: true,
            ..Self::NONE
        }
    }
}

/// One resolved definition with its access decision and permissions.
#[derive(Debug, Clone)]
pub struct ResolvedDefinition {
    /// Persistence summary.
    pub summary: PlaylistSummary,
    /// Audience decision.
    pub access: DefinitionAccess,
    /// Server-derived permissions.
    pub permissions: DefinitionPermissions,
}

impl ResolvedDefinition {
    /// Whether the actor may read the definition at all.
    #[must_use]
    pub fn readable(&self) -> bool {
        self.access != DefinitionAccess::None
    }
}

/// Decide the effective access for an actor and definition.
///
/// The result does not depend on where the request arrived (native, admin,
/// compatibility or CLI); transport handlers must not add their own authority
/// shortcuts.
#[must_use]
pub fn access_for(actor: &Actor, summary: &PlaylistSummary) -> DefinitionAccess {
    let owner = summary.owner == actor.account;
    match summary.management_scope {
        ManagementScope::Personal => {
            if owner {
                DefinitionAccess::Manage
            } else if summary.visibility == Visibility::Public && summary.is_active {
                DefinitionAccess::ReadOnly
            } else {
                DefinitionAccess::None
            }
        }
        ManagementScope::Catalog => {
            if actor.admin_catalog {
                DefinitionAccess::Manage
            } else if summary.visibility == Visibility::Public && summary.is_active {
                DefinitionAccess::ReadOnly
            } else {
                DefinitionAccess::None
            }
        }
    }
}

/// Derive every per-resource permission from the access decision.
#[must_use]
pub fn permissions_for(actor: &Actor, summary: &PlaylistSummary) -> DefinitionPermissions {
    match access_for(actor, summary) {
        DefinitionAccess::None => DefinitionPermissions::NONE,
        DefinitionAccess::Manage => {
            // A legacy policy-null definition cannot begin a bounded session until
            // an explicit revisioned upgrade. The UI exposes that limitation and an
            // upgrade action instead of pretending evaluation works.
            let mut permissions = DefinitionPermissions::manage();
            permissions.can_manage_artwork = match summary.management_scope {
                ManagementScope::Catalog => actor.admin_catalog,
                ManagementScope::Personal => summary.owner == actor.account,
            };
            if summary.result_policy.is_none() {
                permissions.can_evaluate = false;
                permissions.can_export_snapshot = false;
                permissions.can_export_definition = false;
            }
            if !summary.is_active {
                permissions.can_evaluate = false;
            }
            permissions
        }
        DefinitionAccess::ReadOnly => {
            let mut permissions = DefinitionPermissions::audience();
            if summary.result_policy.is_none() {
                permissions.can_evaluate = false;
                permissions.can_export_snapshot = false;
                permissions.can_export_definition = false;
            }
            // Copying a readable definition always creates the actor's own new
            // identity; it never inherits the source's authority.
            permissions.can_copy = true;
            permissions
        }
    }
}
