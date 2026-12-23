//! Optional local `MusicBrainz` PostgreSQL mirror (ADR-0104).
//!
//! When `MELODEE_MUSICBRAINZ_DATABASE_URL` is configured, Melodee connects to a
//! separate logical PostgreSQL database (excluded from Melodee catalog backups)
//! populated from `MetaBrainz` full-export and Cover Art Archive dumps. Queries
//! run locally in sub-millisecond SQL against the `mb_live` schema.

pub mod download;
pub mod import;
pub mod query;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use serde::Serialize;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tokio::sync::OnceCell;
use unicode_normalization::UnicodeNormalization;

/// Environment variable pointing at the separate `melodee_musicbrainz` database.
pub const ENV_DATABASE_URL: &str = "MELODEE_MUSICBRAINZ_DATABASE_URL";
/// Optional `MetaBrainz` full-export base URL override.
pub const ENV_BASE_URL: &str = "MELODEE_MUSICBRAINZ_BASE_URL";
/// Whether to retain downloaded `.tar.bz2` archives after a successful swap (`false` default).
pub const ENV_KEEP_ARCHIVES: &str = "MELODEE_MUSICBRAINZ_KEEP_ARCHIVES";
/// Optional scratch directory for downloading snapshot archives.
pub const ENV_ARCHIVE_DIR: &str = "MELODEE_MUSICBRAINZ_ARCHIVE_DIR";

/// Default `MetaBrainz` full-export URL.
pub const DEFAULT_BASE_URL: &str = "https://data.metabrainz.org/pub/musicbrainz/data/fullexport/";
/// Default archive scratch directory inside the writable API state volume.
pub const DEFAULT_ARCHIVE_DIR: &str = "/var/lib/melodee/musicbrainz-cache";

/// Mirror schema version stored in `mb_live.meta`.
pub const MIRROR_SCHEMA_VERSION: &str = "1";

/// Redacted PostgreSQL URL wrapper.
#[derive(Clone, PartialEq, Eq)]
pub struct MirrorDatabaseUrl(String);

impl MirrorDatabaseUrl {
    /// Wrap a connection string.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Expose for pool construction only.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl core::fmt::Debug for MirrorDatabaseUrl {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("MirrorDatabaseUrl(<redacted>)")
    }
}

/// Runtime settings for the optional local `MusicBrainz` PostgreSQL mirror.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicbrainzMirrorSettings {
    /// Separate PostgreSQL database URL, when enabled.
    pub database_url: Option<MirrorDatabaseUrl>,
    /// `MetaBrainz` full-export base URL.
    pub base_url: String,
    /// Whether to keep downloaded `.tar.bz2` archives after a successful import.
    pub keep_archives: bool,
    /// Scratch directory for snapshot downloads.
    pub archive_dir: PathBuf,
}

impl Default for MusicbrainzMirrorSettings {
    fn default() -> Self {
        Self {
            database_url: None,
            base_url: DEFAULT_BASE_URL.to_owned(),
            keep_archives: false,
            archive_dir: PathBuf::from(DEFAULT_ARCHIVE_DIR),
        }
    }
}

impl MusicbrainzMirrorSettings {
    /// Parse mirror settings from the process environment.
    #[must_use]
    pub fn from_env() -> Self {
        let vars: BTreeMap<String, String> = std::env::vars().collect();
        Self::from_variables(&vars)
    }

    /// Parse mirror settings from an explicit map.
    #[must_use]
    pub fn from_variables(vars: &BTreeMap<String, String>) -> Self {
        let database_url = vars
            .get(ENV_DATABASE_URL)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map(MirrorDatabaseUrl::new);
        let base_url = vars
            .get(ENV_BASE_URL)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .unwrap_or(DEFAULT_BASE_URL)
            .to_owned();
        let keep_archives = vars
            .get(ENV_KEEP_ARCHIVES)
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"));
        let archive_dir = vars
            .get(ENV_ARCHIVE_DIR)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map_or_else(|| PathBuf::from(DEFAULT_ARCHIVE_DIR), PathBuf::from);
        Self {
            database_url,
            base_url,
            keep_archives,
            archive_dir,
        }
    }

    /// Whether the local mirror database is configured.
    #[must_use]
    pub fn is_configured(&self) -> bool {
        self.database_url.is_some()
    }
}

static SHARED_POOL: OnceLock<OnceCell<Option<PgPool>>> = OnceLock::new();

/// Connect to (or reuse) the process-wide pool for the optional local
/// `MusicBrainz` mirror database. Returns `None` when unconfigured or unreachable.
pub async fn shared_pool() -> Option<PgPool> {
    let cell = SHARED_POOL.get_or_init(OnceCell::new);
    cell.get_or_init(|| async {
        let settings = MusicbrainzMirrorSettings::from_env();
        let url = settings.database_url?;
        match connect_pool(&url).await {
            Ok(pool) => Some(pool),
            Err(error) => {
                tracing::warn!(error = %error, "local MusicBrainz mirror pool unavailable");
                None
            }
        }
    })
    .await
    .clone()
}

/// Open a dedicated pool to the local `MusicBrainz` PostgreSQL database.
pub async fn connect_pool(url: &MirrorDatabaseUrl) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(6)
        .acquire_timeout(Duration::from_secs(10))
        .connect(url.expose())
        .await
}

/// Normalize text with NFKC, lowercase folding and collapsed ASCII whitespace.
#[must_use]
pub fn normalize_text(input: &str) -> String {
    let folded: String = input.nfkc().flat_map(char::to_lowercase).collect();
    let mut out = String::with_capacity(folded.len());
    let mut prev_space = true;
    for ch in folded.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Extract a canonical uppercase Wikidata QID (`Q12345`) from a Wikidata URL.
#[must_use]
pub fn parse_wikidata_qid_from_url(url: &str) -> Option<String> {
    let trimmed = url.trim();
    let rest = trimmed
        .strip_prefix("https://www.wikidata.org/wiki/")
        .or_else(|| trimmed.strip_prefix("http://www.wikidata.org/wiki/"))
        .or_else(|| trimmed.strip_prefix("https://wikidata.org/wiki/"))
        .or_else(|| trimmed.strip_prefix("https://www.wikidata.org/entity/"))?;
    let candidate = rest.split(['?', '#', '/']).next()?.trim();
    let upper = candidate.to_ascii_uppercase();
    let digits = upper.strip_prefix('Q')?;
    if !digits.is_empty()
        && !digits.starts_with('0')
        && digits.len() <= 20
        && digits.bytes().all(|byte| byte.is_ascii_digit())
    {
        Some(upper)
    } else {
        None
    }
}

/// Summary row counts from the active `mb_live` mirror schema.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MirrorCounts {
    /// Artists in `mb_live.artist`.
    pub artists: i64,
    /// Releases in `mb_live.release`.
    pub releases: i64,
    /// Release groups in `mb_live.release_group`.
    pub release_groups: i64,
    /// Tracks in `mb_live.track`.
    pub tracks: i64,
    /// Releases with a Cover Art Archive front cover.
    pub release_covers: i64,
    /// Release groups with a Cover Art Archive front cover.
    pub release_group_covers: i64,
    /// Artists with a Wikidata QID link.
    pub artist_wikidata: i64,
}

/// Status of the local `MusicBrainz` PostgreSQL mirror.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MirrorStatus {
    /// Whether `MELODEE_MUSICBRAINZ_DATABASE_URL` is configured.
    pub configured: bool,
    /// Whether `mb_live` is reachable and populated.
    pub ready: bool,
    /// Active snapshot ID, when imported.
    pub snapshot: Option<String>,
    /// RFC 3339 import timestamp, when imported.
    pub imported_at: Option<String>,
    /// Mirror schema version, when imported.
    pub schema_version: Option<String>,
    /// Whether downloaded archives are retained after import.
    pub keep_archives: bool,
    /// Row counts in `mb_live`.
    pub counts: MirrorCounts,
    /// Safe status message when unavailable or not yet imported.
    pub message: Option<String>,
}

/// Inspect the current `mb_live` status from the configured mirror database.
pub async fn inspect_status(settings: &MusicbrainzMirrorSettings) -> MirrorStatus {
    if !settings.is_configured() {
        return MirrorStatus {
            configured: false,
            ready: false,
            snapshot: None,
            imported_at: None,
            schema_version: None,
            keep_archives: settings.keep_archives,
            counts: MirrorCounts::default(),
            message: Some(
                "MELODEE_MUSICBRAINZ_DATABASE_URL is not configured in config/api.env".to_owned(),
            ),
        };
    }
    let Some(pool) = shared_pool().await else {
        return MirrorStatus {
            configured: true,
            ready: false,
            snapshot: None,
            imported_at: None,
            schema_version: None,
            keep_archives: settings.keep_archives,
            counts: MirrorCounts::default(),
            message: Some("Could not connect to the configured MusicBrainz database".to_owned()),
        };
    };
    status_from_pool(&pool, settings.keep_archives).await
}

/// Read `mb_live.meta` from an existing mirror pool.
pub async fn status_from_pool(pool: &PgPool, keep_archives: bool) -> MirrorStatus {
    let rows: Result<Vec<(String, String)>, _> =
        sqlx::query_as("SELECT key, value FROM mb_live.meta")
            .fetch_all(pool)
            .await;
    let Ok(rows) = rows else {
        return MirrorStatus {
            configured: true,
            ready: false,
            snapshot: None,
            imported_at: None,
            schema_version: None,
            keep_archives,
            counts: MirrorCounts::default(),
            message: Some(
                "MusicBrainz database is connected but has not been imported yet".to_owned(),
            ),
        };
    };
    let meta: BTreeMap<String, String> = rows.into_iter().collect();
    let counts = meta
        .get("counts")
        .and_then(|raw| serde_json::from_str::<BTreeMap<String, i64>>(raw).ok())
        .map_or_else(MirrorCounts::default, |map| MirrorCounts {
            artists: map.get("artist").copied().unwrap_or(0),
            releases: map.get("release").copied().unwrap_or(0),
            release_groups: map.get("release_group").copied().unwrap_or(0),
            tracks: map.get("track").copied().unwrap_or(0),
            release_covers: map.get("release_cover").copied().unwrap_or(0),
            release_group_covers: map.get("release_group_cover").copied().unwrap_or(0),
            artist_wikidata: map.get("artist_wikidata").copied().unwrap_or(0),
        });
    let snapshot = meta.get("snapshot").cloned();
    let ready = snapshot.is_some() && counts.artists > 0;
    MirrorStatus {
        configured: true,
        ready,
        snapshot,
        imported_at: meta.get("imported_at").cloned(),
        schema_version: meta.get("schema_version").cloned(),
        keep_archives,
        counts,
        message: if ready {
            None
        } else {
            Some("MusicBrainz mirror schema exists but contains no imported snapshot".to_owned())
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_text_folds_case_and_whitespace() {
        assert_eq!(normalize_text("  The   Beatles \t "), "the beatles");
        assert_eq!(normalize_text("BEYONCÉ"), "beyoncé");
    }

    #[test]
    fn parse_wikidata_qid_extracts_valid_qids() {
        assert_eq!(
            parse_wikidata_qid_from_url("https://www.wikidata.org/wiki/Q187844"),
            Some("Q187844".to_owned())
        );
        assert_eq!(
            parse_wikidata_qid_from_url("https://www.wikidata.org/entity/q42?foo=1"),
            Some("Q42".to_owned())
        );
        assert_eq!(
            parse_wikidata_qid_from_url("https://example.com/wiki/Q123"),
            None
        );
        assert_eq!(
            parse_wikidata_qid_from_url("https://www.wikidata.org/wiki/Q0"),
            None
        );
    }
}
