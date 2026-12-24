//! Canonical listener state: ratings, dislikes, preferences and genres (S4 C3).
//!
//! Every fact follows canonical Track identity. Favorite, rating and dislike are
//! independent facts: a rating does not imply a favorite and a dislike does not
//! erase a rating. Preferences are per account and genre exclusions only affect
//! automatic playback selection.

use melodee_domain::ids::{ArtistId, ReleaseId, TrackId};
use melodee_domain::public_id::{PublicId, kind};
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::StoreError;

/// One canonical genre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Genre {
    /// Public id.
    pub public_id: PublicId<kind::Genre>,
    /// Registry index (0–127 baseline, 128 Christmas extension).
    pub id3_index: i32,
    /// Canonical name.
    pub name: String,
    /// Whether this is a Melodee extension rather than upstream ID3.
    pub extension: bool,
}

/// Per-account playback preferences.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListenerPreference {
    /// Automatic playback enabled.
    pub autoplay_enabled: bool,
    /// Prefer lossless assets when choosing media.
    pub prefer_lossless: bool,
    /// Report qualifying plays.
    pub scrobble_enabled: bool,
    /// Excluded canonical genre public ids.
    pub excluded_genres: Vec<PublicId<kind::Genre>>,
}

impl Default for ListenerPreference {
    fn default() -> Self {
        Self {
            autoplay_enabled: true,
            prefer_lossless: false,
            scrobble_enabled: true,
            excluded_genres: Vec::new(),
        }
    }
}

/// Which rating fact a random mix filter evaluates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RandomRatingSource {
    /// The requesting account's own rating.
    Mine,
    /// The consenting, active community aggregate.
    Community,
}

impl RandomRatingSource {
    /// Parse the published `mine`/`community` token.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "mine" => Some(Self::Mine),
            "community" => Some(Self::Community),
            _ => None,
        }
    }
}

/// Bounded filters for a random eligible-Track selection.
#[allow(clippy::struct_excessive_bools)] // the filter contract is independent booleans
#[derive(Debug, Clone, Copy)]
pub struct RandomTrackFilter<'a> {
    /// Maximum number of Track public ids to return.
    pub limit: u32,
    /// Canonical genre name (exact, case-insensitive match).
    pub genre: Option<&'a str>,
    /// Earliest Release original year (inclusive).
    pub from_year: Option<i16>,
    /// Latest Release original year (inclusive).
    pub to_year: Option<i16>,
    /// Exclude Tracks the caller dislikes.
    pub exclude_disliked: bool,
    /// Return only Tracks the caller has favorited.
    pub favorite_only: bool,
    /// Inclusive minimum rating; `None` keeps unrated Tracks eligible.
    pub min_rating: Option<i16>,
    /// Rating fact evaluated by `min_rating`.
    pub rating_source: RandomRatingSource,
    /// Minimum number of consenting, active community ratings required.
    pub min_community_rating_count: i32,
    /// Exclude a Track when any containing Release is disliked by the caller.
    pub exclude_disliked_releases: bool,
    /// Exclude a Track when any credited Artist is disliked by the caller.
    pub exclude_disliked_artists: bool,
}

/// One row from deterministic seeded random pagination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeededRandomTrack {
    /// Canonical Track public id.
    pub public_id: Uuid,
    /// Stable hash sort key within the seed.
    pub sort_key: String,
}

/// The last returned position for a seeded random continuation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RandomTrackAfter<'a> {
    /// Canonical Track public id of the last row.
    pub public_id: Uuid,
    /// That row's hash sort key.
    pub sort_key: &'a str,
}

/// Resolve an account public id to its database key.
async fn account_key(pool: &PgPool, account: Uuid) -> Result<i64, StoreError> {
    let row: Option<(i64,)> = sqlx::query_as("SELECT id FROM account WHERE public_id = $1")
        .bind(account)
        .fetch_optional(pool)
        .await?;
    row.map(|(id,)| id).ok_or(StoreError::NotFound)
}

/// Set or replace a Track rating (1–5), idempotent per account/Track.
///
/// # Errors
/// Returns [`StoreError`] for a missing account/Track or invalid rating.
pub async fn set_rating(
    pool: &PgPool,
    account: Uuid,
    track: TrackId,
    rating: i16,
    source: &str,
) -> Result<(), StoreError> {
    if !(1..=5).contains(&rating) {
        return Err(StoreError::InvalidInput(
            "rating must be between 1 and 5".to_owned(),
        ));
    }
    let account_key = account_key(pool, account).await?;
    sqlx::query(
        "INSERT INTO track_rating (account_id, track_id, rating, source) VALUES ($1, $2, $3, $4) \
         ON CONFLICT (account_id, track_id) DO UPDATE SET rating = EXCLUDED.rating, \
             rated_at = now(), source = EXCLUDED.source",
    )
    .bind(account_key)
    .bind(track.raw())
    .bind(rating)
    .bind(source)
    .execute(pool)
    .await?;
    Ok(())
}

/// Remove a Track rating; returns whether a row was removed.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn remove_rating(
    pool: &PgPool,
    account: Uuid,
    track: TrackId,
) -> Result<bool, StoreError> {
    let account_key = account_key(pool, account).await?;
    let result = sqlx::query("DELETE FROM track_rating WHERE account_id = $1 AND track_id = $2")
        .bind(account_key)
        .bind(track.raw())
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Set or clear a Track dislike, idempotently.
///
/// # Errors
/// Returns [`StoreError`] for a missing account/Track.
pub async fn set_dislike(
    pool: &PgPool,
    account: Uuid,
    track: TrackId,
    source: &str,
) -> Result<(), StoreError> {
    let account_key = account_key(pool, account).await?;
    sqlx::query(
        "INSERT INTO track_dislike (account_id, track_id, source) VALUES ($1, $2, $3) \
         ON CONFLICT (account_id, track_id) DO NOTHING",
    )
    .bind(account_key)
    .bind(track.raw())
    .bind(source)
    .execute(pool)
    .await?;
    Ok(())
}

/// Remove a Track dislike; returns whether a row was removed.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn remove_dislike(
    pool: &PgPool,
    account: Uuid,
    track: TrackId,
) -> Result<bool, StoreError> {
    let account_key = account_key(pool, account).await?;
    let result = sqlx::query("DELETE FROM track_dislike WHERE account_id = $1 AND track_id = $2")
        .bind(account_key)
        .bind(track.raw())
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Combined listener state for one canonical Artist, Release or Track.
///
/// Favorite, rating, dislike and pin are independent account-scoped facts. A
/// missing rating is `None`; it is never coerced to zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListenerState {
    /// Favorite.
    pub favorite: bool,
    /// Rating 1–5, or `None` when unrated.
    pub rating: Option<i16>,
    /// Disliked.
    pub disliked: bool,
    /// Pinned.
    pub pinned: bool,
}

/// Declare a single-query combined listener-state reader for one entity kind.
///
/// The entity tables differ only by name and key column, so the SQL shape stays
/// in one place. Every reader binds the authenticated account key and the
/// canonical entity key; it never accepts an account from a request parameter.
macro_rules! entity_listener_state {
    ($(#[$meta:meta])* $name:ident, $entity:ty, $table:literal) => {
        $(#[$meta])*
        pub async fn $name(
            pool: &PgPool,
            account_key: i64,
            entity: $entity,
        ) -> Result<ListenerState, StoreError> {
            let row: Option<(bool, Option<i16>, bool, bool)> = sqlx::query_as(concat!(
                "SELECT EXISTS (SELECT 1 FROM ", $table, "_favorite f ",
                "WHERE f.account_id = $1 AND f.", $table, "_id = $2), ",
                "(SELECT r.rating FROM ", $table, "_rating r ",
                "WHERE r.account_id = $1 AND r.", $table, "_id = $2), ",
                "EXISTS (SELECT 1 FROM ", $table, "_dislike d ",
                "WHERE d.account_id = $1 AND d.", $table, "_id = $2), ",
                "EXISTS (SELECT 1 FROM ", $table, "_pin p ",
                "WHERE p.account_id = $1 AND p.", $table, "_id = $2)"
            ))
            .bind(account_key)
            .bind(entity.raw())
            .fetch_optional(pool)
            .await?;
            let (favorite, rating, disliked, pinned) = row.ok_or(StoreError::NotFound)?;
            Ok(ListenerState {
                favorite,
                rating,
                disliked,
                pinned,
            })
        }
    };
}

entity_listener_state!(
    /// Read one Track's combined listener state for the authenticated account key.
    ///
    /// The caller must pass the account key resolved by the authentication
    /// middleware; it is never derived from request input.
    ///
    /// # Errors
    /// Returns [`StoreError`] for database failure.
    track_state,
    TrackId,
    "track"
);

entity_listener_state!(
    /// Read one Artist's combined listener state for the authenticated account key.
    ///
    /// The caller must pass the account key resolved by the authentication
    /// middleware; it is never derived from request input.
    ///
    /// # Errors
    /// Returns [`StoreError`] for database failure.
    artist_state,
    ArtistId,
    "artist"
);

entity_listener_state!(
    /// Read one Release's combined listener state for the authenticated account
    /// key.
    ///
    /// The caller must pass the account key resolved by the authentication
    /// middleware; it is never derived from request input.
    ///
    /// # Errors
    /// Returns [`StoreError`] for database failure.
    release_state,
    ReleaseId,
    "release"
);

/// Read or create default preferences for an account.
///
/// # Errors
/// Returns [`StoreError`] for a missing account or database failure.
pub async fn preferences(pool: &PgPool, account: Uuid) -> Result<ListenerPreference, StoreError> {
    let account_key = account_key(pool, account).await?;
    let row: Option<(bool, bool, bool)> = sqlx::query_as(
        "INSERT INTO account_listener_preference (account_id) VALUES ($1) \
         ON CONFLICT (account_id) DO UPDATE SET account_id = EXCLUDED.account_id \
         RETURNING autoplay_enabled, prefer_lossless, scrobble_enabled",
    )
    .bind(account_key)
    .fetch_optional(pool)
    .await?;
    let (autoplay_enabled, prefer_lossless, scrobble_enabled) = row.ok_or(StoreError::NotFound)?;
    let excluded: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT g.public_id FROM account_genre_exclusion e \
         JOIN genre g ON g.id = e.genre_id WHERE e.account_id = $1 ORDER BY g.id3_index",
    )
    .bind(account_key)
    .fetch_all(pool)
    .await?;
    Ok(ListenerPreference {
        autoplay_enabled,
        prefer_lossless,
        scrobble_enabled,
        excluded_genres: excluded
            .into_iter()
            .map(|(id,)| PublicId::from_uuid(id))
            .collect(),
    })
}

/// Replace preferences and the complete genre-exclusion set.
///
/// # Errors
/// Returns [`StoreError`] for a missing account, unknown genre or database
/// failure.
pub async fn set_preferences(
    pool: &PgPool,
    account: Uuid,
    preference: &ListenerPreference,
) -> Result<(), StoreError> {
    let account_key = account_key(pool, account).await?;
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO account_listener_preference \
         (account_id, autoplay_enabled, prefer_lossless, scrobble_enabled) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (account_id) DO UPDATE SET autoplay_enabled = EXCLUDED.autoplay_enabled, \
             prefer_lossless = EXCLUDED.prefer_lossless, \
             scrobble_enabled = EXCLUDED.scrobble_enabled, updated_at = now()",
    )
    .bind(account_key)
    .bind(preference.autoplay_enabled)
    .bind(preference.prefer_lossless)
    .bind(preference.scrobble_enabled)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM account_genre_exclusion WHERE account_id = $1")
        .bind(account_key)
        .execute(&mut *tx)
        .await?;
    for genre in &preference.excluded_genres {
        let inserted = sqlx::query(
            "INSERT INTO account_genre_exclusion (account_id, genre_id) \
             SELECT $1, id FROM genre WHERE public_id = $2 \
             ON CONFLICT (account_id, genre_id) DO NOTHING",
        )
        .bind(account_key)
        .bind(genre.as_uuid())
        .execute(&mut *tx)
        .await?;
        if inserted.rows_affected() == 0 {
            let existing: Option<(i64,)> =
                sqlx::query_as("SELECT id FROM genre WHERE public_id = $1")
                    .bind(genre.as_uuid())
                    .fetch_optional(&mut *tx)
                    .await?;
            if existing.is_none() {
                return Err(StoreError::NotFound);
            }
        }
    }
    tx.commit().await?;
    Ok(())
}

/// List the canonical genre registry in index order.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn genres(pool: &PgPool) -> Result<Vec<Genre>, StoreError> {
    let rows: Vec<(Uuid, i32, String, bool)> = sqlx::query_as(
        "SELECT public_id, id3_index, name, is_extension FROM genre ORDER BY id3_index",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(public_id, id3_index, name, extension)| Genre {
            public_id: PublicId::from_uuid(public_id),
            id3_index,
            name,
            extension,
        })
        .collect())
}

/// Genres assigned to one Track, in registry order.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn track_genres(pool: &PgPool, track: TrackId) -> Result<Vec<String>, StoreError> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT g.name FROM track_genre tg JOIN genre g ON g.id = tg.genre_id \
         WHERE tg.track_id = $1 ORDER BY g.id3_index",
    )
    .bind(track.raw())
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(name,)| name).collect())
}

/// Replace a Track's canonical genres with canonical names resolved through the
/// closed registry. Unknown names are rejected; `Other` must be explicit.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for an unknown genre and [`StoreError`]
/// for a missing Track or database failure.
pub async fn set_track_genres(
    pool: &PgPool,
    track: Uuid,
    names: &[String],
    source: &str,
) -> Result<(), StoreError> {
    let mut tx = pool.begin().await?;
    let track_key: Option<(i64,)> = sqlx::query_as("SELECT id FROM track WHERE public_id = $1")
        .bind(track)
        .fetch_optional(&mut *tx)
        .await?;
    let (track_key,) = track_key.ok_or(StoreError::NotFound)?;
    sqlx::query("DELETE FROM track_genre WHERE track_id = $1")
        .bind(track_key)
        .execute(&mut *tx)
        .await?;
    for name in names {
        let inserted = sqlx::query(
            "INSERT INTO track_genre (track_id, genre_id, source) \
             SELECT $1, id, $3 FROM genre WHERE name_key = $2 \
             ON CONFLICT (track_id, genre_id) DO NOTHING",
        )
        .bind(track_key)
        .bind(super::super::genres::normalize_key(name))
        .bind(source)
        .execute(&mut *tx)
        .await?;
        if inserted.rows_affected() == 0 {
            let known: Option<(i64,)> = sqlx::query_as("SELECT id FROM genre WHERE name_key = $1")
                .bind(super::super::genres::normalize_key(name))
                .fetch_optional(&mut *tx)
                .await?;
            if known.is_none() {
                return Err(StoreError::InvalidInput(format!(
                    "unknown canonical genre {name:?}"
                )));
            }
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Record canonical genres for an ingested Track, mapping observed tag text.
///
/// Unknown text is recorded as `Other` only when a claim existed, so a Track with
/// no genre claim stays distinguishable from one tagged with an unrecognized
/// value. Returns the canonical names assigned.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn assign_genres_from_tags(
    pool: &PgPool,
    track: TrackId,
    tags: &[String],
    source: &str,
) -> Result<Vec<String>, StoreError> {
    let mut canonical: Vec<&str> = Vec::new();
    let mut saw_unknown = false;
    for tag in tags {
        match crate::genres::canonical_for_tag(tag) {
            Some(name) => canonical.push(name),
            None => {
                if !crate::genres::normalize_key(tag).is_empty() {
                    saw_unknown = true;
                }
            }
        }
    }
    if saw_unknown {
        canonical.push(crate::genres::other());
    }
    canonical.sort_unstable();
    canonical.dedup();
    for name in &canonical {
        sqlx::query(
            "INSERT INTO track_genre (track_id, genre_id, source) \
             SELECT $1, id, $3 FROM genre WHERE name_key = $2 \
             ON CONFLICT (track_id, genre_id) DO NOTHING",
        )
        .bind(track.raw())
        .bind(crate::genres::normalize_key(name))
        .bind(source)
        .execute(pool)
        .await?;
    }
    Ok(canonical.into_iter().map(str::to_owned).collect())
}

/// Record canonical genres for an ingested Track from one observed tag string.
///
/// Unknown text resolves to `Other`; a blank tag records nothing. Returns the
/// canonical names assigned.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn assign_observed_genres(
    pool: &PgPool,
    track: TrackId,
    observed: &str,
    source: &str,
    attempt: Option<super::jobs::AttemptFence>,
) -> Result<Vec<String>, StoreError> {
    let names = crate::genres::canonical_names_for_observed(observed);
    let mut transaction = pool.begin().await?;
    for name in &names {
        sqlx::query(
            "INSERT INTO track_genre (track_id, genre_id, source) \
             SELECT $1, id, $3 FROM genre WHERE name_key = $2 \
             ON CONFLICT (track_id, genre_id) DO NOTHING",
        )
        .bind(track.raw())
        .bind(crate::genres::normalize_key(name))
        .bind(source)
        .execute(&mut *transaction)
        .await?;
    }
    if let Some(fence) = attempt {
        fence.verify_running(&mut transaction).await?;
    }
    transaction.commit().await?;
    Ok(names.into_iter().map(str::to_owned).collect())
}

/// Bounded automatic-playback candidates for an account.
///
/// Excludes disabled autoplay, disliked Tracks, Tracks carrying an excluded genre
/// and Tracks whose preferred asset is not currently playable. Explicit search,
/// detail and playback never use this filter.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn autoplay_candidates(
    pool: &PgPool,
    account: Uuid,
    seed: &str,
    limit: u32,
) -> Result<Vec<Uuid>, StoreError> {
    let account_key = account_key(pool, account).await?;
    let excluded: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint FROM account_genre_exclusion WHERE account_id = $1",
    )
    .bind(account_key)
    .fetch_one(pool)
    .await?;
    let rows: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT t.public_id FROM track t \
         WHERE t.retired_at IS NULL \
           AND t.preferred_asset_id IS NOT NULL \
           AND NOT EXISTS (SELECT 1 FROM track_dislike d \
                            WHERE d.account_id = $1 AND d.track_id = t.id) \
           AND ($4 = 0 OR NOT EXISTS ( \
                 SELECT 1 FROM track_genre tg \
                  JOIN account_genre_exclusion e ON e.genre_id = tg.genre_id \
                 WHERE tg.track_id = t.id AND e.account_id = $1)) \
         ORDER BY md5(t.public_id::text || $2) \
         LIMIT $3",
    )
    .bind(account_key)
    .bind(seed)
    .bind(i64::from(limit))
    .bind(excluded)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

/// Track eligibility for the explicit random selection. It mirrors the
/// automatic-playback policy; the caller's persisted genre exclusions are reused
/// directly and are never re-derived from a request or a second setting.
const RANDOM_TRACK_ELIGIBLE: &str = "\
    t.retired_at IS NULL \
    AND t.preferred_asset_id IS NOT NULL \
    AND EXISTS (SELECT 1 FROM asset_location l \
                JOIN media_asset m ON m.id = t.preferred_asset_id \
                WHERE l.asset_id = t.preferred_asset_id \
                  AND l.state IN ('published', 'verified') \
                  AND m.lifecycle_state = 'available') \
    AND ($5::boolean = FALSE OR NOT EXISTS ( \
          SELECT 1 FROM track_dislike d \
          WHERE d.account_id = $1 AND d.track_id = t.id)) \
    AND ($6::boolean = FALSE OR EXISTS ( \
          SELECT 1 FROM track_favorite f \
          WHERE f.account_id = $1 AND f.track_id = t.id)) \
    AND ($7::smallint IS NULL OR ( \
          CASE WHEN $8::boolean THEN ( \
            SELECT avg(r.rating) FROM track_rating r \
            JOIN account ac ON ac.id = r.account_id AND ac.status = 'active' \
            JOIN account_playlist_rating_sharing s \
              ON s.account_id = r.account_id AND s.opted_in \
            WHERE r.track_id = t.id HAVING count(*) >= $9::int \
          ) ELSE ( \
            SELECT r.rating FROM track_rating r \
            WHERE r.account_id = $1 AND r.track_id = t.id \
          ) END) >= $7::smallint) \
    AND ($10::boolean = FALSE OR NOT EXISTS ( \
          SELECT 1 FROM release_membership rmd \
          JOIN release_dislike rd ON rd.release_id = rmd.release_id \
          WHERE rmd.track_id = t.id AND rd.account_id = $1)) \
    AND ($11::boolean = FALSE OR NOT EXISTS ( \
          SELECT 1 FROM track_artist_credit tc \
          JOIN artist_dislike ad ON ad.artist_id = tc.artist_id \
          WHERE tc.track_id = t.id AND ad.account_id = $1)) \
    AND NOT EXISTS ( \
          SELECT 1 FROM track_genre tg \
          JOIN account_genre_exclusion e ON e.genre_id = tg.genre_id \
          WHERE e.account_id = $1 AND tg.track_id = t.id) \
    AND ($2::bigint IS NULL OR EXISTS ( \
          SELECT 1 FROM track_genre tg2 \
          WHERE tg2.track_id = t.id AND tg2.genre_id = $2)) \
    AND (($3::smallint IS NULL AND $4::smallint IS NULL) OR EXISTS ( \
          SELECT 1 FROM release_membership m2 \
          JOIN release r2 ON r2.id = m2.release_id \
          WHERE m2.track_id = t.id AND r2.retired_at IS NULL \
            AND ($3::smallint IS NULL OR r2.original_year >= $3) \
            AND ($4::smallint IS NULL OR r2.original_year <= $4)))";

/// Bounded sampling limits for the explicit random selection.
const RANDOM_TRACK_MAX_ATTEMPTS: usize = 4;
const RANDOM_TRACK_SAMPLE_MIN: i64 = 64;
const RANDOM_TRACK_SAMPLE_MAX: i64 = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
struct RandomCandidate {
    track: Uuid,
    artist: Option<i64>,
    release: Option<i64>,
}

async fn resolve_random_genre_id(
    pool: &PgPool,
    genre: Option<&str>,
) -> Result<Option<i64>, StoreError> {
    match genre {
        None => Ok(None),
        Some(name) => {
            let key = crate::genres::normalize_key(name);
            let row: Option<(i64,)> = sqlx::query_as("SELECT id FROM genre WHERE name_key = $1")
                .bind(&key)
                .fetch_optional(pool)
                .await?;
            Ok(Some(
                row.ok_or_else(|| {
                    StoreError::InvalidInput(format!("unknown canonical genre {name:?}"))
                })?
                .0,
            ))
        }
    }
}

fn declump_random_tracks(candidates: Vec<RandomCandidate>) -> Vec<Uuid> {
    if candidates.len() <= 1 {
        return candidates.into_iter().map(|c| c.track).collect();
    }
    let mut artist_counts: std::collections::HashMap<i64, usize> = std::collections::HashMap::new();
    let mut release_counts: std::collections::HashMap<i64, usize> =
        std::collections::HashMap::new();
    for candidate in &candidates {
        if let Some(artist) = candidate.artist {
            *artist_counts.entry(artist).or_default() += 1;
        }
        if let Some(release) = candidate.release {
            *release_counts.entry(release).or_default() += 1;
        }
    }
    let mut entropy = vec![0u8; candidates.len() * 8];
    getrandom::fill(&mut entropy).expect("OS entropy");
    let mut pool: Vec<(RandomCandidate, u64)> = candidates
        .into_iter()
        .enumerate()
        .map(|(idx, candidate)| {
            let start = idx * 8;
            let key = u64::from_le_bytes(entropy[start..start + 8].try_into().expect("8 bytes"));
            (candidate, key)
        })
        .collect();

    let mut ordered = Vec::with_capacity(pool.len());
    let mut last_artist: Option<i64> = None;
    let mut last_release: Option<i64> = None;

    while !pool.is_empty() {
        let mut best_idx = 0usize;
        let mut best_score = (u8::MAX, 0usize, 0u64);
        for (idx, (candidate, rand_key)) in pool.iter().enumerate() {
            let artist_conflict = last_artist.is_some() && candidate.artist == last_artist;
            let release_conflict = last_release.is_some() && candidate.release == last_release;
            let tier = match (artist_conflict, release_conflict) {
                (false, false) => 0,
                (false, true) => 1,
                (true, false) => 2,
                (true, true) => 3,
            };
            let artist_rem = candidate
                .artist
                .and_then(|id| artist_counts.get(&id).copied())
                .unwrap_or(0);
            let release_rem = candidate
                .release
                .and_then(|id| release_counts.get(&id).copied())
                .unwrap_or(0);
            let weight = artist_rem.max(release_rem);
            // Lower tier is better; within a tier, prefer higher remaining count, then random key.
            let better = tier < best_score.0
                || (tier == best_score.0
                    && (weight > best_score.1
                        || (weight == best_score.1 && *rand_key > best_score.2)));
            if idx == 0 || better {
                best_idx = idx;
                best_score = (tier, weight, *rand_key);
            }
        }
        let (chosen, _) = pool.swap_remove(best_idx);
        if let Some(artist) = chosen.artist
            && let Some(count) = artist_counts.get_mut(&artist)
        {
            *count = count.saturating_sub(1);
        }
        if let Some(release) = chosen.release
            && let Some(count) = release_counts.get_mut(&release)
        {
            *count = count.saturating_sub(1);
        }
        last_artist = chosen.artist;
        last_release = chosen.release;
        ordered.push(chosen.track);
    }

    ordered
}

/// Random eligible Track public ids for an account.
///
/// The selection samples candidate ids uniformly from the Track primary-key
/// range instead of sorting the catalog with `ORDER BY random()`. Each attempt
/// looks up at most `8 * remaining` (capped at 512) sampled ids through the
/// primary-key index and applies the eligibility policy to that bounded set,
/// deduplicating by canonical song `(primary_artist_id, canonical_title_key)`.
/// Sampling stops after at most four attempts, so the work per request is
/// bounded even when a filter is selective; `{ "items": [] }` is a valid result
/// when too few eligible rows are sampled. A final de-clumping reorder spaces
/// repeated artists and releases apart while keeping the selection randomized.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for an unknown canonical genre and
/// [`StoreError`] for database failure.
pub async fn random_tracks(
    pool: &PgPool,
    account: Uuid,
    filter: &RandomTrackFilter<'_>,
) -> Result<Vec<Uuid>, StoreError> {
    if filter.limit == 0 {
        return Ok(Vec::new());
    }
    let limit = i64::from(filter.limit);
    let account_key = account_key(pool, account).await?;
    let genre_id = resolve_random_genre_id(pool, filter.genre).await?;
    let (low, high): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(min(id), 0)::bigint, COALESCE(max(id), 0)::bigint FROM track",
    )
    .fetch_one(pool)
    .await?;
    if high < low || high <= 0 {
        return Ok(Vec::new());
    }
    let sample_sql = format!(
        "WITH picks AS ( \
           SELECT DISTINCT \
             ($12::bigint + floor(random() * (($13::bigint - $12::bigint) + 1)))::bigint AS id \
           FROM generate_series(1, $14::int) \
         ) \
         SELECT t.public_id, artist.artist_id, release.release_id, t.canonical_title_key \
         FROM picks p \
         JOIN track t ON t.id = p.id \
         LEFT JOIN LATERAL ( \
           SELECT c.artist_id \
           FROM track_artist_credit c \
           JOIN artist ar ON ar.id = c.artist_id \
           WHERE c.track_id = t.id AND ar.retired_at IS NULL \
           ORDER BY (c.role = 'primary_artist') DESC, c.position, c.id \
           LIMIT 1 \
         ) artist ON TRUE \
         LEFT JOIN LATERAL ( \
           SELECT r.id AS release_id \
           FROM release_membership m \
           JOIN release r ON r.id = m.release_id \
           WHERE m.track_id = t.id AND r.retired_at IS NULL \
           ORDER BY m.is_addition, r.id, m.disc_number, m.position, m.id \
           LIMIT 1 \
         ) release ON TRUE \
         WHERE {RANDOM_TRACK_ELIGIBLE} \
         ORDER BY random() LIMIT $15::bigint"
    );
    let mut selected: Vec<RandomCandidate> = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();
    let mut seen_songs: std::collections::HashSet<(i64, String)> = std::collections::HashSet::new();
    for _ in 0..RANDOM_TRACK_MAX_ATTEMPTS {
        let remaining = limit - i64::try_from(selected.len()).unwrap_or(limit);
        if remaining <= 0 {
            break;
        }
        let sample = remaining
            .saturating_mul(8)
            .clamp(RANDOM_TRACK_SAMPLE_MIN, RANDOM_TRACK_SAMPLE_MAX);
        let rows: Vec<(Uuid, Option<i64>, Option<i64>, String)> =
            sqlx::query_as(sqlx::AssertSqlSafe(sample_sql.clone()))
                .bind(account_key)
                .bind(genre_id)
                .bind(filter.from_year)
                .bind(filter.to_year)
                .bind(filter.exclude_disliked)
                .bind(filter.favorite_only)
                .bind(filter.min_rating)
                .bind(filter.rating_source == RandomRatingSource::Community)
                .bind(filter.min_community_rating_count)
                .bind(filter.exclude_disliked_releases)
                .bind(filter.exclude_disliked_artists)
                .bind(low)
                .bind(high)
                .bind(i32::try_from(sample).unwrap_or(i32::MAX))
                .bind(remaining)
                .fetch_all(pool)
                .await?;
        for (track, artist, release, canonical_title_key) in rows {
            if !seen_ids.insert(track) {
                continue;
            }
            if let Some(aid) = artist
                && !seen_songs.insert((aid, canonical_title_key))
            {
                continue;
            }
            selected.push(RandomCandidate {
                track,
                artist,
                release,
            });
            if i64::try_from(selected.len()).unwrap_or(i64::MAX) >= limit {
                break;
            }
        }
    }
    Ok(declump_random_tracks(selected))
}

fn seeded_random_tracks_sql() -> String {
    format!(
        "WITH eligible AS ( \
           SELECT t.public_id, \
                  CASE \
                    WHEN artist.artist_id IS NOT NULL \
                      THEN 'a:' || artist.artist_id::text || ':' || t.canonical_title_key \
                    ELSE 't:' || t.public_id::text \
                  END AS dedup_key, \
                  COALESCE('a:' || artist.artist_id::text, 'ta:' || t.public_id::text) AS artist_group, \
                  COALESCE('r:' || release.release_id::text, 'tr:' || t.public_id::text) AS release_group, \
                  md5($12 || t.public_id::text) AS track_hash \
           FROM track t \
           LEFT JOIN LATERAL ( \
             SELECT c.artist_id \
             FROM track_artist_credit c \
             JOIN artist ar ON ar.id = c.artist_id \
             WHERE c.track_id = t.id AND ar.retired_at IS NULL \
             ORDER BY (c.role = 'primary_artist') DESC, c.position, c.id \
             LIMIT 1 \
           ) artist ON TRUE \
           LEFT JOIN LATERAL ( \
             SELECT r.id AS release_id \
             FROM release_membership m \
             JOIN release r ON r.id = m.release_id \
             WHERE m.track_id = t.id AND r.retired_at IS NULL \
             ORDER BY m.is_addition, r.id, m.disc_number, m.position, m.id \
             LIMIT 1 \
           ) release ON TRUE \
           WHERE {RANDOM_TRACK_ELIGIBLE} \
         ), \
         deduped AS ( \
           SELECT DISTINCT ON (dedup_key) \
                  public_id, artist_group, release_group, track_hash \
           FROM eligible \
           ORDER BY dedup_key, track_hash ASC, public_id ASC \
         ), \
         with_counts AS ( \
           SELECT public_id, artist_group, release_group, track_hash, \
                  COUNT(*) OVER (PARTITION BY artist_group) AS artist_count, \
                  COUNT(*) OVER (PARTITION BY release_group) AS release_count \
           FROM deduped \
         ), \
         grouped AS ( \
           SELECT public_id, track_hash, \
                  CASE WHEN artist_count >= release_count THEN artist_group ELSE release_group END AS primary_group, \
                  CASE WHEN artist_count >= release_count THEN release_group ELSE artist_group END AS secondary_group \
           FROM with_counts \
         ), \
         secondary_ranked AS ( \
           SELECT public_id, track_hash, primary_group, \
                  (ROW_NUMBER() OVER (PARTITION BY primary_group, secondary_group ORDER BY track_hash ASC, public_id ASC) - 1) AS sec_rank, \
                  COUNT(*) OVER (PARTITION BY primary_group, secondary_group) AS sec_count, \
                  DENSE_RANK() OVER (PARTITION BY primary_group ORDER BY md5($12 || 's:' || secondary_group) ASC, secondary_group ASC) AS sec_group_order \
           FROM grouped \
         ), \
         secondary_phased AS ( \
           SELECT public_id, track_hash, primary_group, \
                  (sec_rank::double precision + ((sec_group_order::double precision - 0.5) / (MAX(sec_group_order) OVER (PARTITION BY primary_group))::double precision)) / sec_count::double precision AS sec_pos \
           FROM secondary_ranked \
         ), \
         primary_ranked AS ( \
           SELECT public_id, track_hash, \
                  (ROW_NUMBER() OVER (PARTITION BY primary_group ORDER BY sec_pos ASC, track_hash ASC, public_id ASC) - 1) AS prim_rank, \
                  COUNT(*) OVER (PARTITION BY primary_group) AS prim_count, \
                  DENSE_RANK() OVER (ORDER BY md5($12 || 'p:' || primary_group) ASC, primary_group ASC) AS prim_group_order \
           FROM secondary_phased \
         ), \
         scored_pos AS ( \
           SELECT public_id, track_hash, \
                  (prim_rank::double precision + ((prim_group_order::double precision - 0.5) / (MAX(prim_group_order) OVER ())::double precision)) / prim_count::double precision AS pos \
           FROM primary_ranked \
         ), \
         scored AS ( \
           SELECT public_id, \
                  lpad(LEAST(GREATEST(floor(pos * 1000000000000000.0)::bigint, 0::bigint), 999999999999999::bigint)::text, 16, '0') || left(track_hash, 16) AS sort_key \
           FROM scored_pos \
         ) \
         SELECT public_id, sort_key \
         FROM scored \
         WHERE ($13::text IS NULL OR (sort_key, public_id) > ($13::text, $14::uuid)) \
         ORDER BY sort_key ASC, public_id ASC \
         LIMIT $15::bigint"
    )
}

/// Deterministic, finite-window eligible Tracks for seeded random pagination.
///
/// Eligible Tracks are deduplicated by canonical song `(primary_artist_id,
/// canonical_title_key)` so the same song never repeats within a mix session,
/// then ordered with stratified spacing across primary artist/release groups
/// (interleaving sub-groups within each primary group) using deterministic
/// `md5` hashes derived from `seed`. The cursor is a keyset `(sort_key, id)`
/// position rather than an offset, and the query fetches one extra row to prove
/// whether a next page exists. Unlike the no-seed mix this intentionally sorts
/// all eligible Tracks; callers must treat it as an explicit opt-in mode and keep
/// the seed/filter binding in the continuation token.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for an unknown canonical genre and
/// [`StoreError`] for database failure.
pub async fn seeded_random_tracks(
    pool: &PgPool,
    account: Uuid,
    filter: &RandomTrackFilter<'_>,
    seed: &str,
    after: Option<RandomTrackAfter<'_>>,
) -> Result<Vec<SeededRandomTrack>, StoreError> {
    if filter.limit == 0 {
        return Ok(Vec::new());
    }
    let account_key = account_key(pool, account).await?;
    let genre_id = resolve_random_genre_id(pool, filter.genre).await?;
    let sql = seeded_random_tracks_sql();
    let rows: Vec<(Uuid, String)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(account_key)
        .bind(genre_id)
        .bind(filter.from_year)
        .bind(filter.to_year)
        .bind(filter.exclude_disliked)
        .bind(filter.favorite_only)
        .bind(filter.min_rating)
        .bind(filter.rating_source == RandomRatingSource::Community)
        .bind(filter.min_community_rating_count)
        .bind(filter.exclude_disliked_releases)
        .bind(filter.exclude_disliked_artists)
        .bind(seed)
        .bind(after.map(|position| position.sort_key))
        .bind(after.map(|position| position.public_id))
        .bind(i64::from(filter.limit) + 1)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(public_id, sort_key)| SeededRandomTrack {
            public_id,
            sort_key,
        })
        .collect())
}

/// Set or replace an Artist rating (1–5), idempotent per account/Artist.
///
/// # Errors
/// Returns [`StoreError`] for a missing account/Artist or invalid rating.
pub async fn set_artist_rating(
    pool: &PgPool,
    account: Uuid,
    artist: ArtistId,
    rating: i16,
    source: &str,
) -> Result<(), StoreError> {
    if !(1..=5).contains(&rating) {
        return Err(StoreError::InvalidInput(
            "rating must be between 1 and 5".to_owned(),
        ));
    }
    let account_key = account_key(pool, account).await?;
    sqlx::query(
        "INSERT INTO artist_rating (account_id, artist_id, rating, source) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (account_id, artist_id) DO UPDATE SET rating = EXCLUDED.rating, \
             rated_at = now(), source = EXCLUDED.source",
    )
    .bind(account_key)
    .bind(artist.raw())
    .bind(rating)
    .bind(source)
    .execute(pool)
    .await?;
    Ok(())
}

/// Remove an Artist rating; returns whether a row was removed.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn remove_artist_rating(
    pool: &PgPool,
    account: Uuid,
    artist: ArtistId,
) -> Result<bool, StoreError> {
    let account_key = account_key(pool, account).await?;
    let result = sqlx::query("DELETE FROM artist_rating WHERE account_id = $1 AND artist_id = $2")
        .bind(account_key)
        .bind(artist.raw())
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Set or replace a Release rating (1–5), idempotent per account/Release.
///
/// # Errors
/// Returns [`StoreError`] for a missing account/Release or invalid rating.
pub async fn set_release_rating(
    pool: &PgPool,
    account: Uuid,
    release: ReleaseId,
    rating: i16,
    source: &str,
) -> Result<(), StoreError> {
    if !(1..=5).contains(&rating) {
        return Err(StoreError::InvalidInput(
            "rating must be between 1 and 5".to_owned(),
        ));
    }
    let account_key = account_key(pool, account).await?;
    sqlx::query(
        "INSERT INTO release_rating (account_id, release_id, rating, source) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (account_id, release_id) DO UPDATE SET rating = EXCLUDED.rating, \
             rated_at = now(), source = EXCLUDED.source",
    )
    .bind(account_key)
    .bind(release.raw())
    .bind(rating)
    .bind(source)
    .execute(pool)
    .await?;
    Ok(())
}

/// Remove a Release rating; returns whether a row was removed.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn remove_release_rating(
    pool: &PgPool,
    account: Uuid,
    release: ReleaseId,
) -> Result<bool, StoreError> {
    let account_key = account_key(pool, account).await?;
    let result =
        sqlx::query("DELETE FROM release_rating WHERE account_id = $1 AND release_id = $2")
            .bind(account_key)
            .bind(release.raw())
            .execute(pool)
            .await?;
    Ok(result.rows_affected() > 0)
}

/// Set an Artist dislike, idempotently.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn set_artist_dislike(
    pool: &PgPool,
    account: Uuid,
    artist: ArtistId,
    source: &str,
) -> Result<(), StoreError> {
    let account_key = account_key(pool, account).await?;
    sqlx::query(
        "INSERT INTO artist_dislike (account_id, artist_id, source) VALUES ($1, $2, $3) \
         ON CONFLICT (account_id, artist_id) DO NOTHING",
    )
    .bind(account_key)
    .bind(artist.raw())
    .bind(source)
    .execute(pool)
    .await?;
    Ok(())
}

/// Remove an Artist dislike; returns whether a row was removed.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn remove_artist_dislike(
    pool: &PgPool,
    account: Uuid,
    artist: ArtistId,
) -> Result<bool, StoreError> {
    let account_key = account_key(pool, account).await?;
    let result = sqlx::query("DELETE FROM artist_dislike WHERE account_id = $1 AND artist_id = $2")
        .bind(account_key)
        .bind(artist.raw())
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Set a Release dislike, idempotently.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn set_release_dislike(
    pool: &PgPool,
    account: Uuid,
    release: ReleaseId,
    source: &str,
) -> Result<(), StoreError> {
    let account_key = account_key(pool, account).await?;
    sqlx::query(
        "INSERT INTO release_dislike (account_id, release_id, source) VALUES ($1, $2, $3) \
         ON CONFLICT (account_id, release_id) DO NOTHING",
    )
    .bind(account_key)
    .bind(release.raw())
    .bind(source)
    .execute(pool)
    .await?;
    Ok(())
}

/// Remove a Release dislike; returns whether a row was removed.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn remove_release_dislike(
    pool: &PgPool,
    account: Uuid,
    release: ReleaseId,
) -> Result<bool, StoreError> {
    let account_key = account_key(pool, account).await?;
    let result =
        sqlx::query("DELETE FROM release_dislike WHERE account_id = $1 AND release_id = $2")
            .bind(account_key)
            .bind(release.raw())
            .execute(pool)
            .await?;
    Ok(result.rows_affected() > 0)
}

#[cfg(test)]
mod tests {
    use super::{RandomCandidate, declump_random_tracks};
    use sqlx::types::Uuid;
    use std::collections::{HashMap, HashSet};

    fn make_candidate(seed: u128, artist: Option<i64>, release: Option<i64>) -> RandomCandidate {
        RandomCandidate {
            track: Uuid::from_u128(seed),
            artist,
            release,
        }
    }

    fn assert_no_adjacent_repeats(
        ordered: &[Uuid],
        by_id: &HashMap<Uuid, (Option<i64>, Option<i64>)>,
    ) {
        let mut prev_artist: Option<i64> = None;
        let mut prev_release: Option<i64> = None;
        for id in ordered {
            let (artist, release) = by_id[id];
            if let (Some(prev), Some(curr)) = (prev_artist, artist) {
                assert_ne!(prev, curr, "adjacent same artist {curr}");
            }
            if let (Some(prev), Some(curr)) = (prev_release, release) {
                assert_ne!(prev, curr, "adjacent same release {curr}");
            }
            prev_artist = artist;
            prev_release = release;
        }
    }

    #[test]
    fn declump_balances_artists_and_releases() {
        let mut candidates = Vec::new();
        let mut seq = 1u128;
        for artist in 1..=4 {
            for release_offset in 0..2 {
                let release = artist * 10 + release_offset;
                for _ in 0..2 {
                    candidates.push(make_candidate(seq, Some(artist), Some(release)));
                    seq += 1;
                }
            }
        }
        let by_id: HashMap<_, _> = candidates
            .iter()
            .map(|c| (c.track, (c.artist, c.release)))
            .collect();
        let ordered = declump_random_tracks(candidates);
        assert_eq!(ordered.len(), 16);
        assert_eq!(ordered.iter().copied().collect::<HashSet<_>>().len(), 16);
        assert_no_adjacent_repeats(&ordered, &by_id);
    }

    #[test]
    fn declump_handles_skewed_50_25_25_artists() {
        let mut candidates = Vec::new();
        let mut seq = 100u128;
        for idx in 0..8 {
            candidates.push(make_candidate(seq, Some(1), Some(10 + (idx % 2))));
            seq += 1;
        }
        for idx in 0..4 {
            candidates.push(make_candidate(seq, Some(2), Some(20 + (idx % 2))));
            seq += 1;
        }
        for idx in 0..4 {
            candidates.push(make_candidate(seq, Some(3), Some(30 + (idx % 2))));
            seq += 1;
        }
        let by_id: HashMap<_, _> = candidates
            .iter()
            .map(|c| (c.track, (c.artist, c.release)))
            .collect();
        let ordered = declump_random_tracks(candidates);
        assert_eq!(ordered.len(), 16);
        assert_no_adjacent_repeats(&ordered, &by_id);
    }

    #[test]
    fn declump_separates_releases_for_single_artist() {
        let mut candidates = Vec::new();
        let mut seq = 200u128;
        for release in [101, 102] {
            for _ in 0..4 {
                candidates.push(make_candidate(seq, Some(1), Some(release)));
                seq += 1;
            }
        }
        let by_id: HashMap<_, _> = candidates
            .iter()
            .map(|c| (c.track, (c.artist, c.release)))
            .collect();
        let ordered = declump_random_tracks(candidates);
        assert_eq!(ordered.len(), 8);
        let mut prev_release = None;
        for id in ordered {
            let (_, release) = by_id[&id];
            if let (Some(prev), Some(curr)) = (prev_release, release) {
                assert_ne!(prev, curr, "adjacent same release {curr} for single artist");
            }
            prev_release = release;
        }
    }

    #[test]
    fn declump_separates_various_artists_compilation() {
        let mut candidates = Vec::new();
        let mut seq = 300u128;
        // 5 tracks on one compilation release by 5 distinct artists
        for artist in 1..=5 {
            candidates.push(make_candidate(seq, Some(artist), Some(999)));
            seq += 1;
        }
        // 5 tracks from distinct artists/releases
        for artist in 6..=10 {
            candidates.push(make_candidate(seq, Some(artist), Some(1000 + artist)));
            seq += 1;
        }
        let by_id: HashMap<_, _> = candidates
            .iter()
            .map(|c| (c.track, (c.artist, c.release)))
            .collect();
        let ordered = declump_random_tracks(candidates);
        assert_eq!(ordered.len(), 10);
        assert_no_adjacent_repeats(&ordered, &by_id);
    }

    #[test]
    fn declump_does_not_treat_none_metadata_as_matching() {
        let candidates = vec![
            make_candidate(1, None, None),
            make_candidate(2, None, None),
            make_candidate(3, Some(1), None),
            make_candidate(4, None, Some(1)),
            make_candidate(5, Some(2), Some(2)),
        ];
        let ordered = declump_random_tracks(candidates);
        assert_eq!(ordered.len(), 5);
        assert_eq!(ordered.iter().copied().collect::<HashSet<_>>().len(), 5);
    }
}
