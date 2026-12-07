//! Liveness endpoint.
//!
//! Liveness answers one question: can this process continue operating? It must
//! stay cheap and bounded, must not touch a database, a filesystem or a network,
//! and must not be used as a readiness signal. An optional provider outage or a
//! missing Storage Volume is degraded operation, not a reason to restart the
//! service.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::Serialize;
use std::time::Duration;

use super::{AppState, VolumeRegistry};

/// Upper bound on the live storage identity probe.
///
/// A hung or unresponsive filesystem degrades readiness instead of hanging the
/// probe. Recovery is automatic: the next probe re-reads the marker.
const STORAGE_PROBE_TIMEOUT: Duration = Duration::from_secs(2);

/// Upper bound on the database readiness probe.
///
/// A stopped or unreachable PostgreSQL server degrades readiness with `503`
/// instead of holding the HTTP request until the pool's connect timeout. The
/// next probe attempts a fresh connection, so recovery needs no restart.
const DATABASE_PROBE_TIMEOUT: Duration = Duration::from_secs(3);

/// Value of the `status` field for a live process.
pub const STATUS_LIVE: &str = "ok";

/// Liveness response body.
///
/// The field set is a contract: it is asserted by
/// `tests/contract_api.rs`, so adding or removing a field is a deliberate
/// contract change rather than an accident.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LivenessResponse {
    /// Fixed marker that the process answered a liveness probe.
    pub status: &'static str,
    /// Service name.
    pub service: &'static str,
    /// Server version (not the design baseline version).
    pub version: &'static str,
    /// When this process started, in Unix epoch milliseconds.
    pub started_at_millis: i64,
}

/// Report that the process can serve requests.
pub async fn liveness(State(state): State<AppState>) -> (StatusCode, Json<LivenessResponse>) {
    let build = state.build();
    (
        StatusCode::OK,
        Json(LivenessResponse {
            status: STATUS_LIVE,
            service: build.service(),
            version: build.version(),
            started_at_millis: build.started_at_millis(),
        }),
    )
}

/// Readiness response body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReadinessResponse {
    /// `ready` or `not_ready`.
    pub status: &'static str,
    /// Dependency checks.
    pub checks: ReadinessChecks,
}

/// Dependency check values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReadinessChecks {
    /// Database check (`ok`, `failed` or `not_configured`).
    pub database: &'static str,
    /// Storage check (`ok` or `missing`).
    pub storage: &'static str,
}

/// Probe registered writable volumes for live identity, bounded in time.
///
/// The check runs on a blocking thread because it performs filesystem syscalls.
/// `spawn_blocking` cannot be cancelled, so the timeout bounds the readiness
/// response, not a wedged syscall; a hung filesystem may keep one blocking
/// thread occupied while readiness reports `missing`.
async fn storage_ready(volumes: VolumeRegistry) -> bool {
    if volumes.writable().is_none() {
        return false;
    }
    let probe = tokio::task::spawn_blocking(move || volumes.verified_writable());
    match tokio::time::timeout(STORAGE_PROBE_TIMEOUT, probe).await {
        Ok(Ok(verified)) => verified,
        Ok(Err(error)) => {
            tracing::warn!(%error, "storage identity probe task failed");
            false
        }
        Err(_) => {
            tracing::warn!("storage identity probe timed out");
            false
        }
    }
}

/// Report whether required dependencies are currently available.
pub async fn readiness(State(state): State<AppState>) -> (StatusCode, Json<ReadinessResponse>) {
    let Some(api) = state.api() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ReadinessResponse {
                status: "not_ready",
                checks: ReadinessChecks {
                    database: "not_configured",
                    storage: "missing",
                },
            }),
        );
    };
    let database = match tokio::time::timeout(
        DATABASE_PROBE_TIMEOUT,
        sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(api.pool()),
    )
    .await
    {
        Ok(Ok(1)) => "ok",
        _ => "failed",
    };
    let storage = if storage_ready(api.volumes().clone()).await {
        "ok"
    } else {
        "missing"
    };
    let ready = database == "ok" && storage == "ok";
    (
        if ready {
            StatusCode::OK
        } else {
            StatusCode::SERVICE_UNAVAILABLE
        },
        Json(ReadinessResponse {
            status: if ready { "ready" } else { "not_ready" },
            checks: ReadinessChecks { database, storage },
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Volume;
    use melodee_domain::public_id::{PublicId, kind};

    #[tokio::test]
    async fn storage_probe_degrades_and_recovers_with_live_identity() {
        let root = std::env::temp_dir().join(format!(
            "melodee-readiness-{}-{}",
            std::process::id(),
            PublicId::<kind::StorageVolume>::generate()
        ));
        let volume = Volume::initialise(&root, PublicId::generate()).expect("initialise volume");
        let mut registry = VolumeRegistry::new();
        registry.register(1, volume);
        assert!(storage_ready(registry.clone()).await, "healthy volume");

        let marker = root.join(crate::storage::MARKER_FILE);
        let marker_bytes = std::fs::read(&marker).expect("marker bytes");
        std::fs::remove_file(&marker).expect("remove marker");
        assert!(
            !storage_ready(registry.clone()).await,
            "readiness must degrade when the live marker disappears"
        );

        std::fs::write(&marker, marker_bytes).expect("restore marker");
        assert!(
            storage_ready(registry).await,
            "readiness must recover without a process restart"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
