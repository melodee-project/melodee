//! Fast read queries against `mb_live` in `melodee_musicbrainz` (ADR-0104).

use serde::Serialize;
use sqlx::PgPool;

use super::normalize_text;

/// One `MusicBrainz` artist match returned by local search.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MirrorArtist {
    /// `MusicBrainz` Artist UUID.
    pub mbid: String,
    /// Canonical artist name.
    pub name: String,
    /// `MusicBrainz` sort name.
    pub sort_name: String,
    /// `MusicBrainz` disambiguation comment.
    pub disambiguation: String,
    /// Wikidata QID, when linked.
    pub wikidata_id: Option<String>,
    /// Number of release groups credited to this artist.
    pub release_group_count: i64,
}

/// One `MusicBrainz` release entry for an artist.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MirrorRelease {
    /// `MusicBrainz` Release UUID.
    pub mbid: String,
    /// `MusicBrainz` Release Group UUID.
    pub release_group_mbid: String,
    /// Release title.
    pub title: String,
    /// Earliest release date (`YYYY`, `YYYY-MM`, or `YYYY-MM-DD`).
    pub date: Option<String>,
    /// Earliest release year, when known.
    pub year: Option<i16>,
    /// Primary release-group type (`Album`, `Single`, `EP`, etc.).
    pub primary_type: Option<String>,
    /// Secondary release-group types (`Live`, `Compilation`, etc.).
    pub secondary_types: Vec<String>,
    /// Release disambiguation comment.
    pub disambiguation: String,
    /// Release status (`Official`, `Promotion`, etc.).
    pub status: Option<String>,
    /// Total track count across all media.
    pub track_count: i64,
    /// Whether Cover Art Archive has a front cover for this release or its group.
    pub has_cover: bool,
    /// Direct Cover Art Archive front-cover URL, when `has_cover` is true.
    pub cover_url: Option<String>,
}

/// One ordered track from `mb_live.track`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirrorTrack {
    /// 1-based disc/medium position.
    pub disc_number: i16,
    /// 1-based track position on that medium.
    pub position: i16,
    /// Track title.
    pub title: String,
    /// Track length in milliseconds, when known.
    pub length_ms: Option<i32>,
}

/// Unambiguous local release match used by artwork discovery and ingestion enrichment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalReleaseMatch {
    /// Matched `MusicBrainz` Artist UUID.
    pub artist_mbid: String,
    /// Matched `MusicBrainz` Release UUID (prefers an edition with a front cover when tied).
    pub release_mbid: String,
    /// Matched `MusicBrainz` Release Group UUID.
    pub release_group_mbid: String,
    /// Canonical `MusicBrainz` release title.
    pub title: String,
    /// Earliest known release year (group first year, fallback release year).
    pub year: Option<i16>,
    /// Mapped Melodee classification (`studio`, `live`, `compilation`, etc.).
    pub classification: Option<String>,
    /// Whether `mb_live.release_cover` has a front cover for `release_mbid`.
    pub has_release_cover: bool,
    /// Whether `mb_live.release_group_cover` has a front cover for `release_group_mbid`.
    pub has_group_cover: bool,
    /// Ordered tracks on the matched release.
    pub tracks: Vec<MirrorTrack>,
}

fn format_date(year: Option<i16>, month: Option<i16>, day: Option<i16>) -> Option<String> {
    let year = year?;
    match (month, day) {
        (Some(m), Some(d)) => Some(format!("{year:04}-{m:02}-{d:02}")),
        (Some(m), None) => Some(format!("{year:04}-{m:02}")),
        _ => Some(format!("{year:04}")),
    }
}

fn split_secondary_types(raw: &str) -> Vec<String> {
    raw.split('|')
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Map `MusicBrainz` primary + secondary release-group types to Melodee's classification.
#[must_use]
pub fn map_classification(primary: Option<&str>, secondary_types: &[String]) -> Option<String> {
    let has_sec = |needle: &str| {
        secondary_types
            .iter()
            .any(|item| item.eq_ignore_ascii_case(needle))
    };
    if has_sec("Live") {
        return Some("live".to_owned());
    }
    if has_sec("Remix") {
        return Some("remix".to_owned());
    }
    if has_sec("Compilation") {
        return Some("compilation".to_owned());
    }
    if has_sec("Soundtrack") {
        return Some("soundtrack".to_owned());
    }
    if has_sec("Spokenword") || has_sec("Audiobook") || has_sec("Interview") {
        return Some("spoken_word".to_owned());
    }
    match primary.map(str::to_ascii_lowercase).as_deref() {
        Some("album") => Some("studio".to_owned()),
        Some("ep") => Some("ep".to_owned()),
        Some("single") => Some("single".to_owned()),
        _ => None,
    }
}

/// Search `mb_live.artist` by name (supports plain substring/prefix or `%` wildcards).
pub async fn search_artists(
    pool: &PgPool,
    raw_query: &str,
    limit: i64,
) -> Result<Vec<MirrorArtist>, sqlx::Error> {
    let trimmed = raw_query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let normalized = normalize_text(trimmed);
    let has_wildcard = normalized.contains('%') || normalized.contains('_');
    let like_pattern = if has_wildcard {
        normalized.clone()
    } else {
        format!("%{normalized}%")
    };
    let exact = normalized.replace(['%', '_'], "");
    let prefix = format!("{exact}%");
    let limit = limit.clamp(1, 50);

    #[allow(clippy::type_complexity)]
    let rows: Vec<(String, String, String, String, Option<String>, i64)> = sqlx::query_as(
        "SELECT a.mbid, a.name, a.sort_name, a.disambiguation, w.qid, \
                (SELECT COUNT(*)::bigint FROM mb_live.artist_release_group arg WHERE arg.artist = a.id) AS rg_count \
         FROM mb_live.artist a \
         LEFT JOIN mb_live.artist_wikidata w ON w.artist = a.id \
         WHERE a.name_norm LIKE $1 \
         ORDER BY (a.name_norm = $2) DESC, (a.name_norm LIKE $3) DESC, rg_count DESC, a.name_norm ASC \
         LIMIT $4",
    )
    .bind(&like_pattern)
    .bind(&exact)
    .bind(&prefix)
    .bind(limit)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(
            |(mbid, name, sort_name, disambiguation, wikidata_id, release_group_count)| {
                MirrorArtist {
                    mbid,
                    name,
                    sort_name,
                    disambiguation,
                    wikidata_id,
                    release_group_count,
                }
            },
        )
        .collect())
}

/// List releases for an artist MBID from `mb_live`, ordered newest-first.
pub async fn artist_releases(
    pool: &PgPool,
    artist_mbid: &str,
    limit: i64,
) -> Result<Vec<MirrorRelease>, sqlx::Error> {
    let limit = limit.clamp(1, 2000);
    #[allow(clippy::type_complexity)]
    let rows: Vec<(
        String,
        String,
        String,
        Option<i16>,
        Option<i16>,
        Option<i16>,
        Option<String>,
        String,
        String,
        Option<String>,
        i64,
        bool,
        bool,
    )> = sqlx::query_as(
        "SELECT r.mbid, rg.mbid, r.name, \
                COALESCE(rd.date_year, rg.first_date_year), \
                COALESCE(rd.date_month, rg.first_date_month), \
                COALESCE(rd.date_day, rg.first_date_day), \
                rg.primary_type, rg.secondary_types, r.disambiguation, rs.name, \
                COALESCE((SELECT SUM(m.track_count)::bigint FROM mb_live.medium m WHERE m.release = r.id), 0), \
                EXISTS (SELECT 1 FROM mb_live.release_cover rc WHERE rc.release = r.id), \
                EXISTS (SELECT 1 FROM mb_live.release_group_cover rgc WHERE rgc.release_group = rg.id) \
         FROM mb_live.artist a \
         JOIN mb_live.artist_release ar ON ar.artist = a.id \
         JOIN mb_live.release r ON r.id = ar.release \
         JOIN mb_live.release_group rg ON rg.id = r.release_group \
         LEFT JOIN mb_live.release_date rd ON rd.release = r.id \
         LEFT JOIN mb_live.release_status rs ON rs.id = r.status \
         WHERE a.mbid = $1 \
         ORDER BY COALESCE(rd.date_year, rg.first_date_year) DESC NULLS LAST, \
                  EXISTS (SELECT 1 FROM mb_live.release_cover rc WHERE rc.release = r.id) DESC, \
                  r.name_norm ASC \
         LIMIT $2",
    )
    .bind(artist_mbid.trim().to_ascii_lowercase())
    .bind(limit)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(
            |(
                mbid,
                release_group_mbid,
                title,
                year,
                month,
                day,
                primary_type,
                secondary_raw,
                disambiguation,
                status,
                track_count,
                has_rel_cover,
                has_group_cover,
            )| {
                let has_cover = has_rel_cover || has_group_cover;
                let cover_url = if has_rel_cover {
                    Some(format!("https://coverartarchive.org/release/{mbid}/front"))
                } else if has_group_cover {
                    Some(format!(
                        "https://coverartarchive.org/release-group/{release_group_mbid}/front"
                    ))
                } else {
                    None
                };
                MirrorRelease {
                    mbid,
                    release_group_mbid,
                    title,
                    date: format_date(year, month, day),
                    year,
                    primary_type,
                    secondary_types: split_secondary_types(&secondary_raw),
                    disambiguation,
                    status,
                    track_count,
                    has_cover,
                    cover_url,
                }
            },
        )
        .collect())
}

/// Look up an Artist's Wikidata QID from `mb_live.artist_wikidata`.
pub async fn artist_wikidata_qid(
    pool: &PgPool,
    artist_mbid: &str,
) -> Result<Option<String>, sqlx::Error> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT w.qid FROM mb_live.artist a \
         JOIN mb_live.artist_wikidata w ON w.artist = a.id \
         WHERE a.mbid = $1 LIMIT 1",
    )
    .bind(artist_mbid.trim().to_ascii_lowercase())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(qid,)| qid))
}

/// Resolve an unambiguous release in `mb_live` for an accepted Artist MBID.
///
/// Matches normalized title (or release-group title) and total track count,
/// preferring editions that have a Cover Art Archive front cover and belong to
/// the same Release Group.
#[allow(clippy::too_many_lines)]
pub async fn resolve_release_for_artist_mbid(
    pool: &PgPool,
    artist_mbid: &str,
    title: &str,
    expected_track_count: usize,
    expected_year: Option<i16>,
) -> Result<Option<LocalReleaseMatch>, sqlx::Error> {
    let title_norm = normalize_text(title);
    if title_norm.is_empty() || expected_track_count == 0 {
        return Ok(None);
    }
    let artist_mbid_norm = artist_mbid.trim().to_ascii_lowercase();
    let track_count_i64 = i64::try_from(expected_track_count).unwrap_or(i64::MAX);
    #[allow(clippy::type_complexity)]
    let mut candidates: Vec<(
        i64,
        String,
        String,
        String,
        Option<i16>,
        Option<String>,
        String,
        bool,
        bool,
    )> = sqlx::query_as(
        "SELECT r.id, r.mbid, rg.mbid, r.name, \
                COALESCE(rg.first_date_year, rd.date_year), \
                rg.primary_type, rg.secondary_types, \
                EXISTS (SELECT 1 FROM mb_live.release_cover rc WHERE rc.release = r.id) AS has_rel_cover, \
                EXISTS (SELECT 1 FROM mb_live.release_group_cover rgc WHERE rgc.release_group = rg.id) AS has_grp_cover \
         FROM mb_live.artist a \
         JOIN mb_live.artist_release ar ON ar.artist = a.id \
         JOIN mb_live.release r ON r.id = ar.release \
         JOIN mb_live.release_group rg ON rg.id = r.release_group \
         LEFT JOIN mb_live.release_date rd ON rd.release = r.id \
         WHERE a.mbid = $1 \
           AND (r.name_norm = $2 OR rg.name_norm = $2) \
           AND (SELECT COALESCE(SUM(m.track_count)::bigint, 0) FROM mb_live.medium m WHERE m.release = r.id) = $3 \
         ORDER BY has_rel_cover DESC, has_grp_cover DESC, \
                  (COALESCE(rg.first_date_year, rd.date_year) = $4) DESC NULLS LAST, \
                  r.id ASC \
         LIMIT 20",
    )
    .bind(&artist_mbid_norm)
    .bind(&title_norm)
    .bind(track_count_i64)
    .bind(expected_year)
    .fetch_all(pool)
    .await?;

    // If no edition matches the exact track count (e.g. bonus/regional editions
    // or incomplete rips), fall back to title-only matching so long as every
    // matching edition belongs to a single unambiguous Release Group.
    if candidates.is_empty() {
        candidates = sqlx::query_as(
            "SELECT r.id, r.mbid, rg.mbid, r.name, \
                    COALESCE(rg.first_date_year, rd.date_year), \
                    rg.primary_type, rg.secondary_types, \
                    EXISTS (SELECT 1 FROM mb_live.release_cover rc WHERE rc.release = r.id) AS has_rel_cover, \
                    EXISTS (SELECT 1 FROM mb_live.release_group_cover rgc WHERE rgc.release_group = rg.id) AS has_grp_cover \
             FROM mb_live.artist a \
             JOIN mb_live.artist_release ar ON ar.artist = a.id \
             JOIN mb_live.release r ON r.id = ar.release \
             JOIN mb_live.release_group rg ON rg.id = r.release_group \
             LEFT JOIN mb_live.release_date rd ON rd.release = r.id \
             WHERE a.mbid = $1 \
               AND (r.name_norm = $2 OR rg.name_norm = $2) \
             ORDER BY has_rel_cover DESC, has_grp_cover DESC, \
                      ABS((SELECT COALESCE(SUM(m.track_count)::bigint, 0) FROM mb_live.medium m WHERE m.release = r.id) - $3) ASC, \
                      (COALESCE(rg.first_date_year, rd.date_year) = $4) DESC NULLS LAST, \
                      r.id ASC \
             LIMIT 20",
        )
        .bind(&artist_mbid_norm)
        .bind(&title_norm)
        .bind(track_count_i64)
        .bind(expected_year)
        .fetch_all(pool)
        .await?;
    }

    let Some(first) = candidates.first() else {
        return Ok(None);
    };
    // Require all matching candidates to belong to the same Release Group (or
    // narrow unambiguously via expected_year).
    let same_group = candidates.iter().all(|row| row.2 == first.2);
    let chosen = if same_group {
        first.clone()
    } else if let Some(year) = expected_year {
        let by_year: Vec<_> = candidates
            .iter()
            .filter(|row| row.4 == Some(year))
            .collect();
        if let Some(y_first) = by_year.first()
            && by_year.iter().all(|row| row.2 == y_first.2)
        {
            (*y_first).clone()
        } else {
            return Ok(None);
        }
    } else {
        return Ok(None);
    };

    let track_rows: Vec<(i32, i32, String, Option<i32>)> = sqlx::query_as(
        "SELECT m.position, t.position, t.name, t.length \
         FROM mb_live.medium m \
         JOIN mb_live.track t ON t.medium = m.id \
         WHERE m.release = $1 \
         ORDER BY m.position ASC, t.position ASC",
    )
    .bind(chosen.0)
    .fetch_all(pool)
    .await?;

    let tracks = track_rows
        .into_iter()
        .map(|(disc, pos, name, length_ms)| MirrorTrack {
            disc_number: i16::try_from(disc).unwrap_or(1),
            position: i16::try_from(pos).unwrap_or(1),
            title: name,
            length_ms,
        })
        .collect();
    let secondary = split_secondary_types(&chosen.6);
    let classification = map_classification(chosen.5.as_deref(), &secondary);

    Ok(Some(LocalReleaseMatch {
        artist_mbid: artist_mbid.trim().to_ascii_lowercase(),
        release_mbid: chosen.1.clone(),
        release_group_mbid: chosen.2.clone(),
        title: chosen.3.clone(),
        year: chosen.4,
        classification,
        has_release_cover: chosen.7,
        has_group_cover: chosen.8,
        tracks,
    }))
}

/// Load a specific release and its ordered tracks from `mb_live` by Release MBID.
pub async fn release_detail_by_mbid(
    pool: &PgPool,
    release_mbid: &str,
) -> Result<Option<LocalReleaseMatch>, sqlx::Error> {
    let mbid_norm = release_mbid.trim().to_ascii_lowercase();
    #[allow(clippy::type_complexity)]
    let row: Option<(
        i64,
        String,
        String,
        String,
        Option<i16>,
        Option<String>,
        String,
        bool,
        bool,
        Option<String>,
    )> = sqlx::query_as(
        "SELECT r.id, r.mbid, rg.mbid, r.name, \
                COALESCE(rg.first_date_year, rd.date_year), \
                rg.primary_type, rg.secondary_types, \
                EXISTS (SELECT 1 FROM mb_live.release_cover rc WHERE rc.release = r.id) AS has_rel_cover, \
                EXISTS (SELECT 1 FROM mb_live.release_group_cover rgc WHERE rgc.release_group = rg.id) AS has_grp_cover, \
                (SELECT a.mbid FROM mb_live.artist_release ar JOIN mb_live.artist a ON a.id = ar.artist WHERE ar.release = r.id ORDER BY ar.artist LIMIT 1) \
         FROM mb_live.release r \
         JOIN mb_live.release_group rg ON rg.id = r.release_group \
         LEFT JOIN mb_live.release_date rd ON rd.release = r.id \
         WHERE r.mbid = $1 \
         LIMIT 1",
    )
    .bind(&mbid_norm)
    .fetch_optional(pool)
    .await?;

    let Some((
        release_id,
        mbid,
        group_mbid,
        title,
        year,
        primary_type,
        secondary_raw,
        has_release_cover,
        has_group_cover,
        artist_mbid,
    )) = row
    else {
        return Ok(None);
    };

    let track_rows: Vec<(i32, i32, String, Option<i32>)> = sqlx::query_as(
        "SELECT m.position, t.position, t.name, t.length \
         FROM mb_live.medium m \
         JOIN mb_live.track t ON t.medium = m.id \
         WHERE m.release = $1 \
         ORDER BY m.position ASC, t.position ASC",
    )
    .bind(release_id)
    .fetch_all(pool)
    .await?;

    let tracks = track_rows
        .into_iter()
        .map(|(disc, pos, name, length_ms)| MirrorTrack {
            disc_number: i16::try_from(disc).unwrap_or(1),
            position: i16::try_from(pos).unwrap_or(1),
            title: name,
            length_ms,
        })
        .collect();
    let secondary = split_secondary_types(&secondary_raw);
    let classification = map_classification(primary_type.as_deref(), &secondary);

    Ok(Some(LocalReleaseMatch {
        artist_mbid: artist_mbid.unwrap_or_default(),
        release_mbid: mbid,
        release_group_mbid: group_mbid,
        title,
        year,
        classification,
        has_release_cover,
        has_group_cover,
        tracks,
    }))
}
