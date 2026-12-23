//! Administrative System Doctor.
//!
//! One bounded, read-only report that answers "can this deployment use what it
//! is configured with?". Every check is independent, timeout-bounded where it
//! touches the network or storage, and returns a stable status plus an actionable
//! remediation. Nothing here mutates configuration, restarts a service or exposes
//! a secret, a connection string or a contact address.

use axum::Json;
use axum::extract::{Extension, State};
use melodee_domain::reporting::Timestamp;
use serde::Serialize;

use super::{ApiError, Authenticated, require_capability, system_now_ms};
use crate::http::AppState;
use crate::store::{migrate, provider_circuit, storage};

const CAPABILITY: &str = "admin_jobs";
const DB_TIMEOUT_SECS: u64 = 5;
const STORAGE_TIMEOUT_SECS: u64 = 5;
const SMTP_TIMEOUT_SECS: u64 = 8;

/// One doctor check.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DoctorCheckDto {
    /// Stable check key.
    pub key: String,
    /// Short title.
    pub title: String,
    /// `ok`, `warn`, `fail` or `not_configured`.
    pub status: String,
    /// One-line result.
    pub summary: String,
    /// Bounded, non-secret detail.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Actionable remediation when not `ok`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remediation: Option<String>,
    /// Observed latency for network/database checks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<i64>,
}

/// Doctor report.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DoctorReportDto {
    /// Response generation epoch milliseconds.
    pub generated_at_millis: i64,
    /// `ok`, `degraded` or `failed`.
    pub overall: String,
    /// Checks in stable order.
    pub checks: Vec<DoctorCheckDto>,
}

fn check(
    key: &str,
    title: &str,
    status: &str,
    summary: impl Into<String>,
    detail: Option<String>,
    remediation: Option<&str>,
) -> DoctorCheckDto {
    DoctorCheckDto {
        key: key.to_owned(),
        title: title.to_owned(),
        status: status.to_owned(),
        summary: summary.into(),
        detail,
        remediation: remediation.map(str::to_owned),
        latency_ms: None,
    }
}

fn elapsed_ms(started: std::time::Instant) -> i64 {
    i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX)
}

fn version_check() -> DoctorCheckDto {
    check(
        "version",
        "Version and contract",
        "ok",
        format!(
            "Melodee API {} serving OpenAPI {}",
            env!("CARGO_PKG_VERSION"),
            super::openapi::OPENAPI_VERSION
        ),
        None,
        None,
    )
}

async fn database_check(api: &crate::http::api::NativeApi) -> DoctorCheckDto {
    let started = std::time::Instant::now();
    let query = tokio::time::timeout(
        std::time::Duration::from_secs(DB_TIMEOUT_SECS),
        sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(api.pool()),
    )
    .await;
    let latency_ms = elapsed_ms(started);
    match query {
        Ok(Ok(_)) => {
            let mut value = check(
                "database",
                "Database connectivity",
                "ok",
                "PostgreSQL accepted a bounded query",
                Some(format!(
                    "pool size {} / idle {}",
                    api.pool().size(),
                    api.pool().num_idle()
                )),
                None,
            );
            value.latency_ms = Some(latency_ms);
            value
        }
        Ok(Err(error)) => {
            let mut value = check(
                "database",
                "Database connectivity",
                "fail",
                "PostgreSQL did not answer the probe",
                Some(error.to_string()),
                Some(
                    "Check MELODEE_DATABASE_URL, the database container and its network reachability, then restart the API.",
                ),
            );
            value.latency_ms = Some(latency_ms);
            value
        }
        Err(_) => {
            let mut value = check(
                "database",
                "Database connectivity",
                "fail",
                "PostgreSQL did not answer within the timeout",
                None,
                Some("Check database load, pool exhaustion and network latency."),
            );
            value.latency_ms = Some(latency_ms);
            value
        }
    }
}

async fn migrations_check(api: &crate::http::api::NativeApi) -> DoctorCheckDto {
    match migrate::preflight(api.pool()).await {
        Ok(preflight) if preflight.pending.is_empty() => check(
            "migrations",
            "Schema migrations",
            "ok",
            format!(
                "{} applied migration(s); no pending migrations",
                preflight.applied
            ),
            None,
            None,
        ),
        Ok(preflight) if !preflight.ledger_present => check(
            "migrations",
            "Schema migrations",
            "warn",
            "The migration ledger is absent",
            None,
            Some("Start the API so its schema preflight applies the migrations."),
        ),
        Ok(preflight) => {
            let pending: Vec<String> = preflight
                .pending
                .iter()
                .map(|(version, description)| format!("{version:04} {description}"))
                .collect();
            check(
                "migrations",
                "Schema migrations",
                "warn",
                format!("{} pending migration(s)", pending.len()),
                Some(pending.join(", ")),
                Some("Restart the API to apply the pending forward migrations."),
            )
        }
        Err(error) => check(
            "migrations",
            "Schema migrations",
            "fail",
            "The migration ledger failed validation",
            Some(error.to_string()),
            Some(
                "Do not upgrade over this database. Reconcile the reported migration version before restarting.",
            ),
        ),
    }
}

async fn clock_check(api: &crate::http::api::NativeApi) -> DoctorCheckDto {
    let now = i64::try_from(system_now_ms()).unwrap_or(i64::MAX);
    match sqlx::query_scalar::<_, i64>("SELECT (EXTRACT(EPOCH FROM now()) * 1000)::bigint")
        .fetch_one(api.pool())
        .await
    {
        Ok(database_now) => {
            let skew = database_now.saturating_sub(now).unsigned_abs();
            let status = if skew > 60_000 {
                "fail"
            } else if skew > 2_000 {
                "warn"
            } else {
                "ok"
            };
            check(
                "clock",
                "Database clock",
                status,
                format!("Observed skew {skew} ms"),
                None,
                (status != "ok").then_some(
                    "Keep the API host and PostgreSQL host on the same time source (NTP). Large skew distorts presence, sessions and reports.",
                ),
            )
        }
        Err(error) => check(
            "clock",
            "Database clock",
            "warn",
            "The database clock could not be read",
            Some(error.to_string()),
            Some("Confirm the database is reachable; clock skew is unknown."),
        ),
    }
}

async fn storage_check(api: &crate::http::api::NativeApi) -> DoctorCheckDto {
    let volumes = match storage::volumes(api.pool()).await {
        Ok(volumes) => volumes,
        Err(error) => {
            return check(
                "storage",
                "Storage volumes",
                "fail",
                "The volume registry could not be read",
                Some(error.to_string()),
                Some("Check database connectivity; no storage claim can be made."),
            );
        }
    };
    let missing = volumes
        .iter()
        .filter(|volume| volume.status == "missing")
        .count();
    let locked = volumes
        .iter()
        .filter(|volume| volume.status == "locked")
        .count();
    let registry = api.volumes().clone();
    let verified = tokio::time::timeout(
        std::time::Duration::from_secs(STORAGE_TIMEOUT_SECS),
        tokio::task::spawn_blocking(move || registry.verified_writable()),
    )
    .await;
    match verified {
        Ok(Ok(true)) => {
            let status = if missing > 0 { "warn" } else { "ok" };
            check(
                "storage",
                "Storage volumes",
                status,
                format!(
                    "{} volume(s); at least one writable volume proves its identity",
                    volumes.len()
                ),
                Some(format!("missing={missing}, locked={locked}")),
                (missing > 0).then_some(
                    "Mount the missing volume or update its status. Media on an unmounted volume is unavailable, not deleted.",
                ),
            )
        }
        Ok(Ok(false)) => check(
            "storage",
            "Storage volumes",
            "fail",
            "No writable storage volume is reachable",
            Some(format!(
                "{} volume(s); missing={missing}, locked={locked}",
                volumes.len()
            )),
            Some("Mount the library volume and confirm the process can read its identity marker."),
        ),
        _ => check(
            "storage",
            "Storage volumes",
            "fail",
            "The storage probe did not complete",
            None,
            Some(
                "Check that the NAS or disk is mounted and responsive; ingestion will not publish without it.",
            ),
        ),
    }
}

async fn jobs_check(api: &crate::http::api::NativeApi) -> DoctorCheckDto {
    let rows: Result<Vec<(String, i64)>, sqlx::Error> =
        sqlx::query_as("SELECT state, count(*)::bigint FROM job GROUP BY state")
            .fetch_all(api.pool())
            .await;
    let Ok(rows) = rows else {
        return check(
            "jobs",
            "Background jobs",
            "warn",
            "The job queue could not be read",
            None,
            Some("Check database connectivity."),
        );
    };
    let count = |state: &str| {
        rows.iter()
            .find(|(value, _)| value == state)
            .map_or(0, |(_, count)| *count)
    };
    let failed = count("failed");
    let queued = count("queued");
    let running = count("running");
    let status = if failed > 0 { "warn" } else { "ok" };
    check(
        "jobs",
        "Background jobs",
        status,
        format!("running={running}, queued={queued}, failed={failed}"),
        None,
        (failed > 0).then_some(
            "Open Ingest → Jobs and inspect failed jobs; retry after correcting the cause.",
        ),
    )
}

async fn mail_check(api: &crate::http::api::NativeApi) -> DoctorCheckDto {
    let configured = api.magic_link_delivery().is_some();
    if !configured {
        return check(
            "mail",
            "Authentication mail",
            "not_configured",
            "SMTP is not configured",
            None,
            Some(
                "Set MELODEE_SMTP_HOST and MELODEE_SMTP_FROM to enable magic-link and recovery mail.",
            ),
        );
    }
    let health = crate::auth::mail_delivery::health(
        api.pool(),
        configured,
        Timestamp::from_millis(system_now_ms()),
    )
    .await
    .ok();
    let recorded = health.as_ref().map_or_else(
        || "delivery health unavailable".to_owned(),
        |value| {
            format!(
                "state={}, last success={:?}, last failure={:?}",
                value.state, value.last_success_at_ms, value.last_failure_at_ms
            )
        },
    );

    // Live connectivity probe: build the transport from the same environment
    // configuration and complete the handshake without sending a message.
    let settings = crate::config::Settings::from_env();
    let probe = match settings {
        Ok(settings) => match settings.smtp() {
            Some(smtp) => {
                let smtp = smtp.clone();
                match tokio::time::timeout(
                    std::time::Duration::from_secs(SMTP_TIMEOUT_SECS),
                    crate::mail::verify_connection(&smtp),
                )
                .await
                {
                    Ok(Ok(())) => Ok(()),
                    Ok(Err(error)) => Err(error.to_string()),
                    Err(_) => Err("connection timed out".to_owned()),
                }
            }
            None => Ok(()),
        },
        Err(error) => Err(error.to_string()),
    };
    match probe {
        Ok(()) => check(
            "mail",
            "Authentication mail",
            "ok",
            "SMTP handshake succeeded",
            Some(recorded),
            None,
        ),
        Err(reason) => check(
            "mail",
            "Authentication mail",
            "fail",
            "SMTP is configured but the relay could not be reached",
            Some(format!("{reason}; {recorded}")),
            Some(
                "Check MELODEE_SMTP_HOST/PORT/TLS and credentials, and that the API host may reach the relay.",
            ),
        ),
    }
}

async fn providers_check(api: &crate::http::api::NativeApi) -> DoctorCheckDto {
    let now = i64::try_from(system_now_ms()).unwrap_or(i64::MAX);
    match provider_circuit::list(api.pool()).await {
        Ok(circuits) => {
            let open: Vec<&provider_circuit::CircuitInfo> = circuits
                .iter()
                .filter(|circuit| circuit.opened_until_ms.is_some_and(|until| until > now))
                .collect();
            let status = if open.is_empty() { "ok" } else { "warn" };
            check(
                "providers",
                "Metadata providers",
                status,
                if open.is_empty() {
                    format!("{} provider host(s); no circuit is open", circuits.len())
                } else {
                    format!("{} provider circuit(s) open", open.len())
                },
                (!open.is_empty()).then(|| {
                    open.iter()
                        .map(|circuit| format!("{}: {} failures", circuit.host, circuit.consecutive_failures))
                        .collect::<Vec<_>>()
                        .join(", ")
                }),
                (status != "ok").then_some(
                    "Review the optional provider host allowlist and outbound connectivity; circuits reopen after the cooldown.",
                ),
            )
        }
        Err(error) => check(
            "providers",
            "Metadata providers",
            "warn",
            "Provider circuits could not be read",
            Some(error.to_string()),
            Some("Check database connectivity."),
        ),
    }
}

async fn compat_check(api: &crate::http::api::NativeApi) -> DoctorCheckDto {
    let rows: Result<Vec<(String, i64, Option<i64>)>, sqlx::Error> = sqlx::query_as(
        "SELECT protocol, count(*) FILTER (WHERE revoked_at IS NULL)::bigint, \
                (EXTRACT(EPOCH FROM max(last_used_at)) * 1000)::bigint \
         FROM compatibility_credential GROUP BY protocol ORDER BY protocol",
    )
    .fetch_all(api.pool())
    .await;
    let Ok(rows) = rows else {
        return check(
            "compat",
            "Compatibility clients",
            "warn",
            "Compatibility credentials could not be read",
            None,
            Some("Check database connectivity."),
        );
    };
    if rows.iter().all(|(_, active, _)| *active == 0) {
        return check(
            "compat",
            "Compatibility clients",
            "not_configured",
            "No OpenSubsonic or Jellyfin credential exists",
            None,
            Some(
                "Create a credential under Users & Access → Compatibility Credentials, then point the client at https://<MELODEE_HOSTNAME> with no /jellyfin prefix.",
            ),
        );
    }
    let detail = rows
        .iter()
        .map(|(protocol, active, last_used)| {
            format!(
                "{protocol}: {active} active, last used {}",
                last_used.map_or_else(|| "never".to_owned(), |value| value.to_string())
            )
        })
        .collect::<Vec<_>>()
        .join("; ");
    check(
        "compat",
        "Compatibility clients",
        "ok",
        "Compatibility credentials are configured",
        Some(detail),
        None,
    )
}

#[allow(clippy::too_many_lines)] // one bounded environment audit
fn configuration_check() -> DoctorCheckDto {
    let known = [
        "MELODEE_HTTP_BIND",
        "MELODEE_LOG_FILTER",
        "MELODEE_LOG_FORMAT",
        "MELODEE_DATABASE_URL",
        "MELODEE_SMTP_HOST",
        "MELODEE_SMTP_PORT",
        "MELODEE_SMTP_USERNAME",
        "MELODEE_SMTP_PASSWORD",
        "MELODEE_SMTP_FROM",
        "MELODEE_SMTP_TLS",
        "MELODEE_SMTP_ALLOW_PLAINTEXT_HOST",
        "MELODEE_PUBLIC_BASE_URL",
        "MELODEE_GOOGLE_CLIENT_ID",
        "MELODEE_GOOGLE_ISSUER",
        "MELODEE_GOOGLE_JWKS_URL",
        "MELODEE_GOOGLE_CLIENT_SECRET",
        "MELODEE_GOOGLE_REDIRECT_URI",
        "MELODEE_GOOGLE_AUTH_URL",
        "MELODEE_GOOGLE_TOKEN_URL",
        "MELODEE_WEBAUTHN_RP_ID",
        "MELODEE_WEBAUTHN_RP_NAME",
        "MELODEE_WEBAUTHN_ORIGIN",
        "MELODEE_WEBAUTHN_ALLOWED_AAGUIDS",
        "MELODEE_ARTWORK_PROVIDER_HOSTS",
        "MELODEE_DEVICE_CLIENT_ID",
        "MELODEE_DEVICE_CLIENT_IDS",
        "MELODEE_AUTH_BROWSER_RETURN_URL",
        "MELODEE_TRUSTED_PROXIES",
        "MELODEE_DB_MAX_CONNECTIONS",
        "MELODEE_JOB_MAX_SLOTS",
        "MELODEE_AUTO_INGEST_DELETE_VIDEOS",
        "MELODEE_AUTO_INGEST_PURGE_EXTENSIONS",
        "MELODEE_SPOKEN_WORD_DELETE",
        "MELODEE_DROP_JANITOR_ENFORCE",
        "MELODEE_DROP_JANITOR_SIDECAR_EXTENSIONS",
        "MELODEE_DROP_JANITOR_RESIDUE_EXTENSIONS",
        "MELODEE_DROP_JANITOR_REPORT_ONLY_EXTENSIONS",
        "MELODEE_DROP_JANITOR_SETTLE_SECS",
        "MELODEE_TELEGRAM_BOT_TOKEN",
        "MELODEE_TELEGRAM_CHAT_ID",
        "MELODEE_TELEGRAM_API_BASE",
        "MELODEE_TELEGRAM_MIN_SEVERITY",
        "MELODEE_TELEGRAM_EVENTS",
        "MELODEE_TELEGRAM_MAX_PER_MINUTE",
        "MELODEE_ALLOW_TEST_CREDENTIALS",
        "MELODEE_TEST_AUTOMATION_TOKEN",
        "MELODEE_TEST_AUTOMATION_ACCOUNT",
        "MELODEE_TEST_AUTOMATION_SCOPES",
    ];
    let mut unknown: Vec<String> = std::env::vars()
        .map(|(name, _)| name)
        .filter(|name| name.starts_with("MELODEE_"))
        .filter(|name| !known.contains(&name.as_str()))
        .collect();
    unknown.sort();

    let mut warnings: Vec<String> = Vec::new();
    if let Ok(base) = std::env::var("MELODEE_PUBLIC_BASE_URL") {
        let base = base.trim().to_ascii_lowercase();
        let loopback = base.contains("://127.0.0.1")
            || base.contains("://localhost")
            || base.contains("://[::1]");
        if !base.starts_with("https://") && !loopback {
            warnings.push(
                "MELODEE_PUBLIC_BASE_URL is not HTTPS; confirmation links will use plaintext"
                    .to_owned(),
            );
        }
    }
    if let Ok(url) = std::env::var("MELODEE_DATABASE_URL")
        && url.to_ascii_lowercase().contains("sslmode=disable")
        && !url.contains("127.0.0.1")
        && !url.contains("localhost")
    {
        warnings.push(
            "MELODEE_DATABASE_URL disables TLS for a non-loopback database; use sslmode=require or verify".to_owned(),
        );
    }
    let telegram_token =
        std::env::var("MELODEE_TELEGRAM_BOT_TOKEN").is_ok_and(|v| !v.trim().is_empty());
    let telegram_chat =
        std::env::var("MELODEE_TELEGRAM_CHAT_ID").is_ok_and(|v| !v.trim().is_empty());
    if telegram_token != telegram_chat {
        warnings.push(
            "Telegram notification configuration is partial: both MELODEE_TELEGRAM_BOT_TOKEN and MELODEE_TELEGRAM_CHAT_ID are required"
                .to_owned(),
        );
    }
    if std::env::var("MELODEE_DROP_JANITOR_ENFORCE").is_ok_and(|v| v.trim() == "true") {
        warnings
            .push("Drop janitor enforce mode is enabled; automatic deletion is active".to_owned());
    }
    if !unknown.is_empty() {
        warnings.push(format!(
            "Unknown MELODEE_ environment variable(s) are ignored: {}",
            unknown.join(", ")
        ));
    }
    if warnings.is_empty() {
        check(
            "configuration",
            "Configuration validation",
            "ok",
            "Configured environment values passed the doctor checks",
            None,
            None,
        )
    } else {
        check(
            "configuration",
            "Configuration validation",
            "warn",
            format!("{} configuration warning(s)", warnings.len()),
            Some(warnings.join("; ")),
            Some(
                "Review System → Configuration and correct the environment; a restart applies changes.",
            ),
        )
    }
}

fn overall(checks: &[DoctorCheckDto]) -> &'static str {
    if checks.iter().any(|check| check.status == "fail") {
        "failed"
    } else if checks
        .iter()
        .any(|check| check.status == "warn" || check.status == "not_configured")
    {
        "degraded"
    } else {
        "ok"
    }
}

/// `GET /api/v1/admin/doctor`
pub async fn doctor(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<DoctorReportDto>, ApiError> {
    let api = require_capability(&state, &authenticated, CAPABILITY).await?;
    let checks = vec![
        version_check(),
        database_check(&api).await,
        migrations_check(&api).await,
        clock_check(&api).await,
        storage_check(&api).await,
        jobs_check(&api).await,
        mail_check(&api).await,
        providers_check(&api).await,
        compat_check(&api).await,
        configuration_check(),
    ];
    let overall = overall(&checks);
    Ok(Json(DoctorReportDto {
        generated_at_millis: i64::try_from(system_now_ms()).unwrap_or(i64::MAX),
        overall: overall.to_owned(),
        checks,
    }))
}
