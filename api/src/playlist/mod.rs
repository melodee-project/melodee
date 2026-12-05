//! Dynamic playlist application service.
//!
//! The HTTP handlers, compatibility adapters and CLI-driven operations share the
//! typed operations in this module. Authorization, validation, lifecycle and
//! evaluation policy live here rather than in transport handlers so a new adapter
//! cannot silently diverge. Persistence stays in [`crate::store::playlists`] and
//! the evaluation store.

pub mod authorization;
pub mod definition;
pub mod evaluation;
pub mod export;
pub mod import;

pub use authorization::{
    Actor, DefinitionAccess, DefinitionPermissions, ResolvedDefinition, access_for, permissions_for,
};
pub use definition::{
    DefinitionInput, DefinitionMetadata, DefinitionValidation, validate_definition,
};

use crate::store::playlists::{ManagementScope, PlaylistKind, PlaylistSummary, Visibility};

/// A normalized definition input as supplied by an authorized operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedDefinition {
    /// Trimmed title.
    pub title: String,
    /// Description content; `None` means absent/cleared depending on the caller.
    pub description: Option<String>,
    /// Visibility.
    pub visibility: Visibility,
    /// Lifecycle state at creation/update.
    pub is_active: bool,
    /// MQL version.
    pub mql_version: String,
    /// MQL source.
    pub mql_query: String,
    /// Explicit bounded policy.
    pub result_policy: crate::store::playlists::ResultPolicy,
}

/// Whether a definition is a catalog template.
#[must_use]
pub fn is_catalog(summary: &PlaylistSummary) -> bool {
    summary.management_scope == ManagementScope::Catalog
}

/// Whether the definition carries an explicit bounded policy.
#[must_use]
pub fn has_policy(summary: &PlaylistSummary) -> bool {
    summary.result_policy.is_some()
}

/// Whether the summary is a dynamic definition usable by the new operations.
#[must_use]
pub fn is_dynamic(summary: &PlaylistSummary) -> bool {
    summary.kind == PlaylistKind::Dynamic
}
