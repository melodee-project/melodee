//! Public listener profile settings and public projection (ADR-0095).
//!
//! A public profile is an explicit opt-in projection, not a redacted private
//! profile. This module owns the settings row, the stable non-secret profile
//! key lookup and the bounded public-safe aggregate. Private contacts (except
//! the one selected for display), devices, sessions, credentials, now-playing,
//! favorites, ratings, dislikes, pins, capabilities and account settings never
//! enter the public result.

use std::collections::{HashMap, HashSet};

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sqlx::types::Uuid;
use sqlx::{PgPool, Postgres, Transaction};

use crate::auth::magic_link::{self, MagicLinkError};
use crate::store::accounts;
use crate::store::history::{self, ArtistChartRow, DayBucket, ListeningReport, ListeningTotals};
use crate::store::playlists::{self, PlaylistSummary};
use crate::store::profile;
use crate::store::query::{self, TrackContextRow};

use super::StoreError;

/// Maximum tagline length in Unicode characters.
pub const TAGLINE_MAX_CHARS: usize = 200;
/// Maximum website URL length in Unicode characters.
pub const WEBSITE_URL_MAX_CHARS: usize = 500;
/// Number of public playlists returned with a profile.
pub const PUBLIC_PLAYLIST_LIMIT: u32 = 20;

/// Owner-facing profile settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileSettings {
    /// Stable public profile key.
    pub profile_key: String,
    /// Whether the public profile is enabled.
    pub is_public: bool,
    /// Account display name.
    pub display_name: String,
    /// Public tagline, when set.
    pub tagline: Option<String>,
    /// Whether the selected email is displayed publicly.
    pub show_email: bool,
    /// Selected verified email address, even when not displayed.
    pub email: Option<String>,
    /// Public website URL, even when not displayed.
    pub website_url: Option<String>,
    /// Whether the website URL is displayed publicly.
    pub show_website_url: bool,
    /// Current avatar revision, when one exists.
    pub avatar_revision: Option<i32>,
    /// Last settings update epoch milliseconds.
    pub updated_at_ms: i64,
}

/// Public-safe account identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicIdentity {
    /// Account public id.
    pub account: PublicId<kind::Account>,
    /// Stable public profile key.
    pub profile_key: String,
    /// Display name.
    pub display_name: String,
    /// Public tagline, when set.
    pub tagline: Option<String>,
    /// Displayed verified email, only when the owner enabled display.
    pub email: Option<String>,
    /// Website URL, only when the owner enabled display.
    pub website_url: Option<String>,
    /// Account creation epoch milliseconds.
    pub created_at_ms: i64,
    /// Current avatar revision, when one exists.
    pub avatar_revision: Option<i32>,
}

/// All-time public listening totals.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PublicProfileCounts {
    /// Qualified live plays.
    pub qualified_plays: i64,
    /// Qualified played milliseconds.
    pub played_ms: i64,
    /// Distinct Tracks played.
    pub distinct_tracks: i64,
    /// Distinct primary Artists played.
    pub distinct_artists: i64,
    /// Distinct containing Releases played.
    pub distinct_releases: i64,
}

/// One public top Track. Catalog display context is nullable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicProfileTrack {
    /// Track public id.
    pub track: PublicId<kind::Track>,
    /// Title.
    pub title: String,
    /// Qualified plays in the window.
    pub plays: i64,
    /// Played milliseconds in the window.
    pub played_ms: i64,
    /// Duration of the preferred asset, when known.
    pub duration_ms: Option<i64>,
    /// Representative Artist public id, when the Track has a credit.
    pub artist_id: Option<PublicId<kind::Artist>>,
    /// Representative Artist name, when the Track has a credit.
    pub artist_name: Option<String>,
    /// Representative Release public id, when the Track has a membership.
    pub release_id: Option<PublicId<kind::Release>>,
    /// Representative Release title, when the Track has a membership.
    pub release_title: Option<String>,
}

/// One public top Release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicProfileRelease {
    /// Release public id.
    pub release: PublicId<kind::Release>,
    /// Title.
    pub title: String,
    /// Qualified plays in the window.
    pub plays: i64,
    /// Played milliseconds in the window.
    pub played_ms: i64,
    /// Main Release Artist public id.
    pub artist_id: Option<PublicId<kind::Artist>>,
    /// Main Release Artist name.
    pub artist_name: Option<String>,
}

/// One public recent qualified play.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicProfileActivity {
    /// Listening-event public id.
    pub id: PublicId<kind::ListeningEvent>,
    /// Track public id.
    pub track: PublicId<kind::Track>,
    /// Track title.
    pub title: String,
    /// Occurrence epoch milliseconds.
    pub occurred_at_ms: i64,
    /// Played milliseconds.
    pub played_ms: i64,
    /// Preferred-asset duration, when known.
    pub duration_ms: Option<i64>,
    /// Representative Artist public id.
    pub artist_id: Option<PublicId<kind::Artist>>,
    /// Representative Artist name.
    pub artist_name: Option<String>,
    /// Representative Release public id.
    pub release_id: Option<PublicId<kind::Release>>,
    /// Representative Release title.
    pub release_title: Option<String>,
}

/// Public listening statistics for the declared window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicProfileStats {
    /// Window totals.
    pub totals: ListeningTotals,
    /// Local-day buckets.
    pub days: Vec<DayBucket>,
    /// Top Tracks with display context.
    pub top_tracks: Vec<PublicProfileTrack>,
    /// Top Artists.
    pub top_artists: Vec<ArtistChartRow>,
    /// Top Releases with main Artist context.
    pub top_releases: Vec<PublicProfileRelease>,
}

/// Public profile aggregate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicProfileData {
    /// Public-safe identity.
    pub identity: PublicIdentity,
    /// All-time counts.
    pub counts: PublicProfileCounts,
    /// Bounded 30-day statistics.
    pub stats: PublicProfileStats,
    /// Statistics window start epoch milliseconds.
    pub stats_from_ms: i64,
    /// Statistics window end epoch milliseconds.
    pub stats_to_ms: i64,
    /// Effective statistics timezone.
    pub stats_timezone: String,
    /// Recent qualified plays, newest first.
    pub recent: Vec<PublicProfileActivity>,
    /// Active public playlists owned by the account.
    pub playlists: Vec<PlaylistSummary>,
}

/// Partial owner update. `Some(None)` clears a nullable field; `None` leaves it
/// unchanged.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfileSettingsUpdate {
    /// New public visibility.
    pub is_public: Option<bool>,
    /// New display name.
    pub display_name: Option<String>,
    /// New tagline; `Some(None)` clears it.
    pub tagline: Option<Option<String>>,
    /// New email display switch.
    pub show_email: Option<bool>,
    /// Selected verified email; `Some(None)` clears it.
    pub email: Option<Option<String>>,
    /// New website URL; `Some(None)` clears it.
    pub website_url: Option<Option<String>>,
    /// New website display switch.
    pub show_website_url: Option<bool>,
}

async fn ensure_row_tx(
    tx: &mut Transaction<'_, Postgres>,
    account: PublicId<kind::Account>,
) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO account_public_profile (account_id, profile_key) \
         SELECT id, replace(gen_random_uuid()::text, '-', '') \
         FROM account WHERE public_id = $1 \
         ON CONFLICT (account_id) DO NOTHING",
    )
    .bind(account.as_uuid())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

type SettingsRow = (
    String,
    bool,
    String,
    Option<String>,
    bool,
    Option<String>,
    Option<String>,
    bool,
    Option<i32>,
    i64,
);

async fn settings_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    account: PublicId<kind::Account>,
) -> Result<Option<ProfileSettings>, StoreError> {
    let row: Option<SettingsRow> = sqlx::query_as(
        "SELECT p.profile_key, p.is_public, a.display_name, p.tagline, p.show_email, \
                c.address, p.website_url, p.show_website_url, \
                (SELECT av.revision FROM artwork av \
                  WHERE av.owner_kind = 'account' AND av.owner_public_id = a.public_id \
                    AND av.retired_at IS NULL LIMIT 1), \
                (EXTRACT(EPOCH FROM p.updated_at) * 1000)::bigint \
         FROM account a \
         JOIN account_public_profile p ON p.account_id = a.id \
         LEFT JOIN auth_contact c ON c.id = p.public_email_contact_id \
           AND c.account_id = a.id AND c.kind = 'email' \
           AND c.verified_at IS NOT NULL AND c.retired_at IS NULL \
         WHERE a.public_id = $1",
    )
    .bind(account.as_uuid())
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(
        |(
            profile_key,
            is_public,
            display_name,
            tagline,
            show_email,
            email,
            website_url,
            show_website_url,
            avatar_revision,
            updated_at_ms,
        )| ProfileSettings {
            profile_key,
            is_public,
            display_name,
            tagline,
            show_email,
            email,
            website_url,
            show_website_url,
            avatar_revision,
            updated_at_ms,
        },
    ))
}

/// Read the authenticated account's public-profile settings.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn settings(
    pool: &PgPool,
    account: PublicId<kind::Account>,
) -> Result<Option<ProfileSettings>, StoreError> {
    let mut tx = pool.begin().await?;
    ensure_row_tx(&mut tx, account).await?;
    let result = settings_in_tx(&mut tx, account).await?;
    tx.commit().await?;
    Ok(result)
}

fn normalize_tagline(value: &str) -> Result<Option<String>, StoreError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > TAGLINE_MAX_CHARS {
        return Err(StoreError::InvalidInput(format!(
            "tagline must be at most {TAGLINE_MAX_CHARS} characters"
        )));
    }
    Ok(Some(trimmed.to_owned()))
}

fn normalize_website_url(value: &str) -> Result<Option<String>, StoreError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > WEBSITE_URL_MAX_CHARS {
        return Err(StoreError::InvalidInput(format!(
            "websiteUrl must be at most {WEBSITE_URL_MAX_CHARS} characters"
        )));
    }
    let parsed = reqwest::Url::parse(trimmed).map_err(|_| {
        StoreError::InvalidInput("websiteUrl must be an absolute HTTP(S) URL".to_owned())
    })?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(StoreError::InvalidInput(
            "websiteUrl must use http or https".to_owned(),
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(StoreError::InvalidInput(
            "websiteUrl must not contain credentials".to_owned(),
        ));
    }
    if parsed.host_str().is_none() {
        return Err(StoreError::InvalidInput(
            "websiteUrl must include a host".to_owned(),
        ));
    }
    let normalized = parsed.to_string();
    if normalized.chars().count() > WEBSITE_URL_MAX_CHARS {
        return Err(StoreError::InvalidInput(format!(
            "websiteUrl must be at most {WEBSITE_URL_MAX_CHARS} characters"
        )));
    }
    Ok(Some(normalized))
}

fn normalize_email(value: &str) -> Result<Option<String>, StoreError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    match magic_link::normalize_email(trimmed) {
        Ok(address) => Ok(Some(address)),
        Err(MagicLinkError::Invalid(detail)) => Err(StoreError::InvalidInput(detail)),
        Err(_) => Err(StoreError::InvalidInput(
            "email is not a valid address".to_owned(),
        )),
    }
}

type SettingsUpdateRow = (
    bool,
    Option<String>,
    bool,
    Option<i64>,
    Option<String>,
    bool,
);

/// Update the authenticated account's public-profile settings.
///
/// The transaction serializes with account administration through the existing
/// advisory lock, validates every field before changing anything, and writes
/// audit rows for display-name and profile-setting changes.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for a missing or inactive account,
/// [`StoreError::AccountExists`] for a duplicate active display name and
/// [`StoreError::InvalidInput`] for an invalid field or unavailable email.
#[allow(clippy::too_many_lines)] // one explicit ordered validation/update transaction
pub async fn update_settings(
    pool: &PgPool,
    account: PublicId<kind::Account>,
    update: &ProfileSettingsUpdate,
    actor: &str,
) -> Result<ProfileSettings, StoreError> {
    let new_display_name = update
        .display_name
        .as_deref()
        .map(super::invitations::validate_display_name)
        .transpose()?;
    let new_tagline = match &update.tagline {
        Some(Some(value)) => Some(normalize_tagline(value)?),
        Some(None) => Some(None),
        None => None,
    };
    let new_website_url = match &update.website_url {
        Some(Some(value)) => Some(normalize_website_url(value)?),
        Some(None) => Some(None),
        None => None,
    };
    let new_email = match &update.email {
        Some(Some(value)) => Some(normalize_email(value)?),
        Some(None) => Some(None),
        None => None,
    };

    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(accounts::ADMINISTRATION_LOCK)
        .execute(&mut *tx)
        .await?;
    ensure_row_tx(&mut tx, account).await?;

    let account_row: Option<(i64, String, String)> = sqlx::query_as(
        "SELECT id, display_name, status FROM account WHERE public_id = $1 FOR UPDATE",
    )
    .bind(account.as_uuid())
    .fetch_optional(&mut *tx)
    .await?;
    let Some((account_key, current_display_name, status)) = account_row else {
        return Err(StoreError::NotFound);
    };
    if status != "active" {
        return Err(StoreError::NotFound);
    }

    let profile_row: Option<SettingsUpdateRow> = sqlx::query_as(
        "SELECT is_public, tagline, show_email, public_email_contact_id, \
                    website_url, show_website_url \
             FROM account_public_profile WHERE account_id = $1 FOR UPDATE",
    )
    .bind(account_key)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((
        current_is_public,
        current_tagline,
        current_show_email,
        current_contact_id,
        current_website_url,
        current_show_website_url,
    )) = profile_row
    else {
        return Err(StoreError::NotFound);
    };

    let display_name_changed = new_display_name
        .as_ref()
        .is_some_and(|name| name != &current_display_name);
    let final_display_name = new_display_name.unwrap_or(current_display_name);
    if display_name_changed {
        accounts::update_display_name_locked(&mut tx, account, &final_display_name, actor).await?;
    }

    let current_contact_valid: bool = match current_contact_id {
        Some(contact_id) => sqlx::query_as::<_, (i32,)>(
            "SELECT 1 FROM auth_contact \
             WHERE id = $1 AND account_id = $2 AND kind = 'email' \
               AND verified_at IS NOT NULL AND retired_at IS NULL",
        )
        .bind(contact_id)
        .bind(account_key)
        .fetch_optional(&mut *tx)
        .await?
        .is_some(),
        None => false,
    };
    let current_selected_id = current_contact_id.filter(|_| current_contact_valid);

    let (mut final_contact_id, email_explicitly_cleared) = match &new_email {
        Some(Some(address)) => {
            let contact: Option<(i64,)> = sqlx::query_as(
                "SELECT id FROM auth_contact \
                 WHERE account_id = $1 AND kind = 'email' AND address = $2 \
                   AND verified_at IS NOT NULL AND retired_at IS NULL",
            )
            .bind(account_key)
            .bind(address)
            .fetch_optional(&mut *tx)
            .await?;
            let Some((contact_id,)) = contact else {
                return Err(StoreError::InvalidInput(
                    "selected email must be a verified account contact".to_owned(),
                ));
            };
            (Some(contact_id), false)
        }
        Some(None) => (None, true),
        None => (current_selected_id, false),
    };

    let final_show_email = update.show_email.unwrap_or(current_show_email);
    if final_show_email && final_contact_id.is_none() {
        if email_explicitly_cleared {
            return Err(StoreError::InvalidInput(
                "showEmail requires a verified email".to_owned(),
            ));
        }
        let first: Option<(i64,)> = sqlx::query_as(
            "SELECT id FROM auth_contact \
             WHERE account_id = $1 AND kind = 'email' \
               AND verified_at IS NOT NULL AND retired_at IS NULL \
             ORDER BY created_at, id LIMIT 1",
        )
        .bind(account_key)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((contact_id,)) = first else {
            return Err(StoreError::InvalidInput(
                "no verified email is available to display".to_owned(),
            ));
        };
        final_contact_id = Some(contact_id);
    }

    let final_is_public = update.is_public.unwrap_or(current_is_public);
    let final_tagline = new_tagline.unwrap_or_else(|| current_tagline.clone());
    let final_website_url = new_website_url.unwrap_or_else(|| current_website_url.clone());
    let final_show_website_url = update.show_website_url.unwrap_or(current_show_website_url);

    let profile_changed = final_is_public != current_is_public
        || final_tagline != current_tagline
        || final_show_email != current_show_email
        || final_contact_id != current_contact_id
        || final_website_url != current_website_url
        || final_show_website_url != current_show_website_url;

    sqlx::query(
        "UPDATE account_public_profile \
         SET is_public = $2, tagline = $3, show_email = $4, \
             public_email_contact_id = $5, website_url = $6, \
             show_website_url = $7, updated_at = now() \
         WHERE account_id = $1",
    )
    .bind(account_key)
    .bind(final_is_public)
    .bind(final_tagline.as_deref())
    .bind(final_show_email)
    .bind(final_contact_id)
    .bind(final_website_url.as_deref())
    .bind(final_show_website_url)
    .execute(&mut *tx)
    .await?;

    if profile_changed {
        let mut detail = Vec::new();
        if final_is_public != current_is_public {
            detail.push(format!("isPublic={final_is_public}"));
        }
        if final_tagline != current_tagline {
            detail.push(format!(
                "tagline={}",
                if final_tagline.is_some() {
                    "set"
                } else {
                    "cleared"
                }
            ));
        }
        if final_show_email != current_show_email {
            detail.push(format!("showEmail={final_show_email}"));
        }
        if final_contact_id != current_contact_id {
            detail.push("publicEmail=changed".to_owned());
        }
        if final_website_url != current_website_url {
            detail.push(format!(
                "websiteUrl={}",
                if final_website_url.is_some() {
                    "set"
                } else {
                    "cleared"
                }
            ));
        }
        if final_show_website_url != current_show_website_url {
            detail.push(format!("showWebsiteUrl={final_show_website_url}"));
        }
        sqlx::query(
            "INSERT INTO operations_audit (actor, action, target, detail) \
             VALUES ($1, 'account.public_profile', $2, $3)",
        )
        .bind(actor)
        .bind(account.to_hyphenated())
        .bind(detail.join("; "))
        .execute(&mut *tx)
        .await?;
    }

    let result = settings_in_tx(&mut tx, account).await?;
    let result = result.ok_or(StoreError::NotFound)?;
    tx.commit().await?;
    Ok(result)
}

type PublicIdentityRow = (
    Uuid,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
    Option<i32>,
);

async fn identity_by_identifier(
    pool: &PgPool,
    identifier: &str,
) -> Result<Option<PublicIdentity>, StoreError> {
    let rows: Vec<PublicIdentityRow> = sqlx::query_as(
        "SELECT a.public_id, p.profile_key, a.display_name, p.tagline, \
                CASE WHEN p.show_email THEN c.address ELSE NULL END, \
                CASE WHEN p.show_website_url THEN p.website_url ELSE NULL END, \
                (EXTRACT(EPOCH FROM a.created_at) * 1000)::bigint, \
                (SELECT av.revision FROM artwork av \
                  WHERE av.owner_kind = 'account' AND av.owner_public_id = a.public_id \
                    AND av.retired_at IS NULL LIMIT 1) \
         FROM account_public_profile p \
         JOIN account a ON a.id = p.account_id \
         LEFT JOIN auth_contact c ON c.id = p.public_email_contact_id \
           AND c.account_id = a.id AND c.kind = 'email' \
           AND c.verified_at IS NOT NULL AND c.retired_at IS NULL \
         WHERE p.is_public = TRUE AND a.status = 'active' \
           AND (p.profile_key = lower($1) \
                OR a.public_id::text = lower($1) \
                OR EXISTS (SELECT 1 FROM auth_contact ec \
                            WHERE ec.account_id = a.id AND ec.kind = 'email' \
                              AND ec.address = lower($1) \
                              AND ec.verified_at IS NOT NULL \
                              AND ec.retired_at IS NULL)) \
         LIMIT 1",
    )
    .bind(identifier)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().next().map(
        |(
            account,
            profile_key,
            display_name,
            tagline,
            email,
            website_url,
            created_at_ms,
            avatar_revision,
        )| PublicIdentity {
            account: PublicId::from_uuid(account),
            profile_key,
            display_name,
            tagline,
            email,
            website_url,
            created_at_ms,
            avatar_revision,
        },
    ))
}

/// Resolve a public profile identifier to a public-safe identity.
///
/// Unknown, private and disabled accounts all return `None`.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn public_identity(
    pool: &PgPool,
    identifier: &str,
) -> Result<Option<PublicIdentity>, StoreError> {
    identity_by_identifier(pool, identifier).await
}

async fn counts(
    pool: &PgPool,
    account: PublicId<kind::Account>,
) -> Result<PublicProfileCounts, StoreError> {
    let row: (i64, i64, i64, i64, i64) = sqlx::query_as(
        "WITH target AS ( \
             SELECT id, public_id::text AS public_id FROM account WHERE public_id = $1 \
         ) \
         SELECT \
           (SELECT count(*)::bigint FROM listening_event e JOIN target t \
              ON e.listener_id = t.public_id \
              WHERE e.listener_namespace = 'account' AND e.qualification = 'qualified'), \
           (SELECT COALESCE(sum(e.played_ms), 0)::bigint FROM listening_event e JOIN target t \
              ON e.listener_id = t.public_id \
              WHERE e.listener_namespace = 'account' AND e.qualification = 'qualified'), \
           (SELECT count(DISTINCT e.track_id)::bigint FROM listening_event e JOIN target t \
              ON e.listener_id = t.public_id \
              WHERE e.listener_namespace = 'account' AND e.qualification = 'qualified'), \
           (SELECT count(DISTINCT c.artist_id)::bigint FROM listening_event e JOIN target t \
              ON e.listener_id = t.public_id \
              JOIN track_artist_credit c ON c.track_id = e.track_id \
              WHERE e.listener_namespace = 'account' AND e.qualification = 'qualified' \
                AND c.role = 'primary_artist'), \
           (SELECT count(DISTINCT m.release_id)::bigint FROM listening_event e JOIN target t \
              ON e.listener_id = t.public_id \
              JOIN release_membership m ON m.track_id = e.track_id \
              WHERE e.listener_namespace = 'account' AND e.qualification = 'qualified')",
    )
    .bind(account.as_uuid())
    .fetch_one(pool)
    .await?;
    Ok(PublicProfileCounts {
        qualified_plays: row.0,
        played_ms: row.1,
        distinct_tracks: row.2,
        distinct_artists: row.3,
        distinct_releases: row.4,
    })
}

async fn track_durations(
    pool: &PgPool,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, Option<i64>>, StoreError> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Uuid, Option<i64>)> = sqlx::query_as(
        "SELECT t.public_id, a.duration_ms FROM track t \
         LEFT JOIN media_asset a ON a.id = t.preferred_asset_id \
         WHERE t.public_id = ANY($1)",
    )
    .bind(ids)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().collect())
}

async fn release_artists(
    pool: &PgPool,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, (Uuid, String)>, StoreError> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT r.public_id, a.public_id, a.display_name \
         FROM release r JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.public_id = ANY($1)",
    )
    .bind(ids)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(release, artist, name)| (release, (artist, name)))
        .collect())
}

type TrackContextFields = (
    Option<PublicId<kind::Artist>>,
    Option<String>,
    Option<PublicId<kind::Release>>,
    Option<String>,
);

fn context_fields(context: Option<&TrackContextRow>) -> TrackContextFields {
    context.map_or((None, None, None, None), |context| {
        (
            context.artist_id,
            context.artist_name.clone(),
            context.release_id,
            context.release_title.clone(),
        )
    })
}

/// Load a bounded public profile projection for one identifier.
///
/// # Errors
/// Returns [`StoreError`] for database failure or an invalid timezone.
#[allow(clippy::too_many_lines)] // one bounded public projection with shared context queries
pub async fn load_public(
    pool: &PgPool,
    identifier: &str,
    now: Timestamp,
    timezone: &str,
) -> Result<Option<PublicProfileData>, StoreError> {
    let Some(identity) = identity_by_identifier(pool, identifier).await? else {
        return Ok(None);
    };
    let now_ms = i64::try_from(now.as_millis()).unwrap_or(i64::MAX);
    let from_ms = now_ms.saturating_sub(profile::STATS_WINDOW_DAYS * 24 * 60 * 60 * 1_000);
    let listener_id = identity.account.to_hyphenated();

    let counts = counts(pool, identity.account).await?;
    let report = history::report(
        pool,
        &listener_id,
        from_ms,
        now_ms,
        timezone,
        profile::TOP_LIMIT,
    )
    .await?;
    let recent_events =
        history::history(pool, &listener_id, 0, now_ms, None, profile::RECENT_LIMIT).await?;

    let ListeningReport {
        totals,
        days,
        top_tracks: top_track_rows,
        top_artists,
        top_releases: top_release_rows,
    } = report;

    let mut track_ids: Vec<Uuid> = top_track_rows
        .iter()
        .map(|track| track.id.as_uuid())
        .collect();
    track_ids.extend(recent_events.iter().map(|event| event.track.as_uuid()));
    let unique_track_ids: Vec<Uuid> = track_ids
        .into_iter()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let contexts = query::track_context(pool, &unique_track_ids).await?;
    let durations = track_durations(pool, &unique_track_ids).await?;

    let top_release_ids: Vec<Uuid> = top_release_rows
        .iter()
        .map(|release| release.id.as_uuid())
        .collect();
    let release_artists = release_artists(pool, &top_release_ids).await?;

    let top_tracks = top_track_rows
        .into_iter()
        .map(|track| {
            let context = contexts.get(&track.id.as_uuid());
            let (artist_id, artist_name, release_id, release_title) = context_fields(context);
            PublicProfileTrack {
                track: track.id,
                title: track.name,
                plays: track.plays,
                played_ms: track.played_ms,
                duration_ms: durations.get(&track.id.as_uuid()).copied().flatten(),
                artist_id,
                artist_name,
                release_id,
                release_title,
            }
        })
        .collect();

    let top_releases = top_release_rows
        .into_iter()
        .map(|release| {
            let artist = release_artists.get(&release.id.as_uuid());
            PublicProfileRelease {
                release: release.id,
                title: release.title,
                plays: release.plays,
                played_ms: release.played_ms,
                artist_id: artist.map(|(artist, _)| PublicId::from_uuid(*artist)),
                artist_name: artist.map(|(_, name)| name.clone()),
            }
        })
        .collect();

    let recent = recent_events
        .into_iter()
        .map(|event| {
            let context = contexts.get(&event.track.as_uuid());
            let (artist_id, artist_name, release_id, release_title) = context_fields(context);
            PublicProfileActivity {
                id: event.public_id,
                track: event.track,
                title: event.title,
                occurred_at_ms: event.occurred_at_ms,
                played_ms: event.played_ms,
                duration_ms: durations.get(&event.track.as_uuid()).copied().flatten(),
                artist_id,
                artist_name,
                release_id,
                release_title,
            }
        })
        .collect();

    let playlists =
        playlists::list_public_for_account(pool, identity.account.as_uuid(), PUBLIC_PLAYLIST_LIMIT)
            .await?;

    Ok(Some(PublicProfileData {
        identity,
        counts,
        stats: PublicProfileStats {
            totals,
            days,
            top_tracks,
            top_artists,
            top_releases,
        },
        stats_from_ms: from_ms,
        stats_to_ms: now_ms,
        stats_timezone: timezone.to_owned(),
        recent,
        playlists,
    }))
}
