//! Pinned native API contract facts.
//!
//! The authoritative artifact is `contracts/openapi/v1/openapi.json`, vendored
//! byte-for-byte from the upstream commit recorded in
//! `contracts/openapi/README.md`. The client is handwritten for the small C3
//! surface; this module makes the contract version and provenance explicit and
//! is checked by `scripts/check-openapi.py` and the live integration suite.

/// Contract major implemented by the CLI.
pub const API_MAJOR: u32 = 1;
/// Pinned contract version.
pub const CONTRACT_VERSION: &str = crate::generated::operations::CONTRACT_VERSION;
/// Supported API contract range, declared independently of the CLI CalVer.
pub const SUPPORTED_API_CONTRACT: &str = ">=1.0.0 <2.0.0";
/// SHA-256 of the vendored OpenAPI artifact (generated with the operation catalog).
pub const CONTRACT_SHA256: &str = crate::generated::operations::CONTRACT_SHA256;
/// Path serving the contract.
pub const OPENAPI_PATH: &str = "api/v1/openapi.json";
/// Path serving capabilities.
pub const CAPABILITIES_PATH: &str = "api/v1/capabilities";

/// Operation identifiers this client consumes from the pinned artifact. The
/// check script fails if any is removed or renamed without a client change.
#[cfg(test)]
pub const REQUIRED_OPERATIONS: &[&str] = &[
    "healthz",
    "getOpenApi",
    "getCapabilities",
    "listArtists",
    "listReleases",
    "getRelease",
    "listTracks",
    "getTrack",
    "getFavorite",
    "setFavorite",
    "removeFavorite",
    "listFavorites",
    "search",
    "startDeviceAuthorization",
    "pollDeviceToken",
    "selfRevokeAutomationToken",
    "adminReportCatalog",
    "adminListJobSchedules",
    "adminJobEvents",
    "adminListStorageVolumes",
    "adminListReviews",
    "adminMergeTrack",
    "getArtworkVariant",
    "enqueueIngest",
    "enqueueNormalize",
    "listMqlFields",
    "validateMql",
    "executeMql",
    "listPlaylists",
    "createPlaylist",
    "getPlaylist",
    "listDynamicPlaylistDefinitions",
    "createDynamicPlaylistDefinition",
    "getPlaylistMetadata",
    "setDynamicPlaylistActive",
    "exportDynamicPlaylistDefinition",
    "previewDynamicPlaylist",
    "createPlaylistEvaluation",
    "getPlaylistEvaluation",
    "deletePlaylistEvaluation",
    "exportPlaylistEvaluationSnapshot",
    "previewDynamicPlaylistImport",
    "applyDynamicPlaylistImport",
    "adminListDynamicPlaylists",
    "adminCreateDynamicPlaylist",
    "adminGetDynamicPlaylist",
    "adminUpdateDynamicPlaylist",
    "adminSetDynamicPlaylistActive",
    "adminDeleteDynamicPlaylist",
    "adminExportDynamicPlaylistDefinition",
    "adminPreviewDynamicPlaylist",
    "adminPreviewDynamicPlaylistImport",
    "adminApplyDynamicPlaylistImport",
    "getCommunityPlaylistSharing",
    "setCommunityPlaylistSharing",
    "updatePlaylist",
    "retirePlaylist",
    "addPlaylistEntry",
    "movePlaylistEntry",
    "removePlaylistEntry",
    "reorderPlaylist",
    "importPlaylist",
    "exportPlaylist",
    "getTrackListenerState",
    "setTrackRating",
    "clearTrackRating",
    "setTrackDislike",
    "clearTrackDislike",
    "getListenerPreferences",
    "setListenerPreferences",
    "listGenres",
    "autoplayCandidates",
    "exportUserState",
    "previewUserStateImport",
    "applyUserStateImport",
    "listUserStateImports",
    "getUserStateImport",
    "enqueueUserStateImportJob",
    "listUnresolvedReferences",
    "resolveUnresolvedReference",
    "listListeningHistory",
    "listRecentlyPlayed",
    "listeningStatistics",
    "listShares",
    "createShare",
    "revokeShare",
    "getSharedView",
    "streamSharedTrack",
    "listAdminAccounts",
    "getAdminAccount",
    "setAdminAccountStatus",
    "grantAdminAccountCapability",
    "revokeAdminAccountCapability",
    "revokeAdminAccountSessions",
    "adminListJobs",
    "adminListStorageAssets",
    "adminBrowseInbound",
    "adminBrowseInboundReviews",
    "adminGetReview",
    "adminListNotifications",
    "adminTestNotification",
    "getMetrics",
    "setTrackGenres",
];

/// A parsed `MAJOR.MINOR.PATCH` contract version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ContractVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl ContractVersion {
    pub fn parse(value: &str) -> Option<Self> {
        let mut parts = value.trim().split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
        })
    }
}

/// Parse a URL-major marker such as `v1`, `1`, or `1.0`.
pub fn parse_api_major(value: &str) -> Option<u32> {
    let value = value.trim().trim_start_matches(['v', 'V']);
    let major = value.split('.').next()?.parse().ok()?;
    (major > 0).then_some(major)
}

/// Whether a server's contract satisfies this client's major and minimum
/// version. Same-major additive (minor/patch) changes are accepted; a different
/// major is rejected. A server older than the pinned contract is also rejected
/// because this client may use fields it does not publish.
pub fn ensure_compatible(server: &ContractVersion) -> Result<(), String> {
    if server.major != API_MAJOR {
        return Err(format!(
            "server API major {} is incompatible with this client's major {API_MAJOR}",
            server.major
        ));
    }
    let pinned = ContractVersion::parse(CONTRACT_VERSION).expect("pinned contract version");
    if *server < pinned {
        return Err(format!(
            "server contract {}.{}.{} is older than the required {CONTRACT_VERSION}",
            server.major, server.minor, server.patch
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_strict_and_major_is_parsed_from_the_published_forms() {
        assert_eq!(
            ContractVersion::parse("1.0.0"),
            Some(ContractVersion {
                major: 1,
                minor: 0,
                patch: 0
            })
        );
        assert_eq!(ContractVersion::parse("1.2"), None);
        assert_eq!(ContractVersion::parse("1.2.3.4"), None);
        assert_eq!(ContractVersion::parse("x.0.0"), None);
        assert_eq!(parse_api_major("v1"), Some(1));
        assert_eq!(parse_api_major("1.0"), Some(1));
        assert_eq!(parse_api_major("2"), Some(2));
        assert_eq!(parse_api_major("v0"), None);
    }

    #[test]
    fn pinned_artifact_matches_the_declared_version_sha_and_operations() {
        use sha2::{Digest, Sha256};
        let bytes = include_bytes!("../contracts/openapi/v1/openapi.json");
        assert_eq!(hex::encode(Sha256::digest(bytes)), CONTRACT_SHA256);
        let document: serde_json::Value =
            serde_json::from_slice(bytes).expect("pinned OpenAPI is JSON");
        assert_eq!(document["openapi"], "3.1.0");
        assert_eq!(document["info"]["version"], CONTRACT_VERSION);
        assert_eq!(document["x-melodee-api-major"], API_MAJOR.to_string());
        let operations: std::collections::HashSet<&str> = document["paths"]
            .as_object()
            .expect("paths")
            .values()
            .flat_map(|item| item.as_object().expect("operation map").values())
            .filter_map(|operation| operation["operationId"].as_str())
            .collect();
        for required in REQUIRED_OPERATIONS {
            assert!(operations.contains(required), "missing {required}");
        }
    }

    #[test]
    fn published_automation_scope_vocabulary_matches_the_artifact() {
        use sha2::{Digest, Sha256};
        let bytes = include_bytes!("../contracts/openapi/v1/openapi.json");
        assert_eq!(hex::encode(Sha256::digest(bytes)), CONTRACT_SHA256);
        let document: serde_json::Value =
            serde_json::from_slice(bytes).expect("pinned OpenAPI is JSON");
        let published: Vec<&str> = document["components"]["schemas"]["AutomationScope"]["enum"]
            .as_array()
            .expect("AutomationScope enum")
            .iter()
            .map(|value| value.as_str().expect("scope string"))
            .collect();
        assert_eq!(published, crate::generated::operations::AUTOMATION_SCOPES);
        assert_eq!(published.len(), 12);
        let unique: std::collections::HashSet<&str> = published.iter().copied().collect();
        assert_eq!(unique.len(), 12);
        assert_eq!(crate::device::SCOPES, published.as_slice());
    }

    #[test]
    fn additive_minor_and_patch_are_accepted_but_older_servers_and_other_majors_are_not() {
        let version = |major, minor, patch| ContractVersion {
            major,
            minor,
            patch,
        };
        assert!(ensure_compatible(&version(1, 0, 1)).is_err());
        assert!(ensure_compatible(&version(1, 1, 0)).is_err());
        assert!(ensure_compatible(&version(1, 2, 0)).is_err());
        assert!(ensure_compatible(&version(1, 2, 1)).is_err());
        assert!(ensure_compatible(&version(1, 3, 0)).is_err());
        assert!(ensure_compatible(&version(1, 3, 3)).is_err());
        assert!(ensure_compatible(&version(1, 4, 0)).is_err());
        assert!(ensure_compatible(&version(1, 4, 1)).is_err());
        assert!(ensure_compatible(&version(1, 4, 2)).is_err());
        assert!(ensure_compatible(&version(1, 4, 5)).is_err());
        assert!(ensure_compatible(&version(1, 4, 6)).is_err());
        assert!(ensure_compatible(&version(1, 5, 0)).is_err());
        assert!(ensure_compatible(&version(1, 5, 1)).is_err());
        assert!(ensure_compatible(&version(1, 6, 0)).is_err());
        assert!(ensure_compatible(&version(1, 7, 0)).is_err());
        assert!(ensure_compatible(&version(1, 7, 1)).is_err());
        assert!(ensure_compatible(&version(1, 8, 0)).is_err());
        assert!(ensure_compatible(&version(1, 8, 1)).is_err());
        assert!(ensure_compatible(&version(1, 9, 0)).is_err());
        assert!(ensure_compatible(&version(1, 10, 0)).is_err());
        assert!(ensure_compatible(&version(1, 11, 0)).is_err());
        assert!(ensure_compatible(&version(1, 11, 1)).is_err());
        assert!(ensure_compatible(&version(1, 11, 2)).is_err());
        assert!(ensure_compatible(&version(1, 12, 0)).is_err());
        assert!(ensure_compatible(&version(1, 13, 0)).is_err());
        assert!(ensure_compatible(&version(1, 14, 0)).is_err());
        assert!(ensure_compatible(&version(1, 14, 1)).is_err());
        assert!(ensure_compatible(&version(1, 15, 0)).is_err());
        assert!(ensure_compatible(&version(1, 15, 1)).is_err());
        assert!(ensure_compatible(&version(1, 16, 0)).is_err());
        assert!(ensure_compatible(&version(1, 16, 1)).is_err());
        assert!(ensure_compatible(&version(1, 17, 0)).is_err());
        assert!(ensure_compatible(&version(1, 17, 1)).is_err());
        assert!(ensure_compatible(&version(1, 18, 0)).is_ok());
        assert!(ensure_compatible(&version(1, 18, 1)).is_ok());
        assert!(ensure_compatible(&version(2, 0, 0)).is_err());
        assert!(ensure_compatible(&version(0, 9, 9)).is_err());
    }
}

#[cfg(test)]
mod generated_tests {
    use super::*;

    #[test]
    fn generated_catalog_matches_the_pinned_contract_and_covers_admin_operations() {
        assert_eq!(
            crate::generated::operations::CONTRACT_VERSION,
            CONTRACT_VERSION
        );
        assert_eq!(crate::generated::operations::OPERATION_COUNT, 336);
        let admin: Vec<_> = crate::generated::operations::admin_operations().collect();
        assert_eq!(admin.len(), 165);
        // The API route policy scopes job, provider, catalog and reporting
        // reads. Account, storage, mail-diagnostics and report-store mutations
        // are deliberately interactive-only, so they must be unscoped here.
        let unscoped: Vec<_> = admin
            .iter()
            .filter(|operation| operation.scope.is_none())
            .collect();
        assert_eq!(unscoped.len(), 32);
        for operation in &unscoped {
            assert!(
                operation.path.starts_with("/api/v1/admin/accounts")
                    || operation.path.starts_with("/api/v1/admin/storage/")
                    || operation.path == "/api/v1/admin/auth/mail-diagnostics"
                    || (operation.path.starts_with("/api/v1/admin/reports/")
                        && operation.method != "GET")
                    || operation.path == "/api/v1/admin/reviews/bulk-delete"
                    || operation
                        .path
                        .starts_with("/api/v1/admin/ingest/sidecar-inspector"),
                "unexpected unscoped admin operation {} {}",
                operation.method,
                operation.path
            );
        }
        assert_eq!(
            crate::generated::operations::find("adminNowPlaying").map(|operation| operation.scope),
            Some(Some("reporting.read"))
        );
        assert_eq!(
            crate::generated::operations::find("adminGetAccountProfile")
                .map(|operation| operation.scope),
            Some(None)
        );
        assert_eq!(
            crate::generated::operations::find("getProfile").map(|operation| operation.scope),
            Some(None)
        );
        for required in [
            "adminReportCatalog",
            "adminJobEvents",
            "adminListStorageVolumes",
            "adminListReviews",
            "adminMergeTrack",
            "adminSplitMerge",
            "adminSetPreferredAsset",
            "enqueueIngest",
            "enqueueNormalize",
        ] {
            assert!(
                crate::generated::operations::find(required).is_some(),
                "missing {required}"
            );
        }
        let mut ids: Vec<_> = crate::generated::operations::OPERATIONS
            .iter()
            .map(|operation| operation.id)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 336);
    }
}

#[cfg(test)]
mod display_tests {
    use super::*;

    #[test]
    fn displayed_pinned_contract_matches_the_artifact() {
        // `melodee --version` prints a compile-time literal; keep it equal to
        // the generated pin so the user-facing version report cannot drift.
        let source = include_str!("main.rs");
        assert!(
            source.contains(&format!("Pinned contract: {CONTRACT_VERSION}")),
            "the long version string must print the pinned contract version"
        );
    }
}
