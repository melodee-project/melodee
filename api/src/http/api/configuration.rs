//! Read-only administrative configuration view.
//!
//! Process configuration is deliberately environment-only: it is validated once
//! at startup and a change takes effect on restart. This surface exposes the
//! effective, non-secret values and whether each secret is configured, so an
//! administrator can audit a deployment without reading shell history or a
//! Compose file. Secret values, connection strings and tokens are never
//! serialized.

use axum::Json;
use axum::extract::{Extension, State};
use serde::{Deserialize, Serialize};

use super::{ApiError, Authenticated, require_capability};
use crate::http::AppState;

const CAPABILITY: &str = "admin_jobs";

/// One configured (or absent) environment value.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConfigurationValueDto {
    /// Environment variable name.
    pub key: String,
    /// Whether a non-empty value is present.
    pub configured: bool,
    /// Effective value; `null` for a secret.
    pub value: Option<String>,
    /// Whether the value is deliberately redacted.
    pub secret: bool,
    /// Optional operator-facing note.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// One configuration group.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConfigurationSectionDto {
    /// Stable section key.
    pub key: String,
    /// Section title.
    pub title: String,
    /// Values in a stable order.
    pub values: Vec<ConfigurationValueDto>,
}

/// Configuration report.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConfigurationReportDto {
    /// Response generation epoch milliseconds.
    pub generated_at_millis: i64,
    /// Configuration source description.
    pub source: String,
    /// Whether a change requires a process restart.
    pub restart_required: bool,
    /// Groups in a stable order.
    pub sections: Vec<ConfigurationSectionDto>,
}

fn present(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn value(key: &str, secret: bool) -> ConfigurationValueDto {
    let raw = present(key);
    ConfigurationValueDto {
        key: key.to_owned(),
        configured: raw.is_some(),
        value: if secret { None } else { raw },
        secret,
        note: None,
    }
}

fn secret(key: &str, note: Option<&str>) -> ConfigurationValueDto {
    let mut item = value(key, true);
    item.note = note.map(str::to_owned);
    item
}

fn section(key: &str, title: &str, values: Vec<ConfigurationValueDto>) -> ConfigurationSectionDto {
    ConfigurationSectionDto {
        key: key.to_owned(),
        title: title.to_owned(),
        values,
    }
}

#[allow(clippy::too_many_lines)] // one explicit projection of the environment
fn report(purge_override: Option<String>) -> ConfigurationReportDto {
    use crate::config as env;
    ConfigurationReportDto {
        generated_at_millis: i64::try_from(super::system_now_ms()).unwrap_or(i64::MAX),
        source: "process environment (validated at startup)".to_owned(),
        restart_required: true,
        sections: vec![
            section(
                "server",
                "Server and edge",
                vec![
                    value(env::ENV_HTTP_BIND, false),
                    value(env::ENV_PUBLIC_BASE_URL, false),
                    value(env::ENV_TRUSTED_PROXIES, false),
                    value(env::ENV_AUTH_BROWSER_RETURN_URL, false),
                    value(crate::artwork_providers::ENV_ARTWORK_MAX_BYTES, false),
                    value(env::ENV_DEFAULT_PAGE_SIZE, false),
                    value(env::ENV_MAX_PAGE_SIZE, false),
                ],
            ),
            section(
                "curation",
                "Curation document fetch",
                vec![
                    value(crate::curations::fetch::ENV_ENABLED, false),
                    value(crate::curations::fetch::ENV_ALLOWED_HOSTS, false),
                    value(crate::curations::fetch::ENV_MAX_PAGE_BYTES, false),
                    value(crate::curations::fetch::ENV_MAX_TOTAL_BYTES, false),
                    value(crate::curations::fetch::ENV_MAX_PAGES, false),
                    value(crate::curations::fetch::ENV_MAX_REDIRECTS, false),
                    value(crate::curations::fetch::ENV_TIMEOUT_SECS, false),
                    value(crate::curations::fetch::ENV_RUN_TIMEOUT_SECS, false),
                    value(crate::curations::fetch::ENV_PER_ORIGIN_CONCURRENCY, false),
                ],
            ),
            section(
                "database",
                "Database",
                vec![
                    secret(
                        env::ENV_DATABASE_URL,
                        Some(
                            "Connection strings are never exposed. The value is configured when the API is live.",
                        ),
                    ),
                    value(env::ENV_DB_MAX_CONNECTIONS, false),
                    value(env::ENV_JOB_MAX_SLOTS, false),
                ],
            ),
            section(
                "mail",
                "Authentication mail (SMTP)",
                vec![
                    value(env::ENV_SMTP_HOST, false),
                    value(env::ENV_SMTP_PORT, false),
                    value(env::ENV_SMTP_TLS, false),
                    value(env::ENV_SMTP_FROM, false),
                    secret(
                        env::ENV_SMTP_USERNAME,
                        Some("Configured or absent; the value is not exposed."),
                    ),
                    secret(env::ENV_SMTP_PASSWORD, Some("Secret; never exposed.")),
                    value(env::ENV_SMTP_ALLOW_PLAINTEXT_HOST, false),
                ],
            ),
            section(
                "identity",
                "Sign-in and identity",
                vec![
                    value(env::ENV_GOOGLE_CLIENT_ID, false),
                    secret(
                        env::ENV_GOOGLE_CLIENT_SECRET,
                        Some("Secret; never exposed."),
                    ),
                    value(env::ENV_GOOGLE_REDIRECT_URI, false),
                    value(env::ENV_WEBAUTHN_RP_ID, false),
                    value(env::ENV_WEBAUTHN_RP_NAME, false),
                    value(env::ENV_WEBAUTHN_ORIGIN, false),
                    value(env::ENV_WEBAUTHN_ALLOWED_AAGUIDS, false),
                    value(env::ENV_DEVICE_CLIENT_ID, false),
                    value(env::ENV_DEVICE_CLIENT_IDS, false),
                ],
            ),
            section(
                "providers",
                "Metadata and artwork providers",
                vec![
                    value(env::ENV_ARTWORK_PROVIDER_HOSTS, false),
                    value(crate::artwork_providers::ENV_PROVIDERS, false),
                    secret(
                        crate::artwork_providers::ENV_FANART_KEY,
                        Some("Secret; never exposed."),
                    ),
                    secret(
                        crate::artwork_providers::ENV_AUDIODB_KEY,
                        Some("Secret; never exposed."),
                    ),
                    secret(
                        crate::artwork_providers::ENV_BRAVE_KEY,
                        Some("Secret; never exposed."),
                    ),
                    value(crate::artwork_providers::ENV_DAILY_REQUESTS, false),
                    value(crate::artwork_providers::ENV_BRAVE_DAILY_REQUESTS, false),
                    value(crate::artwork_providers::ENV_BRAVE_COST_MICROS, false),
                    value(crate::artwork_providers::ENV_MAX_SPEND_MICROS, false),
                    value(crate::artwork_providers::ENV_MAX_CANDIDATES, false),
                    value(crate::artwork_providers::ENV_TIMEOUT_SECS, false),
                    value(crate::artwork_providers::ENV_PROVIDER_CONCURRENCY, false),
                    value(crate::artwork_providers::ENV_NIGHTLY_OWNERS, false),
                    value(crate::artwork_providers::ENV_NIGHTLY_MINUTE, false),
                    value(crate::artwork_providers::ENV_NIGHTLY_MAX_MINUTES, false),
                    value(crate::artwork_providers::ENV_ARTIST_COALESCE_SECONDS, false),
                    value(crate::artwork_providers::ENV_LOCAL_MIN_WIDTH, false),
                    value(crate::artwork_providers::ENV_LOCAL_MIN_HEIGHT, false),
                    value(
                        crate::artwork_providers::ENV_REMOTE_RELEASE_MIN_WIDTH,
                        false,
                    ),
                    value(
                        crate::artwork_providers::ENV_REMOTE_RELEASE_MIN_HEIGHT,
                        false,
                    ),
                    value(
                        crate::artwork_providers::ENV_REMOTE_RELEASE_ASPECT_PERCENT,
                        false,
                    ),
                    value(
                        crate::artwork_providers::ENV_REMOTE_RELEASE_PREFERRED_WIDTH,
                        false,
                    ),
                    value(
                        crate::artwork_providers::ENV_REMOTE_RELEASE_PREFERRED_HEIGHT,
                        false,
                    ),
                    value(
                        crate::artwork_providers::ENV_REMOTE_ARTIST_PORTRAIT_MIN_WIDTH,
                        false,
                    ),
                    value(
                        crate::artwork_providers::ENV_REMOTE_ARTIST_PORTRAIT_MIN_HEIGHT,
                        false,
                    ),
                    value(
                        crate::artwork_providers::ENV_REMOTE_ARTIST_PORTRAIT_ASPECT_PERCENT,
                        false,
                    ),
                    value(
                        crate::artwork_providers::ENV_REMOTE_ARTIST_PORTRAIT_PREFERRED_WIDTH,
                        false,
                    ),
                    value(
                        crate::artwork_providers::ENV_REMOTE_ARTIST_PORTRAIT_PREFERRED_HEIGHT,
                        false,
                    ),
                    value(
                        crate::artwork_providers::ENV_REMOTE_ARTIST_LOGO_MIN_WIDTH,
                        false,
                    ),
                    value(
                        crate::artwork_providers::ENV_REMOTE_ARTIST_LOGO_MIN_HEIGHT,
                        false,
                    ),
                    value(
                        crate::artwork_providers::ENV_REMOTE_ARTIST_LOGO_ASPECT_PERCENT,
                        false,
                    ),
                ],
            ),
            section(
                "operations",
                "Ingestion and operations",
                vec![
                    value(env::ENV_AUTO_INGEST_DELETE_VIDEOS, false),
                    {
                        let mut item = value(env::ENV_AUTO_INGEST_PURGE_EXTENSIONS, false);
                        if let Some(raw) = purge_override {
                            let trimmed = raw.trim().to_owned();
                            item.configured = !trimmed.is_empty();
                            item.value = (!trimmed.is_empty()).then_some(trimmed);
                        }
                        item.note = Some(
                            "Editable live in Admin UI (overrides startup env without restart)."
                                .to_owned(),
                        );
                        item
                    },
                    value(env::ENV_SPOKEN_WORD_DELETE, false),
                    value(env::ENV_DROP_JANITOR_ENFORCE, false),
                    value(env::ENV_DROP_JANITOR_SETTLE_SECS, false),
                    value(env::ENV_DROP_JANITOR_SIDECAR_EXTENSIONS, false),
                    value(env::ENV_DROP_JANITOR_RESIDUE_EXTENSIONS, false),
                    value(env::ENV_DROP_JANITOR_REPORT_ONLY_EXTENSIONS, false),
                ],
            ),
            section(
                "notifications",
                "Notifications",
                vec![
                    secret("MELODEE_TELEGRAM_BOT_TOKEN", Some("Secret; never exposed.")),
                    value("MELODEE_TELEGRAM_CHAT_ID", false),
                    value("MELODEE_TELEGRAM_MIN_SEVERITY", false),
                    value("MELODEE_TELEGRAM_EVENTS", false),
                ],
            ),
            section(
                "logging",
                "Logging",
                vec![
                    value(env::ENV_LOG_FILTER, false),
                    value(env::ENV_LOG_FORMAT, false),
                    value(env::ENV_LOG_BUFFER_CAPACITY, false),
                ],
            ),
        ],
    }
}

/// Request body for `PUT /api/v1/admin/configuration/purge-extensions`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePurgeExtensionsRequest {
    /// Comma-separated file extensions to purge (empty clears the list).
    pub extensions: String,
}

/// Response body for `PUT /api/v1/admin/configuration/purge-extensions`.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PurgeExtensionsSettingDto {
    /// Setting key (`MELODEE_AUTO_INGEST_PURGE_EXTENSIONS`).
    pub key: String,
    /// Normalized comma-separated string stored in the database.
    pub value: String,
    /// Normalized individual extensions.
    pub extensions: Vec<String>,
}

/// `GET /api/v1/admin/configuration`
pub async fn configuration(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
) -> Result<Json<ConfigurationReportDto>, ApiError> {
    require_capability(&state, &authenticated, CAPABILITY).await?;
    let purge_override = if let Some(api) = state.api() {
        crate::store::operations::get_runtime_setting(
            api.pool(),
            crate::config::ENV_AUTO_INGEST_PURGE_EXTENSIONS,
        )
        .await
        .ok()
        .flatten()
    } else {
        None
    };
    Ok(Json(report(purge_override)))
}

/// `PUT /api/v1/admin/configuration/purge-extensions`
pub async fn update_purge_extensions(
    State(state): State<AppState>,
    Extension(authenticated): Extension<Authenticated>,
    Json(body): Json<UpdatePurgeExtensionsRequest>,
) -> Result<Json<PurgeExtensionsSettingDto>, ApiError> {
    require_capability(&state, &authenticated, CAPABILITY).await?;
    let api = state
        .api()
        .ok_or_else(|| ApiError::unavailable("database unavailable"))?;
    let parsed = crate::config::parse_purge_extensions_str(&body.extensions)
        .map_err(|reason| ApiError::bad_request("invalid_input", reason))?;
    let extensions: Vec<String> = parsed.into_iter().collect();
    let normalized = extensions.join(",");
    let actor = authenticated.account_public();
    crate::store::operations::set_runtime_setting(
        api.pool(),
        crate::config::ENV_AUTO_INGEST_PURGE_EXTENSIONS,
        &normalized,
        Some(&actor),
    )
    .await
    .map_err(ApiError::from_store)?;
    Ok(Json(PurgeExtensionsSettingDto {
        key: crate::config::ENV_AUTO_INGEST_PURGE_EXTENSIONS.to_owned(),
        value: normalized,
        extensions,
    }))
}
