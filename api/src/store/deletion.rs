//! Administrative hard deletion of canonical catalog entities.
//!
//! The owner instruction of 2026-12-06 requires an administrator or catalog
//! editor to be able to delete any Artist, Release or Track, optionally taking
//! the Artist's Releases or a Release's exclusive Tracks with it. The canonical
//! schema has no `ON DELETE CASCADE` for these entities, so this module performs
//! the ordered cleanup explicitly in one transaction and returns the storage
//! paths that may be unlinked after the commit.
//!
//! Deliberate safety rules:
//!
//! * The reserved system Artist (Various Artists) is never deletable.
//! * An Artist with Releases can only be deleted when the caller explicitly
//!   requests deletion of those Releases.
//! * A shared Track (a Track still on another Release) is detached, not
//!   deleted, when a Release cascade runs. Deleting shared bytes would corrupt
//!   another Release.
//! * File removal is reference-aware and happens after the database commit. A
//!   missing volume leaves an orphaned object for bounded cleanup instead of
//!   failing the catalog operation.

use melodee_domain::public_id::{PublicId, kind};
use sqlx::types::Uuid;
use sqlx::{PgPool, Postgres, Transaction};

use super::{StoreError, operations};

/// Counts and outcomes of one deletion.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct DeletionReport {
    /// Releases deleted.
    pub releases_deleted: i64,
    /// Tracks deleted.
    pub tracks_deleted: i64,
    /// Shared tracks detached from a deleted Release.
    pub tracks_detached: i64,
    /// Release membership rows deleted.
    pub memberships_deleted: i64,
    /// Artist/release/track credit rows deleted.
    pub credits_deleted: i64,
    /// Listener-state rows (favorites, ratings, dislikes, pins, genres, history)
    /// deleted.
    pub listener_rows_deleted: i64,
    /// Media asset rows deleted.
    pub assets_deleted: i64,
    /// Artwork revisions deleted.
    pub artwork_rows_deleted: i64,
    /// Redirect and merge-journal rows deleted.
    pub redirects_deleted: i64,
    /// Track merge rows deleted.
    pub merge_rows_deleted: i64,
    /// Public shares deleted.
    pub shares_deleted: i64,
    /// Storage objects whose row reference is gone but bytes could not be
    /// removed immediately.
    pub storage_cleanup_pending: i64,
}

/// One completed deletion transaction plus the files that may now be removed.
#[derive(Debug, Default, Clone)]
pub struct DeletionOutcome {
    /// Counts.
    pub report: DeletionReport,
    /// `(storage_volume_id, relative_path)` pairs from asset locations.
    pub asset_paths: Vec<(i64, String)>,
    /// `(storage_volume_id, relative_path)` pairs from artwork originals and
    /// derivatives.
    pub artwork_paths: Vec<(i64, String)>,
    /// Fingerprint payload paths (content-addressed, no volume column).
    pub fingerprint_paths: Vec<String>,
}

#[derive(Default)]
struct Cleanup {
    report: DeletionReport,
    asset_paths: Vec<(i64, String)>,
    artwork_paths: Vec<(i64, String)>,
    fingerprint_paths: Vec<String>,
}

fn add(count: &mut i64, affected: u64) {
    *count = count.saturating_add(i64::try_from(affected).unwrap_or(i64::MAX));
}

async fn delete_artwork_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    owner_kind: &str,
    owner_public: Uuid,
    cleanup: &mut Cleanup,
) -> Result<(), StoreError> {
    let variants: Vec<(i64, String)> = sqlx::query_as(
        "SELECT storage_volume_id, relative_path FROM artwork_variant \
         WHERE artwork_id IN (SELECT id FROM artwork WHERE owner_kind = $1 \
             AND owner_public_id = $2)",
    )
    .bind(owner_kind)
    .bind(owner_public)
    .fetch_all(&mut **tx)
    .await?;
    let originals: Vec<(i64, String)> = sqlx::query_as(
        "SELECT storage_volume_id, relative_path FROM artwork \
         WHERE owner_kind = $1 AND owner_public_id = $2",
    )
    .bind(owner_kind)
    .bind(owner_public)
    .fetch_all(&mut **tx)
    .await?;
    let deleted_variants = sqlx::query(
        "DELETE FROM artwork_variant WHERE artwork_id IN (SELECT id FROM artwork \
         WHERE owner_kind = $1 AND owner_public_id = $2)",
    )
    .bind(owner_kind)
    .bind(owner_public)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    let deleted_artwork =
        sqlx::query("DELETE FROM artwork WHERE owner_kind = $1 AND owner_public_id = $2")
            .bind(owner_kind)
            .bind(owner_public)
            .execute(&mut **tx)
            .await?
            .rows_affected();
    cleanup.artwork_paths.extend(originals);
    cleanup.artwork_paths.extend(variants);
    add(&mut cleanup.report.artwork_rows_deleted, deleted_artwork);
    let _ = deleted_variants;
    Ok(())
}

async fn delete_shares_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    target_kind: &str,
    target_public: Uuid,
    cleanup: &mut Cleanup,
) -> Result<(), StoreError> {
    if target_kind == "track" {
        // Stream access rows for a playlist share also name a Track UUID.
        sqlx::query("DELETE FROM public_share_access WHERE track_public_id = $1")
            .bind(target_public)
            .execute(&mut **tx)
            .await?;
    }
    let share_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM public_share WHERE target_kind = $1 AND target_public_id = $2",
    )
    .bind(target_kind)
    .bind(target_public)
    .fetch_all(&mut **tx)
    .await?;
    if share_ids.is_empty() {
        return Ok(());
    }
    sqlx::query("DELETE FROM public_share_access WHERE share_id = ANY($1)")
        .bind(&share_ids)
        .execute(&mut **tx)
        .await?;
    let deleted = sqlx::query("DELETE FROM public_share WHERE id = ANY($1)")
        .bind(&share_ids)
        .execute(&mut **tx)
        .await?
        .rows_affected();
    add(&mut cleanup.report.shares_deleted, deleted);
    Ok(())
}

async fn delete_merge_journal_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    track_id: i64,
    cleanup: &mut Cleanup,
) -> Result<(), StoreError> {
    let merge_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM track_merge WHERE from_track_id = $1 OR to_track_id = $1",
    )
    .bind(track_id)
    .fetch_all(&mut **tx)
    .await?;
    if merge_ids.is_empty() {
        return Ok(());
    }
    for table in [
        "track_merge_reference",
        "track_merge_dropped_credit",
        "track_merge_favorite",
        "track_merge_rating",
        "track_merge_dislike",
        "track_merge_genre",
        "track_merge_history_summary",
        "track_merge_dropped_field_lock",
        "track_merge_dropped_asset_lock",
        "track_merge_pin",
    ] {
        let statement = format!("DELETE FROM {table} WHERE merge_id = ANY($1)");
        sqlx::query(sqlx::AssertSqlSafe(statement))
            .bind(&merge_ids)
            .execute(&mut **tx)
            .await?;
    }
    let deleted = sqlx::query("DELETE FROM track_merge WHERE id = ANY($1)")
        .bind(&merge_ids)
        .execute(&mut **tx)
        .await?
        .rows_affected();
    add(&mut cleanup.report.merge_rows_deleted, deleted);
    Ok(())
}

#[allow(clippy::too_many_lines)] // ordered explicit cleanup of every dependency
async fn delete_track_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    track_id: i64,
    track_public: Uuid,
    cleanup: &mut Cleanup,
) -> Result<(), StoreError> {
    delete_merge_journal_in_tx(tx, track_id, cleanup).await?;

    add(
        &mut cleanup.report.redirects_deleted,
        sqlx::query("DELETE FROM track_redirect WHERE from_track_id = $1 OR to_track_id = $1")
            .bind(track_id)
            .execute(&mut **tx)
            .await?
            .rows_affected(),
    );
    sqlx::query("UPDATE track SET preferred_asset_id = NULL WHERE id = $1")
        .bind(track_id)
        .execute(&mut **tx)
        .await?;
    // Listening events must not block membership removal.
    sqlx::query(
        "UPDATE listening_event SET membership_id = NULL \
         WHERE membership_id IN (SELECT id FROM release_membership WHERE track_id = $1)",
    )
    .bind(track_id)
    .execute(&mut **tx)
    .await?;
    add(
        &mut cleanup.report.listener_rows_deleted,
        sqlx::query("DELETE FROM listening_event WHERE track_id = $1")
            .bind(track_id)
            .execute(&mut **tx)
            .await?
            .rows_affected(),
    );
    add(
        &mut cleanup.report.memberships_deleted,
        sqlx::query("DELETE FROM release_membership WHERE track_id = $1")
            .bind(track_id)
            .execute(&mut **tx)
            .await?
            .rows_affected(),
    );
    add(
        &mut cleanup.report.credits_deleted,
        sqlx::query("DELETE FROM track_artist_credit WHERE track_id = $1")
            .bind(track_id)
            .execute(&mut **tx)
            .await?
            .rows_affected(),
    );
    for table in [
        "track_favorite",
        "track_rating",
        "track_dislike",
        "track_pin",
        "track_genre",
        "historical_play_summary",
        "track_field_lock",
        "track_asset_lock",
    ] {
        let statement = format!("DELETE FROM {table} WHERE track_id = $1");
        add(
            &mut cleanup.report.listener_rows_deleted,
            sqlx::query(sqlx::AssertSqlSafe(statement))
                .bind(track_id)
                .execute(&mut **tx)
                .await?
                .rows_affected(),
        );
    }
    add(
        &mut cleanup.report.listener_rows_deleted,
        sqlx::query("DELETE FROM playlist_entry WHERE track_id = $1")
            .bind(track_id)
            .execute(&mut **tx)
            .await?
            .rows_affected(),
    );
    sqlx::query(
        "UPDATE user_state_import_item SET target_track_id = NULL WHERE target_track_id = $1",
    )
    .bind(track_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "UPDATE user_state_unresolved SET resolved_track_id = NULL, resolved_at = NULL \
         WHERE resolved_track_id = $1",
    )
    .bind(track_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query("UPDATE playlist_evaluation_item SET track_id = NULL WHERE track_id = $1")
        .bind(track_id)
        .execute(&mut **tx)
        .await?;
    // Quality rows reference both the Track and, optionally, a media asset.
    sqlx::query("DELETE FROM quality_assessment WHERE track_id = $1")
        .bind(track_id)
        .execute(&mut **tx)
        .await?;

    let asset_ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM media_asset WHERE track_id = $1")
        .bind(track_id)
        .fetch_all(&mut **tx)
        .await?;
    if !asset_ids.is_empty() {
        let locations: Vec<(i64, String)> = sqlx::query_as(
            "SELECT volume_id, relative_path FROM asset_location \
             WHERE asset_id = ANY($1)",
        )
        .bind(&asset_ids)
        .fetch_all(&mut **tx)
        .await?;
        let fingerprints: Vec<String> = sqlx::query_scalar(
            "SELECT payload_relative_path FROM media_fingerprint WHERE media_asset_id = ANY($1)",
        )
        .bind(&asset_ids)
        .fetch_all(&mut **tx)
        .await?;
        cleanup.asset_paths.extend(locations);
        cleanup.fingerprint_paths.extend(fingerprints);
        // A merge journal on another Track may still name one of these assets
        // as a preferred snapshot; detach it before the asset row is removed.
        sqlx::query(
            "UPDATE track_merge SET from_preferred_asset_id = NULL \
             WHERE from_preferred_asset_id = ANY($1)",
        )
        .bind(&asset_ids)
        .execute(&mut **tx)
        .await?;
        sqlx::query(
            "UPDATE track_merge SET to_preferred_asset_id = NULL \
             WHERE to_preferred_asset_id = ANY($1)",
        )
        .bind(&asset_ids)
        .execute(&mut **tx)
        .await?;
        // Quality evidence may outlive its preferred asset reference.
        sqlx::query("UPDATE quality_assessment SET asset_id = NULL WHERE asset_id = ANY($1)")
            .bind(&asset_ids)
            .execute(&mut **tx)
            .await?;
        sqlx::query("DELETE FROM asset_pin WHERE asset_id = ANY($1)")
            .bind(&asset_ids)
            .execute(&mut **tx)
            .await?;
        sqlx::query("DELETE FROM asset_location WHERE asset_id = ANY($1)")
            .bind(&asset_ids)
            .execute(&mut **tx)
            .await?;
        sqlx::query("DELETE FROM media_fingerprint WHERE media_asset_id = ANY($1)")
            .bind(&asset_ids)
            .execute(&mut **tx)
            .await?;
        let deleted = sqlx::query("DELETE FROM media_asset WHERE id = ANY($1)")
            .bind(&asset_ids)
            .execute(&mut **tx)
            .await?
            .rows_affected();
        add(&mut cleanup.report.assets_deleted, deleted);
    }
    delete_artwork_in_tx(tx, "track", track_public, cleanup).await?;
    delete_shares_in_tx(tx, "track", track_public, cleanup).await?;
    sqlx::query("DELETE FROM track WHERE id = $1")
        .bind(track_id)
        .execute(&mut **tx)
        .await?;
    cleanup.report.tracks_deleted = cleanup.report.tracks_deleted.saturating_add(1);
    Ok(())
}

#[allow(clippy::too_many_lines)] // ordered explicit cleanup of every dependency
async fn delete_release_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    release_id: i64,
    release_public: Uuid,
    delete_tracks: bool,
    cleanup: &mut Cleanup,
) -> Result<(), StoreError> {
    if delete_tracks {
        let track_ids: Vec<i64> = sqlx::query_scalar(
            "SELECT DISTINCT track_id FROM release_membership WHERE release_id = $1",
        )
        .bind(release_id)
        .fetch_all(&mut **tx)
        .await?;
        for track_id in track_ids {
            let other_memberships: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM release_membership \
                 WHERE track_id = $1 AND release_id <> $2",
            )
            .bind(track_id)
            .bind(release_id)
            .fetch_one(&mut **tx)
            .await?;
            if other_memberships > 0 {
                cleanup.report.tracks_detached = cleanup.report.tracks_detached.saturating_add(1);
                continue;
            }
            let track_public: Uuid =
                sqlx::query_scalar("SELECT public_id FROM track WHERE id = $1")
                    .bind(track_id)
                    .fetch_one(&mut **tx)
                    .await?;
            delete_track_in_tx(tx, track_id, track_public, cleanup).await?;
        }
    }
    sqlx::query(
        "UPDATE listening_event SET membership_id = NULL \
         WHERE membership_id IN (SELECT id FROM release_membership WHERE release_id = $1)",
    )
    .bind(release_id)
    .execute(&mut **tx)
    .await?;
    add(
        &mut cleanup.report.memberships_deleted,
        sqlx::query("DELETE FROM release_membership WHERE release_id = $1")
            .bind(release_id)
            .execute(&mut **tx)
            .await?
            .rows_affected(),
    );
    add(
        &mut cleanup.report.credits_deleted,
        sqlx::query("DELETE FROM release_credit WHERE release_id = $1")
            .bind(release_id)
            .execute(&mut **tx)
            .await?
            .rows_affected(),
    );
    sqlx::query("DELETE FROM release_alias WHERE release_id = $1")
        .bind(release_id)
        .execute(&mut **tx)
        .await?;
    for table in [
        "release_field_lock",
        "release_favorite",
        "release_rating",
        "release_dislike",
        "release_pin",
    ] {
        let statement = format!("DELETE FROM {table} WHERE release_id = $1");
        add(
            &mut cleanup.report.listener_rows_deleted,
            sqlx::query(sqlx::AssertSqlSafe(statement))
                .bind(release_id)
                .execute(&mut **tx)
                .await?
                .rows_affected(),
        );
    }
    sqlx::query(
        "UPDATE user_state_import_item SET target_release_id = NULL \
         WHERE target_release_id = $1",
    )
    .bind(release_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "UPDATE user_state_unresolved SET resolved_release_id = NULL, resolved_at = NULL \
         WHERE resolved_release_id = $1",
    )
    .bind(release_id)
    .execute(&mut **tx)
    .await?;
    delete_artwork_in_tx(tx, "release", release_public, cleanup).await?;
    add(
        &mut cleanup.report.redirects_deleted,
        sqlx::query(
            "DELETE FROM release_redirect WHERE from_release_id = $1 OR to_release_id = $1",
        )
        .bind(release_id)
        .execute(&mut **tx)
        .await?
        .rows_affected(),
    );
    delete_shares_in_tx(tx, "release", release_public, cleanup).await?;
    sqlx::query("DELETE FROM release WHERE id = $1")
        .bind(release_id)
        .execute(&mut **tx)
        .await?;
    cleanup.report.releases_deleted = cleanup.report.releases_deleted.saturating_add(1);
    Ok(())
}

#[allow(clippy::too_many_lines)] // ordered explicit cleanup of every dependency
async fn delete_artist_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    artist_id: i64,
    artist_public: Uuid,
    delete_releases: bool,
    cleanup: &mut Cleanup,
) -> Result<(), StoreError> {
    let system_key: Option<Option<String>> =
        sqlx::query_scalar("SELECT system_key FROM artist WHERE id = $1")
            .bind(artist_id)
            .fetch_optional(&mut **tx)
            .await?;
    let Some(system_key) = system_key else {
        return Err(StoreError::NotFound);
    };
    if system_key.is_some() {
        return Err(StoreError::ReservedArtistProtected);
    }
    let release_ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM release WHERE main_artist_id = $1")
            .bind(artist_id)
            .fetch_all(&mut **tx)
            .await?;
    if !release_ids.is_empty() && !delete_releases {
        return Err(StoreError::ArtistHasReleases {
            releases: i64::try_from(release_ids.len()).unwrap_or(i64::MAX),
        });
    }
    if delete_releases {
        for release_id in release_ids {
            let release_public: Uuid =
                sqlx::query_scalar("SELECT public_id FROM release WHERE id = $1")
                    .bind(release_id)
                    .fetch_one(&mut **tx)
                    .await?;
            // The Artist option deletes Releases only; Tracks stay in the
            // catalog and are deleted explicitly by a Release/Track request.
            delete_release_in_tx(tx, release_id, release_public, false, cleanup).await?;
        }
    }
    add(
        &mut cleanup.report.credits_deleted,
        sqlx::query("DELETE FROM track_artist_credit WHERE artist_id = $1")
            .bind(artist_id)
            .execute(&mut **tx)
            .await?
            .rows_affected(),
    );
    add(
        &mut cleanup.report.credits_deleted,
        sqlx::query("DELETE FROM release_credit WHERE artist_id = $1")
            .bind(artist_id)
            .execute(&mut **tx)
            .await?
            .rows_affected(),
    );
    sqlx::query("UPDATE playlist SET concert_artist_id = NULL WHERE concert_artist_id = $1")
        .bind(artist_id)
        .execute(&mut **tx)
        .await?;
    add(
        &mut cleanup.report.listener_rows_deleted,
        sqlx::query("DELETE FROM track_merge_dropped_credit WHERE artist_id = $1")
            .bind(artist_id)
            .execute(&mut **tx)
            .await?
            .rows_affected(),
    );
    for table in [
        "artist_alias",
        "artist_external_identifier",
        "artist_field_lock",
        "artist_favorite",
        "artist_rating",
        "artist_dislike",
        "artist_pin",
    ] {
        let statement = format!("DELETE FROM {table} WHERE artist_id = $1");
        add(
            &mut cleanup.report.listener_rows_deleted,
            sqlx::query(sqlx::AssertSqlSafe(statement))
                .bind(artist_id)
                .execute(&mut **tx)
                .await?
                .rows_affected(),
        );
    }
    sqlx::query(
        "UPDATE user_state_import_item SET target_artist_id = NULL WHERE target_artist_id = $1",
    )
    .bind(artist_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "UPDATE user_state_unresolved SET resolved_artist_id = NULL, resolved_at = NULL \
         WHERE resolved_artist_id = $1",
    )
    .bind(artist_id)
    .execute(&mut **tx)
    .await?;
    delete_artwork_in_tx(tx, "artist", artist_public, cleanup).await?;
    add(
        &mut cleanup.report.redirects_deleted,
        sqlx::query("DELETE FROM artist_redirect WHERE from_artist_id = $1 OR to_artist_id = $1")
            .bind(artist_id)
            .execute(&mut **tx)
            .await?
            .rows_affected(),
    );
    // ADR-0063-C07: remove Artist relationships touching the deleted Artist without
    // modifying any related Artist's releases, artwork, metadata, or listener state.
    sqlx::query(
        "DELETE FROM artist_relationship WHERE source_artist_id = $1 OR target_artist_id = $1",
    )
    .bind(artist_id)
    .execute(&mut **tx)
    .await?;
    sqlx::query("DELETE FROM artist WHERE id = $1")
        .bind(artist_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Delete one Release inside an existing transaction, leaving its Tracks.
///
/// Used by the ADR-0074 Artist merge after memberships and release-level state
/// have been moved to the surviving Release.
pub(crate) async fn delete_release_empty_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    release_id: i64,
    release_public: Uuid,
) -> Result<DeletionOutcome, StoreError> {
    let mut cleanup = Cleanup::default();
    delete_release_in_tx(tx, release_id, release_public, false, &mut cleanup).await?;
    Ok(finish(cleanup))
}

/// Delete one Artist inside an existing transaction after its references moved.
///
/// The ADR-0074 merge has already moved every Release and every transferable
/// reference to the target Artist; this deletes the remaining source row and any
/// intentional leftovers (conflicting locks/artwork/redirects). It refuses while
/// a Release still names the Artist, so a missed mapping cannot silently delete a
/// Release.
pub(crate) async fn delete_artist_leftovers_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    artist_id: i64,
    artist_public: Uuid,
) -> Result<DeletionOutcome, StoreError> {
    let mut cleanup = Cleanup::default();
    delete_artist_in_tx(tx, artist_id, artist_public, false, &mut cleanup).await?;
    Ok(finish(cleanup))
}

fn finish(mut cleanup: Cleanup) -> DeletionOutcome {
    cleanup.report.storage_cleanup_pending = 0;
    DeletionOutcome {
        report: cleanup.report,
        asset_paths: cleanup.asset_paths,
        artwork_paths: cleanup.artwork_paths,
        fingerprint_paths: cleanup.fingerprint_paths,
    }
}

async fn request_curation_reconcile(pool: &PgPool, actor: &str) {
    if let Err(error) =
        crate::store::curation_collection::enqueue_reconcile(pool, actor).await
    {
        tracing::warn!(
            code = error.reason_code(),
            "could not request Curation reconciliation after catalog deletion"
        );
    }
}

/// Delete one Track and every dependent row.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown Track or database failure.
pub async fn delete_track(
    pool: &PgPool,
    track: PublicId<kind::Track>,
    actor: &str,
) -> Result<DeletionOutcome, StoreError> {
    let mut tx = pool.begin().await?;
    let row: Option<(i64, Uuid)> =
        sqlx::query_as("SELECT id, public_id FROM track WHERE public_id = $1 FOR UPDATE")
            .bind(track.as_uuid())
            .fetch_optional(&mut *tx)
            .await?;
    let Some((track_id, track_public)) = row else {
        return Err(StoreError::NotFound);
    };
    let mut cleanup = Cleanup::default();
    delete_track_in_tx(&mut tx, track_id, track_public, &mut cleanup).await?;
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        "track.delete",
        &track.to_hyphenated(),
        &format!(
            "tracks={} memberships={} assets={} artwork={}",
            cleanup.report.tracks_deleted,
            cleanup.report.memberships_deleted,
            cleanup.report.assets_deleted,
            cleanup.report.artwork_rows_deleted
        ),
    )
    .await?;
    tx.commit().await?;
    request_curation_reconcile(pool, actor).await;
    Ok(finish(cleanup))
}

/// Delete one Release, optionally taking its exclusive Tracks.
///
/// Shared Tracks are detached because they remain on another Release.
///
/// # Errors
/// Returns [`StoreError::NotFound`] for an unknown Release or database failure.
pub async fn delete_release(
    pool: &PgPool,
    release: PublicId<kind::Release>,
    delete_tracks: bool,
    actor: &str,
) -> Result<DeletionOutcome, StoreError> {
    let mut tx = pool.begin().await?;
    let row: Option<(i64, Uuid)> =
        sqlx::query_as("SELECT id, public_id FROM release WHERE public_id = $1 FOR UPDATE")
            .bind(release.as_uuid())
            .fetch_optional(&mut *tx)
            .await?;
    let Some((release_id, release_public)) = row else {
        return Err(StoreError::NotFound);
    };
    let mut cleanup = Cleanup::default();
    delete_release_in_tx(
        &mut tx,
        release_id,
        release_public,
        delete_tracks,
        &mut cleanup,
    )
    .await?;
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        "release.delete",
        &release.to_hyphenated(),
        &format!(
            "releases={} tracks={} detached={} memberships={} assets={} artwork={}",
            cleanup.report.releases_deleted,
            cleanup.report.tracks_deleted,
            cleanup.report.tracks_detached,
            cleanup.report.memberships_deleted,
            cleanup.report.assets_deleted,
            cleanup.report.artwork_rows_deleted
        ),
    )
    .await?;
    tx.commit().await?;
    request_curation_reconcile(pool, actor).await;
    Ok(finish(cleanup))
}

/// Delete one Artist, optionally taking every Release that names it as main
/// Artist. The reserved system Artist is rejected.
///
/// # Errors
/// Returns [`StoreError::NotFound`], [`StoreError::ReservedArtistProtected`],
/// [`StoreError::ArtistHasReleases`] or a database error.
pub async fn delete_artist(
    pool: &PgPool,
    artist: PublicId<kind::Artist>,
    delete_releases: bool,
    actor: &str,
) -> Result<DeletionOutcome, StoreError> {
    let mut tx = pool.begin().await?;
    let row: Option<(i64, Uuid)> =
        sqlx::query_as("SELECT id, public_id FROM artist WHERE public_id = $1 FOR UPDATE")
            .bind(artist.as_uuid())
            .fetch_optional(&mut *tx)
            .await?;
    let Some((artist_id, artist_public)) = row else {
        return Err(StoreError::NotFound);
    };
    let mut cleanup = Cleanup::default();
    delete_artist_in_tx(
        &mut tx,
        artist_id,
        artist_public,
        delete_releases,
        &mut cleanup,
    )
    .await?;
    operations::insert_audit_in_tx(
        &mut tx,
        actor,
        "artist.delete",
        &artist.to_hyphenated(),
        &format!(
            "releases={} tracks={} credits={} artwork={}",
            cleanup.report.releases_deleted,
            cleanup.report.tracks_deleted,
            cleanup.report.credits_deleted,
            cleanup.report.artwork_rows_deleted
        ),
    )
    .await?;
    tx.commit().await?;
    request_curation_reconcile(pool, actor).await;
    Ok(finish(cleanup))
}
