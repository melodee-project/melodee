//! Typed configuration and real provider adapters for artwork discovery
//! (ADR-0100).
//!
//! Providers are disabled by default. A local-only deployment makes zero
//! network calls. Enabling a provider is an explicit operator decision; a
//! missing credential remains distinguishable from a conclusive no-match.
//! Provider responses and image bytes are untrusted: every URL passes the
//! shared outbound policy and every image passes the normal decode, dimension
//! and derivative pipeline.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::Url;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use sqlx::types::Uuid;

use melodee_domain::reporting::Timestamp;

use crate::artwork::{ArtworkPurpose, OwnerKind, PreparedImage};
use crate::config::ConfigError;
use crate::provider_artwork::{self, ProviderFetchPolicy};
use crate::store::StoreError;
use crate::store::provider_circuit;

/// Environment variable selecting ordered provider modes.
pub const ENV_PROVIDERS: &str = "MELODEE_ARTWORK_PROVIDERS";
/// fanart.tv API key.
pub const ENV_FANART_KEY: &str = "MELODEE_ARTWORK_FANART_API_KEY";
/// `TheAudioDB` API key.
pub const ENV_AUDIODB_KEY: &str = "MELODEE_ARTWORK_THEAUDIODB_API_KEY";
/// Brave Image Search API key (review-only, explicit opt-in).
pub const ENV_BRAVE_KEY: &str = "MELODEE_ARTWORK_BRAVE_API_KEY";
/// Shared daily remote request cap per provider (`0` = unlimited).
pub const ENV_DAILY_REQUESTS: &str = "MELODEE_ARTWORK_PROVIDER_DAILY_REQUESTS";
/// Brave-specific daily request cap (zero disables paid calls).
pub const ENV_BRAVE_DAILY_REQUESTS: &str = "MELODEE_ARTWORK_BRAVE_DAILY_REQUESTS";
/// Brave per-request configured cost in micros (informational budget guard).
pub const ENV_BRAVE_COST_MICROS: &str = "MELODEE_ARTWORK_BRAVE_COST_MICROS";
/// Maximum daily provider spend in micros (zero disables the spend cap).
pub const ENV_MAX_SPEND_MICROS: &str = "MELODEE_ARTWORK_PROVIDER_MAX_SPEND_MICROS";
/// Maximum candidate images downloaded per provider per owner.
pub const ENV_MAX_CANDIDATES: &str = "MELODEE_ARTWORK_MAX_CANDIDATES";
/// Provider request timeout in seconds.
pub const ENV_TIMEOUT_SECS: &str = "MELODEE_ARTWORK_PROVIDER_TIMEOUT_SECS";
/// Maximum concurrent requests per provider in one worker process.
pub const ENV_PROVIDER_CONCURRENCY: &str = "MELODEE_ARTWORK_PROVIDER_CONCURRENCY";
/// Maximum nightly owner admissions.
pub const ENV_NIGHTLY_OWNERS: &str = "MELODEE_ARTWORK_NIGHTLY_OWNERS";
/// Nightly local minute-of-day (default 03:00 = 180).
pub const ENV_NIGHTLY_MINUTE: &str = "MELODEE_ARTWORK_NIGHTLY_MINUTE";
/// Maximum minutes of nightly admission work per worker run (default 120).
pub const ENV_NIGHTLY_MAX_MINUTES: &str = "MELODEE_ARTWORK_NIGHTLY_MAX_MINUTES";
/// Delay before queued Artist portrait provider work becomes eligible.
pub const ENV_ARTIST_COALESCE_SECONDS: &str = "MELODEE_ARTWORK_ARTIST_COALESCE_SECONDS";
/// Optional comma-separated outbound host allowlist for provider adapters.
pub const ENV_HOSTS: &str = "MELODEE_ARTWORK_PROVIDER_HOSTS";
/// Local artwork minimum width.
pub const ENV_LOCAL_MIN_WIDTH: &str = "MELODEE_ARTWORK_LOCAL_MIN_WIDTH";
/// Local artwork minimum height.
pub const ENV_LOCAL_MIN_HEIGHT: &str = "MELODEE_ARTWORK_LOCAL_MIN_HEIGHT";
/// Remote Release cover minimum width.
pub const ENV_REMOTE_RELEASE_MIN_WIDTH: &str = "MELODEE_ARTWORK_REMOTE_RELEASE_MIN_WIDTH";
/// Remote Release cover minimum height.
pub const ENV_REMOTE_RELEASE_MIN_HEIGHT: &str = "MELODEE_ARTWORK_REMOTE_RELEASE_MIN_HEIGHT";
/// Remote Release cover maximum aspect ratio in percent.
pub const ENV_REMOTE_RELEASE_ASPECT_PERCENT: &str = "MELODEE_ARTWORK_REMOTE_RELEASE_ASPECT_PERCENT";
/// Remote Release cover preferred width for candidate ranking.
pub const ENV_REMOTE_RELEASE_PREFERRED_WIDTH: &str =
    "MELODEE_ARTWORK_REMOTE_RELEASE_PREFERRED_WIDTH";
/// Remote Release cover preferred height for candidate ranking.
pub const ENV_REMOTE_RELEASE_PREFERRED_HEIGHT: &str =
    "MELODEE_ARTWORK_REMOTE_RELEASE_PREFERRED_HEIGHT";
/// Remote Artist portrait minimum width.
pub const ENV_REMOTE_ARTIST_PORTRAIT_MIN_WIDTH: &str =
    "MELODEE_ARTWORK_REMOTE_ARTIST_PORTRAIT_MIN_WIDTH";
/// Remote Artist portrait minimum height.
pub const ENV_REMOTE_ARTIST_PORTRAIT_MIN_HEIGHT: &str =
    "MELODEE_ARTWORK_REMOTE_ARTIST_PORTRAIT_MIN_HEIGHT";
/// Remote Artist portrait maximum aspect ratio in percent.
pub const ENV_REMOTE_ARTIST_PORTRAIT_ASPECT_PERCENT: &str =
    "MELODEE_ARTWORK_REMOTE_ARTIST_PORTRAIT_ASPECT_PERCENT";
/// Remote Artist portrait preferred width for candidate ranking.
pub const ENV_REMOTE_ARTIST_PORTRAIT_PREFERRED_WIDTH: &str =
    "MELODEE_ARTWORK_REMOTE_ARTIST_PORTRAIT_PREFERRED_WIDTH";
/// Remote Artist portrait preferred height for candidate ranking.
pub const ENV_REMOTE_ARTIST_PORTRAIT_PREFERRED_HEIGHT: &str =
    "MELODEE_ARTWORK_REMOTE_ARTIST_PORTRAIT_PREFERRED_HEIGHT";
/// Remote Artist logo minimum width.
pub const ENV_REMOTE_ARTIST_LOGO_MIN_WIDTH: &str = "MELODEE_ARTWORK_REMOTE_ARTIST_LOGO_MIN_WIDTH";
/// Remote Artist logo minimum height.
pub const ENV_REMOTE_ARTIST_LOGO_MIN_HEIGHT: &str = "MELODEE_ARTWORK_REMOTE_ARTIST_LOGO_MIN_HEIGHT";
/// Remote Artist logo maximum aspect ratio in percent.
pub const ENV_REMOTE_ARTIST_LOGO_ASPECT_PERCENT: &str =
    "MELODEE_ARTWORK_REMOTE_ARTIST_LOGO_ASPECT_PERCENT";
/// Maximum source image size accepted for artwork uploads, avatars and fetches.
pub const ENV_ARTWORK_MAX_BYTES: &str = "MELODEE_ARTWORK_MAX_BYTES";
/// Default maximum source image size (50 MiB).
pub const DEFAULT_ARTWORK_MAX_BYTES: usize = 50 * 1024 * 1024;
/// Hard ceiling for the configured maximum source image size (512 MiB).
pub const MAX_ARTWORK_MAX_BYTES: usize = 512 * 1024 * 1024;

/// Provider behavior mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderMode {
    /// Zero calls.
    Disabled,
    /// Qualified results may publish automatically.
    Automatic,
    /// Results are shown for explicit selection only.
    ReviewRequired,
}

impl ProviderMode {
    /// Stable label.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Automatic => "automatic",
            Self::ReviewRequired => "review_required",
        }
    }

    /// Parse a configured mode.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "disabled" | "off" => Some(Self::Disabled),
            "automatic" | "auto" => Some(Self::Automatic),
            "review" | "review_required" | "review-required" => Some(Self::ReviewRequired),
            _ => None,
        }
    }
}

/// A credential that never renders in Debug output.
#[derive(Clone, PartialEq, Eq)]
pub struct ProviderSecret(String);

impl ProviderSecret {
    /// Build from a non-empty value.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Expose for an outbound request only.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl core::fmt::Debug for ProviderSecret {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("ProviderSecret(<redacted>)")
    }
}

/// Configurable local and remote artwork quality floors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtworkQualitySettings {
    /// Local minimum width.
    pub local_min_width: u32,
    /// Local minimum height.
    pub local_min_height: u32,
    /// Remote Release cover minimum width.
    pub remote_release_width: u32,
    /// Remote Release cover minimum height.
    pub remote_release_height: u32,
    /// Remote Release cover maximum aspect ratio in percent.
    pub remote_release_aspect_percent: u16,
    /// Remote Release cover preferred width for candidate ranking.
    pub remote_release_preferred_width: u32,
    /// Remote Release cover preferred height for candidate ranking.
    pub remote_release_preferred_height: u32,
    /// Remote Artist portrait minimum width.
    pub remote_artist_portrait_width: u32,
    /// Remote Artist portrait minimum height.
    pub remote_artist_portrait_height: u32,
    /// Remote Artist portrait maximum aspect ratio in percent.
    pub remote_artist_portrait_aspect_percent: u16,
    /// Remote Artist portrait preferred width for candidate ranking.
    pub remote_artist_portrait_preferred_width: u32,
    /// Remote Artist portrait preferred height for candidate ranking.
    pub remote_artist_portrait_preferred_height: u32,
    /// Remote Artist logo minimum width.
    pub remote_artist_logo_width: u32,
    /// Remote Artist logo minimum height.
    pub remote_artist_logo_height: u32,
    /// Remote Artist logo maximum aspect ratio in percent.
    pub remote_artist_logo_aspect_percent: u16,
}

impl Default for ArtworkQualitySettings {
    fn default() -> Self {
        Self {
            local_min_width: 300,
            local_min_height: 300,
            remote_release_width: 600,
            remote_release_height: 600,
            remote_release_aspect_percent: 118,
            remote_release_preferred_width: 1_200,
            remote_release_preferred_height: 1_200,
            remote_artist_portrait_width: 600,
            remote_artist_portrait_height: 600,
            remote_artist_portrait_aspect_percent: 160,
            remote_artist_portrait_preferred_width: 1_000,
            remote_artist_portrait_preferred_height: 1_000,
            remote_artist_logo_width: 300,
            remote_artist_logo_height: 300,
            remote_artist_logo_aspect_percent: 300,
        }
    }
}

/// Parsed artwork provider configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtworkRemoteSettings {
    /// Ordered provider ids and their modes.
    pub providers: Vec<(String, ProviderMode)>,
    /// fanart.tv credential.
    pub fanart_key: Option<ProviderSecret>,
    /// `TheAudioDB` credential.
    pub audiodb_key: Option<ProviderSecret>,
    /// Brave credential.
    pub brave_key: Option<ProviderSecret>,
    /// Shared per-provider daily request allowance.
    pub daily_requests: i64,
    /// Brave daily request allowance.
    pub brave_daily_requests: i64,
    /// Brave configured per-request cost in micros.
    pub brave_cost_micros: i64,
    /// Maximum daily provider spend in micros (zero disables the cap).
    pub max_spend_micros: i64,
    /// Candidate downloads per provider.
    pub max_candidates: usize,
    /// Request timeout.
    pub timeout_secs: u64,
    /// Maximum source image bytes accepted for upload and fetch paths.
    pub max_artwork_bytes: usize,
    /// Maximum concurrent requests per provider in one worker process.
    pub provider_concurrency: usize,
    /// Nightly owner limit.
    pub nightly_owners: usize,
    /// Nightly local minute-of-day.
    pub nightly_minute: i64,
    /// Maximum nightly admission work in minutes.
    pub nightly_max_minutes: i64,
    /// Delay before queued Artist portrait provider work becomes eligible.
    pub artist_coalesce_secs: u64,
    /// Configurable local and remote quality floors.
    pub quality: ArtworkQualitySettings,
    /// Outbound host allowlist (empty = public HTTPS).
    pub allowed_hosts: Vec<String>,
    /// Optional base URL overrides for deterministic fixtures.
    pub base_urls: BTreeMap<String, String>,
}

impl Default for ArtworkRemoteSettings {
    fn default() -> Self {
        Self {
            providers: Vec::new(),
            fanart_key: None,
            audiodb_key: None,
            brave_key: None,
            daily_requests: 0,
            brave_daily_requests: 0,
            brave_cost_micros: 0,
            max_spend_micros: 0,
            max_candidates: 3,
            timeout_secs: 15,
            max_artwork_bytes: DEFAULT_ARTWORK_MAX_BYTES,
            provider_concurrency: 1,
            nightly_owners: 1_000,
            nightly_minute: 180,
            nightly_max_minutes: 120,
            artist_coalesce_secs: 0,
            quality: ArtworkQualitySettings::default(),
            allowed_hosts: Vec::new(),
            base_urls: BTreeMap::new(),
        }
    }
}

impl ArtworkRemoteSettings {
    /// Parse settings from the process environment.
    ///
    /// # Errors
    /// Returns [`ConfigError`] when a recognized variable is invalid.
    pub fn from_env() -> Result<Self, ConfigError> {
        let vars = std::env::vars().collect();
        Self::from_variables(&vars)
    }

    /// Parse settings from an arbitrary environment map.
    ///
    /// # Errors
    /// Returns [`ConfigError`] when a recognized variable is invalid.
    #[allow(clippy::too_many_lines)] // explicit branch order and input breadth
    pub fn from_variables(vars: &BTreeMap<String, String>) -> Result<Self, ConfigError> {
        let mut settings = Self::default();
        if let Some(raw) = vars.get(ENV_PROVIDERS).map(|value| value.trim()) {
            if raw.is_empty() {
                return Err(ConfigError::EmptyValue {
                    variable: ENV_PROVIDERS,
                });
            }
            for entry in raw
                .split(',')
                .map(str::trim)
                .filter(|entry| !entry.is_empty())
            {
                let Some((id, mode)) = entry.split_once(':').or_else(|| entry.split_once('='))
                else {
                    return Err(ConfigError::InvalidCapacity {
                        variable: ENV_PROVIDERS,
                        reason: "each provider needs an id and a mode".to_owned(),
                    });
                };
                let id = id.trim().to_ascii_lowercase();
                if !PROVIDER_IDS.contains(&id.as_str()) {
                    return Err(ConfigError::InvalidCapacity {
                        variable: ENV_PROVIDERS,
                        reason: format!("unknown provider id {id:?}"),
                    });
                }
                let Some(mode) = ProviderMode::parse(mode) else {
                    return Err(ConfigError::InvalidCapacity {
                        variable: ENV_PROVIDERS,
                        reason: format!("invalid mode for {id:?}"),
                    });
                };
                if id == "brave" && mode == ProviderMode::Automatic {
                    return Err(ConfigError::InvalidCapacity {
                        variable: ENV_PROVIDERS,
                        reason: "brave is review-only and cannot use automatic mode".to_owned(),
                    });
                }
                settings.providers.retain(|(seen, _)| seen != &id);
                settings.providers.push((id, mode));
            }
        }
        let secret = |key: &str| {
            vars.get(key)
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .map(ProviderSecret::new)
        };
        settings.fanart_key = secret(ENV_FANART_KEY);
        settings.audiodb_key = secret(ENV_AUDIODB_KEY);
        settings.brave_key = secret(ENV_BRAVE_KEY);
        settings.daily_requests = parse_i64(vars, ENV_DAILY_REQUESTS, 0, 0, 100_000)?;
        settings.brave_daily_requests = parse_i64(vars, ENV_BRAVE_DAILY_REQUESTS, 0, 0, 100_000)?;
        settings.brave_cost_micros = parse_i64(vars, ENV_BRAVE_COST_MICROS, 0, 0, 1_000_000_000)?;
        settings.max_spend_micros = parse_i64(vars, ENV_MAX_SPEND_MICROS, 0, 0, 1_000_000_000_000)?;
        settings.max_candidates =
            usize::try_from(parse_i64(vars, ENV_MAX_CANDIDATES, 3, 1, 10)?).unwrap_or(3);
        settings.timeout_secs =
            u64::try_from(parse_i64(vars, ENV_TIMEOUT_SECS, 15, 1, 60)?).unwrap_or(15);
        settings.max_artwork_bytes = usize::try_from(parse_i64(
            vars,
            ENV_ARTWORK_MAX_BYTES,
            i64::try_from(DEFAULT_ARTWORK_MAX_BYTES).unwrap_or(i64::MAX),
            1,
            i64::try_from(MAX_ARTWORK_MAX_BYTES).unwrap_or(i64::MAX),
        )?)
        .unwrap_or(DEFAULT_ARTWORK_MAX_BYTES);
        settings.provider_concurrency =
            usize::try_from(parse_i64(vars, ENV_PROVIDER_CONCURRENCY, 1, 1, 32)?).unwrap_or(1);
        settings.nightly_owners =
            usize::try_from(parse_i64(vars, ENV_NIGHTLY_OWNERS, 1_000, 1, 10_000)?)
                .unwrap_or(1_000);
        settings.nightly_minute = parse_i64(vars, ENV_NIGHTLY_MINUTE, 180, 0, 1_439)?;
        settings.nightly_max_minutes = parse_i64(vars, ENV_NIGHTLY_MAX_MINUTES, 120, 1, 120)?;
        settings.artist_coalesce_secs =
            u64::try_from(parse_i64(vars, ENV_ARTIST_COALESCE_SECONDS, 0, 0, 3_600)?).unwrap_or(0);
        let quality = ArtworkQualitySettings::default();
        settings.quality = ArtworkQualitySettings {
            local_min_width: parse_u32(
                vars,
                ENV_LOCAL_MIN_WIDTH,
                quality.local_min_width,
                1,
                100_000,
            )?,
            local_min_height: parse_u32(
                vars,
                ENV_LOCAL_MIN_HEIGHT,
                quality.local_min_height,
                1,
                100_000,
            )?,
            remote_release_width: parse_u32(
                vars,
                ENV_REMOTE_RELEASE_MIN_WIDTH,
                quality.remote_release_width,
                1,
                100_000,
            )?,
            remote_release_height: parse_u32(
                vars,
                ENV_REMOTE_RELEASE_MIN_HEIGHT,
                quality.remote_release_height,
                1,
                100_000,
            )?,
            remote_release_aspect_percent: parse_u16(
                vars,
                ENV_REMOTE_RELEASE_ASPECT_PERCENT,
                quality.remote_release_aspect_percent,
                100,
                1_000,
            )?,
            remote_release_preferred_width: parse_u32(
                vars,
                ENV_REMOTE_RELEASE_PREFERRED_WIDTH,
                quality.remote_release_preferred_width,
                1,
                100_000,
            )?,
            remote_release_preferred_height: parse_u32(
                vars,
                ENV_REMOTE_RELEASE_PREFERRED_HEIGHT,
                quality.remote_release_preferred_height,
                1,
                100_000,
            )?,
            remote_artist_portrait_width: parse_u32(
                vars,
                ENV_REMOTE_ARTIST_PORTRAIT_MIN_WIDTH,
                quality.remote_artist_portrait_width,
                1,
                100_000,
            )?,
            remote_artist_portrait_height: parse_u32(
                vars,
                ENV_REMOTE_ARTIST_PORTRAIT_MIN_HEIGHT,
                quality.remote_artist_portrait_height,
                1,
                100_000,
            )?,
            remote_artist_portrait_aspect_percent: parse_u16(
                vars,
                ENV_REMOTE_ARTIST_PORTRAIT_ASPECT_PERCENT,
                quality.remote_artist_portrait_aspect_percent,
                100,
                1_000,
            )?,
            remote_artist_portrait_preferred_width: parse_u32(
                vars,
                ENV_REMOTE_ARTIST_PORTRAIT_PREFERRED_WIDTH,
                quality.remote_artist_portrait_preferred_width,
                1,
                100_000,
            )?,
            remote_artist_portrait_preferred_height: parse_u32(
                vars,
                ENV_REMOTE_ARTIST_PORTRAIT_PREFERRED_HEIGHT,
                quality.remote_artist_portrait_preferred_height,
                1,
                100_000,
            )?,
            remote_artist_logo_width: parse_u32(
                vars,
                ENV_REMOTE_ARTIST_LOGO_MIN_WIDTH,
                quality.remote_artist_logo_width,
                1,
                100_000,
            )?,
            remote_artist_logo_height: parse_u32(
                vars,
                ENV_REMOTE_ARTIST_LOGO_MIN_HEIGHT,
                quality.remote_artist_logo_height,
                1,
                100_000,
            )?,
            remote_artist_logo_aspect_percent: parse_u16(
                vars,
                ENV_REMOTE_ARTIST_LOGO_ASPECT_PERCENT,
                quality.remote_artist_logo_aspect_percent,
                100,
                1_000,
            )?,
        };
        if let Some(hosts) = vars.get(ENV_HOSTS) {
            settings.allowed_hosts = hosts
                .split(',')
                .map(str::trim)
                .filter(|host| !host.is_empty())
                .map(str::to_ascii_lowercase)
                .collect();
        }
        Ok(settings)
    }

    /// Mode for one provider (defaults disabled).
    #[must_use]
    pub fn mode(&self, provider: &str) -> ProviderMode {
        self.providers
            .iter()
            .find(|(id, _)| id == provider)
            .map_or(ProviderMode::Disabled, |(_, mode)| *mode)
    }

    /// Ordered enabled providers that support a purpose.
    #[must_use]
    pub fn ordered_for(&self, purpose: ArtworkPurpose) -> Vec<(&str, ProviderMode)> {
        let defaults: &[&str] = match purpose {
            ArtworkPurpose::Front => &[
                "cover_art_archive",
                "cover_art_archive_group",
                "fanart",
                "theaudiodb",
                "brave",
            ],
            ArtworkPurpose::ArtistPortrait => &["fanart", "theaudiodb", "wikimedia", "brave"],
            ArtworkPurpose::ArtistLogo => &["fanart", "theaudiodb", "brave"],
            _ => &[],
        };
        let mut ordered = Vec::new();
        for (id, mode) in &self.providers {
            if *mode != ProviderMode::Disabled
                && defaults.contains(&id.as_str())
                && !ordered.iter().any(|(seen, _)| seen == id)
            {
                ordered.push((id.as_str(), *mode));
            }
        }
        ordered
    }

    /// Stable fingerprint of provider policy that can change lookup outcomes.
    ///
    /// Negative cache evidence keys include this value so quality floors,
    /// request/spend limits, concurrency, hosts, credentials presence and
    /// provider base URLs invalidate cached conclusions when they change.
    #[must_use]
    pub fn configuration_fingerprint(&self) -> String {
        let q = &self.quality;
        let hosts = self.allowed_hosts.join(",");
        let bases = self
            .base_urls
            .iter()
            .map(|(provider, base)| format!("{provider}={base}"))
            .collect::<Vec<_>>()
            .join(",");
        let material = format!(
            "dr={};bdr={};bc={};ms={};mc={};to={};mb={};pc={};no={};nm={};nx={};ac={};\
             q={}/{}/{}/{}/{}/{}/{}/{}/{}/{}/{}/{}/{}/{}/{};h={hosts};b={bases};\
             keys={}{}{}",
            self.daily_requests,
            self.brave_daily_requests,
            self.brave_cost_micros,
            self.max_spend_micros,
            self.max_candidates,
            self.timeout_secs,
            self.max_artwork_bytes,
            self.provider_concurrency,
            self.nightly_owners,
            self.nightly_minute,
            self.nightly_max_minutes,
            self.artist_coalesce_secs,
            q.local_min_width,
            q.local_min_height,
            q.remote_release_width,
            q.remote_release_height,
            q.remote_release_aspect_percent,
            q.remote_release_preferred_width,
            q.remote_release_preferred_height,
            q.remote_artist_portrait_width,
            q.remote_artist_portrait_height,
            q.remote_artist_portrait_aspect_percent,
            q.remote_artist_portrait_preferred_width,
            q.remote_artist_portrait_preferred_height,
            q.remote_artist_logo_width,
            q.remote_artist_logo_height,
            q.remote_artist_logo_aspect_percent,
            self.fanart_key.is_some(),
            self.audiodb_key.is_some(),
            self.brave_key.is_some(),
        );
        identity_fingerprint(&["config", &material])
    }

    /// Evidence key for a nightly owner with no current primary and no
    /// proposed identity. Used only when the `MusicBrainz` resolver is disabled,
    /// where identity evidence cannot change independently of this key.
    #[must_use]
    pub fn nightly_evidence_key(&self, purpose: ArtworkPurpose) -> String {
        let providers = self.provider_modes(purpose);
        format!(
            "v1:{}:none:{providers}:{}:identity=none",
            purpose.as_str(),
            self.configuration_fingerprint()
        )
    }

    /// Evidence-key prefix for a nightly owner with no primary image. The
    /// resolver evidence suffix is intentionally excluded so conclusive misses
    /// can be filtered without resolving every owner first.
    #[must_use]
    pub fn nightly_evidence_prefix(&self, purpose: ArtworkPurpose) -> String {
        let providers = self.provider_modes(purpose);
        format!(
            "v1:{}:none:{providers}:{}:",
            purpose.as_str(),
            self.configuration_fingerprint()
        )
    }

    fn provider_modes(&self, purpose: ArtworkPurpose) -> String {
        self.ordered_for(purpose)
            .iter()
            .map(|(provider, mode)| format!("{provider}:{}", mode.as_str()))
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Base URL for a provider, with fixture override support.
    #[must_use]
    pub fn base_url(&self, provider: &str) -> String {
        self.base_urls
            .get(provider)
            .cloned()
            .unwrap_or_else(|| match provider {
                "cover_art_archive" | "cover_art_archive_group" => {
                    "https://coverartarchive.org".to_owned()
                }
                "fanart" => "https://webservice.fanart.tv/v3".to_owned(),
                "theaudiodb" => "https://www.theaudiodb.com/api/v1/json".to_owned(),
                "musicbrainz" => "https://musicbrainz.org/ws/2".to_owned(),
                "wikidata" => "https://www.wikidata.org/w/api.php".to_owned(),
                "wikimedia" => "https://commons.wikimedia.org/w/api.php".to_owned(),
                "brave" => "https://api.search.brave.com/res/v1/images/search".to_owned(),
                _ => String::new(),
            })
    }

    /// Effective mode for the Wikidata QID lookup. An explicitly configured
    /// `wikidata` provider controls it; otherwise the `wikimedia` provider mode
    /// remains the compatibility switch.
    #[must_use]
    pub fn wikidata_query_mode(&self) -> ProviderMode {
        if self
            .providers
            .iter()
            .any(|(provider, _)| provider == "wikidata")
        {
            self.mode("wikidata")
        } else {
            self.mode("wikimedia")
        }
    }

    fn missing_credential(&self, provider: &str) -> bool {
        (provider == "fanart" && self.fanart_key.is_none())
            || (provider == "theaudiodb" && self.audiodb_key.is_none())
            || (provider == "brave" && self.brave_key.is_none())
    }

    /// Shared daily request allowance and optional Brave paid-search cost.
    #[must_use]
    pub fn provider_budget(&self, provider: &str) -> (i64, i64, i64) {
        if provider == "brave" {
            (
                self.brave_daily_requests,
                self.brave_cost_micros,
                self.max_spend_micros,
            )
        } else {
            (self.daily_requests, 0, self.max_spend_micros)
        }
    }

    fn provider_ready(&self, provider: &str) -> bool {
        self.mode(provider) != ProviderMode::Disabled
            && !self.missing_credential(provider)
            && (provider != "brave" || self.brave_daily_requests > 0)
    }

    /// Sanitized provider status for the administration surface.
    #[must_use]
    pub fn status(&self) -> Vec<ProviderStatus> {
        let mut ordered: Vec<&str> = Vec::new();
        for (id, _) in &self.providers {
            if PROVIDER_IDS.contains(&id.as_str()) && !ordered.contains(&id.as_str()) {
                ordered.push(id.as_str());
            }
        }
        for id in PROVIDER_IDS {
            if !ordered.contains(&id) {
                ordered.push(id);
            }
        }
        ordered
            .into_iter()
            .map(|id| {
                let mode = self.mode(id);
                let missing_credential = self.missing_credential(id);
                let allowance = self.provider_budget(id).0;
                let ready = self.provider_ready(id);
                ProviderStatus {
                    id: id.to_owned(),
                    mode,
                    credential_configured: !missing_credential,
                    ready,
                    reason: if mode == ProviderMode::Disabled {
                        "disabled"
                    } else if missing_credential {
                        "missing_credential"
                    } else if id == "brave" && allowance == 0 {
                        "no_paid_allowance"
                    } else {
                        "ready"
                    },
                    purposes: provider_purposes(id).to_vec(),
                    required_identifiers: provider_required_identifiers(id).to_vec(),
                }
            })
            .collect()
    }

    /// Whether the provider is configured in review mode and has the
    /// credential and allowance required to make an explicit request.
    #[must_use]
    pub fn review_ready(&self, provider: &str) -> bool {
        self.mode(provider) == ProviderMode::ReviewRequired && self.provider_ready(provider)
    }

    /// Whether at least one automatic image provider is configured, ready and
    /// relevant to a supported artwork purpose. The resolver alone is not
    /// sufficient to queue background image work.
    #[must_use]
    pub fn automatic_image_available(&self) -> bool {
        [
            ArtworkPurpose::Front,
            ArtworkPurpose::ArtistPortrait,
            ArtworkPurpose::ArtistLogo,
        ]
        .into_iter()
        .any(|purpose| {
            self.ordered_for(purpose)
                .into_iter()
                .any(|(provider, mode)| {
                    mode == ProviderMode::Automatic && self.automatic_ready(provider)
                })
        })
    }

    /// Whether the provider is in automatic mode, has no missing credential and
    /// has a configured request allowance.
    #[must_use]
    pub fn automatic_ready(&self, provider: &str) -> bool {
        self.mode(provider) == ProviderMode::Automatic && self.provider_ready(provider)
    }
}

fn provider_purposes(id: &str) -> &'static [&'static str] {
    match id {
        "cover_art_archive" | "cover_art_archive_group" => &["front"],
        "fanart" | "theaudiodb" => &["front", "artist_portrait", "artist_logo"],
        "wikimedia" => &["artist_portrait"],
        _ => &[],
    }
}

fn provider_required_identifiers(id: &str) -> &'static [&'static str] {
    match id {
        "cover_art_archive" => &["musicbrainz_release"],
        "cover_art_archive_group" => &["musicbrainz_release_group"],
        "fanart" | "theaudiodb" => &["musicbrainz_artist", "musicbrainz_release"],
        "wikimedia" => &["wikidata_qid"],
        "wikidata" => &["musicbrainz_artist"],
        _ => &[],
    }
}

/// Stable provider ids in preferred order.
pub const PROVIDER_IDS: [&str; 8] = [
    "cover_art_archive",
    "cover_art_archive_group",
    "fanart",
    "theaudiodb",
    "wikimedia",
    "wikidata",
    "brave",
    "musicbrainz",
];

/// Sanitized provider status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    /// Stable provider id.
    pub id: String,
    /// Effective mode.
    pub mode: ProviderMode,
    /// Whether the required credential is configured.
    pub credential_configured: bool,
    /// Whether automatic requests are ready.
    pub ready: bool,
    /// Safe reason label.
    pub reason: &'static str,
    /// Image purposes this provider can serve.
    pub purposes: Vec<&'static str>,
    /// Identity identifiers required before the provider can be used.
    pub required_identifiers: Vec<&'static str>,
}

fn parse_i64(
    vars: &BTreeMap<String, String>,
    key: &'static str,
    default: i64,
    minimum: i64,
    maximum: i64,
) -> Result<i64, ConfigError> {
    let Some(raw) = vars.get(key).map(|value| value.trim()) else {
        return Ok(default);
    };
    if raw.is_empty() {
        return Err(ConfigError::EmptyValue { variable: key });
    }
    let value = raw
        .parse::<i64>()
        .map_err(|_| ConfigError::InvalidCapacity {
            variable: key,
            reason: "not an integer".to_owned(),
        })?;
    if value < minimum || value > maximum {
        return Err(ConfigError::InvalidCapacity {
            variable: key,
            reason: format!("must be between {minimum} and {maximum}"),
        });
    }
    Ok(value)
}

// ConfigError uses &'static str variable names. All callers pass module
// constants; this helper maps only those known names.
fn parse_u32(
    vars: &BTreeMap<String, String>,
    key: &'static str,
    default: u32,
    minimum: u32,
    maximum: u32,
) -> Result<u32, ConfigError> {
    let Some(raw) = vars.get(key).map(|value| value.trim()) else {
        return Ok(default);
    };
    if raw.is_empty() {
        return Err(ConfigError::EmptyValue { variable: key });
    }
    let value = raw
        .parse::<u32>()
        .map_err(|_| ConfigError::InvalidCapacity {
            variable: key,
            reason: "not an integer".to_owned(),
        })?;
    if value < minimum || value > maximum {
        return Err(ConfigError::InvalidCapacity {
            variable: key,
            reason: format!("must be between {minimum} and {maximum}"),
        });
    }
    Ok(value)
}

fn parse_u16(
    vars: &BTreeMap<String, String>,
    key: &'static str,
    default: u16,
    minimum: u16,
    maximum: u16,
) -> Result<u16, ConfigError> {
    let Some(raw) = vars.get(key).map(|value| value.trim()) else {
        return Ok(default);
    };
    if raw.is_empty() {
        return Err(ConfigError::EmptyValue { variable: key });
    }
    let value = raw
        .parse::<u16>()
        .map_err(|_| ConfigError::InvalidCapacity {
            variable: key,
            reason: "not an integer".to_owned(),
        })?;
    if value < minimum || value > maximum {
        return Err(ConfigError::InvalidCapacity {
            variable: key,
            reason: format!("must be between {minimum} and {maximum}"),
        });
    }
    Ok(value)
}

/// One qualified provider candidate reference. Bytes are fetched only after
/// ordering and are not retained in PostgreSQL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderCandidate {
    /// Provider id.
    pub provider: String,
    /// Candidate image URL.
    pub url: String,
    /// Provider-side image id.
    pub provider_image_id: Option<String>,
    /// Typed entity kind used for identity.
    pub entity_kind: &'static str,
    /// External entity id.
    pub external_id: String,
    /// Attribution text.
    pub attribution: Option<String>,
    /// Safe match evidence.
    pub evidence: String,
    /// Confidence label.
    pub confidence: &'static str,
    /// Provider-declared expected width, when the provider exposes it.
    pub expected_width: Option<u32>,
    /// Provider-declared expected height, when the provider exposes it.
    pub expected_height: Option<u32>,
}

/// Provider outcome that is safe to persist and report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderOutcome {
    /// Provider returned candidates.
    Found(Vec<ProviderCandidate>),
    /// Conclusive no-match.
    NoMatch,
    /// Provider has no identity evidence for this owner.
    NoIdentity(&'static str),
    /// Provider is disabled, unconfigured or lacks credentials.
    NotReady(&'static str),
    /// Temporary failure; another provider may continue.
    Deferred {
        /// Safe reason code.
        code: &'static str,
        /// Suggested retry delay in milliseconds.
        retry_after_ms: i64,
    },
    /// Permanent provider/configuration problem.
    Failed(&'static str),
}

struct FetchContext<'a> {
    settings: &'a ArtworkRemoteSettings,
    user_agent: &'a str,
    headers: Vec<(String, String)>,
    timeout_secs: u64,
    max_bytes: usize,
    content_type_prefix: &'a str,
    allow_redirects: bool,
    redirect_hosts: Vec<String>,
}

impl FetchContext<'_> {
    fn policy(&self) -> ProviderFetchPolicy<'_> {
        ProviderFetchPolicy {
            allowed_hosts: &self.settings.allowed_hosts,
            redirect_hosts: &self.redirect_hosts,
            allow_redirects: self.allow_redirects,
            max_bytes: self.max_bytes,
            timeout_secs: self.timeout_secs,
            content_type_prefix: self.content_type_prefix,
            user_agent: self.user_agent,
            headers: &self.headers,
            max_redirects: 4,
        }
    }
}

async fn fetch_json(
    pool: &PgPool,
    settings: &ArtworkRemoteSettings,
    url: &str,
    user_agent: &str,
    headers: &[(String, String)],
    allow_redirects: bool,
) -> Result<Value, ProviderOutcome> {
    let context = FetchContext {
        settings,
        user_agent,
        headers: headers.to_vec(),
        timeout_secs: settings.timeout_secs,
        max_bytes: 2 * 1024 * 1024,
        content_type_prefix: "application/",
        allow_redirects,
        redirect_hosts: vec![
            "coverartarchive.org".to_owned(),
            "musicbrainz.org".to_owned(),
            "archive.org".to_owned(),
            "*.archive.org".to_owned(),
        ],
    };
    let host = Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_owned))
        .unwrap_or_default();
    let now = Timestamp::from_millis(u64::try_from(unix_now_ms()).unwrap_or(0));
    if !provider_circuit::allow(pool, &host, now)
        .await
        .unwrap_or(true)
    {
        return Err(ProviderOutcome::Deferred {
            code: "provider.circuit_open",
            retry_after_ms: 300_000,
        });
    }
    match provider_artwork::fetch_for_provider(url, &context.policy()).await {
        Ok((bytes, _)) => {
            let _ = provider_circuit::record_success(pool, &host).await;
            serde_json::from_slice(&bytes)
                .map_err(|_| ProviderOutcome::Failed("provider.invalid_payload"))
        }
        Err(error) => {
            if matches!(
                &error,
                provider_artwork::ProviderArtworkError::Fetch(_)
                    | provider_artwork::ProviderArtworkError::Status(500..=599)
            ) || matches!(
                &error,
                provider_artwork::ProviderArtworkError::StatusWithRetry(status, _)
                    if (500..=599).contains(status) && *status != 503
            ) {
                let _ = provider_circuit::record_failure(pool, &host, now).await;
            }
            Err(provider_error_outcome(&error))
        }
    }
}

fn provider_error_outcome(error: &provider_artwork::ProviderArtworkError) -> ProviderOutcome {
    match error {
        provider_artwork::ProviderArtworkError::Invalid(_) => {
            ProviderOutcome::Failed("provider.invalid_destination")
        }
        provider_artwork::ProviderArtworkError::TooLarge => {
            ProviderOutcome::Failed("provider.too_large")
        }
        provider_artwork::ProviderArtworkError::ContentType => {
            ProviderOutcome::Failed("provider.content_type")
        }
        provider_artwork::ProviderArtworkError::Status(404) => ProviderOutcome::NoMatch,
        provider_artwork::ProviderArtworkError::Status(429) => ProviderOutcome::Deferred {
            code: "provider.rate_limited",
            retry_after_ms: 300_000,
        },
        provider_artwork::ProviderArtworkError::StatusWithRetry(429, delay) => {
            ProviderOutcome::Deferred {
                code: "provider.rate_limited",
                retry_after_ms: i64::try_from(*delay).unwrap_or(i64::MAX),
            }
        }
        provider_artwork::ProviderArtworkError::Status(500..=599) => ProviderOutcome::Deferred {
            code: "provider.unavailable",
            retry_after_ms: 300_000,
        },
        provider_artwork::ProviderArtworkError::StatusWithRetry(500..=599, delay) => {
            ProviderOutcome::Deferred {
                code: "provider.unavailable",
                retry_after_ms: i64::try_from(*delay).unwrap_or(i64::MAX),
            }
        }
        provider_artwork::ProviderArtworkError::Status(401 | 403)
        | provider_artwork::ProviderArtworkError::StatusWithRetry(401 | 403, _) => {
            ProviderOutcome::Failed("provider.credentials_rejected")
        }
        provider_artwork::ProviderArtworkError::Status(_)
        | provider_artwork::ProviderArtworkError::StatusWithRetry(_, _) => {
            ProviderOutcome::Failed("provider.status")
        }
        provider_artwork::ProviderArtworkError::Redirect(_) => {
            ProviderOutcome::Failed("provider.redirect")
        }
        provider_artwork::ProviderArtworkError::Fetch(detail) if detail.contains("timed out") => {
            ProviderOutcome::Deferred {
                code: "provider.timeout",
                retry_after_ms: 60_000,
            }
        }
        provider_artwork::ProviderArtworkError::Fetch(_) => ProviderOutcome::Deferred {
            code: "provider.transport",
            retry_after_ms: 60_000,
        },
    }
}

async fn identity_rejected(
    pool: &PgPool,
    namespace: &str,
    value: &str,
    subject_kind: &str,
    owner_public: Uuid,
) -> Result<bool, crate::store::StoreError> {
    Ok(matches!(
        crate::store::correction::match_decision(
            pool,
            namespace,
            value,
            subject_kind,
            owner_public,
        )
        .await?,
        Some(decision) if decision.decision == "reject"
    ))
}

async fn external_artist_id(
    pool: &PgPool,
    artist: Uuid,
    namespace: &str,
) -> Result<Option<String>, crate::store::StoreError> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT e.value FROM artist_external_identifier e JOIN artist a ON a.id = e.artist_id \
         WHERE a.public_id = $1 AND e.namespace = $2 AND e.status = 'accepted' \
           AND a.retired_at IS NULL",
    )
    .bind(artist)
    .bind(namespace)
    .fetch_optional(pool)
    .await?;
    let Some((value,)) = row else {
        return Ok(None);
    };
    if identity_rejected(pool, namespace, &value, "artist", artist).await? {
        return Ok(None);
    }
    Ok(Some(value))
}

async fn external_release_id(
    pool: &PgPool,
    release: Uuid,
    namespace: &str,
) -> Result<Option<String>, crate::store::StoreError> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT e.value FROM release_external_identifier e \
         JOIN release r ON r.id = e.release_id \
         WHERE r.public_id = $1 AND e.namespace = $2 AND e.status = 'accepted' \
           AND r.retired_at IS NULL",
    )
    .bind(release)
    .bind(namespace)
    .fetch_optional(pool)
    .await?;
    let Some((value,)) = row else {
        return Ok(None);
    };
    if identity_rejected(pool, namespace, &value, "release", release).await? {
        return Ok(None);
    }
    Ok(Some(value))
}

async fn owner_artist_id(
    pool: &PgPool,
    owner_public: Uuid,
) -> Result<Option<Uuid>, crate::store::StoreError> {
    let row: Option<(Uuid,)> = sqlx::query_as(
        "SELECT a.public_id FROM release r JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.public_id = $1 AND r.retired_at IS NULL",
    )
    .bind(owner_public)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id,)| id))
}

fn value_str<'a>(value: &'a Value, pointer: &str) -> Option<&'a str> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
}

/// Proposed identity evidence used only for the current bounded provider
/// operation. It is never written as an accepted canonical identifier.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IdentityOverrides {
    /// Proposed `MusicBrainz` Artist id.
    pub artist_mbid: Option<String>,
    /// Proposed `MusicBrainz` Release id.
    pub release_mbid: Option<String>,
    /// Proposed `MusicBrainz` Release Group id.
    pub release_group_mbid: Option<String>,
    /// Proposed Wikidata entity id.
    pub wikidata_qid: Option<String>,
    /// Safe resolution evidence appended to candidate provenance.
    pub evidence: Option<String>,
}

impl IdentityOverrides {
    /// Identity evidence that must still exist in the proposed evidence table
    /// at publication. Accepted canonical identifiers are not stored there.
    #[must_use]
    pub fn publication_evidence(&self) -> Option<&str> {
        self.evidence.as_deref().filter(|evidence| {
            !evidence.contains("accepted-mbid=") && !evidence.contains("accepted-qid=")
        })
    }

    /// Whether any external identity is available.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.artist_mbid.is_none()
            && self.release_mbid.is_none()
            && self.release_group_mbid.is_none()
            && self.wikidata_qid.is_none()
    }
}

fn canonical_mbid(value: &str) -> Option<String> {
    let value = value.trim();
    if value.len() > 64 {
        return None;
    }
    Uuid::parse_str(value)
        .ok()
        .map(|parsed| parsed.hyphenated().to_string())
}

fn sidecar_mbid(object: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter()
        .filter_map(|key| object.get(*key).and_then(Value::as_str))
        .find_map(canonical_mbid)
}

/// Bounded source-provided `MusicBrainz` ids. These are proposed evidence only:
/// they are never written to the accepted external-identifier tables.
#[must_use]
pub fn source_musicbrainz_identity(root: &Path) -> Option<IdentityOverrides> {
    let sidecar_path = root.join("melodee-metadata.json");
    let mut artist_mbid = None;
    let mut release_mbid = None;
    let mut release_group_mbid = None;
    if let Ok(metadata) = std::fs::symlink_metadata(&sidecar_path)
        && metadata.file_type().is_file()
        && metadata.len() <= crate::ingest::source::MAX_SIDECAR_BYTES
        && let Ok(bytes) = std::fs::read(&sidecar_path)
        && let Ok(value) = serde_json::from_slice::<Value>(&bytes)
        && let Some(object) = value.as_object()
    {
        artist_mbid = sidecar_mbid(object, &["musicbrainzArtistId", "musicbrainz_artist_id"]);
        release_mbid = sidecar_mbid(
            object,
            &[
                "musicbrainzReleaseId",
                "musicbrainz_release_id",
                "musicbrainzAlbumId",
                "musicbrainz_album_id",
            ],
        );
        release_group_mbid = sidecar_mbid(
            object,
            &["musicbrainzReleaseGroupId", "musicbrainz_release_group_id"],
        );
    }
    if artist_mbid.is_none() || release_mbid.is_none() || release_group_mbid.is_none() {
        for path in crate::ingest::artwork_recovery::bounded_audio_files(root)
            .iter()
            .take(2)
        {
            let Ok(tags) = crate::media::tags::probe(path) else {
                continue;
            };
            if artist_mbid.is_none() {
                artist_mbid = tags
                    .musicbrainz_artist_id
                    .as_deref()
                    .and_then(canonical_mbid);
            }
            if release_mbid.is_none() {
                release_mbid = tags
                    .musicbrainz_album_id
                    .as_deref()
                    .and_then(canonical_mbid);
            }
            if release_group_mbid.is_none() {
                release_group_mbid = tags
                    .musicbrainz_release_group_id
                    .as_deref()
                    .and_then(canonical_mbid);
            }
            if artist_mbid.is_some() && release_mbid.is_some() && release_group_mbid.is_some() {
                break;
            }
        }
    }
    if artist_mbid.is_none() && release_mbid.is_none() && release_group_mbid.is_none() {
        return None;
    }
    let evidence = format!(
        "source-musicbrainz:artist={} release={} release-group={}",
        artist_mbid.as_deref().unwrap_or("none"),
        release_mbid.as_deref().unwrap_or("none"),
        release_group_mbid.as_deref().unwrap_or("none")
    );
    Some(IdentityOverrides {
        artist_mbid,
        release_mbid,
        release_group_mbid,
        wikidata_qid: None,
        evidence: Some(evidence),
    })
}

/// Save source-provided `MusicBrainz` evidence as proposed, expiring evidence.
/// Returns `false` when the Release has no local metadata or already has an
/// accepted `MusicBrainz` Release id. Accepted identifiers are never written.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn save_source_release_identity(
    pool: &PgPool,
    owner_public: Uuid,
    identity: &IdentityOverrides,
) -> Result<bool, StoreError> {
    let Some(local) = local_release_metadata(pool, owner_public).await? else {
        return Ok(false);
    };
    if external_release_id(pool, owner_public, "musicbrainz")
        .await
        .ok()
        .flatten()
        .is_some()
    {
        return Ok(false);
    }
    let evidence = identity.evidence.clone().unwrap_or_default();
    if evidence.is_empty() {
        return Ok(false);
    }
    let fingerprint = release_identity_fingerprint(&local);
    let row = crate::store::artwork_identity::ProposedIdentity {
        status: "proposed".to_owned(),
        artist_mbid: identity.artist_mbid.clone(),
        release_mbid: identity.release_mbid.clone(),
        release_group_mbid: identity.release_group_mbid.clone(),
        wikidata_qid: None,
        evidence,
        expires_at_ms: unix_now_ms().saturating_add(24 * 60 * 60 * 1_000),
    };
    crate::store::artwork_identity::save(
        pool,
        "release",
        owner_public,
        &fingerprint,
        "proposed",
        &row,
    )
    .await?;
    Ok(true)
}

type LocalReleaseRow = (i64, i64, Uuid, String, String, i16, String, Option<String>);

#[derive(Debug, Clone)]
struct LocalReleaseMetadata {
    artist_public_id: Uuid,
    title: String,
    artist: String,
    year: i16,
    classification: String,
    tracks: Vec<String>,
    artist_mbid: Option<String>,
    title_aliases: Vec<String>,
    artist_aliases: Vec<String>,
}

#[derive(Debug, Clone)]
struct MbReleaseCandidate {
    mbid: String,
    title: String,
    artist: String,
    artist_mbid: Option<String>,
    date: Option<String>,
    group_mbid: Option<String>,
}

#[derive(Debug, Clone)]
struct MbReleaseMatch {
    candidate: MbReleaseCandidate,
}

fn unix_now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
        })
}

fn identity_text(value: &str) -> String {
    let mut out = String::new();
    let mut pending_space = false;
    for ch in value.chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            out.push(ch);
        } else {
            pending_space = true;
        }
    }
    out
}

fn identity_fingerprint(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part.as_bytes());
        hasher.update(b"\0");
    }
    let digest = hasher.finalize();
    let mut out = String::new();
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn mb_query_term(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn mb_detail_tracks(json: &Value) -> Vec<String> {
    if let Some(media) = json.get("media").and_then(Value::as_array) {
        let mut titles = Vec::new();
        for medium in media {
            for track in medium
                .get("tracks")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(title) = track.get("title").and_then(Value::as_str) {
                    titles.push(title.to_owned());
                }
            }
        }
        return titles;
    }
    json.get("tracks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|track| track.get("title").and_then(Value::as_str))
        .map(str::to_owned)
        .collect()
}

fn release_tracks_equal(local: &[String], remote: &[String]) -> bool {
    local.len() == remote.len()
        && local
            .iter()
            .zip(remote.iter())
            .all(|(left, right)| identity_text(left) == identity_text(right))
}

fn classification_compatible(
    local: &str,
    primary_type: Option<&str>,
    secondary_types: &[String],
) -> bool {
    let primary = primary_type.unwrap_or_default().to_ascii_lowercase();
    let secondary: Vec<String> = secondary_types
        .iter()
        .map(|value| value.to_ascii_lowercase())
        .collect();
    let has_secondary = |needle: &str| secondary.iter().any(|value| value == needle);
    match local {
        "studio" => matches!(primary.as_str(), "album" | "ep" | "single" | ""),
        "ep" => primary == "ep",
        "single" => primary == "single",
        "live" => primary == "live" || has_secondary("live"),
        "compilation" => primary == "compilation" || has_secondary("compilation"),
        "remix" => primary == "remix" || has_secondary("remix"),
        "soundtrack" => primary == "soundtrack" || has_secondary("soundtrack"),
        "other" => true,
        _ => false,
    }
}

async fn release_alias_metadata(
    pool: &PgPool,
    release_id: i64,
    artist_id: i64,
) -> Result<(Vec<String>, Vec<String>), crate::store::StoreError> {
    let titles: Vec<(String,)> = sqlx::query_as(
        "SELECT name FROM release_alias WHERE release_id = $1 ORDER BY scope, name LIMIT 16",
    )
    .bind(release_id)
    .fetch_all(pool)
    .await?;
    let artists: Vec<(String,)> = sqlx::query_as(
        "SELECT name FROM artist_alias WHERE artist_id = $1 ORDER BY scope, name LIMIT 16",
    )
    .bind(artist_id)
    .fetch_all(pool)
    .await?;
    Ok((
        titles.into_iter().map(|(name,)| name).collect(),
        artists.into_iter().map(|(name,)| name).collect(),
    ))
}

async fn local_release_metadata(
    pool: &PgPool,
    owner_public: Uuid,
) -> Result<Option<LocalReleaseMetadata>, crate::store::StoreError> {
    let row: Option<LocalReleaseRow> = sqlx::query_as(
        "SELECT r.id, a.id, a.public_id, r.title, a.display_name, r.original_year, r.classification, \
                (SELECT e.value FROM artist_external_identifier e \
                 WHERE e.artist_id = a.id AND e.namespace = 'musicbrainz' \
                   AND e.status = 'accepted' LIMIT 1) \
         FROM release r JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.public_id = $1 AND r.retired_at IS NULL AND a.retired_at IS NULL",
    )
    .bind(owner_public)
    .fetch_optional(pool)
    .await?;
    let Some((
        release_id,
        artist_id,
        artist_public_id,
        title,
        artist,
        year,
        classification,
        artist_mbid,
    )) = row
    else {
        return Ok(None);
    };
    let (title_aliases, artist_aliases) =
        release_alias_metadata(pool, release_id, artist_id).await?;
    let tracks: Vec<(String,)> = sqlx::query_as(
        "SELECT t.title FROM release_membership rm JOIN track t ON t.id = rm.track_id \
         WHERE rm.release_id = $1 AND rm.is_addition = FALSE AND t.retired_at IS NULL \
         ORDER BY rm.disc_number, rm.position",
    )
    .bind(release_id)
    .fetch_all(pool)
    .await?;
    Ok(Some(LocalReleaseMetadata {
        artist_public_id,
        title,
        artist,
        year,
        classification,
        tracks: tracks.into_iter().map(|(title,)| title).collect(),
        artist_mbid,
        title_aliases,
        artist_aliases,
    }))
}

async fn local_release_tracks(
    pool: &PgPool,
    release_id: i64,
) -> Result<Vec<String>, crate::store::StoreError> {
    let tracks: Vec<(String,)> = sqlx::query_as(
        "SELECT t.title FROM release_membership rm JOIN track t ON t.id = rm.track_id \
         WHERE rm.release_id = $1 AND rm.is_addition = FALSE AND t.retired_at IS NULL \
         ORDER BY rm.disc_number, rm.position",
    )
    .bind(release_id)
    .fetch_all(pool)
    .await?;
    Ok(tracks.into_iter().map(|(title,)| title).collect())
}

async fn musicbrainz_json(
    pool: &PgPool,
    settings: &ArtworkRemoteSettings,
    url: &str,
) -> Result<Value, ProviderOutcome> {
    const MAX_RATE_LIMIT_RETRIES: u8 = 3;
    const MAX_INLINE_RETRY_MS: i64 = 5_000;
    let user_agent = concat!(
        "Melodee/",
        env!("CARGO_PKG_VERSION"),
        " ( https://github.com/melodee-project/melodee )"
    );
    let mut attempt = 0_u8;
    loop {
        if !crate::store::artwork_search::consume_provider_budget(
            pool,
            "musicbrainz",
            settings.daily_requests,
            0,
            settings.max_spend_micros,
        )
        .await
        .unwrap_or(false)
        {
            return Err(ProviderOutcome::Deferred {
                code: "provider.budget_exhausted",
                retry_after_ms: 300_000,
            });
        }
        let scheduled_ms = crate::store::artwork_search::reserve_provider_slot(pool, "musicbrainz")
            .await
            .map_err(|_| ProviderOutcome::Failed("provider.throttle_read"))?;
        let now_ms = unix_now_ms();
        if scheduled_ms > now_ms {
            tokio::time::sleep(Duration::from_millis(
                u64::try_from(scheduled_ms - now_ms).unwrap_or(0),
            ))
            .await;
        }
        match fetch_json(pool, settings, url, user_agent, &[], false).await {
            Ok(value) => return Ok(value),
            Err(ProviderOutcome::Deferred {
                code: "provider.unavailable" | "provider.rate_limited",
                retry_after_ms,
            }) if attempt < MAX_RATE_LIMIT_RETRIES && retry_after_ms <= MAX_INLINE_RETRY_MS => {
                attempt += 1;
                let backoff_ms = retry_after_ms.max(1_100 * i64::from(attempt));
                tokio::time::sleep(Duration::from_millis(
                    u64::try_from(backoff_ms).unwrap_or(1_100),
                ))
                .await;
            }
            Err(other) => return Err(other),
        }
    }
}

fn mb_release_candidates(json: &Value, local: &LocalReleaseMetadata) -> Vec<MbReleaseCandidate> {
    let mut candidates = Vec::new();
    for release in json
        .get("releases")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(mbid) = value_str(release, "/id") else {
            continue;
        };
        let Some(title) = value_str(release, "/title") else {
            continue;
        };
        let Some(artist) = release
            .get("artist-credit")
            .and_then(Value::as_array)
            .and_then(|credits| credits.first())
            .and_then(|credit| credit.get("name"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        let title_matches = identity_text(title) == identity_text(&local.title)
            || local
                .title_aliases
                .iter()
                .any(|alias| identity_text(title) == identity_text(alias));
        let artist_matches = identity_text(artist) == identity_text(&local.artist)
            || local
                .artist_aliases
                .iter()
                .any(|alias| identity_text(artist) == identity_text(alias));
        if !title_matches || !artist_matches {
            continue;
        }
        let artist_mbid = release
            .get("artist-credit")
            .and_then(Value::as_array)
            .and_then(|credits| credits.first())
            .and_then(|credit| credit.pointer("/artist/id"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        if let (Some(expected), Some(candidate)) =
            (local.artist_mbid.as_deref(), artist_mbid.as_deref())
            && expected != candidate
        {
            continue;
        }
        let group = release.get("release-group");
        let group_mbid = group
            .and_then(|value| value.get("id"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        let primary_type = group
            .and_then(|value| value.get("primary-type"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        let secondary_types = group
            .and_then(|value| value.get("secondary-types"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if !classification_compatible(
            &local.classification,
            primary_type.as_deref(),
            &secondary_types,
        ) {
            continue;
        }
        let track_count = release.get("track-count").and_then(Value::as_i64);
        if track_count.is_some_and(|count| {
            local.tracks.is_empty() || usize::try_from(count).ok() != Some(local.tracks.len())
        }) {
            continue;
        }
        candidates.push(MbReleaseCandidate {
            mbid: mbid.to_owned(),
            title: title.to_owned(),
            artist: artist.to_owned(),
            artist_mbid,
            date: release
                .get("date")
                .and_then(Value::as_str)
                .map(str::to_owned),
            group_mbid,
        });
    }
    candidates
}

#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn resolve_release_match(
    pool: &PgPool,
    settings: &ArtworkRemoteSettings,
    local: &LocalReleaseMetadata,
    require_verified_artist: bool,
) -> Result<Option<MbReleaseMatch>, ProviderOutcome> {
    if local.tracks.is_empty() {
        return Ok(None);
    }
    if require_verified_artist && local.artist_mbid.is_none() {
        return Ok(None);
    }
    let title_clause = std::iter::once(local.title.as_str())
        .chain(local.title_aliases.iter().map(String::as_str))
        .map(|value| format!("release:\"{}\"", mb_query_term(value)))
        .collect::<Vec<_>>()
        .join(" OR ");
    let artist_clause = std::iter::once(local.artist.as_str())
        .chain(local.artist_aliases.iter().map(String::as_str))
        .map(|value| format!("artist:\"{}\"", mb_query_term(value)))
        .collect::<Vec<_>>()
        .join(" OR ");
    let query = format!("({title_clause}) AND ({artist_clause})");
    let url = format!(
        "{}/release?query={}&fmt=json&limit=5",
        settings.base_url("musicbrainz").trim_end_matches('/'),
        urlencoding(&query)
    );
    let json = musicbrainz_json(pool, settings, &url).await?;
    let candidates = mb_release_candidates(&json, local);
    if candidates.is_empty() || candidates.len() > 5 {
        return Ok(None);
    }
    let mut matches = Vec::new();
    for candidate in candidates {
        let detail_url = format!(
            "{}/release/{}?inc=recordings&fmt=json",
            settings.base_url("musicbrainz").trim_end_matches('/'),
            candidate.mbid
        );
        let detail = musicbrainz_json(pool, settings, &detail_url).await?;
        let tracks = mb_detail_tracks(&detail);
        if release_tracks_equal(&local.tracks, &tracks) {
            let _ = tracks;
            matches.push(MbReleaseMatch { candidate });
        }
    }
    if matches.len() == 1 {
        return Ok(matches.pop());
    }
    if matches.len() > 1 {
        let year = local.year.to_string();
        let year_matches: Vec<MbReleaseMatch> = matches
            .iter()
            .filter(|item| {
                item.candidate
                    .date
                    .as_deref()
                    .is_some_and(|date| date.starts_with(&year))
            })
            .cloned()
            .collect();
        if year_matches.len() == 1 {
            return Ok(year_matches.into_iter().next());
        }
        let pool_to_check = if year_matches.is_empty() {
            matches
        } else {
            year_matches
        };
        if let Some(first) = pool_to_check.first()
            && let (Some(group_mbid), Some(artist_mbid)) = (
                first.candidate.group_mbid.as_deref(),
                first.candidate.artist_mbid.as_deref(),
            )
            && pool_to_check.iter().all(|item| {
                item.candidate.group_mbid.as_deref() == Some(group_mbid)
                    && item.candidate.artist_mbid.as_deref() == Some(artist_mbid)
            })
        {
            return Ok(pool_to_check.into_iter().next());
        }
    }
    Ok(None)
}

async fn save_resolution(
    pool: &PgPool,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    fingerprint: &str,
    identity: &IdentityOverrides,
    status: &str,
    evidence: &str,
) {
    let now_ms = unix_now_ms();
    let row = crate::store::artwork_identity::ProposedIdentity {
        status: status.to_owned(),
        artist_mbid: identity.artist_mbid.clone(),
        release_mbid: identity.release_mbid.clone(),
        release_group_mbid: identity.release_group_mbid.clone(),
        wikidata_qid: identity.wikidata_qid.clone(),
        evidence: evidence.to_owned(),
        expires_at_ms: now_ms.saturating_add(24 * 60 * 60 * 1_000),
    };
    let kind = if owner_kind == OwnerKind::Artist {
        "artist"
    } else {
        "release"
    };
    let _ =
        crate::store::artwork_identity::save(pool, kind, owner_public, fingerprint, status, &row)
            .await;
    let _ = crate::store::operations::audit(
        pool,
        "artwork-identity-resolver",
        "artwork.identity.resolve",
        &format!("{kind}:{}", owner_public.hyphenated()),
        evidence,
    )
    .await;
}

async fn cached_resolution(
    pool: &PgPool,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    fingerprint: &str,
) -> Option<Option<IdentityOverrides>> {
    let kind = if owner_kind == OwnerKind::Artist {
        "artist"
    } else {
        "release"
    };
    match crate::store::artwork_identity::load(pool, kind, owner_public, fingerprint, unix_now_ms())
        .await
    {
        Ok(Some(row)) => {
            // Source sidecar/tag ids are proposed evidence, not corroborated
            // provider identity. Re-resolve them through MusicBrainz before
            // they can drive Cover Art Archive, fanart, TheAudioDB or Wikimedia.
            if row.evidence.contains("source-musicbrainz:") {
                None
            } else {
                Some(Some(IdentityOverrides {
                    artist_mbid: row.artist_mbid,
                    release_mbid: row.release_mbid,
                    release_group_mbid: row.release_group_mbid,
                    wikidata_qid: row.wikidata_qid,
                    evidence: Some(row.evidence),
                }))
            }
        }
        _ => None,
    }
}

async fn wikidata_qid(
    pool: &PgPool,
    settings: &ArtworkRemoteSettings,
    artist_mbid: &str,
    allow_review: bool,
) -> Option<String> {
    if let Some(mb_pool) = crate::musicbrainz_mirror::shared_pool().await
        && let Ok(Some(qid)) =
            crate::musicbrainz_mirror::query::artist_wikidata_qid(&mb_pool, artist_mbid).await
    {
        return Some(qid);
    }
    let mode = settings.wikidata_query_mode();
    if mode == ProviderMode::Disabled || (mode == ProviderMode::ReviewRequired && !allow_review) {
        return None;
    }
    let url = format!(
        "{}/artist/{}?inc=url-rels&fmt=json",
        settings.base_url("musicbrainz").trim_end_matches('/'),
        artist_mbid
    );
    let json = musicbrainz_json(pool, settings, &url).await.ok()?;
    for relation in json
        .get("relations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if relation.get("type").and_then(Value::as_str) != Some("wikidata") {
            continue;
        }
        let Some(resource) = relation
            .get("url")
            .and_then(|value| value.get("resource"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        if let Some(position) = resource.find("/wiki/") {
            let qid = &resource[position + 6..];
            if qid.starts_with('Q') && qid[1..].chars().all(|ch| ch.is_ascii_digit()) {
                return Some(qid.to_owned());
            }
        }
    }
    None
}

fn release_identity_fingerprint(local: &LocalReleaseMetadata) -> String {
    let mut parts = vec![
        "release".to_owned(),
        local.title.clone(),
        local.artist.clone(),
        local.year.to_string(),
        local.classification.clone(),
        local
            .artist_mbid
            .clone()
            .unwrap_or_else(|| "none".to_owned()),
    ];
    parts.extend(local.title_aliases.iter().cloned());
    parts.extend(local.artist_aliases.iter().cloned());
    parts.extend(local.tracks.iter().cloned());
    let references: Vec<&str> = parts.iter().map(String::as_str).collect();
    identity_fingerprint(&references)
}

fn release_source_conflict(
    candidate: &MbReleaseCandidate,
    source: &IdentityOverrides,
) -> Option<String> {
    let release_conflict = source
        .release_mbid
        .as_deref()
        .is_some_and(|value| value != candidate.mbid);
    let artist_conflict = matches!(
        (source.artist_mbid.as_deref(), candidate.artist_mbid.as_deref()),
        (Some(source), Some(resolved)) if source != resolved
    );
    let group_conflict = matches!(
        (source.release_group_mbid.as_deref(), candidate.group_mbid.as_deref()),
        (Some(source), Some(resolved)) if source != resolved
    );
    if !release_conflict && !artist_conflict && !group_conflict {
        return None;
    }
    Some(format!(
        "musicbrainz-release:conflict source-release={} source-artist={} source-group={} resolved-release={} resolved-artist={} resolved-group={}",
        source.release_mbid.as_deref().unwrap_or("none"),
        source.artist_mbid.as_deref().unwrap_or("none"),
        source.release_group_mbid.as_deref().unwrap_or("none"),
        candidate.mbid,
        candidate.artist_mbid.as_deref().unwrap_or("none"),
        candidate.group_mbid.as_deref().unwrap_or("none")
    ))
}

#[allow(clippy::too_many_lines)] // explicit candidate, source-conflict and corroboration order
async fn resolve_release_identities(
    pool: &PgPool,
    settings: &ArtworkRemoteSettings,
    owner_public: Uuid,
) -> (Option<IdentityOverrides>, Option<i64>) {
    let Some(mut local) = local_release_metadata(pool, owner_public)
        .await
        .ok()
        .flatten()
    else {
        return (None, None);
    };
    if local.artist_mbid.is_none() {
        let (artist_identity, artist_deferred) =
            resolve_artist_identities(pool, settings, local.artist_public_id, false).await;
        if let Some(retry_after_ms) = artist_deferred {
            return (None, Some(retry_after_ms));
        }
        if let Some(mbid) = artist_identity.and_then(|identity| identity.artist_mbid) {
            local.artist_mbid = Some(mbid);
        }
    }
    let fingerprint = release_identity_fingerprint(&local);
    let source_identity =
        cached_source_identity(pool, OwnerKind::Release, owner_public, &fingerprint).await;
    let mb_pool = crate::musicbrainz_mirror::shared_pool().await;
    if let Some(cached) =
        cached_resolution(pool, OwnerKind::Release, owner_public, &fingerprint).await
    {
        let stale_non_local_ambiguous = mb_pool.is_some()
            && local.artist_mbid.is_some()
            && cached.as_ref().is_none_or(|identity| {
                identity.release_mbid.is_none()
                    && identity.release_group_mbid.is_none()
                    && !identity
                        .evidence
                        .as_deref()
                        .is_some_and(|ev| ev.starts_with("musicbrainz-local-release:"))
            });
        if stale_non_local_ambiguous {
            tracing::info!(
                release_id = %owner_public.hyphenated(),
                title = %local.title,
                artist = %local.artist,
                "bypassing stale non-local ambiguous identity cache to query local MusicBrainz mirror"
            );
        } else {
            tracing::info!(
                release_id = %owner_public.hyphenated(),
                title = %local.title,
                artist = %local.artist,
                release_mbid = cached.as_ref().and_then(|id| id.release_mbid.as_deref()).unwrap_or("none"),
                group_mbid = cached.as_ref().and_then(|id| id.release_group_mbid.as_deref()).unwrap_or("none"),
                evidence = cached.as_ref().and_then(|id| id.evidence.as_deref()).unwrap_or("none"),
                "artwork release identity resolved from cache"
            );
            return (cached, None);
        }
    }
    if let Some(artist_mbid) = local.artist_mbid.as_deref()
        && let Some(mb_pool) = mb_pool.as_ref()
    {
        match crate::musicbrainz_mirror::query::resolve_release_for_artist_mbid(
            mb_pool,
            artist_mbid,
            &local.title,
            local.tracks.len(),
            Some(local.year),
        )
        .await
        {
            Ok(Some(local_match))
                if !identity_rejected(
                    pool,
                    "musicbrainz",
                    &local_match.release_mbid,
                    "release",
                    owner_public,
                )
                .await
                .unwrap_or(false) =>
            {
                let evidence = format!(
                    "musicbrainz-local-release:corroborated title={:?} artist={:?} year={} tracks={} mbid={} group={}",
                    local_match.title,
                    local.artist,
                    local.year,
                    local.tracks.len(),
                    local_match.release_mbid,
                    local_match.release_group_mbid
                );
                tracing::info!(
                    release_id = %owner_public.hyphenated(),
                    title = %local.title,
                    artist_mbid = artist_mbid,
                    release_mbid = %local_match.release_mbid,
                    group_mbid = %local_match.release_group_mbid,
                    "artwork release identity matched in local MusicBrainz mirror"
                );
                let identity = IdentityOverrides {
                    artist_mbid: Some(artist_mbid.to_owned()),
                    release_mbid: Some(local_match.release_mbid),
                    release_group_mbid: Some(local_match.release_group_mbid),
                    wikidata_qid: None,
                    evidence: Some(evidence.clone()),
                };
                save_resolution(
                    pool,
                    OwnerKind::Release,
                    owner_public,
                    &fingerprint,
                    &identity,
                    "proposed",
                    &evidence,
                )
                .await;
                return (Some(identity), None);
            }
            Ok(_) => {
                tracing::info!(
                    release_id = %owner_public.hyphenated(),
                    title = %local.title,
                    artist_mbid = artist_mbid,
                    tracks = local.tracks.len(),
                    year = local.year,
                    "local MusicBrainz mirror had no unambiguous match; falling back to remote resolver"
                );
            }
            Err(error) => {
                tracing::warn!(
                    release_id = %owner_public.hyphenated(),
                    title = %local.title,
                    error = %error,
                    "local MusicBrainz mirror query failed; falling back to remote resolver"
                );
            }
        }
    }
    let match_row = match resolve_release_match(pool, settings, &local, true).await {
        Ok(Some(value)) => value,
        Ok(None) => {
            let evidence = format!(
                "musicbrainz-release:unresolved title={:?} artist={:?} tracks={}",
                local.title,
                local.artist,
                local.tracks.len()
            );
            save_resolution(
                pool,
                OwnerKind::Release,
                owner_public,
                &fingerprint,
                &IdentityOverrides::default(),
                "ambiguous",
                &evidence,
            )
            .await;
            return (
                Some(IdentityOverrides {
                    evidence: Some(evidence),
                    ..IdentityOverrides::default()
                }),
                None,
            );
        }
        Err(ProviderOutcome::Deferred { retry_after_ms, .. }) => {
            return (None, Some(retry_after_ms));
        }
        Err(_) => return (None, None),
    };
    let candidate = &match_row.candidate;
    if identity_rejected(
        pool,
        "musicbrainz",
        &candidate.mbid,
        "release",
        owner_public,
    )
    .await
    .unwrap_or(false)
    {
        let evidence = format!("musicbrainz-release:rejected mbid={}", candidate.mbid);
        save_resolution(
            pool,
            OwnerKind::Release,
            owner_public,
            &fingerprint,
            &IdentityOverrides::default(),
            "ambiguous",
            &evidence,
        )
        .await;
        return (
            Some(IdentityOverrides {
                evidence: Some(evidence),
                ..IdentityOverrides::default()
            }),
            None,
        );
    }
    if let Some(source) = &source_identity
        && let Some(evidence) = release_source_conflict(candidate, source)
    {
        save_resolution(
            pool,
            OwnerKind::Release,
            owner_public,
            &fingerprint,
            &IdentityOverrides::default(),
            "ambiguous",
            &evidence,
        )
        .await;
        return (
            Some(IdentityOverrides {
                evidence: Some(evidence),
                ..IdentityOverrides::default()
            }),
            None,
        );
    }
    let evidence = format!(
        "musicbrainz-release:corroborated title={:?} artist={:?} year={} tracks={} mbid={} group={}",
        candidate.title,
        candidate.artist,
        local.year,
        local.tracks.len(),
        candidate.mbid,
        candidate.group_mbid.as_deref().unwrap_or("none")
    );
    let identity = IdentityOverrides {
        artist_mbid: candidate.artist_mbid.clone(),
        release_mbid: Some(candidate.mbid.clone()),
        release_group_mbid: candidate.group_mbid.clone(),
        wikidata_qid: None,
        evidence: Some(evidence.clone()),
    };
    save_resolution(
        pool,
        OwnerKind::Release,
        owner_public,
        &fingerprint,
        &identity,
        "proposed",
        &evidence,
    )
    .await;
    (Some(identity), None)
}

async fn resolve_missing_release_group(
    pool: &PgPool,
    settings: &ArtworkRemoteSettings,
    owner_public: Uuid,
    accepted_release_mbid: &str,
) -> (Option<IdentityOverrides>, Option<i64>) {
    let Some(mut local) = local_release_metadata(pool, owner_public)
        .await
        .ok()
        .flatten()
    else {
        return (None, None);
    };
    if local.artist_mbid.is_none() {
        let (artist_identity, artist_deferred) =
            resolve_artist_identities(pool, settings, local.artist_public_id, false).await;
        if let Some(retry_after_ms) = artist_deferred {
            return (None, Some(retry_after_ms));
        }
        if let Some(mbid) = artist_identity.and_then(|identity| identity.artist_mbid) {
            local.artist_mbid = Some(mbid);
        }
    }
    let fingerprint = release_identity_fingerprint(&local);
    if let Some(Some(identity)) =
        cached_resolution(pool, OwnerKind::Release, owner_public, &fingerprint).await
        && identity.release_group_mbid.is_some()
    {
        return (Some(identity), None);
    }
    let url = format!(
        "{}/release/{}?fmt=json",
        settings.base_url("musicbrainz").trim_end_matches('/'),
        accepted_release_mbid
    );
    let json = match musicbrainz_json(pool, settings, &url).await {
        Ok(json) => json,
        Err(ProviderOutcome::Deferred { retry_after_ms, .. }) => {
            return (None, Some(retry_after_ms));
        }
        Err(_) => return (None, None),
    };
    let Some(group) = json
        .pointer("/release-group/id")
        .and_then(Value::as_str)
        .and_then(canonical_mbid)
    else {
        return (None, None);
    };
    let evidence = format!(
        "musicbrainz-release-group:corroborated release={accepted_release_mbid} group={group}"
    );
    let identity = IdentityOverrides {
        release_group_mbid: Some(group),
        evidence: Some(evidence.clone()),
        ..IdentityOverrides::default()
    };
    save_resolution(
        pool,
        OwnerKind::Release,
        owner_public,
        &fingerprint,
        &identity,
        "proposed",
        &evidence,
    )
    .await;
    (Some(identity), None)
}

async fn source_artist_mbids(pool: &PgPool, artist_id: i64) -> Result<Vec<String>, sqlx::Error> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT DISTINCT ir.artist_mbid FROM artwork_identity_resolution ir \
         JOIN release r ON r.public_id = ir.owner_public_id AND ir.owner_kind = 'release' \
         WHERE r.main_artist_id = $1 AND r.retired_at IS NULL \
           AND ir.evidence LIKE 'source-musicbrainz:%' AND ir.expires_at > now() \
           AND ir.artist_mbid IS NOT NULL",
    )
    .bind(artist_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(value,)| value).collect())
}

#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn resolve_artist_identities(
    pool: &PgPool,
    settings: &ArtworkRemoteSettings,
    owner_public: Uuid,
    allow_review: bool,
) -> (Option<IdentityOverrides>, Option<i64>) {
    let Some((artist_id, artist_name)) = sqlx::query_as::<_, (i64, String)>(
        "SELECT id, display_name FROM artist WHERE public_id = $1 AND retired_at IS NULL",
    )
    .bind(owner_public)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten() else {
        return (None, None);
    };
    let accepted_artist = external_artist_id(pool, owner_public, "musicbrainz")
        .await
        .ok()
        .flatten();
    if let Some(accepted_artist) = accepted_artist {
        let accepted_qid = external_artist_id(pool, owner_public, "wikidata")
            .await
            .ok()
            .flatten();
        if accepted_qid.is_some() {
            return (None, None);
        }
        let qid = wikidata_qid(pool, settings, &accepted_artist, allow_review).await;
        return (
            Some(IdentityOverrides {
                artist_mbid: Some(accepted_artist.clone()),
                wikidata_qid: qid.clone(),
                evidence: Some(format!(
                    "musicbrainz-artist:accepted-mbid={} wikidata={}",
                    accepted_artist,
                    qid.as_deref().unwrap_or("none")
                )),
                ..IdentityOverrides::default()
            }),
            None,
        );
    }
    let source_artist_mbids = source_artist_mbids(pool, artist_id)
        .await
        .unwrap_or_default();
    let Ok(releases) = sqlx::query_as::<_, (i64, String, i16, String)>(
        "SELECT id, title, original_year, classification FROM release \
         WHERE main_artist_id = $1 AND retired_at IS NULL ORDER BY original_year, title LIMIT 4",
    )
    .bind(artist_id)
    .fetch_all(pool)
    .await
    else {
        return (None, None);
    };
    let mut local_releases = Vec::new();
    for (release_id, title, year, classification) in releases {
        if let Ok(tracks) = local_release_tracks(pool, release_id).await
            && !tracks.is_empty()
        {
            let (title_aliases, artist_aliases) =
                release_alias_metadata(pool, release_id, artist_id)
                    .await
                    .unwrap_or_default();
            local_releases.push(LocalReleaseMetadata {
                artist_public_id: owner_public,
                title,
                artist: artist_name.clone(),
                year,
                classification,
                tracks,
                artist_mbid: None,
                title_aliases,
                artist_aliases,
            });
        }
    }
    if local_releases.len() < 2 {
        return (None, None);
    }
    let mut fingerprint_parts = vec!["artist".to_owned(), artist_name.clone()];
    for release in &local_releases {
        fingerprint_parts.push(release.title.clone());
        fingerprint_parts.push(release.year.to_string());
        fingerprint_parts.extend(release.title_aliases.iter().cloned());
        fingerprint_parts.extend(release.artist_aliases.iter().cloned());
        fingerprint_parts.extend(release.tracks.iter().cloned());
    }
    let references: Vec<&str> = fingerprint_parts.iter().map(String::as_str).collect();
    let fingerprint = identity_fingerprint(&references);
    if let Some(cached) =
        cached_resolution(pool, OwnerKind::Artist, owner_public, &fingerprint).await
    {
        if let Some(identity) = &cached
            && let Some(resolved) = identity.artist_mbid.as_deref()
            && source_artist_mbids
                .iter()
                .any(|source| source.as_str() != resolved)
        {
            let evidence = format!(
                "musicbrainz-artist:conflict source={} resolved={resolved}",
                source_artist_mbids.join(",")
            );
            save_resolution(
                pool,
                OwnerKind::Artist,
                owner_public,
                &fingerprint,
                &IdentityOverrides::default(),
                "ambiguous",
                &evidence,
            )
            .await;
            return (
                Some(IdentityOverrides {
                    evidence: Some(evidence),
                    ..IdentityOverrides::default()
                }),
                None,
            );
        }
        return (cached, None);
    }
    let mut artist_mbids = Vec::new();
    let mut used = Vec::new();
    let mut deferred: Option<i64> = None;
    for release in local_releases.iter().take(3) {
        match resolve_release_match(pool, settings, release, false).await {
            Ok(Some(match_row)) => {
                if let Some(mbid) = match_row.candidate.artist_mbid.clone() {
                    if !artist_mbids.contains(&mbid) {
                        artist_mbids.push(mbid);
                    }
                    used.push(match_row.candidate.mbid);
                }
            }
            Err(ProviderOutcome::Deferred { retry_after_ms, .. }) => {
                deferred =
                    Some(deferred.map_or(retry_after_ms, |current| current.max(retry_after_ms)));
            }
            Ok(None) | Err(_) => {}
        }
    }
    if artist_mbids.len() != 1 || used.len() < 2 {
        if deferred.is_some() {
            return (None, deferred);
        }
        let evidence = format!(
            "musicbrainz-artist:unresolved name={:?} matching-releases={}",
            artist_name,
            used.len()
        );
        save_resolution(
            pool,
            OwnerKind::Artist,
            owner_public,
            &fingerprint,
            &IdentityOverrides::default(),
            "ambiguous",
            &evidence,
        )
        .await;
        return (
            Some(IdentityOverrides {
                evidence: Some(evidence),
                ..IdentityOverrides::default()
            }),
            None,
        );
    }
    let Some(artist_mbid) = artist_mbids.pop() else {
        return (None, None);
    };
    if identity_rejected(pool, "musicbrainz", &artist_mbid, "artist", owner_public)
        .await
        .unwrap_or(false)
    {
        let evidence = format!("musicbrainz-artist:rejected mbid={artist_mbid}");
        save_resolution(
            pool,
            OwnerKind::Artist,
            owner_public,
            &fingerprint,
            &IdentityOverrides::default(),
            "ambiguous",
            &evidence,
        )
        .await;
        return (
            Some(IdentityOverrides {
                evidence: Some(evidence),
                ..IdentityOverrides::default()
            }),
            None,
        );
    }
    if source_artist_mbids
        .iter()
        .any(|source| source.as_str() != artist_mbid)
    {
        let evidence = format!(
            "musicbrainz-artist:conflict source={} resolved={artist_mbid}",
            source_artist_mbids.join(",")
        );
        save_resolution(
            pool,
            OwnerKind::Artist,
            owner_public,
            &fingerprint,
            &IdentityOverrides::default(),
            "ambiguous",
            &evidence,
        )
        .await;
        return (
            Some(IdentityOverrides {
                evidence: Some(evidence),
                ..IdentityOverrides::default()
            }),
            None,
        );
    }
    let qid = wikidata_qid(pool, settings, &artist_mbid, allow_review).await;
    let evidence = format!(
        "musicbrainz-artist:corroborated name={:?} releases={} artist-mbid={} wikidata={}",
        artist_name,
        used.len(),
        artist_mbid,
        qid.as_deref().unwrap_or("none")
    );
    let identity = IdentityOverrides {
        artist_mbid: Some(artist_mbid),
        ..IdentityOverrides::default()
    };
    let identity = IdentityOverrides {
        wikidata_qid: qid,
        evidence: Some(evidence.clone()),
        ..identity
    };
    save_resolution(
        pool,
        OwnerKind::Artist,
        owner_public,
        &fingerprint,
        &identity,
        "proposed",
        &evidence,
    )
    .await;
    (Some(identity), None)
}

async fn cached_source_identity(
    pool: &PgPool,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    fingerprint: &str,
) -> Option<IdentityOverrides> {
    let kind = if owner_kind == OwnerKind::Artist {
        "artist"
    } else {
        "release"
    };
    let row =
        crate::store::artwork_identity::load(pool, kind, owner_public, fingerprint, unix_now_ms())
            .await
            .ok()
            .flatten()?;
    if !row.evidence.contains("source-musicbrainz:") {
        return None;
    }
    Some(IdentityOverrides {
        artist_mbid: row.artist_mbid,
        release_mbid: row.release_mbid,
        release_group_mbid: row.release_group_mbid,
        wikidata_qid: row.wikidata_qid,
        evidence: Some(row.evidence),
    })
}

async fn cached_release_identity(pool: &PgPool, owner_public: Uuid) -> Option<IdentityOverrides> {
    let local = local_release_metadata(pool, owner_public).await.ok()??;
    let fingerprint = release_identity_fingerprint(&local);
    match cached_resolution(pool, OwnerKind::Release, owner_public, &fingerprint).await {
        Some(Some(identity)) => Some(identity),
        _ => None,
    }
}

async fn cached_artist_identity(pool: &PgPool, owner_public: Uuid) -> Option<IdentityOverrides> {
    let (artist_id, artist_name): (i64, String) = sqlx::query_as(
        "SELECT id, display_name FROM artist WHERE public_id = $1 AND retired_at IS NULL",
    )
    .bind(owner_public)
    .fetch_optional(pool)
    .await
    .ok()??;
    let releases: Vec<(i64, String, i16, String)> = sqlx::query_as(
        "SELECT id, title, original_year, classification FROM release \
         WHERE main_artist_id = $1 AND retired_at IS NULL ORDER BY original_year, title LIMIT 4",
    )
    .bind(artist_id)
    .fetch_all(pool)
    .await
    .ok()?;
    let mut local_releases = Vec::new();
    for (release_id, title, year, classification) in releases {
        if let Ok(tracks) = local_release_tracks(pool, release_id).await
            && !tracks.is_empty()
        {
            let (title_aliases, artist_aliases) =
                release_alias_metadata(pool, release_id, artist_id)
                    .await
                    .ok()?;
            local_releases.push(LocalReleaseMetadata {
                artist_public_id: owner_public,
                title,
                artist: artist_name.clone(),
                year,
                classification,
                tracks,
                artist_mbid: None,
                title_aliases,
                artist_aliases,
            });
        }
    }
    if local_releases.len() < 2 {
        return None;
    }
    let mut fingerprint_parts = vec!["artist".to_owned(), artist_name];
    for release in &local_releases {
        fingerprint_parts.push(release.title.clone());
        fingerprint_parts.push(release.year.to_string());
        fingerprint_parts.extend(release.title_aliases.iter().cloned());
        fingerprint_parts.extend(release.artist_aliases.iter().cloned());
        fingerprint_parts.extend(release.tracks.iter().cloned());
    }
    let references: Vec<&str> = fingerprint_parts.iter().map(String::as_str).collect();
    let fingerprint = identity_fingerprint(&references);
    match cached_resolution(pool, OwnerKind::Artist, owner_public, &fingerprint).await {
        Some(Some(identity)) => Some(identity),
        _ => None,
    }
}

/// Resolve missing typed identity through `MusicBrainz` for this provider
/// operation only. Accepted canonical identifiers are never written. Evidence
/// is cached in `artwork_identity_resolution` with expiry and a metadata
/// fingerprint; no name-only single-result guess is accepted.
pub async fn resolve_identities(
    pool: &PgPool,
    settings: &ArtworkRemoteSettings,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    allow_review: bool,
) -> Option<IdentityOverrides> {
    resolve_identities_with_status(pool, settings, owner_kind, owner_public, allow_review)
        .await
        .0
}

/// Resolve identity and report whether a viable resolver was unavailable.
pub async fn resolve_identities_with_status(
    pool: &PgPool,
    settings: &ArtworkRemoteSettings,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    allow_review: bool,
) -> (Option<IdentityOverrides>, Option<i64>) {
    let mode = settings.mode("musicbrainz");
    let ready = if mode == ProviderMode::Automatic {
        settings.automatic_ready("musicbrainz")
    } else if mode == ProviderMode::ReviewRequired {
        allow_review && settings.review_ready("musicbrainz")
    } else {
        false
    };
    match owner_kind {
        OwnerKind::Release => {
            let accepted_release = external_release_id(pool, owner_public, "musicbrainz")
                .await
                .ok()
                .flatten();
            let has_release = accepted_release.is_some();
            let has_group = external_release_id(pool, owner_public, "musicbrainz_release_group")
                .await
                .ok()
                .flatten()
                .is_some();
            if let Some(release) = accepted_release.as_deref()
                && identity_rejected(pool, "musicbrainz", release, "release", owner_public)
                    .await
                    .unwrap_or(false)
            {
                return (None, None);
            }
            if has_release && has_group {
                return (None, None);
            }
            if has_release {
                if let Some(cached) = cached_release_identity(pool, owner_public).await
                    && cached.release_group_mbid.is_some()
                    && accepted_release.as_deref().is_some_and(|release| {
                        cached.evidence.as_deref().is_some_and(|evidence| {
                            evidence.contains(&format!("release={release}"))
                        })
                    })
                {
                    return (Some(cached), None);
                }
                if !ready {
                    return (None, None);
                }
                let Some(release) = accepted_release.as_deref() else {
                    return (None, None);
                };
                return resolve_missing_release_group(pool, settings, owner_public, release).await;
            }
            if has_group {
                return (None, None);
            }
            if !ready {
                // No accepted id exists; local source/resolver evidence may still
                // be usable without a MusicBrainz request.
                return (cached_release_identity(pool, owner_public).await, None);
            }
            resolve_release_identities(pool, settings, owner_public).await
        }
        OwnerKind::Artist => {
            let accepted_artist = external_artist_id(pool, owner_public, "musicbrainz")
                .await
                .ok()
                .flatten();
            let has_qid = external_artist_id(pool, owner_public, "wikidata")
                .await
                .ok()
                .flatten()
                .is_some();
            let has_artist = accepted_artist.is_some();
            if let Some(artist) = accepted_artist.as_deref()
                && identity_rejected(pool, "musicbrainz", artist, "artist", owner_public)
                    .await
                    .unwrap_or(false)
            {
                return (None, None);
            }
            if has_artist || has_qid {
                if let Some(cached) = cached_artist_identity(pool, owner_public).await
                    && (cached.artist_mbid.is_some() || cached.wikidata_qid.is_some())
                    && accepted_artist
                        .as_deref()
                        .is_none_or(|accepted| cached.artist_mbid.as_deref() == Some(accepted))
                {
                    return (Some(cached), None);
                }
                if !ready {
                    return (None, None);
                }
                return resolve_artist_identities(pool, settings, owner_public, allow_review).await;
            }
            if !ready {
                // No accepted id exists; cached source/resolver evidence remains
                // usable when the resolver itself is disabled or not ready.
                return (cached_artist_identity(pool, owner_public).await, None);
            }
            resolve_artist_identities(pool, settings, owner_public, allow_review).await
        }
        _ => (None, None),
    }
}

async fn ensure_release_group_edition_allowed(
    pool: &PgPool,
    owner_public: Uuid,
) -> Result<(), ProviderOutcome> {
    let edition: Option<(String, String, bool)> = sqlx::query_as(
        "SELECT r.release_kind, r.classification, \
           EXISTS (SELECT 1 FROM release_membership rm \
             WHERE rm.release_id = r.id AND rm.source_edition IS NOT NULL \
               AND btrim(rm.source_edition) <> '') \
         FROM release r WHERE r.public_id = $1 AND r.retired_at IS NULL",
    )
    .bind(owner_public)
    .fetch_optional(pool)
    .await
    .map_err(|_| ProviderOutcome::Failed("provider.identity_read"))?;
    let allowed = edition.is_none_or(|(kind, classification, has_edition)| {
        kind == "real" && classification == "studio" && !has_edition
    });
    if allowed {
        Ok(())
    } else {
        Err(ProviderOutcome::NoIdentity(
            "identity.release_group_edition",
        ))
    }
}

/// Search one provider for candidates. Identity evidence is required; a name
/// alone never calls a provider that expects an external id.
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn search_one_provider(
    pool: &PgPool,
    settings: &ArtworkRemoteSettings,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    purpose: ArtworkPurpose,
    provider: &str,
    identity: &IdentityOverrides,
) -> ProviderOutcome {
    let user_agent = "Melodee-Artwork/1.0 (artwork discovery; contact: operator)";
    match provider {
        "cover_art_archive" | "cover_art_archive_group" => {
            let namespace = if provider == "cover_art_archive" {
                "musicbrainz"
            } else {
                "musicbrainz_release_group"
            };
            let mbid = if let Some(id) = if provider == "cover_art_archive" {
                identity.release_mbid.as_deref()
            } else {
                identity.release_group_mbid.as_deref()
            } {
                id.to_owned()
            } else {
                match external_release_id(pool, owner_public, namespace).await {
                    Ok(Some(value)) => value,
                    Ok(None) => return ProviderOutcome::NoIdentity("identity.release_missing"),
                    Err(_) => return ProviderOutcome::Failed("provider.identity_read"),
                }
            };
            if provider == "cover_art_archive_group"
                && let Err(outcome) = ensure_release_group_edition_allowed(pool, owner_public).await
            {
                return outcome;
            }
            let path = if provider == "cover_art_archive" {
                format!("/release/{mbid}")
            } else {
                format!("/release-group/{mbid}")
            };
            let url = format!(
                "{}{path}",
                settings.base_url(provider).trim_end_matches('/')
            );
            let json = match fetch_json(pool, settings, &url, user_agent, &[], true).await {
                Ok(json) => json,
                Err(outcome) => return outcome,
            };
            let Some(images) = json.get("images").and_then(Value::as_array) else {
                return ProviderOutcome::Failed("provider.invalid_payload");
            };
            let mut candidates = Vec::new();
            for image in images {
                let is_front = image.get("front").and_then(Value::as_bool).unwrap_or(false)
                    || image
                        .get("types")
                        .and_then(Value::as_array)
                        .is_some_and(|types| {
                            types.iter().any(|kind| kind.as_str() == Some("Front"))
                        });
                if !is_front {
                    continue;
                }
                let Some(raw_image_url) = value_str(image, "/image") else {
                    continue;
                };
                // Cover Art Archive JSON returns `http://coverartarchive.org/...`
                // URLs; upgrade known CAA/IA origins to HTTPS for safe fetching.
                let image_url =
                    if let Some(rest) = raw_image_url.strip_prefix("http://coverartarchive.org/") {
                        format!("https://coverartarchive.org/{rest}")
                    } else if let Some(rest) = raw_image_url.strip_prefix("http://archive.org/") {
                        format!("https://archive.org/{rest}")
                    } else {
                        raw_image_url.to_owned()
                    };
                // Cover Art Archive returns `id` as a JSON integer (or string in
                // some fixtures); accept both so valid front covers are not dropped.
                let Some(image_id) = image.get("id").and_then(|val| {
                    val.as_str()
                        .map(str::to_owned)
                        .or_else(|| val.as_i64().map(|n| n.to_string()))
                        .or_else(|| val.as_u64().map(|n| n.to_string()))
                }) else {
                    continue;
                };
                let expected =
                    image
                        .get("thumbnails")
                        .and_then(Value::as_object)
                        .and_then(|thumbnails| {
                            thumbnails
                                .keys()
                                .filter_map(|size| size.parse::<u32>().ok())
                                .max()
                        });
                candidates.push(ProviderCandidate {
                    provider: provider.to_owned(),
                    url: image_url,
                    provider_image_id: Some(image_id),
                    entity_kind: if provider == "cover_art_archive" {
                        "release"
                    } else {
                        "release_group"
                    },
                    external_id: mbid.clone(),
                    attribution: Some("Cover Art Archive / MusicBrainz".to_owned()),
                    evidence: format!("verified-{namespace}"),
                    confidence: "verified",
                    expected_width: expected,
                    expected_height: expected,
                });
            }
            if candidates.is_empty() {
                ProviderOutcome::NoMatch
            } else {
                ProviderOutcome::Found(candidates)
            }
        }
        "fanart" => {
            if settings.fanart_key.is_none() {
                return ProviderOutcome::NotReady("provider.missing_credential");
            }
            let (id, entity_kind, path) = match owner_kind {
                OwnerKind::Artist => {
                    let id = if let Some(id) = identity.artist_mbid.as_deref() {
                        id.to_owned()
                    } else {
                        match external_artist_id(pool, owner_public, "musicbrainz").await {
                            Ok(Some(value)) => value,
                            Ok(None) => {
                                return ProviderOutcome::NoIdentity("identity.artist_missing");
                            }
                            Err(_) => {
                                return ProviderOutcome::Failed("provider.identity_read");
                            }
                        }
                    };
                    (id.clone(), "artist", format!("/music/{id}"))
                }
                OwnerKind::Release => {
                    // Presence confirms the Release has a main Artist; the
                    // provider request itself uses the Release-group identity.
                    let Some(_artist) = (match owner_artist_id(pool, owner_public).await {
                        Ok(value) => value,
                        Err(_) => return ProviderOutcome::Failed("provider.identity_read"),
                    }) else {
                        return ProviderOutcome::NoIdentity("identity.artist_missing");
                    };
                    let id = if let Some(id) = identity.release_group_mbid.as_deref() {
                        id.to_owned()
                    } else {
                        match external_release_id(pool, owner_public, "musicbrainz_release_group")
                            .await
                        {
                            Ok(Some(value)) => value,
                            Ok(None) => {
                                return ProviderOutcome::NoIdentity(
                                    "identity.release_group_missing",
                                );
                            }
                            Err(_) => {
                                return ProviderOutcome::Failed("provider.identity_read");
                            }
                        }
                    };
                    if let Err(outcome) =
                        ensure_release_group_edition_allowed(pool, owner_public).await
                    {
                        return outcome;
                    }
                    (id.clone(), "release_group", format!("/music/albums/{id}"))
                }
                _ => return ProviderOutcome::NoIdentity("identity.unsupported_owner"),
            };
            let key = settings
                .fanart_key
                .as_ref()
                .map_or("", ProviderSecret::expose);
            let url = format!(
                "{}{path}?api_key={}",
                settings.base_url("fanart").trim_end_matches('/'),
                key
            );
            let json = match fetch_json(
                pool,
                settings,
                &url,
                user_agent,
                &[("api-key".to_owned(), key.to_owned())],
                false,
            )
            .await
            {
                Ok(json) => json,
                Err(outcome) => return outcome,
            };
            let field = match purpose {
                ArtworkPurpose::Front => "albumcover",
                ArtworkPurpose::ArtistPortrait => "artistthumb",
                ArtworkPurpose::ArtistLogo => "hdmusiclogo",
                _ => return ProviderOutcome::NoMatch,
            };
            let mut candidates = Vec::new();
            for entry in json
                .get(field)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(image_url) = value_str(entry, "/url") else {
                    continue;
                };
                let id_text = value_str(entry, "/id").map(str::to_owned);
                candidates.push(ProviderCandidate {
                    provider: "fanart".to_owned(),
                    url: image_url.to_owned(),
                    provider_image_id: id_text,
                    entity_kind,
                    external_id: id.clone(),
                    attribution: Some("fanart.tv".to_owned()),
                    evidence: format!("verified-{entity_kind}"),
                    confidence: "verified",
                    expected_width: None,
                    expected_height: None,
                });
            }
            if candidates.is_empty() && purpose == ArtworkPurpose::ArtistLogo {
                for entry in json
                    .get("musiclogo")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let Some(image_url) = value_str(entry, "/url") else {
                        continue;
                    };
                    candidates.push(ProviderCandidate {
                        provider: "fanart".to_owned(),
                        url: image_url.to_owned(),
                        provider_image_id: value_str(entry, "/id").map(str::to_owned),
                        entity_kind,
                        external_id: id.clone(),
                        attribution: Some("fanart.tv".to_owned()),
                        evidence: format!("verified-{entity_kind}"),
                        confidence: "verified",
                        expected_width: None,
                        expected_height: None,
                    });
                }
            }
            if candidates.is_empty() {
                ProviderOutcome::NoMatch
            } else {
                ProviderOutcome::Found(candidates)
            }
        }
        "theaudiodb" => {
            if settings.audiodb_key.is_none() {
                return ProviderOutcome::NotReady("provider.missing_credential");
            }
            let (id, entity_kind, path) = match owner_kind {
                OwnerKind::Artist => {
                    let id = if let Some(id) = identity.artist_mbid.as_deref() {
                        id.to_owned()
                    } else {
                        match external_artist_id(pool, owner_public, "musicbrainz").await {
                            Ok(Some(value)) => value,
                            Ok(None) => {
                                return ProviderOutcome::NoIdentity("identity.artist_missing");
                            }
                            Err(_) => {
                                return ProviderOutcome::Failed("provider.identity_read");
                            }
                        }
                    };
                    (id.clone(), "artist", format!("/artist-mb.php?i={id}"))
                }
                OwnerKind::Release => {
                    let id = if let Some(id) = identity.release_group_mbid.as_deref() {
                        id.to_owned()
                    } else {
                        match external_release_id(pool, owner_public, "musicbrainz_release_group")
                            .await
                        {
                            Ok(Some(value)) => value,
                            Ok(None) => {
                                return ProviderOutcome::NoIdentity(
                                    "identity.release_group_missing",
                                );
                            }
                            Err(_) => {
                                return ProviderOutcome::Failed("provider.identity_read");
                            }
                        }
                    };
                    if let Err(outcome) =
                        ensure_release_group_edition_allowed(pool, owner_public).await
                    {
                        return outcome;
                    }
                    (id.clone(), "release_group", format!("/album-mb.php?i={id}"))
                }
                _ => return ProviderOutcome::NoIdentity("identity.unsupported_owner"),
            };
            let key = settings
                .audiodb_key
                .as_ref()
                .map_or("", ProviderSecret::expose);
            let url = format!(
                "{}/{}{}",
                settings.base_url("theaudiodb").trim_end_matches('/'),
                key,
                path
            );
            let json = match fetch_json(pool, settings, &url, user_agent, &[], false).await {
                Ok(json) => json,
                Err(outcome) => return outcome,
            };
            let list_key = if owner_kind == OwnerKind::Artist {
                "artists"
            } else {
                "album"
            };
            let field = match purpose {
                ArtworkPurpose::Front => "strAlbumThumb",
                ArtworkPurpose::ArtistPortrait => "strArtistThumb",
                ArtworkPurpose::ArtistLogo => "strArtistLogo",
                _ => return ProviderOutcome::NoMatch,
            };
            let mut candidates = Vec::new();
            for entry in json
                .get(list_key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(image_url) = value_str(entry, &format!("/{field}")) else {
                    continue;
                };
                candidates.push(ProviderCandidate {
                    provider: "theaudiodb".to_owned(),
                    url: image_url.to_owned(),
                    provider_image_id: None,
                    entity_kind,
                    external_id: id.clone(),
                    attribution: Some("TheAudioDB".to_owned()),
                    evidence: format!("verified-{entity_kind}"),
                    confidence: "verified",
                    expected_width: None,
                    expected_height: None,
                });
            }
            if candidates.is_empty() {
                ProviderOutcome::NoMatch
            } else {
                ProviderOutcome::Found(candidates)
            }
        }
        "wikimedia" => {
            if settings.wikidata_query_mode() == ProviderMode::Disabled {
                return ProviderOutcome::NoIdentity("identity.wikidata_disabled");
            }
            if owner_kind != OwnerKind::Artist || purpose != ArtworkPurpose::ArtistPortrait {
                return ProviderOutcome::NoMatch;
            }
            let qid = if let Some(id) = identity.wikidata_qid.as_deref() {
                id.to_owned()
            } else {
                match external_artist_id(pool, owner_public, "wikidata").await {
                    Ok(Some(value)) => value,
                    Ok(None) => return ProviderOutcome::NoIdentity("identity.wikidata_missing"),
                    Err(_) => return ProviderOutcome::Failed("provider.identity_read"),
                }
            };
            let entity_url = format!(
                "{}?action=wbgetentities&ids={qid}&props=claims&format=json",
                settings.base_url("wikidata")
            );
            let entity = match fetch_json(pool, settings, &entity_url, user_agent, &[], false).await
            {
                Ok(json) => json,
                Err(outcome) => return outcome,
            };
            let Some(filename) = entity
                .pointer(&format!(
                    "/entities/{qid}/claims/P18/0/mainsnak/datavalue/value"
                ))
                .and_then(Value::as_str)
            else {
                return ProviderOutcome::NoMatch;
            };
            let commons_url = format!(
                "{}?action=query&titles=File%3A{}&prop=imageinfo&iiprop=url%7Cextmetadata&format=json",
                settings.base_url("wikimedia"),
                urlencoding(filename)
            );
            let commons =
                match fetch_json(pool, settings, &commons_url, user_agent, &[], false).await {
                    Ok(json) => json,
                    Err(outcome) => return outcome,
                };
            let Some(page) = commons
                .pointer("/query/pages")
                .and_then(Value::as_object)
                .and_then(|pages| pages.values().next())
            else {
                return ProviderOutcome::NoMatch;
            };
            let Some(info) = page.pointer("/imageinfo/0") else {
                return ProviderOutcome::NoMatch;
            };
            let Some(image_url) = info.get("url").and_then(Value::as_str) else {
                return ProviderOutcome::NoMatch;
            };
            let Some(license) = info
                .pointer("/extmetadata/LicenseShortName/value")
                .and_then(Value::as_str)
                .map(strip_html)
                .filter(|license| commons_license_allowed(license))
            else {
                return ProviderOutcome::NoMatch;
            };
            let artist = info
                .pointer("/extmetadata/Artist/value")
                .and_then(Value::as_str)
                .map(strip_html);
            let credit = info
                .pointer("/extmetadata/Credit/value")
                .and_then(Value::as_str)
                .map(strip_html);
            let author = artist.or(credit);
            let attribution = match author {
                Some(author) if !author.trim().is_empty() => {
                    format!("Wikimedia Commons: {author} · {license}")
                }
                _ => format!("Wikimedia Commons: {license}"),
            };
            ProviderOutcome::Found(vec![ProviderCandidate {
                provider: "wikimedia".to_owned(),
                url: image_url.to_owned(),
                provider_image_id: Some(filename.to_owned()),
                entity_kind: "artist",
                external_id: qid,
                attribution: Some(attribution),
                evidence: format!("verified-wikidata-p18:license={license}"),
                confidence: "verified",
                expected_width: None,
                expected_height: None,
            }])
        }
        "brave" => {
            let Some(key) = settings.brave_key.as_ref() else {
                return ProviderOutcome::NotReady("provider.missing_credential");
            };
            if settings.brave_daily_requests == 0 {
                return ProviderOutcome::NotReady("provider.no_paid_allowance");
            }
            let (artist, title) = match owner_kind {
                OwnerKind::Artist => {
                    let row: Option<(String,)> = match sqlx::query_as(
                        "SELECT display_name FROM artist WHERE public_id = $1 \
                           AND retired_at IS NULL",
                    )
                    .bind(owner_public)
                    .fetch_optional(pool)
                    .await
                    {
                        Ok(row) => row,
                        Err(_) => return ProviderOutcome::Failed("provider.identity_read"),
                    };
                    match row {
                        Some((name,)) => (name, None),
                        None => return ProviderOutcome::NoIdentity("identity.artist_missing"),
                    }
                }
                OwnerKind::Release => {
                    let row: Option<(String, String)> = match sqlx::query_as(
                        "SELECT r.title, a.display_name FROM release r \
                         JOIN artist a ON a.id = r.main_artist_id \
                         WHERE r.public_id = $1 AND r.retired_at IS NULL",
                    )
                    .bind(owner_public)
                    .fetch_optional(pool)
                    .await
                    {
                        Ok(row) => row,
                        Err(_) => return ProviderOutcome::Failed("provider.identity_read"),
                    };
                    match row {
                        Some((title, artist)) => (artist, Some(title)),
                        None => return ProviderOutcome::NoIdentity("identity.release_missing"),
                    }
                }
                _ => return ProviderOutcome::NoIdentity("identity.unsupported_owner"),
            };
            let suffix = match purpose {
                ArtworkPurpose::Front => "album cover",
                ArtworkPurpose::ArtistPortrait => "artist portrait",
                ArtworkPurpose::ArtistLogo => "logo",
                _ => return ProviderOutcome::NoMatch,
            };
            let query = match title.as_deref() {
                Some(title) => format!("{artist} {title} {suffix}"),
                None => format!("{artist} {suffix}"),
            };
            let url = format!(
                "{}?q={}&count={}&safesearch=strict",
                settings.base_url("brave"),
                urlencoding(&query),
                settings.max_candidates.max(1),
            );
            let headers = [("X-Subscription-Token".to_owned(), key.expose().to_owned())];
            let json = match fetch_json(pool, settings, &url, user_agent, &headers, false).await {
                Ok(json) => json,
                Err(outcome) => return outcome,
            };
            let mut candidates = Vec::new();
            for result in json
                .get("results")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(image_url) = value_str(result, "/properties/url")
                    .or_else(|| value_str(result, "/thumbnail/src"))
                else {
                    continue;
                };
                let source = value_str(result, "/source").unwrap_or("web");
                let title = value_str(result, "/title").unwrap_or("untitled result");
                candidates.push(ProviderCandidate {
                    provider: "brave".to_owned(),
                    url: image_url.to_owned(),
                    provider_image_id: None,
                    entity_kind: if owner_kind == OwnerKind::Artist {
                        "artist"
                    } else {
                        "release"
                    },
                    external_id: "brave-review".to_owned(),
                    attribution: Some(format!(
                        "{source} via Brave Image Search — verify reuse rights"
                    )),
                    evidence: format!("brave-review query={query:?} title={title:?}"),
                    confidence: "review",
                    expected_width: None,
                    expected_height: None,
                });
            }
            if candidates.is_empty() {
                ProviderOutcome::NoMatch
            } else {
                ProviderOutcome::Found(candidates)
            }
        }
        _ => ProviderOutcome::NotReady("provider.unknown"),
    }
}

fn commons_license_allowed(license: &str) -> bool {
    let lower = license.to_ascii_lowercase();
    let mut has_free =
        lower.contains("cc0") || lower.contains("public domain") || lower.contains("cc by");
    let mut has_restriction = false;
    for token in lower.split(|character: char| !character.is_ascii_alphanumeric()) {
        if token == "nc" || token == "nd" {
            has_restriction = true;
            break;
        }
    }
    has_free &= !has_restriction;
    has_free
}

fn strip_html(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut in_tag = false;
    for character in value.chars() {
        match character {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(character),
            _ => {}
        }
    }
    out.trim().chars().take(300).collect()
}

fn urlencoding(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push('%');
            let _ = write!(out, "{byte:02X}");
        }
    }
    out
}

/// Search one provider with explicit transient identity evidence.
pub async fn search_one_with_identity(
    pool: &PgPool,
    settings: &ArtworkRemoteSettings,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    purpose: ArtworkPurpose,
    provider: &str,
    identity: &IdentityOverrides,
) -> ProviderOutcome {
    let mut filtered = identity.clone();
    match owner_kind {
        OwnerKind::Release => {
            if let Some(value) = filtered.release_mbid.as_deref()
                && identity_rejected(pool, "musicbrainz", value, "release", owner_public)
                    .await
                    .unwrap_or(false)
            {
                filtered.release_mbid = None;
            }
            if let Some(value) = filtered.release_group_mbid.as_deref()
                && (identity_rejected(
                    pool,
                    "musicbrainz_release_group",
                    value,
                    "release",
                    owner_public,
                )
                .await
                .unwrap_or(false)
                    || identity_rejected(pool, "musicbrainz", value, "release", owner_public)
                        .await
                        .unwrap_or(false))
            {
                filtered.release_group_mbid = None;
            }
        }
        OwnerKind::Artist => {
            if let Some(value) = filtered.artist_mbid.as_deref()
                && identity_rejected(pool, "musicbrainz", value, "artist", owner_public)
                    .await
                    .unwrap_or(false)
            {
                filtered.artist_mbid = None;
            }
            if let Some(value) = filtered.wikidata_qid.as_deref()
                && identity_rejected(pool, "wikidata", value, "artist", owner_public)
                    .await
                    .unwrap_or(false)
            {
                filtered.wikidata_qid = None;
            }
        }
        _ => {}
    }
    let mut outcome = search_one_provider(
        pool,
        settings,
        owner_kind,
        owner_public,
        purpose,
        provider,
        &filtered,
    )
    .await;
    if let ProviderOutcome::Found(candidates) = &mut outcome {
        for candidate in candidates {
            if let Some(evidence) = &identity.evidence {
                candidate.evidence = format!("{};identity={evidence}", candidate.evidence);
            }
        }
    }
    outcome
}

/// Search one provider without transient identity resolution.
pub async fn search_one(
    pool: &PgPool,
    settings: &ArtworkRemoteSettings,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    purpose: ArtworkPurpose,
    provider: &str,
) -> ProviderOutcome {
    search_one_with_identity(
        pool,
        settings,
        owner_kind,
        owner_public,
        purpose,
        provider,
        &IdentityOverrides::default(),
    )
    .await
}

/// Search ordered automatic providers for one owner and purpose.
///
/// Returns the first provider that yields at least one candidate reference. A
/// temporary provider failure continues to the next enabled provider. The
/// caller then downloads and validates candidates sequentially.
pub async fn search_automatic(
    pool: &PgPool,
    settings: &ArtworkRemoteSettings,
    owner_kind: OwnerKind,
    owner_public: Uuid,
    purpose: ArtworkPurpose,
) -> ProviderOutcome {
    let mut deferred: Option<ProviderOutcome> = None;
    let mut no_identity = false;
    for (provider, mode) in settings.ordered_for(purpose) {
        if mode != ProviderMode::Automatic || !settings.automatic_ready(provider) {
            continue;
        }
        if provider == "brave" {
            continue;
        }
        match search_one(pool, settings, owner_kind, owner_public, purpose, provider).await {
            ProviderOutcome::Found(candidates) => return ProviderOutcome::Found(candidates),
            ProviderOutcome::Deferred {
                code,
                retry_after_ms,
            } => {
                deferred = Some(ProviderOutcome::Deferred {
                    code,
                    retry_after_ms,
                });
            }
            ProviderOutcome::NotReady(reason) => {
                if reason == "provider.review_only" {
                    continue;
                }
                deferred = Some(ProviderOutcome::NotReady(reason));
            }
            ProviderOutcome::NoIdentity(reason) => {
                no_identity = true;
                let _ = reason;
            }
            ProviderOutcome::NoMatch | ProviderOutcome::Failed(_) => {}
        }
    }
    if let Some(outcome) = deferred {
        return outcome;
    }
    if no_identity {
        ProviderOutcome::NoIdentity("identity.required")
    } else {
        ProviderOutcome::NoMatch
    }
}

/// Safe candidate-download failure with an optional provider retry delay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateDownloadError {
    /// Stable reason code.
    pub code: &'static str,
    /// Human-readable explanation when validation or fetch rejected the candidate.
    pub detail: Option<String>,
    /// Provider-requested delay, when supplied.
    pub retry_after_ms: Option<i64>,
}

fn candidate_download_error(
    error: &provider_artwork::ProviderArtworkError,
) -> CandidateDownloadError {
    use provider_artwork::ProviderArtworkError as Provider;
    let (code, detail, retry_after_ms) = match error {
        Provider::Status(404) => (
            "provider.candidate_missing",
            Some("candidate image returned 404 Not Found".to_owned()),
            None,
        ),
        Provider::StatusWithRetry(429, delay) => (
            "provider.candidate_rate_limited",
            None,
            Some(i64::try_from(*delay).unwrap_or(i64::MAX)),
        ),
        Provider::StatusWithRetry(500..=599, delay) => (
            "provider.candidate_unavailable",
            None,
            Some(i64::try_from(*delay).unwrap_or(i64::MAX)),
        ),
        Provider::StatusWithRetry(_, _) | Provider::Fetch(_) => {
            ("provider.candidate_fetch", None, None)
        }
        Provider::TooLarge => (
            "provider.candidate_too_large",
            Some("candidate image exceeds maximum allowed size".to_owned()),
            None,
        ),
        Provider::ContentType => (
            "provider.candidate_type",
            Some("unsupported media type (expected JPEG, PNG or WebP)".to_owned()),
            None,
        ),
        _ => ("provider.candidate_invalid", None, None),
    };
    CandidateDownloadError {
        code,
        detail,
        retry_after_ms,
    }
}

fn provider_destination_allowed(provider: &str, url: &str) -> bool {
    let Some(host) = Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_ascii_lowercase))
    else {
        return false;
    };
    let suffixes: &[&str] = match provider {
        "cover_art_archive" | "cover_art_archive_group" => &["coverartarchive.org", "archive.org"],
        "fanart" => &["fanart.tv"],
        "theaudiodb" => &["theaudiodb.com"],
        "wikimedia" => &["wikimedia.org"],
        _ => return false,
    };
    suffixes
        .iter()
        .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
}

/// Download and validate one candidate image through the normal artwork
/// pipeline. The caller owns publication and the conditional check.
///
/// # Errors
/// Returns a safe reason code when the candidate is unavailable, too small,
/// the wrong aspect ratio, or invalid.
pub async fn download_candidate(
    pool: &PgPool,
    settings: &ArtworkRemoteSettings,
    candidate: &ProviderCandidate,
    min_width: u32,
    min_height: u32,
    max_aspect: f64,
) -> Result<(Vec<u8>, &'static str, PreparedImage), CandidateDownloadError> {
    let context = FetchContext {
        settings,
        user_agent: "Melodee-Artwork/1.0",
        headers: Vec::new(),
        timeout_secs: settings.timeout_secs,
        max_bytes: settings.max_artwork_bytes,
        content_type_prefix: "image/",
        allow_redirects: true,
        redirect_hosts: vec![
            "coverartarchive.org".to_owned(),
            "*.archive.org".to_owned(),
            "archive.org".to_owned(),
        ],
    };
    let host = Url::parse(&candidate.url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_owned))
        .unwrap_or_default();
    if settings.allowed_hosts.is_empty()
        && candidate.provider != "brave"
        && !provider_destination_allowed(&candidate.provider, &candidate.url)
    {
        return Err(CandidateDownloadError {
            code: "provider.candidate_destination",
            detail: Some("candidate image host is not allowed for this provider".to_owned()),
            retry_after_ms: None,
        });
    }
    let now = Timestamp::from_millis(u64::try_from(unix_now_ms()).unwrap_or(0));
    if !provider_circuit::allow(pool, &host, now)
        .await
        .unwrap_or(true)
    {
        return Err(CandidateDownloadError {
            code: "provider.candidate_circuit_open",
            detail: None,
            retry_after_ms: Some(300_000),
        });
    }
    let (bytes, media_type) =
        match provider_artwork::fetch_for_provider(&candidate.url, &context.policy()).await {
            Ok(value) => {
                let _ = provider_circuit::record_success(pool, &host).await;
                value
            }
            Err(error) => {
                tracing::warn!(
                    provider = %candidate.provider,
                    url = %candidate.url,
                    error = %error,
                    "artwork candidate download failed"
                );
                if matches!(
                    &error,
                    provider_artwork::ProviderArtworkError::Fetch(_)
                        | provider_artwork::ProviderArtworkError::Status(500..=599)
                        | provider_artwork::ProviderArtworkError::StatusWithRetry(500..=599, _)
                ) {
                    let _ = provider_circuit::record_failure(pool, &host, now).await;
                }
                return Err(candidate_download_error(&error));
            }
        };
    let (media_type, prepared) = prepare_candidate_image(
        candidate,
        bytes,
        &media_type,
        min_width,
        min_height,
        max_aspect,
    )
    .await?;
    Ok((prepared.original.clone(), media_type, prepared))
}

async fn prepare_candidate_image(
    candidate: &ProviderCandidate,
    bytes: Vec<u8>,
    raw_media_type: &str,
    min_width: u32,
    min_height: u32,
    max_aspect: f64,
) -> Result<(&'static str, PreparedImage), CandidateDownloadError> {
    let media_type = match raw_media_type {
        "image/jpeg" => "image/jpeg",
        "image/png" => "image/png",
        "image/webp" => "image/webp",
        other => {
            tracing::info!(
                provider = %candidate.provider,
                url = %candidate.url,
                media_type = %other,
                "artwork candidate rejected: unsupported media type"
            );
            return Err(CandidateDownloadError {
                code: "provider.candidate_type",
                detail: Some(format!(
                    "unsupported media type {other} (expected JPEG, PNG or WebP)"
                )),
                retry_after_ms: None,
            });
        }
    };
    let prepared = tokio::task::spawn_blocking(move || {
        crate::artwork::prepare_catalog_upload(&bytes, media_type)
    })
    .await
        .map_err(|_| CandidateDownloadError {
            code: "provider.candidate_prepare",
            detail: None,
            retry_after_ms: None,
        })?
        .map_err(|_| {
            tracing::info!(
                provider = %candidate.provider,
                url = %candidate.url,
                media_type,
                "artwork candidate rejected: image decode failed"
            );
            CandidateDownloadError {
                code: "provider.candidate_decode",
                detail: Some("image could not be decoded".to_owned()),
                retry_after_ms: None,
            }
        })?;
    validate_candidate_dimensions(candidate, &prepared, min_width, min_height, max_aspect)?;
    Ok((media_type, prepared))
}

fn validate_candidate_dimensions(
    candidate: &ProviderCandidate,
    prepared: &PreparedImage,
    min_width: u32,
    min_height: u32,
    max_aspect: f64,
) -> Result<(), CandidateDownloadError> {
    if prepared.width < min_width || prepared.height < min_height {
        let detail = format!(
            "{}×{} is below the minimum {}×{} required",
            prepared.width, prepared.height, min_width, min_height
        );
        tracing::info!(
            provider = %candidate.provider,
            url = %candidate.url,
            width = prepared.width,
            height = prepared.height,
            min_width,
            min_height,
            "artwork candidate rejected: below minimum dimensions"
        );
        return Err(CandidateDownloadError {
            code: "provider.candidate_below_minimum",
            detail: Some(detail),
            retry_after_ms: None,
        });
    }
    let ratio = f64::from(prepared.width) / f64::from(prepared.height.max(1));
    if ratio < 1.0 / max_aspect || ratio > max_aspect {
        let display_ratio = ratio.max(1.0 / ratio);
        let detail = format!(
            "{}×{} (aspect ratio {display_ratio:.2}:1) exceeds the maximum {max_aspect:.2}:1 ratio",
            prepared.width, prepared.height
        );
        tracing::info!(
            provider = %candidate.provider,
            url = %candidate.url,
            width = prepared.width,
            height = prepared.height,
            ratio,
            max_aspect,
            "artwork candidate rejected: aspect ratio out of range"
        );
        return Err(CandidateDownloadError {
            code: "provider.candidate_aspect",
            detail: Some(detail),
            retry_after_ms: None,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn vars(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
        entries
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn artist_coalescing_delay_is_read_from_environment() {
        let configured =
            ArtworkRemoteSettings::from_variables(&vars(&[(ENV_ARTIST_COALESCE_SECONDS, "45")]))
                .expect("coalescing delay");
        assert_eq!(configured.artist_coalesce_secs, 45);
    }

    #[test]
    fn artwork_max_bytes_defaults_to_50_mib_and_is_bounded() {
        let default = ArtworkRemoteSettings::default();
        assert_eq!(default.max_artwork_bytes, DEFAULT_ARTWORK_MAX_BYTES);
        assert_eq!(default.max_artwork_bytes, 52_428_800);

        let configured =
            ArtworkRemoteSettings::from_variables(&vars(&[(ENV_ARTWORK_MAX_BYTES, "1048576")]))
                .expect("configured maximum");
        assert_eq!(configured.max_artwork_bytes, 1_048_576);
        for (value, expected) in [("1", 1), ("536870912", 536_870_912)] {
            assert_eq!(
                ArtworkRemoteSettings::from_variables(&vars(&[(ENV_ARTWORK_MAX_BYTES, value)]))
                    .expect("boundary value")
                    .max_artwork_bytes,
                expected
            );
        }

        for value in ["0", "536870913", "-1", "", "50m"] {
            assert!(
                ArtworkRemoteSettings::from_variables(&vars(&[(ENV_ARTWORK_MAX_BYTES, value)]))
                    .is_err(),
                "{value:?} must be rejected"
            );
        }
    }

    #[test]
    fn provider_status_exposes_purposes_identifiers_and_effective_order() {
        let settings = ArtworkRemoteSettings {
            providers: vec![
                ("cover_art_archive".to_owned(), ProviderMode::Automatic),
                ("fanart".to_owned(), ProviderMode::Automatic),
                ("wikimedia".to_owned(), ProviderMode::Automatic),
            ],
            ..ArtworkRemoteSettings::default()
        };
        let statuses = settings.status();
        let cover_art = statuses
            .iter()
            .find(|status| status.id == "cover_art_archive")
            .expect("cover art status");
        assert_eq!(cover_art.purposes, vec!["front"]);
        assert_eq!(cover_art.required_identifiers, vec!["musicbrainz_release"]);
        let fanart = statuses
            .iter()
            .find(|status| status.id == "fanart")
            .expect("fanart status");
        assert!(fanart.purposes.contains(&"artist_portrait"));
        assert!(fanart.required_identifiers.contains(&"musicbrainz_artist"));
        let order: Vec<&str> = settings
            .ordered_for(ArtworkPurpose::Front)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(order, vec!["cover_art_archive", "fanart"]);
    }

    #[test]
    fn negative_cache_keys_track_provider_configuration() {
        let base = ArtworkRemoteSettings::default();
        let mut changed = base.clone();
        changed.max_candidates = 4;
        changed.max_artwork_bytes = base.max_artwork_bytes - 1;
        changed.quality.local_min_width = 301;
        changed.allowed_hosts.push("127.0.0.1".to_owned());
        assert_ne!(
            base.configuration_fingerprint(),
            changed.configuration_fingerprint()
        );
        assert_ne!(
            base.nightly_evidence_key(ArtworkPurpose::Front),
            changed.nightly_evidence_key(ArtworkPurpose::Front)
        );
        assert_ne!(
            base.nightly_evidence_prefix(ArtworkPurpose::Front),
            changed.nightly_evidence_prefix(ArtworkPurpose::Front)
        );
    }

    #[test]
    fn provider_concurrency_is_bounded() {
        let default = ArtworkRemoteSettings::default();
        assert_eq!(default.provider_concurrency, 1);
        let configured =
            ArtworkRemoteSettings::from_variables(&vars(&[(ENV_PROVIDER_CONCURRENCY, "4")]))
                .expect("concurrency");
        assert_eq!(configured.provider_concurrency, 4);
        assert!(
            ArtworkRemoteSettings::from_variables(&vars(&[(ENV_PROVIDER_CONCURRENCY, "0",)]))
                .is_err()
        );
    }

    #[test]
    fn wikidata_provider_is_configurable() {
        let settings =
            ArtworkRemoteSettings::from_variables(&vars(&[(ENV_PROVIDERS, "wikidata:automatic")]))
                .expect("wikidata provider");
        assert_eq!(settings.mode("wikidata"), ProviderMode::Automatic);
        assert!(
            settings
                .status()
                .iter()
                .any(|provider| provider.id == "wikidata")
        );
    }

    #[test]
    fn explicit_wikidata_mode_controls_qid_lookup() {
        let inherited = ArtworkRemoteSettings {
            providers: vec![("wikimedia".to_owned(), ProviderMode::Automatic)],
            ..ArtworkRemoteSettings::default()
        };
        assert_eq!(inherited.wikidata_query_mode(), ProviderMode::Automatic);
        let disabled = ArtworkRemoteSettings {
            providers: vec![
                ("wikimedia".to_owned(), ProviderMode::Automatic),
                ("wikidata".to_owned(), ProviderMode::Disabled),
            ],
            ..ArtworkRemoteSettings::default()
        };
        assert_eq!(disabled.wikidata_query_mode(), ProviderMode::Disabled);
    }

    #[test]
    fn automatic_candidates_stay_on_provider_destinations() {
        assert!(provider_destination_allowed(
            "cover_art_archive",
            "https://ia800.archive.org/cover.jpg"
        ));
        assert!(provider_destination_allowed(
            "cover_art_archive",
            "https://coverartarchive.org/release/x/front"
        ));
        assert!(provider_destination_allowed(
            "fanart",
            "https://assets.fanart.tv/fanart/x.jpg"
        ));
        assert!(provider_destination_allowed(
            "wikimedia",
            "https://upload.wikimedia.org/wikipedia/commons/x.jpg"
        ));
        assert!(!provider_destination_allowed(
            "cover_art_archive",
            "https://evil.example/x.jpg"
        ));
        assert!(!provider_destination_allowed(
            "fanart",
            "https://fanart.tv.evil.example/x.jpg"
        ));
    }

    #[test]
    fn providers_default_to_disabled_and_secrets_are_redacted() {
        let settings = ArtworkRemoteSettings::from_variables(&vars(&[])).expect("defaults");
        assert_eq!(settings.providers.len(), 0);
        assert_eq!(settings.mode("cover_art_archive"), ProviderMode::Disabled);
        assert!(settings.status().iter().all(|status| !status.ready));
        let secret = ProviderSecret::new("super-secret-key");
        let debug = format!("{secret:?}");
        assert!(!debug.contains("super-secret-key"));
        assert!(debug.contains("redacted"));
    }

    #[test]
    fn provider_order_modes_and_missing_credentials_are_reported() {
        let settings = ArtworkRemoteSettings::from_variables(&vars(&[
            (
                ENV_PROVIDERS,
                "cover_art_archive:automatic,theaudiodb:automatic,fanart:review",
            ),
            (ENV_DAILY_REQUESTS, "25"),
            (ENV_BRAVE_DAILY_REQUESTS, "0"),
        ]))
        .expect("valid configuration");
        assert_eq!(
            settings.ordered_for(ArtworkPurpose::Front),
            vec![
                ("cover_art_archive", ProviderMode::Automatic),
                ("theaudiodb", ProviderMode::Automatic),
                ("fanart", ProviderMode::ReviewRequired),
            ]
        );
        assert!(settings.automatic_ready("cover_art_archive"));
        assert!(!settings.automatic_ready("theaudiodb"));
        assert!(!settings.automatic_ready("fanart"));
        assert_eq!(settings.daily_requests, 25);
        let status = settings.status();
        let fanart = status
            .iter()
            .find(|item| item.id == "fanart")
            .expect("fanart status");
        assert_eq!(fanart.reason, "missing_credential");
        let audio = status
            .iter()
            .find(|item| item.id == "theaudiodb")
            .expect("audiodb status");
        assert_eq!(audio.reason, "missing_credential");
    }

    #[test]
    fn brave_is_review_only_and_requires_an_explicit_allowance() {
        assert!(
            ArtworkRemoteSettings::from_variables(&vars(&[(ENV_PROVIDERS, "brave:automatic")]))
                .is_err(),
            "Brave must never be configured for automatic publication"
        );
        let settings = ArtworkRemoteSettings::from_variables(&vars(&[
            (ENV_PROVIDERS, "brave:review_required"),
            (ENV_BRAVE_KEY, "test-key"),
            (ENV_BRAVE_DAILY_REQUESTS, "10"),
            (ENV_BRAVE_COST_MICROS, "2500"),
            (ENV_MAX_SPEND_MICROS, "5000"),
        ]))
        .expect("review configuration");
        assert!(settings.review_ready("brave"));
        assert!(!settings.automatic_ready("brave"));
        assert_eq!(settings.brave_cost_micros, 2500);
        assert_eq!(settings.max_spend_micros, 5000);
        let no_allowance = ArtworkRemoteSettings::from_variables(&vars(&[
            (ENV_PROVIDERS, "brave:review_required"),
            (ENV_BRAVE_KEY, "test-key"),
            (ENV_BRAVE_DAILY_REQUESTS, "0"),
        ]))
        .expect("no paid allowance");
        assert!(!no_allowance.review_ready("brave"));
        assert_eq!(
            no_allowance
                .status()
                .iter()
                .find(|status| status.id == "brave")
                .expect("brave status")
                .reason,
            "no_paid_allowance"
        );
    }

    #[test]
    fn automatic_image_availability_excludes_review_and_resolver_only_config() {
        assert!(!ArtworkRemoteSettings::default().automatic_image_available());
        let cover = ArtworkRemoteSettings::from_variables(&vars(&[(
            ENV_PROVIDERS,
            "cover_art_archive:automatic",
        )]))
        .expect("cover configuration");
        assert!(cover.automatic_image_available());
        let review = ArtworkRemoteSettings::from_variables(&vars(&[(
            ENV_PROVIDERS,
            "cover_art_archive:review_required",
        )]))
        .expect("review configuration");
        assert!(!review.automatic_image_available());
        let resolver = ArtworkRemoteSettings::from_variables(&vars(&[(
            ENV_PROVIDERS,
            "musicbrainz:automatic",
        )]))
        .expect("resolver configuration");
        assert!(!resolver.automatic_image_available());
    }

    #[test]
    fn musicbrainz_resolver_is_configured_separately_from_image_providers() {
        let settings = ArtworkRemoteSettings::from_variables(&vars(&[(
            ENV_PROVIDERS,
            "musicbrainz:automatic",
        )]))
        .expect("resolver configuration");
        assert!(settings.automatic_ready("musicbrainz"));
        assert!(
            !settings
                .ordered_for(ArtworkPurpose::Front)
                .iter()
                .any(|(provider, _)| *provider == "musicbrainz")
        );
        let status = settings
            .status()
            .into_iter()
            .find(|item| item.id == "musicbrainz")
            .expect("resolver status");
        assert!(status.ready);
        assert_eq!(status.reason, "ready");
        let review = ArtworkRemoteSettings::from_variables(&vars(&[(
            ENV_PROVIDERS,
            "musicbrainz:review_required",
        )]))
        .expect("review resolver");
        assert!(review.review_ready("musicbrainz"));
        assert!(!review.automatic_ready("musicbrainz"));
    }

    #[test]
    fn quality_floors_default_and_override_per_purpose_and_origin() {
        let defaults = ArtworkRemoteSettings::default().quality;
        assert_eq!(defaults.local_min_width, 300);
        assert_eq!(defaults.local_min_height, 300);
        assert_eq!(defaults.remote_release_width, 600);
        assert_eq!(defaults.remote_release_aspect_percent, 118);
        assert_eq!(defaults.remote_artist_portrait_width, 600);
        assert_eq!(defaults.remote_artist_portrait_aspect_percent, 160);
        assert_eq!(defaults.remote_artist_logo_width, 300);
        assert_eq!(defaults.remote_artist_logo_aspect_percent, 300);
        let parsed = ArtworkRemoteSettings::from_variables(&vars(&[
            (ENV_LOCAL_MIN_WIDTH, "512"),
            (ENV_LOCAL_MIN_HEIGHT, "384"),
            (ENV_REMOTE_RELEASE_MIN_WIDTH, "700"),
            (ENV_REMOTE_RELEASE_MIN_HEIGHT, "650"),
            (ENV_REMOTE_RELEASE_ASPECT_PERCENT, "125"),
            (ENV_REMOTE_ARTIST_PORTRAIT_MIN_WIDTH, "610"),
            (ENV_REMOTE_ARTIST_PORTRAIT_MIN_HEIGHT, "620"),
            (ENV_REMOTE_ARTIST_PORTRAIT_ASPECT_PERCENT, "170"),
            (ENV_REMOTE_ARTIST_LOGO_MIN_WIDTH, "320"),
            (ENV_REMOTE_ARTIST_LOGO_MIN_HEIGHT, "330"),
            (ENV_REMOTE_ARTIST_LOGO_ASPECT_PERCENT, "400"),
        ]))
        .expect("quality configuration");
        assert_eq!(parsed.quality.local_min_width, 512);
        assert_eq!(parsed.quality.local_min_height, 384);
        assert_eq!(parsed.quality.remote_release_width, 700);
        assert_eq!(parsed.quality.remote_release_height, 650);
        assert_eq!(parsed.quality.remote_release_aspect_percent, 125);
        assert_eq!(parsed.quality.remote_artist_portrait_width, 610);
        assert_eq!(parsed.quality.remote_artist_portrait_aspect_percent, 170);
        assert_eq!(parsed.quality.remote_artist_logo_width, 320);
        assert_eq!(parsed.quality.remote_artist_logo_aspect_percent, 400);
        assert!(
            ArtworkRemoteSettings::from_variables(&vars(&[(ENV_LOCAL_MIN_WIDTH, "0")])).is_err()
        );
    }

    #[test]
    fn accepted_identity_evidence_is_not_rechecked_as_proposed() {
        let accepted = IdentityOverrides {
            evidence: Some("musicbrainz-artist:accepted-mbid=fixture".to_owned()),
            ..IdentityOverrides::default()
        };
        assert!(accepted.publication_evidence().is_none());
        let proposed = IdentityOverrides {
            evidence: Some("musicbrainz:proposed".to_owned()),
            ..IdentityOverrides::default()
        };
        assert_eq!(
            proposed.publication_evidence(),
            Some("musicbrainz:proposed")
        );
    }

    #[test]
    fn candidate_retry_after_is_propagated() {
        let error = candidate_download_error(
            &provider_artwork::ProviderArtworkError::StatusWithRetry(429, 9_000),
        );
        assert_eq!(error.code, "provider.candidate_rate_limited");
        assert_eq!(error.retry_after_ms, Some(9_000));
    }

    #[test]
    fn provider_retry_after_delay_is_preserved() {
        match provider_error_outcome(&provider_artwork::ProviderArtworkError::StatusWithRetry(
            429, 7_000,
        )) {
            ProviderOutcome::Deferred {
                code,
                retry_after_ms,
            } => {
                assert_eq!(code, "provider.rate_limited");
                assert_eq!(retry_after_ms, 7_000);
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
    }

    #[test]
    fn invalid_provider_configuration_is_rejected() {
        assert!(
            ArtworkRemoteSettings::from_variables(&vars(&[(ENV_PROVIDERS, "unknown:automatic")]))
                .is_err()
        );
        assert!(
            ArtworkRemoteSettings::from_variables(&vars(&[(ENV_PROVIDERS, "cover_art_archive")]))
                .is_err()
        );
        assert!(
            ArtworkRemoteSettings::from_variables(&vars(&[(ENV_DAILY_REQUESTS, "-1")])).is_err()
        );
        assert!(
            ArtworkRemoteSettings::from_variables(&vars(&[(ENV_NIGHTLY_MINUTE, "2000")])).is_err()
        );
        assert!(
            ArtworkRemoteSettings::from_variables(&vars(&[(ENV_NIGHTLY_MAX_MINUTES, "0")]))
                .is_err()
        );
        assert!(
            ArtworkRemoteSettings::from_variables(&vars(&[(ENV_NIGHTLY_MAX_MINUTES, "121")]))
                .is_err()
        );
        assert!(
            ArtworkRemoteSettings::from_variables(&vars(&[(ENV_NIGHTLY_MAX_MINUTES, "120")]))
                .is_ok()
        );
        let settings =
            ArtworkRemoteSettings::from_variables(&vars(&[(ENV_NIGHTLY_MAX_MINUTES, "90")]))
                .expect("nightly max minutes");
        assert_eq!(settings.nightly_max_minutes, 90);
    }

    #[test]
    fn commons_license_requires_free_use() {
        assert!(commons_license_allowed("CC BY-SA 4.0"));
        assert!(commons_license_allowed("CC0"));
        assert!(commons_license_allowed("Public domain"));
        assert!(!commons_license_allowed("CC BY-NC 4.0"));
        assert!(!commons_license_allowed("CC BY-ND 4.0"));
        assert!(!commons_license_allowed("All rights reserved"));
    }

    #[test]
    fn provider_status_follows_configured_order() {
        let settings = ArtworkRemoteSettings {
            providers: vec![
                ("cover_art_archive".to_owned(), ProviderMode::Automatic),
                ("fanart".to_owned(), ProviderMode::ReviewRequired),
                ("musicbrainz".to_owned(), ProviderMode::Automatic),
            ],
            fanart_key: Some(ProviderSecret::new("fixture")),
            ..ArtworkRemoteSettings::default()
        };
        let status = settings.status();
        assert_eq!(status[0].id, "cover_art_archive");
        assert_eq!(status[1].id, "fanart");
        assert_eq!(status[2].id, "musicbrainz");
        assert!(status[1].ready);
        assert_eq!(status[1].mode, ProviderMode::ReviewRequired);
        let unlimited = ArtworkRemoteSettings {
            providers: vec![("cover_art_archive".to_owned(), ProviderMode::Automatic)],
            daily_requests: 0,
            ..ArtworkRemoteSettings::default()
        };
        let status = unlimited.status();
        assert!(status[0].ready);
        assert_eq!(status[0].reason, "ready");
    }

    #[test]
    fn source_musicbrainz_identity_requires_valid_ids_and_remains_proposed() {
        let root = std::env::temp_dir().join(format!(
            "melodee-source-identity-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(
            root.join("melodee-metadata.json"),
            r#"{"musicbrainzReleaseId":"11111111-1111-1111-1111-111111111111","musicbrainzArtistId":"22222222-2222-2222-2222-222222222222"}"#,
        )
        .expect("sidecar");
        let identity = source_musicbrainz_identity(&root).expect("identity");
        assert_eq!(
            identity.release_mbid.as_deref(),
            Some("11111111-1111-1111-1111-111111111111")
        );
        assert_eq!(
            identity.artist_mbid.as_deref(),
            Some("22222222-2222-2222-2222-222222222222")
        );
        assert!(
            identity
                .evidence
                .as_deref()
                .is_some_and(|evidence| evidence.contains("release=11111111"))
        );
        std::fs::write(
            root.join("melodee-metadata.json"),
            r#"{"musicbrainzReleaseId":"not-a-mbid"}"#,
        )
        .expect("invalid sidecar");
        assert!(source_musicbrainz_identity(&root).is_none());
        std::fs::write(
            root.join("melodee-metadata.json"),
            r#"{"musicbrainzRecordingId":"11111111-1111-1111-1111-111111111111"}"#,
        )
        .expect("unsupported sidecar");
        assert!(source_musicbrainz_identity(&root).is_none());
        let _ = std::fs::remove_dir_all(root);
    }
}
