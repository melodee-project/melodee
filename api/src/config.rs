//! Typed startup configuration.
//!
//! **Precedence (S0-01):** process environment only, then the documented
//! defaults. There is no file layer and no runtime-mutable layer yet, so there
//! is exactly one place an effective value can come from. The versioned
//! file/environment/runtime precedence contract of requirement OPS-06 is
//! introduced with the first persisted settings schema (S1/S2); until then this
//! module must not grow hidden sources.
//!
//! **Secrets:** no setting in this packet carries a credential, so no value here
//! is redacted. When the first secret-bearing setting arrives (database URL,
//! provider key, SMTP password, bot token) it must be a dedicated type whose
//! `Debug`/`Display` implementations never print the value, and it must not be
//! echoed by startup logging.
//!
//! Unknown `MELODEE_*` variables are currently ignored rather than rejected.
//! Rejecting or warning on unknown keys requires the versioned configuration
//! schema and is recorded as open S0 evidence in `design/S0-01-BOOTSTRAP.md`.

use std::error::Error;
use std::fmt;
use std::net::SocketAddr;

/// Environment variable selecting the HTTP listen address.
pub const ENV_HTTP_BIND: &str = "MELODEE_HTTP_BIND";
/// Environment variable selecting the tracing filter directives.
pub const ENV_LOG_FILTER: &str = "MELODEE_LOG_FILTER";
/// Environment variable selecting the log output format.
pub const ENV_LOG_FORMAT: &str = "MELODEE_LOG_FORMAT";
/// Environment variable selecting the in-memory log ring-buffer capacity (100-100000).
pub const ENV_LOG_BUFFER_CAPACITY: &str = "MELODEE_LOG_BUFFER_CAPACITY";
/// Default in-memory log ring-buffer capacity.
pub const DEFAULT_LOG_BUFFER_CAPACITY: usize = 10_000;
/// Maximum in-memory log ring-buffer capacity.
pub const MAX_LOG_BUFFER_CAPACITY: usize = 100_000;
/// Environment variable selecting the default API pagination size (1-1000).
pub const ENV_DEFAULT_PAGE_SIZE: &str = "MELODEE_DEFAULT_PAGE_SIZE";
/// Environment variable selecting the maximum API pagination size (1-1000).
pub const ENV_MAX_PAGE_SIZE: &str = "MELODEE_MAX_PAGE_SIZE";
/// Default API pagination size when `MELODEE_DEFAULT_PAGE_SIZE` is unset.
pub const DEFAULT_API_PAGE_SIZE: u32 = 25;
/// Default maximum API pagination size when `MELODEE_MAX_PAGE_SIZE` is unset.
pub const DEFAULT_API_MAX_PAGE_SIZE: u32 = 100;
/// Absolute ceiling for configured pagination sizes.
pub const HARD_MAX_PAGE_SIZE: u32 = 1_000;
/// Optional PostgreSQL connection string. When present, the secured native API is
/// enabled over that database and its registered storage volumes.
pub const ENV_DATABASE_URL: &str = "MELODEE_DATABASE_URL";
/// SMTP relay host for one-time authentication mail.
pub const ENV_SMTP_HOST: &str = "MELODEE_SMTP_HOST";
/// SMTP relay port (default 587).
pub const ENV_SMTP_PORT: &str = "MELODEE_SMTP_PORT";
/// SMTP username (requires password).
pub const ENV_SMTP_USERNAME: &str = "MELODEE_SMTP_USERNAME";
/// SMTP password (requires username); never logged.
pub const ENV_SMTP_PASSWORD: &str = "MELODEE_SMTP_PASSWORD";
/// From address for authentication mail.
pub const ENV_SMTP_FROM: &str = "MELODEE_SMTP_FROM";
/// `starttls` (default), `tls` (implicit) or `none` (controlled local only).
pub const ENV_SMTP_TLS: &str = "MELODEE_SMTP_TLS";
/// Explicit host allowed to receive plaintext SMTP; must equal `MELODEE_SMTP_HOST`.
///
/// This is the development escape hatch for a disposable local relay such as
/// Mailpit, which is reachable by container name rather than loopback. It is
/// opt-in per host, exact-match only and never widens the loopback default.
pub const ENV_SMTP_ALLOW_PLAINTEXT_HOST: &str = "MELODEE_SMTP_ALLOW_PLAINTEXT_HOST";
/// Base URL used to build confirmation links.
pub const ENV_PUBLIC_BASE_URL: &str = "MELODEE_PUBLIC_BASE_URL";
/// Google OAuth client id used as the ID-token audience.
pub const ENV_GOOGLE_CLIENT_ID: &str = "MELODEE_GOOGLE_CLIENT_ID";
/// Google issuer (default `https://accounts.google.com`).
pub const ENV_GOOGLE_ISSUER: &str = "MELODEE_GOOGLE_ISSUER";
/// Google JWKS endpoint (default `https://www.googleapis.com/oauth2/v3/certs`).
pub const ENV_GOOGLE_JWKS_URL: &str = "MELODEE_GOOGLE_JWKS_URL";
/// Google OAuth client secret; enables the browser authorization-code flow.
pub const ENV_GOOGLE_CLIENT_SECRET: &str = "MELODEE_GOOGLE_CLIENT_SECRET";
/// Exact registered redirect URI for the browser flow.
pub const ENV_GOOGLE_REDIRECT_URI: &str = "MELODEE_GOOGLE_REDIRECT_URI";
/// Google authorization endpoint (overridable for controlled tests).
pub const ENV_GOOGLE_AUTH_URL: &str = "MELODEE_GOOGLE_AUTH_URL";
/// Google token endpoint (overridable for controlled tests).
pub const ENV_GOOGLE_TOKEN_URL: &str = "MELODEE_GOOGLE_TOKEN_URL";
/// WebAuthn relying-party id (bare host, e.g. `music.example.test`).
pub const ENV_WEBAUTHN_RP_ID: &str = "MELODEE_WEBAUTHN_RP_ID";
/// WebAuthn relying-party display name.
pub const ENV_WEBAUTHN_RP_NAME: &str = "MELODEE_WEBAUTHN_RP_NAME";
/// WebAuthn expected origin (e.g. `https://music.example.test`).
pub const ENV_WEBAUTHN_ORIGIN: &str = "MELODEE_WEBAUTHN_ORIGIN";
/// Optional comma-separated 32-hex AAGUID allowlist for passkey registration.
pub const ENV_WEBAUTHN_ALLOWED_AAGUIDS: &str = "MELODEE_WEBAUTHN_ALLOWED_AAGUIDS";
/// Explicit guard enabling the disposable CLI test credential.
#[cfg(debug_assertions)]
pub const ENV_ALLOW_TEST_CREDENTIALS: &str = "MELODEE_ALLOW_TEST_CREDENTIALS";
/// Fixed 64-hex token for the disposable CLI credential (test only).
#[cfg(debug_assertions)]
pub const ENV_TEST_AUTOMATION_TOKEN: &str = "MELODEE_TEST_AUTOMATION_TOKEN";
/// Account UUID provisioned for the disposable CLI credential.
#[cfg(debug_assertions)]
pub const ENV_TEST_AUTOMATION_ACCOUNT: &str = "MELODEE_TEST_AUTOMATION_ACCOUNT";
/// Comma-separated scopes for the disposable credential (default `catalog.read`).
#[cfg(debug_assertions)]
pub const ENV_TEST_AUTOMATION_SCOPES: &str = "MELODEE_TEST_AUTOMATION_SCOPES";
/// Optional comma-separated host allowlist for artwork URL fetching.
///
/// Empty allows any public HTTPS image URL; a non-empty list restricts fetches
/// to those hosts (and is how controlled tests allow a loopback HTTP fixture).
pub const ENV_ARTWORK_PROVIDER_HOSTS: &str = "MELODEE_ARTWORK_PROVIDER_HOSTS";
/// Primary registered public client id accepted by the device authorization grant.
pub const ENV_DEVICE_CLIENT_ID: &str = "MELODEE_DEVICE_CLIENT_ID";
/// Additional comma-separated public client ids accepted by the device authorization grant.
/// A deployment uses this to register more first-party clients without replacing the primary id.
pub const ENV_DEVICE_CLIENT_IDS: &str = "MELODEE_DEVICE_CLIENT_IDS";
/// Public client ids the device authorization grant accepts when `MELODEE_DEVICE_CLIENT_IDS`
/// is unset: the command-line client and the desktop client.
pub const DEFAULT_DEVICE_CLIENT_IDS: [&str; 2] = ["melodee-cli", "meloamp"];
/// Optional same-origin browser URL to return to after an OIDC browser sign-in.
pub const ENV_AUTH_BROWSER_RETURN_URL: &str = "MELODEE_AUTH_BROWSER_RETURN_URL";
/// Comma-separated CIDRs of reverse proxies whose forwarding headers are trusted.
pub const ENV_TRUSTED_PROXIES: &str = "MELODEE_TRUSTED_PROXIES";

/// Maximum PostgreSQL pool connections (1-100), bounded against worker slots.
pub const ENV_DB_MAX_CONNECTIONS: &str = "MELODEE_DB_MAX_CONNECTIONS";
/// Default database pool size; the worker pool reserves slots within it.
pub const DEFAULT_DB_MAX_CONNECTIONS: u32 = 16;
/// Process-local ceiling on concurrently running background job attempts (1-32).
/// The durable global ceiling in `job_limit_revision` still applies; this knob
/// keeps a large durable limit from exhausting one process's pool and cores.
pub const ENV_JOB_MAX_SLOTS: &str = "MELODEE_JOB_MAX_SLOTS";
/// Default concurrent background job attempts per process.
pub const DEFAULT_JOB_MAX_SLOTS: usize = 4;

/// Delete video files found inside a music-bearing automatic-ingest directory.
pub const ENV_AUTO_INGEST_DELETE_VIDEOS: &str = "MELODEE_AUTO_INGEST_DELETE_VIDEOS";
/// Default for [`ENV_AUTO_INGEST_DELETE_VIDEOS`]: delete videos in mixed folders.
pub const DEFAULT_AUTO_INGEST_DELETE_VIDEOS: bool = true;
/// Optional comma-separated file extensions to immediately purge from inbound drops.
pub const ENV_AUTO_INGEST_PURGE_EXTENSIONS: &str = "MELODEE_AUTO_INGEST_PURGE_EXTENSIONS";

/// Delete excluded content (spoken word) from the inbound drop (ADR-0084).
///
/// Off by default for the whole project: spoken-word files are kept in the drop
/// unless an installation explicitly opts in. Deleting them is a per-install
/// policy decision, not a product default.
pub const ENV_SPOKEN_WORD_DELETE: &str = "MELODEE_SPOKEN_WORD_DELETE";
/// Default for [`ENV_SPOKEN_WORD_DELETE`]: keep excluded files in the drop.
pub const DEFAULT_SPOKEN_WORD_DELETE: bool = false;

/// Enable the drop janitor's destructive enforce phase (ADR-0067 §4.5).
///
/// Enforce mode is always off by default. The first enforce run is an owner
/// decision after reviewing the dry-run report; this switch is the owner's
/// master gate and a job argument can only narrow it (never widen it).
pub const ENV_DROP_JANITOR_ENFORCE: &str = "MELODEE_DROP_JANITOR_ENFORCE";
/// Default for [`ENV_DROP_JANITOR_ENFORCE`]: report-only, delete nothing.
pub const DEFAULT_DROP_JANITOR_ENFORCE: bool = false;
/// Comma-separated sidecar extensions the janitor classifies as residue.
pub const ENV_DROP_JANITOR_SIDECAR_EXTENSIONS: &str = "MELODEE_DROP_JANITOR_SIDECAR_EXTENSIONS";
/// Comma-separated image-residue extensions harvested before reclaim.
pub const ENV_DROP_JANITOR_RESIDUE_EXTENSIONS: &str = "MELODEE_DROP_JANITOR_RESIDUE_EXTENSIONS";
/// Comma-separated report-only extensions that are never auto-deleted.
pub const ENV_DROP_JANITOR_REPORT_ONLY_EXTENSIONS: &str =
    "MELODEE_DROP_JANITOR_REPORT_ONLY_EXTENSIONS";
/// Quiescence settle window in seconds before the janitor may reclaim a directory.
pub const ENV_DROP_JANITOR_SETTLE_SECS: &str = "MELODEE_DROP_JANITOR_SETTLE_SECS";
/// Default settling window for the janitor's inherited quiescence gate.
pub const DEFAULT_DROP_JANITOR_SETTLE_SECS: u64 = 300;

/// Default HTTP listen address: loopback only, never a public interface.
pub const DEFAULT_HTTP_BIND: &str = "127.0.0.1:8080";
/// Default tracing filter: informational and above.
pub const DEFAULT_LOG_FILTER: &str = "info";
/// Default log output format: human-readable text.
pub const DEFAULT_LOG_FORMAT: &str = "text";

/// Validated process settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// HTTP listener settings.
    pub http: HttpSettings,
    /// Logging and tracing settings.
    pub log: LogSettings,
    /// Optional database/API configuration.
    pub database: Option<DatabaseUrl>,
    /// Maximum PostgreSQL pool connections for the API and workers.
    pub db_max_connections: u32,
    /// Process-local ceiling on concurrently running background job attempts.
    pub job_max_slots: usize,
    /// Whether the watcher deletes video files from music-bearing drop folders.
    pub auto_ingest_delete_videos: bool,
    /// File extensions immediately purged from inbound drops during scan.
    pub auto_ingest_purge_extensions: std::collections::BTreeSet<String>,
    /// Delete excluded (spoken-word) source files from the drop (ADR-0084).
    pub spoken_word_delete: bool,
    /// Drop-janitor policy (report-only by default; enforce is owner-gated).
    pub drop_janitor: crate::ingest::janitor::JanitorPolicy,
    /// Optional authentication mail configuration.
    pub smtp: Option<SmtpSettings>,
    /// Optional Google ID-token configuration.
    pub google: Option<GoogleSettings>,
    /// Optional WebAuthn relying-party configuration.
    pub webauthn: Option<WebauthnSettings>,
    /// Explicitly guarded disposable CLI credential. Compiled only into
    /// debug/test builds; no environment variable can enable it in a release
    /// production artifact.
    #[cfg(debug_assertions)]
    pub test_credential: Option<TestCredential>,
    /// Optional host allowlist for artwork URL fetching (empty allows public HTTPS hosts).
    pub artwork_provider_hosts: Vec<String>,
    /// Registered public client id for the device grant.
    pub device_client_id: String,
    /// Every public client id the device authorization grant accepts, primary first.
    pub device_client_ids: Vec<String>,
    /// Absolute public base URL used for browser verification links.
    pub public_base_url: String,
    /// Optional same-origin URL a browser returns to after federated sign-in.
    pub auth_browser_return_url: Option<String>,
    /// Reverse-proxy networks whose forwarding headers may establish a source.
    pub trusted_proxies: Vec<TrustedProxy>,
    /// Artwork discovery providers (disabled by default).
    pub artwork_remote: crate::artwork_providers::ArtworkRemoteSettings,
    /// Dedicated public document fetch policy for Curation imports.
    pub curation_fetch: crate::curations::fetch::CurationFetchSettings,
    /// Default pagination page size for API list endpoints.
    pub default_page_size: u32,
    /// Maximum pagination page size for API list endpoints.
    pub max_page_size: u32,
}

impl Settings {
    /// Optional database configuration.
    #[must_use]
    pub fn database(&self) -> Option<&DatabaseUrl> {
        self.database.as_ref()
    }

    /// Maximum PostgreSQL pool connections.
    #[must_use]
    pub fn db_max_connections(&self) -> u32 {
        self.db_max_connections
    }

    /// Process-local ceiling on concurrently running background job attempts.
    #[must_use]
    pub fn job_max_slots(&self) -> usize {
        self.job_max_slots
    }

    /// Whether the watcher deletes video files from music-bearing drop folders.
    #[must_use]
    pub fn auto_ingest_delete_videos(&self) -> bool {
        self.auto_ingest_delete_videos
    }

    /// Configured extensions to immediately purge from inbound drops.
    #[must_use]
    pub fn auto_ingest_purge_extensions(&self) -> &std::collections::BTreeSet<String> {
        &self.auto_ingest_purge_extensions
    }

    /// Whether excluded (spoken-word) source files are deleted from the drop.
    #[must_use]
    pub fn spoken_word_delete(&self) -> bool {
        self.spoken_word_delete
    }

    /// The effective drop-janitor policy. Enforce mode is off unless the owner
    /// explicitly enabled it through [`ENV_DROP_JANITOR_ENFORCE`].
    #[must_use]
    pub fn drop_janitor(&self) -> &crate::ingest::janitor::JanitorPolicy {
        &self.drop_janitor
    }

    /// Optional authentication mail configuration.
    #[must_use]
    pub fn smtp(&self) -> Option<&SmtpSettings> {
        self.smtp.as_ref()
    }

    /// Optional Google identity configuration.
    #[must_use]
    pub fn google(&self) -> Option<&GoogleSettings> {
        self.google.as_ref()
    }

    /// Optional WebAuthn configuration.
    #[must_use]
    pub fn webauthn(&self) -> Option<&WebauthnSettings> {
        self.webauthn.as_ref()
    }

    /// Optional disposable CLI credential (debug/test builds only).
    #[cfg(debug_assertions)]
    #[must_use]
    pub fn test_credential(&self) -> Option<&TestCredential> {
        self.test_credential.as_ref()
    }

    /// Optional hosts that restrict artwork URL fetching; empty uses public HTTPS defaults.
    #[must_use]
    pub fn artwork_provider_hosts(&self) -> &[String] {
        &self.artwork_provider_hosts
    }

    /// Registered public client id for the device grant.
    #[must_use]
    pub fn device_client_id(&self) -> &str {
        &self.device_client_id
    }

    /// Every public client id the device authorization grant accepts, primary first.
    #[must_use]
    pub fn device_client_ids(&self) -> &[String] {
        &self.device_client_ids
    }

    /// Absolute public base URL for browser verification links.
    #[must_use]
    pub fn public_base_url(&self) -> &str {
        &self.public_base_url
    }

    /// Optional same-origin browser return URL after federated sign-in.
    #[must_use]
    pub fn auth_browser_return_url(&self) -> Option<&str> {
        self.auth_browser_return_url.as_deref()
    }

    /// Reverse proxies trusted to supply a client source header.
    #[must_use]
    pub fn trusted_proxies(&self) -> &[TrustedProxy] {
        &self.trusted_proxies
    }

    /// Effective artwork discovery provider configuration.
    #[must_use]
    pub fn artwork_remote(&self) -> &crate::artwork_providers::ArtworkRemoteSettings {
        &self.artwork_remote
    }

    /// Effective Curation document fetch policy.
    #[must_use]
    pub fn curation_fetch(&self) -> &crate::curations::fetch::CurationFetchSettings {
        &self.curation_fetch
    }

    /// Maximum source image bytes accepted for artwork upload and fetch paths.
    #[must_use]
    pub fn max_artwork_bytes(&self) -> usize {
        self.artwork_remote.max_artwork_bytes
    }

    /// Default pagination page size.
    #[must_use]
    pub fn default_page_size(&self) -> u32 {
        self.default_page_size
    }

    /// Maximum pagination page size.
    #[must_use]
    pub fn max_page_size(&self) -> u32 {
        self.max_page_size
    }

    /// Read settings from the process environment, applying documented defaults.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] when a supplied value is empty or invalid. A
    /// configuration error is always fatal at startup.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_variables(std::env::vars())
    }

    /// Read settings from an arbitrary variable set.
    ///
    /// Kept separate from [`Settings::from_env`] so unit tests can exercise
    /// parsing without mutating process-global state.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] when a supplied value is empty or invalid.
    #[allow(clippy::too_many_lines)] // one ordered, auditable environment mapping
    pub fn from_variables<I, K, V>(vars: I) -> Result<Self, ConfigError>
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let vars: std::collections::BTreeMap<String, String> = vars
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()))
            .collect();

        let bind = value_or_default(&vars, ENV_HTTP_BIND, DEFAULT_HTTP_BIND)?;
        let filter = value_or_default(&vars, ENV_LOG_FILTER, DEFAULT_LOG_FILTER)?;
        let format = value_or_default(&vars, ENV_LOG_FORMAT, DEFAULT_LOG_FORMAT)?;
        let database = match vars.get(ENV_DATABASE_URL).map(|value| value.trim()) {
            None => None,
            Some("") => {
                return Err(ConfigError::EmptyValue {
                    variable: ENV_DATABASE_URL,
                });
            }
            Some(value) => Some(DatabaseUrl::parse(value)?),
        };

        let db_max_connections = parse_db_max_connections(&vars)?;
        let job_max_slots = parse_job_max_slots(&vars)?;
        let log_buffer_capacity = parse_log_buffer_capacity(&vars)?;
        let (default_page_size, max_page_size) = parse_pagination(&vars)?;
        let auto_ingest_delete_videos = parse_auto_ingest_delete_videos(&vars)?;
        let auto_ingest_purge_extensions = parse_auto_ingest_purge_extensions(&vars)?;
        let spoken_word_delete =
            parse_optional_bool(&vars, ENV_SPOKEN_WORD_DELETE, DEFAULT_SPOKEN_WORD_DELETE)?;
        let drop_janitor = parse_drop_janitor(&vars)?;
        let smtp = parse_smtp(&vars)?;
        let google = parse_google(&vars)?;
        let webauthn = parse_webauthn(&vars)?;
        #[cfg(debug_assertions)]
        let test_credential = parse_test_credential(&vars)?;
        let artwork_provider_hosts =
            vars.get(ENV_ARTWORK_PROVIDER_HOSTS)
                .map_or_else(Vec::new, |value| {
                    value
                        .split(',')
                        .map(str::trim)
                        .filter(|host| !host.is_empty())
                        .map(str::to_ascii_lowercase)
                        .collect()
                });
        let device_client_id = vars
            .get(ENV_DEVICE_CLIENT_ID)
            .map_or("melodee-cli", |value| value.trim())
            .to_owned();
        // The primary id leads; extra ids append in configuration order, de-duplicated.
        // With no extra list configured, every first-party client id is registered.
        let mut device_client_ids = vec![device_client_id.clone()];
        let registered: Vec<&str> = match vars.get(ENV_DEVICE_CLIENT_IDS) {
            Some(value) => value.split(',').collect(),
            None => DEFAULT_DEVICE_CLIENT_IDS.to_vec(),
        };
        for extra in registered {
            let extra = extra.trim();
            if !extra.is_empty() && !device_client_ids.iter().any(|seen| seen == extra) {
                device_client_ids.push(extra.to_owned());
            }
        }
        let public_base_url = vars
            .get(ENV_PUBLIC_BASE_URL)
            .map_or("http://127.0.0.1:3080", |value| value.trim())
            .trim_end_matches('/')
            .to_owned();
        if !public_base_url.starts_with("http://") && !public_base_url.starts_with("https://") {
            return Err(ConfigError::InvalidTestCredential(
                "MELODEE_PUBLIC_BASE_URL must start with http:// or https://",
            ));
        }
        let auth_browser_return_url = match vars
            .get(ENV_AUTH_BROWSER_RETURN_URL)
            .map(|value| value.trim())
        {
            None | Some("") => None,
            Some(value) => {
                if !value.starts_with("http://") && !value.starts_with("https://") {
                    return Err(ConfigError::InvalidTestCredential(
                        "MELODEE_AUTH_BROWSER_RETURN_URL must start with http:// or https://",
                    ));
                }
                let base_origin = url_origin(&public_base_url).ok_or(
                    ConfigError::InvalidTestCredential("MELODEE_PUBLIC_BASE_URL is not a URL"),
                )?;
                let target_origin = url_origin(value).ok_or(ConfigError::InvalidTestCredential(
                    "MELODEE_AUTH_BROWSER_RETURN_URL is not a URL",
                ))?;
                if !base_origin.eq_ignore_ascii_case(&target_origin) {
                    return Err(ConfigError::InvalidTestCredential(
                        "MELODEE_AUTH_BROWSER_RETURN_URL must share the MELODEE_PUBLIC_BASE_URL origin",
                    ));
                }
                Some(value.to_owned())
            }
        };
        let artwork_remote =
            crate::artwork_providers::ArtworkRemoteSettings::from_variables(&vars)?;
        let curation_fetch = crate::curations::fetch::CurationFetchSettings::from_variables(&vars)
            .map_err(|error| ConfigError::InvalidCapacity {
                variable: error.variable,
                reason: error.reason,
            })?;
        let trusted_proxies = match vars.get(ENV_TRUSTED_PROXIES).map(|value| value.trim()) {
            None | Some("") => Vec::new(),
            Some(value) => value
                .split(',')
                .map(str::trim)
                .filter(|entry| !entry.is_empty())
                .map(|entry| {
                    TrustedProxy::parse(entry).ok_or_else(|| ConfigError::InvalidCapacity {
                        variable: ENV_TRUSTED_PROXIES,
                        reason: format!("invalid CIDR {entry:?}"),
                    })
                })
                .collect::<Result<Vec<_>, _>>()?,
        };
        Ok(Self {
            http: HttpSettings {
                bind: parse_bind(&bind)?,
            },
            log: LogSettings {
                filter: LogFilter::parse(&filter)?,
                format: LogFormat::parse(&format)?,
                buffer_capacity: log_buffer_capacity,
            },
            database,
            db_max_connections,
            job_max_slots,
            auto_ingest_delete_videos,
            auto_ingest_purge_extensions,
            spoken_word_delete,
            drop_janitor,
            smtp,
            google,
            webauthn,
            #[cfg(debug_assertions)]
            test_credential,
            artwork_provider_hosts,
            device_client_id,
            device_client_ids,
            public_base_url,
            auth_browser_return_url,
            trusted_proxies,
            artwork_remote,
            curation_fetch,
            default_page_size,
            max_page_size,
        })
    }
}

fn parse_log_buffer_capacity(
    vars: &std::collections::BTreeMap<String, String>,
) -> Result<usize, ConfigError> {
    let Some(raw) = vars.get(ENV_LOG_BUFFER_CAPACITY).map(|value| value.trim()) else {
        return Ok(DEFAULT_LOG_BUFFER_CAPACITY);
    };
    if raw.is_empty() {
        return Ok(DEFAULT_LOG_BUFFER_CAPACITY);
    }
    let parsed: usize = raw.parse().map_err(|_| ConfigError::InvalidCapacity {
        variable: ENV_LOG_BUFFER_CAPACITY,
        reason: format!(
            "expected an integer between 100 and {MAX_LOG_BUFFER_CAPACITY}, got {raw:?}"
        ),
    })?;
    if !(100..=MAX_LOG_BUFFER_CAPACITY).contains(&parsed) {
        return Err(ConfigError::InvalidCapacity {
            variable: ENV_LOG_BUFFER_CAPACITY,
            reason: format!("must be between 100 and {MAX_LOG_BUFFER_CAPACITY}, got {parsed}"),
        });
    }
    Ok(parsed)
}

fn parse_pagination(
    vars: &std::collections::BTreeMap<String, String>,
) -> Result<(u32, u32), ConfigError> {
    let default_page_size = match vars.get(ENV_DEFAULT_PAGE_SIZE).map(|value| value.trim()) {
        None | Some("") => DEFAULT_API_PAGE_SIZE,
        Some(raw) => {
            let parsed: u32 = raw.parse().map_err(|_| ConfigError::InvalidCapacity {
                variable: ENV_DEFAULT_PAGE_SIZE,
                reason: format!(
                    "expected an integer between 1 and {HARD_MAX_PAGE_SIZE}, got {raw:?}"
                ),
            })?;
            if !(1..=HARD_MAX_PAGE_SIZE).contains(&parsed) {
                return Err(ConfigError::InvalidCapacity {
                    variable: ENV_DEFAULT_PAGE_SIZE,
                    reason: format!("must be between 1 and {HARD_MAX_PAGE_SIZE}, got {parsed}"),
                });
            }
            parsed
        }
    };
    let max_page_size = match vars.get(ENV_MAX_PAGE_SIZE).map(|value| value.trim()) {
        None | Some("") => DEFAULT_API_MAX_PAGE_SIZE.max(default_page_size),
        Some(raw) => {
            let parsed: u32 = raw.parse().map_err(|_| ConfigError::InvalidCapacity {
                variable: ENV_MAX_PAGE_SIZE,
                reason: format!(
                    "expected an integer between 1 and {HARD_MAX_PAGE_SIZE}, got {raw:?}"
                ),
            })?;
            if !(1..=HARD_MAX_PAGE_SIZE).contains(&parsed) {
                return Err(ConfigError::InvalidCapacity {
                    variable: ENV_MAX_PAGE_SIZE,
                    reason: format!("must be between 1 and {HARD_MAX_PAGE_SIZE}, got {parsed}"),
                });
            }
            parsed
        }
    };
    if default_page_size > max_page_size {
        return Err(ConfigError::InvalidCapacity {
            variable: ENV_DEFAULT_PAGE_SIZE,
            reason: format!(
                "default page size ({default_page_size}) cannot exceed max page size ({max_page_size})"
            ),
        });
    }
    Ok((default_page_size, max_page_size))
}

/// The `scheme://authority` origin of an absolute URL.
fn url_origin(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split('/').next()?;
    (!scheme.is_empty() && !authority.is_empty()).then(|| format!("{scheme}://{authority}"))
}

/// A validated PostgreSQL connection string.
///
/// This is the first secret-bearing setting. Its `Debug` implementation never
/// prints the value, so startup logs and test failures cannot leak credentials.
#[derive(Clone, PartialEq, Eq)]
pub struct DatabaseUrl(String);

impl DatabaseUrl {
    /// Validate a connection string.
    ///
    /// # Errors
    /// Returns [`ConfigError::InvalidDatabaseUrl`] when `SQLx` cannot parse it.
    pub fn parse(raw: &str) -> Result<Self, ConfigError> {
        if raw.trim().is_empty() {
            return Err(ConfigError::EmptyValue {
                variable: ENV_DATABASE_URL,
            });
        }
        raw.trim()
            .parse::<sqlx::postgres::PgConnectOptions>()
            .map_err(|error| ConfigError::InvalidDatabaseUrl {
                reason: error.to_string(),
            })?;
        Ok(Self(raw.trim().to_owned()))
    }

    /// The connection string, for the database connector only.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for DatabaseUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("DatabaseUrl(<redacted>)")
    }
}

/// HTTP listener settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpSettings {
    bind: SocketAddr,
}

impl HttpSettings {
    /// The validated listen address.
    #[must_use]
    pub fn bind(&self) -> SocketAddr {
        self.bind
    }
}

/// Logging and tracing settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogSettings {
    filter: LogFilter,
    format: LogFormat,
    buffer_capacity: usize,
}

impl LogSettings {
    /// The validated tracing filter directives.
    #[must_use]
    pub fn filter(&self) -> &LogFilter {
        &self.filter
    }

    /// The selected output format.
    #[must_use]
    pub fn format(&self) -> LogFormat {
        self.format
    }

    /// Maximum number of recent log events retained in memory for the admin log view.
    #[must_use]
    pub fn buffer_capacity(&self) -> usize {
        self.buffer_capacity
    }
}

/// A validated [`tracing_subscriber::EnvFilter`] directive string.
///
/// The value is validated on construction so an unparseable filter fails at the
/// configuration boundary rather than after the listener is created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogFilter(String);

impl LogFilter {
    /// Validate a filter directive string.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::EmptyValue`] for a blank value and
    /// [`ConfigError::InvalidLogFilter`] when the directives do not parse.
    pub fn parse(raw: &str) -> Result<Self, ConfigError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(ConfigError::EmptyValue {
                variable: ENV_LOG_FILTER,
            });
        }
        tracing_subscriber::filter::EnvFilter::try_new(trimmed).map_err(|err| {
            ConfigError::InvalidLogFilter {
                value: trimmed.to_owned(),
                reason: err.to_string(),
            }
        })?;
        Ok(Self(trimmed.to_owned()))
    }

    /// The filter directives as supplied.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for LogFilter {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Log output format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    /// Human-readable single-line text, for interactive development.
    Text,
    /// One JSON object per line, for collected or forwarded logs.
    Json,
}

impl LogFormat {
    /// Parse the configured format name.
    ///
    /// ```
    /// use melodee_api::config::LogFormat;
    ///
    /// assert_eq!(LogFormat::parse("json").expect("json is supported"), LogFormat::Json);
    /// assert!(LogFormat::parse("yaml").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::EmptyValue`] for a blank value and
    /// [`ConfigError::InvalidLogFormat`] for an unrecognized name.
    pub fn parse(raw: &str) -> Result<Self, ConfigError> {
        match raw.trim() {
            "" => Err(ConfigError::EmptyValue {
                variable: ENV_LOG_FORMAT,
            }),
            "text" => Ok(Self::Text),
            "json" => Ok(Self::Json),
            other => Err(ConfigError::InvalidLogFormat {
                value: other.to_owned(),
            }),
        }
    }

    /// The canonical configuration name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Json => "json",
        }
    }
}

impl fmt::Display for LogFormat {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Authentication mail settings.
#[derive(Clone, PartialEq, Eq)]
pub struct SmtpSettings {
    /// Relay host.
    pub host: String,
    /// Relay port.
    pub port: u16,
    /// Optional username.
    pub username: Option<String>,
    /// Optional password (redacted in `Debug`).
    pub password: Option<SmtpPassword>,
    /// From address.
    pub from: String,
    /// Transport security.
    pub tls: SmtpTls,
    /// Confirmation-link base URL.
    pub public_base_url: String,
    /// The operator explicitly allowed plaintext delivery to exactly this host.
    pub allow_plaintext: bool,
}

/// SMTP transport security.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmtpTls {
    /// STARTTLS on the submission port.
    StartTls,
    /// Implicit TLS.
    Implicit,
    /// No TLS; only for a controlled local relay.
    None,
}

impl SmtpTls {
    fn parse(value: &str) -> Option<Self> {
        match value.trim().to_lowercase().as_str() {
            "starttls" => Some(Self::StartTls),
            "tls" => Some(Self::Implicit),
            "none" => Some(Self::None),
            _ => None,
        }
    }
}

/// SMTP password that is redacted from diagnostics.
#[derive(Clone, PartialEq, Eq)]
pub struct SmtpPassword(String);

impl SmtpPassword {
    /// Test-only constructor for a controlled secret.
    #[cfg(test)]
    #[must_use]
    pub fn from_test(value: &str) -> Self {
        Self(value.to_owned())
    }

    /// The secret, for the mail adapter only.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SmtpPassword {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SmtpPassword(<redacted>)")
    }
}

impl fmt::Debug for SmtpSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SmtpSettings")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("password", &self.password)
            .field("from", &self.from)
            .field("tls", &self.tls)
            .field("public_base_url", &self.public_base_url)
            .field("allow_plaintext", &self.allow_plaintext)
            .finish()
    }
}

fn parse_smtp(
    vars: &std::collections::BTreeMap<String, String>,
) -> Result<Option<SmtpSettings>, ConfigError> {
    let host = vars.get(ENV_SMTP_HOST).map(|value| value.trim().to_owned());
    let from = vars.get(ENV_SMTP_FROM).map(|value| value.trim().to_owned());
    if host.is_none() && from.is_none() {
        return Ok(None);
    }
    let Some(host) = host.filter(|value| !value.is_empty()) else {
        return Err(ConfigError::IncompleteSmtp {
            reason: "MELODEE_SMTP_HOST is required",
        });
    };
    let Some(from) = from.filter(|value| !value.is_empty()) else {
        return Err(ConfigError::IncompleteSmtp {
            reason: "MELODEE_SMTP_FROM is required",
        });
    };
    if host.chars().any(char::is_whitespace) || !from.contains('@') {
        return Err(ConfigError::IncompleteSmtp {
            reason: "SMTP host/from values are malformed",
        });
    }
    let port =
        match vars.get(ENV_SMTP_PORT).map(|value| value.trim()) {
            None => 587,
            Some(value) => value.parse::<u16>().ok().filter(|port| *port > 0).ok_or(
                ConfigError::InvalidSmtp {
                    variable: ENV_SMTP_PORT,
                    reason: "must be a TCP port".to_owned(),
                },
            )?,
        };
    let tls_raw = vars
        .get(ENV_SMTP_TLS)
        .map_or("starttls", |value| value.trim());
    let tls = SmtpTls::parse(tls_raw).ok_or(ConfigError::InvalidSmtp {
        variable: ENV_SMTP_TLS,
        reason: "use starttls, tls or none".to_owned(),
    })?;
    let username = vars
        .get(ENV_SMTP_USERNAME)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    let password = vars
        .get(ENV_SMTP_PASSWORD)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .map(SmtpPassword);
    if username.is_some() != password.is_some() {
        return Err(ConfigError::IncompleteSmtp {
            reason: "SMTP username and password must be supplied together",
        });
    }
    let allow_plaintext = match vars
        .get(ENV_SMTP_ALLOW_PLAINTEXT_HOST)
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
    {
        None => false,
        Some(value) if value == host => true,
        Some(value) => {
            return Err(ConfigError::InvalidSmtp {
                variable: ENV_SMTP_ALLOW_PLAINTEXT_HOST,
                reason: format!(
                    "must exactly match MELODEE_SMTP_HOST ({host}), got {value};                      plaintext relays are opt-in per host"
                ),
            });
        }
    };
    let public_base_url = vars
        .get(ENV_PUBLIC_BASE_URL)
        .map_or("http://127.0.0.1:3080", |value| value.trim())
        .trim_end_matches('/')
        .to_owned();
    if !public_base_url.starts_with("http://") && !public_base_url.starts_with("https://") {
        return Err(ConfigError::InvalidSmtp {
            variable: ENV_PUBLIC_BASE_URL,
            reason: "must start with http:// or https://".to_owned(),
        });
    }
    Ok(Some(SmtpSettings {
        host,
        port,
        username,
        password,
        from,
        tls,
        public_base_url,
        allow_plaintext,
    }))
}

/// Google ID-token configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoogleSettings {
    /// Expected audience (OAuth client id).
    pub client_id: String,
    /// Expected issuer.
    pub issuer: String,
    /// JWKS endpoint.
    pub jwks_url: String,
    /// Optional client secret; required for the browser code flow.
    pub client_secret: Option<GoogleClientSecret>,
    /// Exact registered redirect URI when the browser flow is enabled.
    pub redirect_uri: Option<String>,
    /// Authorization endpoint.
    pub auth_url: String,
    /// Token endpoint.
    pub token_url: String,
}

/// Google client secret redacted from diagnostics.
#[derive(Clone, PartialEq, Eq)]
pub struct GoogleClientSecret(String);

impl GoogleClientSecret {
    /// Build a secret value (configuration/tests).
    #[must_use]
    pub fn new(value: &str) -> Self {
        Self(value.to_owned())
    }

    /// The secret, for the token exchange only.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for GoogleClientSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("GoogleClientSecret(<redacted>)")
    }
}

fn parse_google(
    vars: &std::collections::BTreeMap<String, String>,
) -> Result<Option<GoogleSettings>, ConfigError> {
    let Some(client_id) = vars
        .get(ENV_GOOGLE_CLIENT_ID)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    else {
        return Ok(None);
    };
    let issuer = vars
        .get(ENV_GOOGLE_ISSUER)
        .map_or("https://accounts.google.com", |value| value.trim())
        .to_owned();
    let jwks_url = vars
        .get(ENV_GOOGLE_JWKS_URL)
        .map_or("https://www.googleapis.com/oauth2/v3/certs", |value| {
            value.trim()
        })
        .to_owned();
    let client_secret = vars
        .get(ENV_GOOGLE_CLIENT_SECRET)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .map(GoogleClientSecret);
    let redirect_uri = vars
        .get(ENV_GOOGLE_REDIRECT_URI)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    if client_secret.is_some() != redirect_uri.is_some() {
        return Err(ConfigError::InvalidGoogle {
            variable: ENV_GOOGLE_REDIRECT_URI,
            reason: "client secret and redirect URI must be supplied together".to_owned(),
        });
    }
    if let Some(uri) = &redirect_uri
        && !uri.starts_with("https://")
        && !uri.starts_with("http://")
    {
        return Err(ConfigError::InvalidGoogle {
            variable: ENV_GOOGLE_REDIRECT_URI,
            reason: "must start with https:// or http://".to_owned(),
        });
    }
    let auth_url = vars
        .get(ENV_GOOGLE_AUTH_URL)
        .map_or("https://accounts.google.com/o/oauth2/v2/auth", |value| {
            value.trim()
        })
        .to_owned();
    let token_url = vars
        .get(ENV_GOOGLE_TOKEN_URL)
        .map_or("https://oauth2.googleapis.com/token", |value| value.trim())
        .to_owned();
    if !jwks_url.starts_with("https://") && !jwks_url.starts_with("http://") {
        return Err(ConfigError::InvalidGoogle {
            variable: ENV_GOOGLE_JWKS_URL,
            reason: "must start with https:// or http://".to_owned(),
        });
    }
    Ok(Some(GoogleSettings {
        client_id,
        issuer,
        jwks_url,
        client_secret,
        redirect_uri,
        auth_url,
        token_url,
    }))
}

/// WebAuthn relying-party configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebauthnSettings {
    /// Bare relying-party id.
    pub rp_id: String,
    /// Display name.
    pub rp_name: String,
    /// Expected browser origin.
    pub origin: String,
    /// Optional normalized 32-hex AAGUID allowlist.
    pub allowed_aaguids: Vec<String>,
}

fn parse_webauthn(
    vars: &std::collections::BTreeMap<String, String>,
) -> Result<Option<WebauthnSettings>, ConfigError> {
    let Some(rp_id) = vars
        .get(ENV_WEBAUTHN_RP_ID)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    else {
        return Ok(None);
    };
    let origin = vars
        .get(ENV_WEBAUTHN_ORIGIN)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .ok_or(ConfigError::InvalidWebauthn {
            variable: ENV_WEBAUTHN_ORIGIN,
            reason: "is required when the relying-party id is configured".to_owned(),
        })?;
    if rp_id.contains("://") || rp_id.contains('/') || rp_id.contains(':') {
        return Err(ConfigError::InvalidWebauthn {
            variable: ENV_WEBAUTHN_RP_ID,
            reason: "must be a bare host, not a URL/origin".to_owned(),
        });
    }
    if !origin.starts_with("https://") && !origin.starts_with("http://") {
        return Err(ConfigError::InvalidWebauthn {
            variable: ENV_WEBAUTHN_ORIGIN,
            reason: "must start with https:// or http://".to_owned(),
        });
    }
    let rp_name = vars
        .get(ENV_WEBAUTHN_RP_NAME)
        .map_or("Melodee", |value| value.trim())
        .to_owned();
    let allowed_aaguids: Vec<String> =
        vars.get(ENV_WEBAUTHN_ALLOWED_AAGUIDS)
            .map_or_else(Vec::new, |value| {
                value
                    .split(',')
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_ascii_lowercase)
                    .collect()
            });
    if allowed_aaguids
        .iter()
        .any(|value| value.len() != 32 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()))
    {
        return Err(ConfigError::InvalidWebauthn {
            variable: ENV_WEBAUTHN_ALLOWED_AAGUIDS,
            reason: "entries must be 32 hexadecimal characters".to_owned(),
        });
    }
    Ok(Some(WebauthnSettings {
        rp_id,
        rp_name,
        origin,
        allowed_aaguids,
    }))
}

/// Disposable CLI test credential configuration (debug/test builds only).
#[cfg(debug_assertions)]
#[derive(Clone, PartialEq, Eq)]
pub struct TestCredential {
    /// Account UUID to provision.
    pub account: String,
    /// Fixed 64-lowercase-hex bearer token (redacted from `Debug`).
    pub token: String,
    /// Allowed automation scopes.
    pub scopes: Vec<String>,
}

#[cfg(debug_assertions)]
impl fmt::Debug for TestCredential {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TestCredential")
            .field("account", &self.account)
            .field("token", &"<redacted>")
            .field("scopes", &self.scopes)
            .finish()
    }
}

#[cfg(debug_assertions)]
fn parse_test_credential(
    vars: &std::collections::BTreeMap<String, String>,
) -> Result<Option<TestCredential>, ConfigError> {
    let token = vars
        .get(ENV_TEST_AUTOMATION_TOKEN)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    let account = vars
        .get(ENV_TEST_AUTOMATION_ACCOUNT)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    if token.is_none() && account.is_none() {
        return Ok(None);
    }
    let allowed = vars
        .get(ENV_ALLOW_TEST_CREDENTIALS)
        .is_some_and(|value| matches!(value.trim(), "1" | "true" | "TRUE"));
    if !allowed {
        return Err(ConfigError::TestCredentialRequiresGuard);
    }
    let (Some(token), Some(account)) = (token, account) else {
        return Err(ConfigError::InvalidTestCredential(
            "token and account must be supplied together",
        ));
    };
    if token.len() != 64 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(ConfigError::InvalidTestCredential(
            "token must be 64 hexadecimal characters",
        ));
    }
    if sqlx::types::Uuid::parse_str(&account).is_err() {
        return Err(ConfigError::InvalidTestCredential("account must be a UUID"));
    }
    let scopes = vars.get(ENV_TEST_AUTOMATION_SCOPES).map_or_else(
        || vec!["catalog.read".to_owned()],
        |value| {
            value
                .split(',')
                .map(str::trim)
                .filter(|scope| !scope.is_empty())
                .map(str::to_owned)
                .collect()
        },
    );
    if scopes.is_empty()
        || scopes.iter().any(|scope| {
            !matches!(
                scope.as_str(),
                "catalog.read" | "catalog.favorite.write" | "playback.report" | "listener.read"
            )
        })
    {
        return Err(ConfigError::InvalidTestCredential(
            "scopes must be a non-empty subset of the automation scope vocabulary",
        ));
    }
    Ok(Some(TestCredential {
        account,
        token,
        scopes,
    }))
}

/// One CIDR network trusted to supply forwarding headers.
///
/// Forwarding headers are attacker-controlled unless the immediate TCP peer is
/// explicitly configured here. An empty list therefore trusts no proxy and the
/// peer address is always authoritative.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrustedProxy {
    network: std::net::IpAddr,
    prefix: u8,
}

impl TrustedProxy {
    /// Parse `address` or `address/prefix`.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        let (address, prefix) = match value.split_once('/') {
            Some((address, prefix)) => {
                let prefix: u8 = prefix.parse().ok()?;
                (address.parse().ok()?, Some(prefix))
            }
            None => (value.parse().ok()?, None),
        };
        let maximum = match address {
            std::net::IpAddr::V4(_) => 32,
            std::net::IpAddr::V6(_) => 128,
        };
        let prefix = prefix.unwrap_or(maximum);
        (prefix <= maximum).then_some(Self {
            network: address,
            prefix,
        })
    }

    /// Whether `address` is inside this trusted network.
    #[must_use]
    pub fn contains(&self, address: std::net::IpAddr) -> bool {
        match (self.network, address) {
            (std::net::IpAddr::V4(network), std::net::IpAddr::V4(address)) => {
                let mask = if self.prefix == 0 {
                    0
                } else {
                    u32::MAX << (32 - u32::from(self.prefix))
                };
                (u32::from(network) & mask) == (u32::from(address) & mask)
            }
            (std::net::IpAddr::V6(network), std::net::IpAddr::V6(address)) => {
                let mask = if self.prefix == 0 {
                    0
                } else {
                    u128::MAX << (128 - u32::from(self.prefix))
                };
                (u128::from(network) & mask) == (u128::from(address) & mask)
            }
            _ => false,
        }
    }
}

/// A startup configuration problem.
///
/// Messages name the offending variable and never include an unrelated value, so
/// a startup failure can be pasted into an issue without leaking environment
/// content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// A recognized variable was set to an empty or blank value.
    EmptyValue {
        /// The environment variable name.
        variable: &'static str,
    },
    /// The listen address is not a valid socket address.
    InvalidBind {
        /// The rejected value.
        value: String,
        /// The parser's explanation.
        reason: String,
    },
    /// The database URL could not be parsed.
    InvalidDatabaseUrl {
        /// Redaction-safe parser detail.
        reason: String,
    },
    /// A bounded numeric capacity setting is invalid.
    InvalidCapacity {
        /// The environment variable name.
        variable: &'static str,
        /// Redaction-safe reason.
        reason: String,
    },
    /// The tracing filter directives did not parse.
    InvalidLogFilter {
        /// The rejected value.
        value: String,
        /// The parser's explanation.
        reason: String,
    },
    /// The log format name is not one of the supported values.
    InvalidLogFormat {
        /// The rejected value.
        value: String,
    },
    /// SMTP configuration is incomplete.
    IncompleteSmtp {
        /// Redaction-safe reason.
        reason: &'static str,
    },
    /// An SMTP variable is invalid.
    InvalidSmtp {
        /// The environment variable name.
        variable: &'static str,
        /// Redaction-safe reason.
        reason: String,
    },
    /// A Google identity variable is invalid.
    InvalidGoogle {
        /// The environment variable name.
        variable: &'static str,
        /// Redaction-safe reason.
        reason: String,
    },
    /// A WebAuthn variable is invalid.
    InvalidWebauthn {
        /// The environment variable name.
        variable: &'static str,
        /// Redaction-safe reason.
        reason: String,
    },
    /// A disposable test credential was supplied without the explicit guard.
    #[cfg(debug_assertions)]
    TestCredentialRequiresGuard,
    /// The disposable test credential is invalid.
    InvalidTestCredential(&'static str),
    /// A boolean setting is not a recognized true/false value.
    InvalidBoolean {
        /// The environment variable name.
        variable: &'static str,
        /// The rejected value.
        value: String,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyValue { variable } => {
                write!(
                    formatter,
                    "{variable} is set but empty; unset it to use the default"
                )
            }
            Self::InvalidBind { value, reason } => write!(
                formatter,
                "{ENV_HTTP_BIND}={value:?} is not a socket address ({reason}); use host:port, for example {DEFAULT_HTTP_BIND}"
            ),
            Self::InvalidDatabaseUrl { reason } => {
                write!(
                    formatter,
                    "{ENV_DATABASE_URL} is not a valid PostgreSQL connection string: {reason}"
                )
            }
            Self::InvalidLogFilter { value, reason } => {
                write!(
                    formatter,
                    "{ENV_LOG_FILTER}={value:?} is not a tracing filter ({reason})"
                )
            }
            Self::IncompleteSmtp { reason } => write!(formatter, "SMTP configuration: {reason}"),
            Self::InvalidCapacity { variable, reason }
            | Self::InvalidSmtp { variable, reason }
            | Self::InvalidGoogle { variable, reason }
            | Self::InvalidWebauthn { variable, reason } => {
                write!(formatter, "{variable} is invalid: {reason}")
            }
            #[cfg(debug_assertions)]
            Self::TestCredentialRequiresGuard => write!(
                formatter,
                "{ENV_ALLOW_TEST_CREDENTIALS}=1 is required for the disposable CLI credential"
            ),
            Self::InvalidTestCredential(reason) => {
                write!(formatter, "disposable CLI credential: {reason}")
            }
            Self::InvalidBoolean { variable, value } => write!(
                formatter,
                "{variable}={value:?} is not a boolean; use true/false, yes/no, on/off or 1/0"
            ),
            Self::InvalidLogFormat { value } => write!(
                formatter,
                "{ENV_LOG_FORMAT}={value:?} is not supported; use \"{}\" or \"{}\"",
                LogFormat::Text.as_str(),
                LogFormat::Json.as_str()
            ),
        }
    }
}

impl Error for ConfigError {}

fn parse_auto_ingest_delete_videos(
    vars: &std::collections::BTreeMap<String, String>,
) -> Result<bool, ConfigError> {
    let Some(raw) = vars.get(ENV_AUTO_INGEST_DELETE_VIDEOS) else {
        return Ok(DEFAULT_AUTO_INGEST_DELETE_VIDEOS);
    };
    let value = raw.trim();
    if value.is_empty() {
        return Err(ConfigError::EmptyValue {
            variable: ENV_AUTO_INGEST_DELETE_VIDEOS,
        });
    }
    match value.to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" | "1" => Ok(true),
        "false" | "no" | "off" | "0" => Ok(false),
        _ => Err(ConfigError::InvalidBoolean {
            variable: ENV_AUTO_INGEST_DELETE_VIDEOS,
            value: value.to_owned(),
        }),
    }
}

/// Parse and validate a comma-separated list of immediate-purge extensions.
///
/// Empty input returns an empty set. Audio extensions are rejected so music
/// files can never be purged by a configuration typo.
///
/// # Errors
/// Returns a human-readable reason string if any entry is invalid or is an audio extension.
pub fn parse_purge_extensions_str(raw: &str) -> Result<std::collections::BTreeSet<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(std::collections::BTreeSet::new());
    }
    let audio_exts = crate::ingest::inbound::scan::auto_ingest_audio_extensions();
    let mut extensions = std::collections::BTreeSet::new();
    for part in trimmed.split(',') {
        let candidate = part.trim().trim_start_matches('.').to_ascii_lowercase();
        if candidate.is_empty()
            || candidate.len() > 32
            || !candidate
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        {
            return Err(format!("{part:?} is not a valid file extension"));
        }
        if audio_exts.contains(&candidate.as_str()) {
            return Err(format!("audio extension {candidate:?} cannot be purged"));
        }
        extensions.insert(candidate);
    }
    Ok(extensions)
}

fn parse_auto_ingest_purge_extensions(
    vars: &std::collections::BTreeMap<String, String>,
) -> Result<std::collections::BTreeSet<String>, ConfigError> {
    let Some(raw) = vars.get(ENV_AUTO_INGEST_PURGE_EXTENSIONS) else {
        return Ok(std::collections::BTreeSet::new());
    };
    parse_purge_extensions_str(raw).map_err(|reason| ConfigError::InvalidCapacity {
        variable: ENV_AUTO_INGEST_PURGE_EXTENSIONS,
        reason,
    })
}

fn parse_drop_janitor(
    vars: &std::collections::BTreeMap<String, String>,
) -> Result<crate::ingest::janitor::JanitorPolicy, ConfigError> {
    use crate::ingest::janitor::JanitorPolicy;

    let mut policy = JanitorPolicy::report_only();
    policy.enforce =
        parse_optional_bool(vars, ENV_DROP_JANITOR_ENFORCE, DEFAULT_DROP_JANITOR_ENFORCE)?;
    if let Some(raw) = vars.get(ENV_DROP_JANITOR_SETTLE_SECS) {
        let value = raw.trim();
        if value.is_empty() {
            return Err(ConfigError::EmptyValue {
                variable: ENV_DROP_JANITOR_SETTLE_SECS,
            });
        }
        let seconds: u64 = value.parse().map_err(|_| ConfigError::InvalidCapacity {
            variable: ENV_DROP_JANITOR_SETTLE_SECS,
            reason: "must be an integer number of seconds".to_owned(),
        })?;
        if seconds > 86_400 {
            return Err(ConfigError::InvalidCapacity {
                variable: ENV_DROP_JANITOR_SETTLE_SECS,
                reason: "must be at most 86400 seconds".to_owned(),
            });
        }
        policy.settle_ms = seconds.saturating_mul(1_000);
    }
    if let Some(value) = vars.get(ENV_DROP_JANITOR_SIDECAR_EXTENSIONS) {
        policy.sidecar_extensions =
            parse_extension_list(ENV_DROP_JANITOR_SIDECAR_EXTENSIONS, value)?;
    }
    if let Some(value) = vars.get(ENV_DROP_JANITOR_RESIDUE_EXTENSIONS) {
        policy.residue_extensions =
            parse_extension_list(ENV_DROP_JANITOR_RESIDUE_EXTENSIONS, value)?;
    }
    if let Some(value) = vars.get(ENV_DROP_JANITOR_REPORT_ONLY_EXTENSIONS) {
        policy.report_only_extensions =
            parse_extension_list(ENV_DROP_JANITOR_REPORT_ONLY_EXTENSIONS, value)?;
    }
    // A type may not be both deletable residue and report-only: the ambiguity
    // is a configuration defect, not something to silently resolve.
    if let Some(overlap) = policy
        .report_only_extensions
        .intersection(&policy.sidecar_extensions)
        .chain(
            policy
                .report_only_extensions
                .intersection(&policy.residue_extensions),
        )
        .next()
    {
        return Err(ConfigError::InvalidCapacity {
            variable: ENV_DROP_JANITOR_REPORT_ONLY_EXTENSIONS,
            reason: format!("extension {overlap:?} is also a deletable sidecar/residue type"),
        });
    }
    Ok(policy)
}

fn parse_optional_bool(
    vars: &std::collections::BTreeMap<String, String>,
    variable: &'static str,
    default: bool,
) -> Result<bool, ConfigError> {
    let Some(raw) = vars.get(variable) else {
        return Ok(default);
    };
    let value = raw.trim();
    if value.is_empty() {
        return Err(ConfigError::EmptyValue { variable });
    }
    match value.to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" | "1" => Ok(true),
        "false" | "no" | "off" | "0" => Ok(false),
        _ => Err(ConfigError::InvalidBoolean {
            variable,
            value: value.to_owned(),
        }),
    }
}

fn parse_extension_list(
    variable: &'static str,
    raw: &str,
) -> Result<std::collections::BTreeSet<String>, ConfigError> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(ConfigError::EmptyValue { variable });
    }
    let mut extensions = std::collections::BTreeSet::new();
    for part in value.split(',') {
        let normalized = crate::ingest::janitor::normalize_extension(part).ok_or_else(|| {
            ConfigError::InvalidCapacity {
                variable,
                reason: format!("{part:?} is not a valid file extension"),
            }
        })?;
        extensions.insert(normalized);
    }
    Ok(extensions)
}

fn parse_job_max_slots(
    vars: &std::collections::BTreeMap<String, String>,
) -> Result<usize, ConfigError> {
    let Some(raw) = vars.get(ENV_JOB_MAX_SLOTS) else {
        return Ok(DEFAULT_JOB_MAX_SLOTS);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ConfigError::EmptyValue {
            variable: ENV_JOB_MAX_SLOTS,
        });
    }
    let value = trimmed
        .parse::<usize>()
        .map_err(|_| ConfigError::InvalidCapacity {
            variable: ENV_JOB_MAX_SLOTS,
            reason: "expected an integer between 1 and 32".to_owned(),
        })?;
    if !(1..=32).contains(&value) {
        return Err(ConfigError::InvalidCapacity {
            variable: ENV_JOB_MAX_SLOTS,
            reason: "expected an integer between 1 and 32".to_owned(),
        });
    }
    Ok(value)
}

fn parse_db_max_connections(
    vars: &std::collections::BTreeMap<String, String>,
) -> Result<u32, ConfigError> {
    let Some(raw) = vars.get(ENV_DB_MAX_CONNECTIONS) else {
        return Ok(DEFAULT_DB_MAX_CONNECTIONS);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ConfigError::EmptyValue {
            variable: ENV_DB_MAX_CONNECTIONS,
        });
    }
    let value = trimmed
        .parse::<u32>()
        .map_err(|_| ConfigError::InvalidCapacity {
            variable: ENV_DB_MAX_CONNECTIONS,
            reason: "expected an integer between 1 and 100".to_owned(),
        })?;
    if !(1..=100).contains(&value) {
        return Err(ConfigError::InvalidCapacity {
            variable: ENV_DB_MAX_CONNECTIONS,
            reason: "expected an integer between 1 and 100".to_owned(),
        });
    }
    Ok(value)
}

fn value_or_default(
    vars: &std::collections::BTreeMap<String, String>,
    key: &'static str,
    default: &'static str,
) -> Result<String, ConfigError> {
    match vars.get(key) {
        None => Ok(default.to_owned()),
        Some(value) if value.trim().is_empty() => Err(ConfigError::EmptyValue { variable: key }),
        Some(value) => Ok(value.clone()),
    }
}

fn parse_bind(value: &str) -> Result<SocketAddr, ConfigError> {
    value
        .trim()
        .parse::<SocketAddr>()
        .map_err(|err| ConfigError::InvalidBind {
            value: value.trim().to_owned(),
            reason: err.to_string(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(pairs: &[(&str, &str)]) -> Result<Settings, ConfigError> {
        Settings::from_variables(pairs.iter().map(|(key, value)| (*key, *value)))
    }

    #[test]
    fn trusted_proxy_networks_parse_and_match() {
        let v4 = TrustedProxy::parse("10.0.0.0/8").expect("v4 cidr");
        assert!(v4.contains("10.1.2.3".parse().expect("ip")));
        assert!(!v4.contains("11.0.0.1".parse().expect("ip")));
        let v6 = TrustedProxy::parse("fd00::/8").expect("v6 cidr");
        assert!(v6.contains("fd12:3456::1".parse().expect("ip")));
        assert!(!v6.contains("fe80::1".parse().expect("ip")));
        assert!(TrustedProxy::parse("192.0.2.1").is_some());
        assert!(TrustedProxy::parse("10.0.0.0/33").is_none());
        assert!(TrustedProxy::parse("not-an-address").is_none());

        let configured =
            settings(&[(ENV_TRUSTED_PROXIES, "10.0.0.0/8, fd00::/8")]).expect("trusted proxies");
        assert_eq!(configured.trusted_proxies().len(), 2);
        assert!(matches!(
            settings(&[(ENV_TRUSTED_PROXIES, "10.0.0.0/99")]),
            Err(ConfigError::InvalidCapacity { .. })
        ));
    }

    #[test]
    fn defaults_are_loopback_and_text_logging() {
        let settings = settings(&[]).expect("defaults must be valid");

        assert_eq!(settings.http.bind(), "127.0.0.1:8080".parse().unwrap());
        assert_eq!(settings.log.filter().as_str(), "info");
        assert_eq!(settings.log.format(), LogFormat::Text);
    }

    #[test]
    fn device_grant_registers_first_party_clients_by_default() {
        let defaults = settings(&[]).expect("defaults");
        assert_eq!(
            defaults.device_client_ids(),
            &["melodee-cli".to_owned(), "meloamp".to_owned()]
        );

        // The primary id always leads, and an explicit list replaces the extra ids only.
        let configured = settings(&[
            (ENV_DEVICE_CLIENT_ID, " acme-cli "),
            (ENV_DEVICE_CLIENT_IDS, "meloamp, melodee-cli,meloamp"),
        ])
        .expect("explicit device clients");
        assert_eq!(configured.device_client_id(), "acme-cli");
        assert_eq!(
            configured.device_client_ids(),
            &[
                "acme-cli".to_owned(),
                "meloamp".to_owned(),
                "melodee-cli".to_owned()
            ]
        );

        // An empty list registers the primary id alone.
        let sole = settings(&[(ENV_DEVICE_CLIENT_IDS, "")]).expect("no extra device clients");
        assert_eq!(sole.device_client_ids(), &["melodee-cli".to_owned()]);
    }

    #[test]
    fn job_max_slots_capacity_is_bounded() {
        let defaults = settings(&[]).expect("defaults");
        assert_eq!(defaults.job_max_slots(), DEFAULT_JOB_MAX_SLOTS);
        let configured = settings(&[(ENV_JOB_MAX_SLOTS, "8")]).expect("explicit");
        assert_eq!(configured.job_max_slots(), 8);
        assert!(matches!(
            settings(&[(ENV_JOB_MAX_SLOTS, "0")]),
            Err(ConfigError::InvalidCapacity { .. })
        ));
        assert!(matches!(
            settings(&[(ENV_JOB_MAX_SLOTS, "33")]),
            Err(ConfigError::InvalidCapacity { .. })
        ));
    }

    #[test]
    fn artwork_max_bytes_is_exposed_and_invalid_values_fail_startup() {
        let defaults = settings(&[]).expect("defaults");
        assert_eq!(
            defaults.max_artwork_bytes(),
            crate::artwork_providers::DEFAULT_ARTWORK_MAX_BYTES
        );
        assert_eq!(defaults.max_artwork_bytes(), 52_428_800);
        let configured = settings(&[(crate::artwork_providers::ENV_ARTWORK_MAX_BYTES, "1048576")])
            .expect("explicit maximum");
        assert_eq!(configured.max_artwork_bytes(), 1_048_576);
        for value in ["", "0", "536870913", "50m"] {
            assert!(
                settings(&[(crate::artwork_providers::ENV_ARTWORK_MAX_BYTES, value)]).is_err(),
                "{value:?} must fail startup"
            );
        }
    }

    #[test]
    fn spoken_word_delete_defaults_false_and_parses_strictly() {
        // ADR-0084: deleting excluded content is an installation option, not a
        // product default; another manager may want spoken word retained.
        let defaults = settings(&[]).expect("defaults");
        assert!(!defaults.spoken_word_delete(), "keep by default");
        for (raw, expected) in [
            ("true", true),
            ("TRUE", true),
            ("yes", true),
            ("on", true),
            ("1", true),
            ("false", false),
            ("FALSE", false),
            ("no", false),
            ("off", false),
            ("0", false),
        ] {
            let configured = settings(&[(ENV_SPOKEN_WORD_DELETE, raw)])
                .unwrap_or_else(|error| panic!("{raw}: {error}"));
            assert_eq!(configured.spoken_word_delete(), expected, "{raw}");
        }
        assert!(matches!(
            settings(&[(ENV_SPOKEN_WORD_DELETE, "maybe")]),
            Err(ConfigError::InvalidBoolean { .. })
        ));
        assert!(matches!(
            settings(&[(ENV_SPOKEN_WORD_DELETE, "")]),
            Err(ConfigError::EmptyValue { .. })
        ));
    }

    #[test]
    fn auto_ingest_delete_videos_defaults_true_and_parses_strictly() {
        let defaults = settings(&[]).expect("defaults");
        assert!(defaults.auto_ingest_delete_videos());
        for (raw, expected) in [
            ("true", true),
            ("TRUE", true),
            ("yes", true),
            ("on", true),
            ("1", true),
            ("false", false),
            ("FALSE", false),
            ("no", false),
            ("off", false),
            ("0", false),
        ] {
            let configured = settings(&[(ENV_AUTO_INGEST_DELETE_VIDEOS, raw)])
                .unwrap_or_else(|error| panic!("{raw}: {error}"));
            assert_eq!(configured.auto_ingest_delete_videos(), expected, "{raw}");
        }
        assert!(matches!(
            settings(&[(ENV_AUTO_INGEST_DELETE_VIDEOS, "maybe")]),
            Err(ConfigError::InvalidBoolean { .. })
        ));
        assert!(matches!(
            settings(&[(ENV_AUTO_INGEST_DELETE_VIDEOS, "")]),
            Err(ConfigError::EmptyValue { .. })
        ));
    }

    #[test]
    fn drop_janitor_defaults_to_report_only_and_parses_its_policy() {
        let defaults = settings(&[]).expect("defaults");
        assert!(!defaults.drop_janitor().enforce, "enforce must default off");
        assert_eq!(
            defaults.drop_janitor().settle_ms,
            DEFAULT_DROP_JANITOR_SETTLE_SECS * 1_000
        );
        assert!(defaults.drop_janitor().sidecar_extensions.contains("nfo"));
        assert!(defaults.drop_janitor().residue_extensions.contains("png"));
        assert!(
            defaults
                .drop_janitor()
                .report_only_extensions
                .contains("pdf")
        );
        let configured = settings(&[
            (ENV_DROP_JANITOR_ENFORCE, "true"),
            (ENV_DROP_JANITOR_SETTLE_SECS, "60"),
            (ENV_DROP_JANITOR_SIDECAR_EXTENSIONS, ".NFO, sfv"),
            (ENV_DROP_JANITOR_RESIDUE_EXTENSIONS, "jpg, PNG"),
            (ENV_DROP_JANITOR_REPORT_ONLY_EXTENSIONS, "pdf, docx"),
        ])
        .expect("configured policy");
        assert!(configured.drop_janitor().enforce);
        assert_eq!(configured.drop_janitor().settle_ms, 60_000);
        assert_eq!(
            configured.drop_janitor().sidecar_extensions,
            ["nfo".to_owned(), "sfv".to_owned()].into_iter().collect()
        );
        assert!(configured.drop_janitor().residue_extensions.contains("png"));
        assert!(
            configured
                .drop_janitor()
                .report_only_extensions
                .contains("docx")
        );
    }

    #[test]
    fn drop_janitor_rejects_invalid_or_ambiguous_configuration() {
        assert!(matches!(
            settings(&[(ENV_DROP_JANITOR_ENFORCE, "maybe")]),
            Err(ConfigError::InvalidBoolean { .. })
        ));
        assert!(matches!(
            settings(&[(ENV_DROP_JANITOR_SETTLE_SECS, "90000")]),
            Err(ConfigError::InvalidCapacity { .. })
        ));
        assert!(matches!(
            settings(&[(ENV_DROP_JANITOR_SIDECAR_EXTENSIONS, "a/b")]),
            Err(ConfigError::InvalidCapacity { .. })
        ));
        assert!(matches!(
            settings(&[
                (ENV_DROP_JANITOR_SIDECAR_EXTENSIONS, "nfo, pdf"),
                (ENV_DROP_JANITOR_REPORT_ONLY_EXTENSIONS, "pdf"),
            ]),
            Err(ConfigError::InvalidCapacity { .. })
        ));
    }

    #[test]
    fn database_pool_capacity_is_bounded() {
        let defaults = settings(&[]).expect("defaults");
        assert_eq!(defaults.db_max_connections(), DEFAULT_DB_MAX_CONNECTIONS);
        let configured = settings(&[(ENV_DB_MAX_CONNECTIONS, "32")]).expect("explicit");
        assert_eq!(configured.db_max_connections(), 32);
        assert!(matches!(
            settings(&[(ENV_DB_MAX_CONNECTIONS, "0")]),
            Err(ConfigError::InvalidCapacity { .. })
        ));
        assert!(matches!(
            settings(&[(ENV_DB_MAX_CONNECTIONS, "101")]),
            Err(ConfigError::InvalidCapacity { .. })
        ));
    }

    #[test]
    fn supplied_values_override_defaults() {
        let settings = settings(&[
            (ENV_HTTP_BIND, "0.0.0.0:9000"),
            (ENV_LOG_FILTER, "melodee_api=debug,info"),
            (ENV_LOG_FORMAT, "json"),
        ])
        .expect("explicit values must be valid");

        assert_eq!(settings.http.bind(), "0.0.0.0:9000".parse().unwrap());
        assert_eq!(settings.log.filter().as_str(), "melodee_api=debug,info");
        assert_eq!(settings.log.format(), LogFormat::Json);
    }

    #[test]
    fn surrounding_whitespace_is_trimmed() {
        let settings = settings(&[
            (ENV_HTTP_BIND, " 127.0.0.1:7000 "),
            (ENV_LOG_FORMAT, " json "),
        ])
        .expect("trimmed values must be valid");

        assert_eq!(settings.http.bind(), "127.0.0.1:7000".parse().unwrap());
        assert_eq!(settings.log.format(), LogFormat::Json);
    }

    #[test]
    fn unrelated_variables_are_ignored() {
        let settings = settings(&[("PATH", "/usr/bin"), ("MELODEE_UNKNOWN", "value")])
            .expect("unrelated variables must not affect settings");

        assert_eq!(settings.http.bind(), "127.0.0.1:8080".parse().unwrap());
    }

    #[test]
    fn empty_values_are_rejected_instead_of_defaulted() {
        let error = settings(&[(ENV_HTTP_BIND, "  ")]).expect_err("blank bind must fail");

        assert_eq!(
            error,
            ConfigError::EmptyValue {
                variable: ENV_HTTP_BIND
            }
        );
        assert!(error.to_string().contains(ENV_HTTP_BIND));
    }

    #[test]
    fn invalid_bind_reports_variable_and_expectation() {
        let error = settings(&[(ENV_HTTP_BIND, "not-an-address")]).expect_err("bind must fail");

        assert!(matches!(error, ConfigError::InvalidBind { .. }));
        let message = error.to_string();
        assert!(message.contains(ENV_HTTP_BIND), "{message}");
        assert!(message.contains("host:port"), "{message}");
    }

    #[test]
    fn invalid_log_filter_is_rejected() {
        let error = settings(&[(ENV_LOG_FILTER, "melodee_api=nonsense_level")])
            .expect_err("invalid filter must fail");

        assert!(matches!(error, ConfigError::InvalidLogFilter { .. }));
        assert!(error.to_string().contains(ENV_LOG_FILTER));
    }

    #[test]
    fn unsupported_log_format_lists_accepted_names() {
        let error = settings(&[(ENV_LOG_FORMAT, "yaml")]).expect_err("format must fail");

        assert_eq!(
            error,
            ConfigError::InvalidLogFormat {
                value: "yaml".to_owned()
            }
        );
        let message = error.to_string();
        assert!(message.contains("\"text\""), "{message}");
        assert!(message.contains("\"json\""), "{message}");
    }

    #[test]
    fn log_format_names_round_trip() {
        for format in [LogFormat::Text, LogFormat::Json] {
            assert_eq!(LogFormat::parse(format.as_str()).unwrap(), format);
        }
    }

    #[test]
    fn settings_debug_output_contains_no_process_environment() {
        let settings = settings(&[(ENV_HTTP_BIND, "127.0.0.1:1234")]).unwrap();
        let rendered = format!("{settings:?}");

        assert!(rendered.contains("1234"), "{rendered}");
        assert!(!rendered.contains("PATH"), "{rendered}");
    }
}

#[cfg(test)]
mod database_tests {
    use super::*;

    fn settings(pairs: &[(&str, &str)]) -> Result<Settings, ConfigError> {
        Settings::from_variables(pairs.iter().map(|(key, value)| (*key, *value)))
    }

    #[test]
    fn database_url_is_optional_and_redacted_in_debug() {
        let none = settings(&[]).expect("defaults");
        assert!(none.database().is_none());

        let configured = settings(&[(
            ENV_DATABASE_URL,
            "postgres://melodee:super-secret@127.0.0.1/melodee_test",
        )])
        .expect("database URL");
        let url = configured.database().expect("configured");
        assert_eq!(
            url.expose(),
            "postgres://melodee:super-secret@127.0.0.1/melodee_test"
        );
        let debug = format!("{configured:?}");
        assert!(!debug.contains("super-secret"), "{debug}");
        assert!(debug.contains("redacted"), "{debug}");
    }

    #[test]
    fn empty_or_invalid_database_urls_are_rejected() {
        assert_eq!(
            settings(&[(ENV_DATABASE_URL, "  ")]),
            Err(ConfigError::EmptyValue {
                variable: ENV_DATABASE_URL
            })
        );
        assert!(matches!(
            settings(&[(ENV_DATABASE_URL, "not a database url")]),
            Err(ConfigError::InvalidDatabaseUrl { .. })
        ));
    }
}

#[cfg(test)]
mod smtp_tests {
    use super::*;

    fn settings(pairs: &[(&str, &str)]) -> Result<Settings, ConfigError> {
        Settings::from_variables(pairs.iter().map(|(key, value)| (*key, *value)))
    }

    #[test]
    fn smtp_is_optional_and_secret_is_redacted() {
        assert!(settings(&[]).expect("defaults").smtp().is_none());
        let configured = settings(&[
            (ENV_SMTP_HOST, "smtp.example.test"),
            (ENV_SMTP_FROM, "melodee@example.test"),
            (ENV_SMTP_USERNAME, "mailer"),
            (ENV_SMTP_PASSWORD, "super-secret"),
            (ENV_SMTP_TLS, "tls"),
            (ENV_PUBLIC_BASE_URL, "https://music.example.test/"),
        ])
        .expect("smtp settings");
        let smtp = configured.smtp().expect("smtp");
        assert_eq!(smtp.port, 587);
        assert_eq!(smtp.tls, SmtpTls::Implicit);
        assert_eq!(smtp.public_base_url, "https://music.example.test");
        let debug = format!("{smtp:?}");
        assert!(!debug.contains("super-secret"));
        assert!(debug.contains("<redacted>"));
    }

    #[test]
    fn smtp_plaintext_allowlist_must_match_the_configured_host() {
        let allowed = settings(&[
            (ENV_SMTP_HOST, "mailpit"),
            (ENV_SMTP_FROM, "melodee@example.test"),
            (ENV_SMTP_TLS, "none"),
            (ENV_SMTP_ALLOW_PLAINTEXT_HOST, "mailpit"),
        ])
        .expect("explicitly allowed plaintext relay");
        assert!(allowed.smtp().expect("smtp").allow_plaintext);

        assert!(matches!(
            settings(&[
                (ENV_SMTP_HOST, "mailpit"),
                (ENV_SMTP_FROM, "melodee@example.test"),
                (ENV_SMTP_TLS, "none"),
                (ENV_SMTP_ALLOW_PLAINTEXT_HOST, "smtp.example.test"),
            ]),
            Err(ConfigError::InvalidSmtp { .. })
        ));
    }

    #[test]
    fn smtp_requires_host_from_and_matching_credentials() {
        assert!(matches!(
            settings(&[(ENV_SMTP_HOST, "smtp.example.test")]),
            Err(ConfigError::IncompleteSmtp { .. })
        ));
        assert!(matches!(
            settings(&[
                (ENV_SMTP_HOST, "smtp.example.test"),
                (ENV_SMTP_FROM, "melodee@example.test"),
                (ENV_SMTP_USERNAME, "mailer"),
            ]),
            Err(ConfigError::IncompleteSmtp { .. })
        ));
        assert!(matches!(
            settings(&[
                (ENV_SMTP_HOST, "smtp.example.test"),
                (ENV_SMTP_FROM, "melodee@example.test"),
                (ENV_SMTP_TLS, "bogus"),
            ]),
            Err(ConfigError::InvalidSmtp { .. })
        ));
    }
}

#[cfg(test)]
mod test_credential_tests {
    use super::*;

    fn settings(pairs: &[(&str, &str)]) -> Result<Settings, ConfigError> {
        Settings::from_variables(pairs.iter().map(|(key, value)| (*key, *value)))
    }

    #[test]
    fn webauthn_aaguid_allowlist_is_validated_and_normalized() {
        let configured = settings(&[
            (ENV_WEBAUTHN_RP_ID, "music.example.test"),
            (ENV_WEBAUTHN_ORIGIN, "https://music.example.test"),
            (
                ENV_WEBAUTHN_ALLOWED_AAGUIDS,
                "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            ),
        ])
        .expect("webauthn");
        assert_eq!(
            configured.webauthn().expect("webauthn").allowed_aaguids,
            vec!["aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"]
        );
        assert!(matches!(
            settings(&[
                (ENV_WEBAUTHN_RP_ID, "music.example.test"),
                (ENV_WEBAUTHN_ORIGIN, "https://music.example.test"),
                (ENV_WEBAUTHN_ALLOWED_AAGUIDS, "not-a-guid"),
            ]),
            Err(ConfigError::InvalidWebauthn { .. })
        ));
    }

    #[test]
    fn disposable_cli_credential_requires_and_honours_the_guard() {
        let token = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let account = "11111111-1111-4111-8111-111111111111";
        assert!(matches!(
            settings(&[
                (ENV_TEST_AUTOMATION_TOKEN, token),
                (ENV_TEST_AUTOMATION_ACCOUNT, account),
            ]),
            Err(ConfigError::TestCredentialRequiresGuard)
        ));
        let configured = settings(&[
            (ENV_ALLOW_TEST_CREDENTIALS, "1"),
            (ENV_TEST_AUTOMATION_TOKEN, token),
            (ENV_TEST_AUTOMATION_ACCOUNT, account),
            (
                ENV_TEST_AUTOMATION_SCOPES,
                "catalog.read,catalog.favorite.write",
            ),
        ])
        .expect("test credential");
        let credential = configured.test_credential().expect("credential");
        assert_eq!(
            credential.scopes,
            vec!["catalog.read", "catalog.favorite.write"]
        );
        let debug = format!("{credential:?}");
        assert!(!debug.contains(token));
        assert!(debug.contains("<redacted>"));
        assert!(matches!(
            settings(&[
                (ENV_ALLOW_TEST_CREDENTIALS, "1"),
                (ENV_TEST_AUTOMATION_TOKEN, "short"),
                (ENV_TEST_AUTOMATION_ACCOUNT, account),
            ]),
            Err(ConfigError::InvalidTestCredential(_))
        ));
    }
}
