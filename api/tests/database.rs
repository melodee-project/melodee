//! S0-02 database suite: schema, constraints, coordination and binary-free review.
//!
//! This suite requires a real PostgreSQL server. It is deliberately *not* part of
//! `make test`: run `make test-database`, which creates a throwaway cluster via
//! `scripts/dev-db.sh`. When `MELODEE_TEST_DATABASE_URL` is unset the harness
//! fails loudly instead of reporting a false pass, and it refuses any database
//! whose name does not start with `melodee_test`.
//!
//! Every test creates and drops its own database so tests can run in parallel
//! processes without sharing state.

use melodee_api::Database;
use melodee_api::StoreError;
use melodee_api::ingest::{self, CaptureContext};
use melodee_api::media::{digest_of, publish_file};
use melodee_api::storage::{MediaFormat, Volume, VolumeStatus};
use melodee_api::store::catalog::{
    self, ArtistResolution, NewMediaAsset, NewMembership, NewRelease,
};
use melodee_api::store::favorites as favorites_store;
use melodee_api::store::fingerprint as fingerprint_store;
use melodee_api::store::jobs as jobs_store;
use melodee_api::store::portability;
use melodee_api::store::reporting::{
    self, NewEffect, NewListeningEvent, NewOperation, RecordOutcome,
};
use melodee_api::store::storage::{
    self as storage_store, LocationState, NewLocation, NewVolume, PinReason, StoredVolumeStatus,
};
use melodee_domain::artist::{
    Artist, ArtistAlias, ArtistKind, VARIOUS_ARTISTS_DISPLAY_NAME, VARIOUS_ARTISTS_PUBLIC_ID,
};
use melodee_domain::credit::{CreditPosition, CreditRole, TrackCredit};
use melodee_domain::jobs::{FailureClass as JobFailure, JobId, JobKind, ResourceClass};
use melodee_domain::membership::{DiscNumber, TrackNumber};
use melodee_domain::public_id::PublicId;
use melodee_domain::release::{ReleaseClassification, ReleaseKind, ReleaseYear};
use melodee_domain::reporting::{
    AttemptId, AudioDisposition, CommittedEffects, EffectId, EffectKey, IngestionOutcome,
    MembershipAction, MetadataEffect, Milestone, OperationId, SourceGeneration, TerminalOutcome,
    Timestamp,
};
use melodee_domain::text::DisplayText;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::types::Uuid;
use sqlx::{AssertSqlSafe, PgPool, Row};
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::mpsc;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

struct TestDb {
    name: String,
    admin: PgPool,
    pool: PgPool,
}

impl TestDb {
    async fn create() -> Self {
        let base = std::env::var("MELODEE_TEST_DATABASE_URL").expect(
            "MELODEE_TEST_DATABASE_URL must point at a disposable PostgreSQL database \
             (run `make test-database`, which creates one)",
        );
        let options: PgConnectOptions = base
            .parse()
            .expect("MELODEE_TEST_DATABASE_URL must be a PostgreSQL connection string");
        let base_name = options.get_database().unwrap_or_default().to_owned();
        assert!(
            base_name.starts_with("melodee_test"),
            "refusing to use database {base_name:?}: the disposable test fence requires a name \
             starting with `melodee_test`"
        );

        let unique = format!(
            "{}_{}_{}",
            base_name,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let admin_options = options.clone().database("postgres");
        let admin = PgPoolOptions::new()
            .max_connections(2)
            .connect_with(admin_options.clone())
            .await
            .expect("connect to the harness database");
        let create = format!("CREATE DATABASE \"{unique}\"");
        sqlx::query(AssertSqlSafe(create))
            .execute(&admin)
            .await
            .expect("create an isolated test database");

        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect_with(options.database(&unique))
            .await
            .expect("connect to the isolated test database");
        Database::from_pool(pool.clone())
            .apply_migrations()
            .await
            .expect("apply the forward migrations");

        Self {
            name: unique,
            admin,
            pool,
        }
    }

    async fn cleanup(self) {
        self.pool.close().await;
        let drop = format!("DROP DATABASE \"{}\" WITH (FORCE)", self.name);
        let _ = sqlx::query(AssertSqlSafe(drop)).execute(&self.admin).await;
        self.admin.close().await;
    }
}

/// Error code of a database failure, if any.
fn sqlstate(error: &sqlx::Error) -> Option<String> {
    if let sqlx::Error::Database(database_error) = error {
        return database_error.code().map(std::borrow::Cow::into_owned);
    }
    None
}

/// Run a test statement built at runtime (identifiers only; no user input).
async fn execute_dynamic(
    pool: &PgPool,
    sql: String,
) -> Result<sqlx::postgres::PgQueryResult, sqlx::Error> {
    sqlx::query(AssertSqlSafe(sql)).execute(pool).await
}

/// Run a statement that must be rejected with a specific SQLSTATE.
async fn expect_rejected(pool: &PgPool, sql: String, expected: &str) -> sqlx::Error {
    let error = sqlx::query(AssertSqlSafe(sql.clone()))
        .execute(pool)
        .await
        .expect_err("statement should be rejected");
    assert_eq!(
        sqlstate(&error).as_deref(),
        Some(expected),
        "unexpected rejection for {sql}: {error}"
    );
    error
}

async fn create_artist(pool: &PgPool, display_name: &str) -> Artist {
    match catalog::resolve_or_create_artist(pool, ArtistKind::Group, display_name, None)
        .await
        .expect("resolve Artist")
    {
        ArtistResolution::Created(artist) | ArtistResolution::Reused(artist) => artist,
        ArtistResolution::Ambiguous { candidates, .. } => {
            panic!("expected one candidate, found {}", candidates.len())
        }
    }
}

fn year(year: u16) -> ReleaseYear {
    ReleaseYear::year_only(year, 2026).expect("valid release year")
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end scenario
async fn migrations_apply_and_seed_matches_domain_constants() {
    let db = TestDb::create().await;
    let applied: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT version, description, checksum_sha256 FROM schema_migration ORDER BY version",
    )
    .fetch_all(&db.pool)
    .await
    .expect("migration ledger");
    assert!(
        applied.len() >= 113,
        "at least 113 embedded forward migrations expected, found {}",
        applied.len()
    );
    for pair in applied.windows(2) {
        assert!(
            pair[1].0 > pair[0].0,
            "migration versions must be strictly increasing ({} <= {})",
            pair[1].0,
            pair[0].0
        );
    }
    for (version, description, checksum) in &applied {
        assert!(
            !description.is_empty(),
            "migration {version} must have a description"
        );
        assert_eq!(
            checksum.len(),
            64,
            "migration {version} checksum must be a 64-char SHA-256 hex digest"
        );
    }
    let descriptions: std::collections::HashSet<&str> =
        applied.iter().map(|(_, desc, _)| desc.as_str()).collect();
    for expected in [
        "quality_score_lineage",
        "media_asset_source_digest",
        "track_edition_folding",
        "extended_release_edition_folding",
        "artist_relationships",
        "artwork_current_owner_primary_index",
        "drop_janitor",
        "track_metadata_editor",
        "review_queue_indexes",
        "notification_defaults",
        "review_linked_track",
        "artist_merge_report",
        "release_merge_report",
        "review_reconciliation",
        "inbound_robustness",
        "account_public_profile",
        "release_alias",
        "artwork_manager",
        "artwork_identity_resolution",
    ] {
        assert!(
            descriptions.contains(expected),
            "expected migration '{expected}' in schema_migration ledger"
        );
    }
    assert_eq!(applied[104].1, "artwork_active_lookup");
    assert_eq!(applied[105].1, "artwork_lookup_waiters");
    assert_eq!(applied[106].1, "artwork_provider_throttle");
    assert_eq!(applied[107].1, "artwork_provider_credentials");
    assert_eq!(applied[108].1, "artwork_running_lookup");
    assert_eq!(applied[0].1, "catalog_identity");
    assert_eq!(applied[1].1, "reporting_capture");
    assert_eq!(applied[2].1, "storage_publication");
    assert_eq!(applied[3].1, "jobs");
    assert_eq!(applied[4].1, "accounts_favorites");
    assert_eq!(applied[5].1, "media_evidence");
    assert_eq!(applied[6].1, "ingestion_review");
    assert_eq!(applied[7].1, "listening_event_scope");
    assert_eq!(applied[8].1, "identity_correction");
    assert_eq!(applied[9].1, "multivolume_lifecycle");
    assert_eq!(applied[10].1, "metadata_provider");
    assert_eq!(applied[11].1, "operations");
    assert_eq!(applied[12].1, "release_revision");
    assert_eq!(applied[13].1, "reporting_rollups");
    assert_eq!(applied[14].1, "auth_sessions");
    assert_eq!(applied[15].1, "auth_automation");
    assert_eq!(applied[16].1, "auth_magic_link");
    assert_eq!(applied[17].1, "auth_contact_verification");
    assert_eq!(applied[18].1, "auth_events");
    assert_eq!(applied[19].1, "artwork");
    assert_eq!(applied[20].1, "auth_recovery");
    assert_eq!(applied[21].1, "auth_external_identity");
    assert_eq!(applied[22].1, "quality_assessment");
    assert_eq!(applied[23].1, "air_decision");
    assert_eq!(applied[24].1, "report_job");
    assert_eq!(applied[25].1, "report_snapshot");
    assert_eq!(applied[26].1, "report_timezone");
    assert_eq!(applied[27].1, "auth_passkey");
    assert_eq!(applied[28].1, "asset_lineage");
    assert_eq!(applied[29].1, "google_nonce");
    assert_eq!(applied[30].1, "google_flow");
    assert_eq!(applied[31].1, "google_sign_in_flow");
    assert_eq!(applied[32].1, "passkey_ceremony");
    assert_eq!(applied[33].1, "passkey_sign_in_ceremony");
    assert_eq!(applied[34].1, "device_authorization");
    assert_eq!(applied[35].1, "device_attempt_budget");
    assert_eq!(applied[36].1, "job_argument");
    assert_eq!(applied[37].1, "provider_circuit");
    assert_eq!(applied[38].1, "job_schedule_payload");
    assert_eq!(applied[39].1, "asset_quarantine");
    assert_eq!(applied[40].1, "automation_admin_scopes");
    assert_eq!(applied[41].1, "schedule_retirement");
    assert_eq!(applied[41].2.len(), 64, "checksum is hexadecimal text");
    assert_eq!(applied[58].1, "automation_provider_scopes");
    assert_eq!(applied[59].1, "listener_automation_scopes");
    assert_eq!(applied[60].1, "family_reauthentication");
    assert_eq!(applied[61].1, "merge_listener_state");
    assert_eq!(applied[62].1, "account_invitation");
    assert_eq!(applied[63].1, "canonical_edit_revision");
    assert_eq!(applied[64].1, "auth_contact_retirement");
    assert_eq!(applied[65].1, "auth_mail_delivery_state");
    assert_eq!(applied[68].1, "auto_ingest");
    assert_eq!(applied[69].1, "artwork_auto_ingest_source");

    let reserved: (String, String, String) = sqlx::query_as(
        "SELECT public_id::text, display_name, kind FROM artist WHERE system_key = 'various_artists'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("seeded Various Artists identity");
    assert_eq!(reserved.0, VARIOUS_ARTISTS_PUBLIC_ID);
    assert_eq!(reserved.1, VARIOUS_ARTISTS_DISPLAY_NAME);
    assert_eq!(reserved.2, "system");

    // Re-applying the embedded migration set is a no-op, not a re-run.
    Database::from_pool(db.pool.clone())
        .apply_migrations()
        .await
        .expect("migrations are idempotent");
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM artist")
        .fetch_one(&db.pool)
        .await
        .expect("artist count");
    assert_eq!(count, 1, "the seed must not be duplicated");
    let checksum: String =
        sqlx::query_scalar("SELECT checksum_sha256 FROM schema_migration WHERE version = 1")
            .fetch_one(&db.pool)
            .await
            .expect("recorded checksum");
    assert_eq!(checksum.len(), 64, "checksum is hexadecimal text");

    // Editing an applied migration is refused, not silently re-applied.
    sqlx::query("UPDATE schema_migration SET checksum_sha256 = repeat('0', 64) WHERE version = 5")
        .execute(&db.pool)
        .await
        .expect("simulate a rewritten migration");
    let drift = Database::from_pool(db.pool.clone())
        .apply_migrations()
        .await
        .expect_err("a changed migration must be refused");
    assert_eq!(drift.reason_code(), "store.migration");

    db.cleanup().await;
}

#[tokio::test]
async fn normalized_names_are_candidates_not_unique_identities() {
    let db = TestDb::create().await;

    let first = create_artist(&db.pool, "Nirvana").await;
    let again = create_artist(&db.pool, "nirvana").await;
    assert_eq!(
        first.id(),
        again.id(),
        "the same evidence resolves to one Artist"
    );

    // An evidenced homonym exists (in S1 it will be created through an explicit
    // external identity or editor decision, not through name resolution).
    sqlx::query(
        "INSERT INTO artist (public_id, kind, display_name, name_key) \
         VALUES (gen_random_uuid(), 'group', 'Nirvana', 'nirvana')",
    )
    .execute(&db.pool)
    .await
    .expect("a second evidenced same-name Artist is representable");

    match catalog::resolve_or_create_artist(&db.pool, ArtistKind::Group, "NIRVANA", None)
        .await
        .expect("resolution runs")
    {
        ArtistResolution::Ambiguous { candidates, .. } => assert_eq!(candidates.len(), 2),
        other => panic!("expected ambiguity, got {other:?}"),
    }

    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM artist WHERE name_key = 'nirvana'")
        .fetch_one(&db.pool)
        .await
        .expect("count");
    assert_eq!(count, 2, "ambiguity must not create a third Artist");

    db.cleanup().await;
}

#[tokio::test]
async fn aliases_are_scoped_and_duplicates_are_rejected() {
    let db = TestDb::create().await;
    let beatles = create_artist(&db.pool, "The Beatles").await;
    let other = create_artist(&db.pool, "The Bootleg Beatles").await;

    let alias = ArtistAlias::new(beatles.id(), "The Fab Four", "musicbrainz").expect("alias");
    catalog::add_artist_alias(&db.pool, &alias)
        .await
        .expect("first alias insert");
    let duplicate = catalog::add_artist_alias(&db.pool, &alias)
        .await
        .expect_err("duplicate scoped alias");
    assert_eq!(duplicate.reason_code(), "store.artist_alias.duplicate");

    // The same alias string for a different Artist in the same scope is allowed:
    // an alias is scoped evidence, not a global name claim.
    let shared = ArtistAlias::new(other.id(), "The Fab Four", "musicbrainz").expect("alias");
    catalog::add_artist_alias(&db.pool, &shared)
        .await
        .expect("same alias text for another Artist");

    let rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM artist_alias WHERE name_key = 'the fab four'")
            .fetch_one(&db.pool)
            .await
            .expect("alias count");
    assert_eq!(rows, 2);

    db.cleanup().await;
}

#[tokio::test]
async fn accepted_external_identity_is_unique_per_namespace_and_value() {
    let db = TestDb::create().await;
    let one = create_artist(&db.pool, "Portishead").await;
    let two = create_artist(&db.pool, "Portishead Tribute").await;

    catalog::record_artist_external_identifier(
        &db.pool,
        one.id(),
        "musicbrainz",
        "8f6bd1e4-fbe1-4f50-aa9b-94c450ec0f11",
        "accepted",
        Some("source:musicbrainz"),
    )
    .await
    .expect("first accepted mapping");

    let conflict = catalog::record_artist_external_identifier(
        &db.pool,
        two.id(),
        "musicbrainz",
        "8f6bd1e4-fbe1-4f50-aa9b-94c450ec0f11",
        "accepted",
        Some("source:provider"),
    )
    .await
    .expect_err("a second accepted owner must be refused");
    assert_eq!(conflict.reason_code(), "store.external_identifier.conflict");

    // A recorded conflict is retained instead of overwriting the accepted row.
    catalog::record_artist_external_identifier(
        &db.pool,
        two.id(),
        "musicbrainz",
        "8f6bd1e4-fbe1-4f50-aa9b-94c450ec0f11",
        "conflict",
        None,
    )
    .await
    .expect("conflict evidence is retained");
    let accepted: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artist_external_identifier WHERE status = 'accepted'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("accepted count");
    assert_eq!(accepted, 1);

    // External evidence resolves the right Artist even with a different display name.
    match catalog::resolve_or_create_artist(
        &db.pool,
        ArtistKind::Group,
        "Portishead (UK)",
        Some(("musicbrainz", "8f6bd1e4-fbe1-4f50-aa9b-94c450ec0f11")),
    )
    .await
    .expect("external resolution")
    {
        ArtistResolution::Reused(artist) => assert_eq!(artist.id(), one.id()),
        other => panic!("expected reuse, got {other:?}"),
    }

    db.cleanup().await;
}

#[tokio::test]
async fn release_has_exactly_one_main_artist() {
    let db = TestDb::create().await;
    let artist = create_artist(&db.pool, "Kate Bush").await;
    let reserved = Artist::reserved_various_artists();

    let release = catalog::create_release(
        &db.pool,
        &NewRelease {
            title: "The Kick Inside",
            kind: ReleaseKind::Real,
            classification: ReleaseClassification::Studio,
            main_artist_id: artist.id(),
            year: year(1978),
        },
    )
    .await
    .expect("release with one main Artist");

    // A missing main Artist is not representable.
    expect_rejected(
        &db.pool,
        "INSERT INTO release (public_id, title, title_key, release_kind, classification, \
          main_artist_id, original_year) VALUES (gen_random_uuid(), 'Orphan', 'orphan', \
          'real', 'studio', 999999, 1990)"
            .to_owned(),
        "23503",
    )
    .await;

    // Additional credits cannot smuggle a second main attribution.
    expect_rejected(
        &db.pool,
        format!(
            "INSERT INTO release_credit (release_id, artist_id, role, position) \
             VALUES ({}, {}, 'main_artist', 1)",
            release.id().raw(),
            artist.id().raw()
        ),
        "23514",
    )
    .await;

    // A confirmed multi-Artist collection uses the reserved system Artist.
    let compilation = catalog::create_release(
        &db.pool,
        &NewRelease {
            title: "Now That's Music",
            kind: ReleaseKind::Virtual,
            classification: ReleaseClassification::Compilation,
            main_artist_id: reserved.id(),
            year: year(1999),
        },
    )
    .await
    .expect("Various Artists release");
    assert_eq!(compilation.main_artist().artist_id(), reserved.id());

    db.cleanup().await;
}

/// ADR-0058: edition-suffix variants fold into the canonical release;
/// performance markers and year/kind/artist differences never fold.
#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end scenario
async fn release_edition_variants_fold_into_the_canonical_release() {
    let db = TestDb::create().await;
    let artist = create_artist(&db.pool, "Fold Test Artist").await;
    let input = |title: &'static str, release_year: u16| NewRelease {
        title,
        kind: ReleaseKind::Real,
        classification: ReleaseClassification::Studio,
        main_artist_id: artist.id(),
        year: year(release_year),
    };

    // The canonical release is created first.
    let canonical = catalog::resolve_or_create_release(&db.pool, &input("The Stranger", 1977))
        .await
        .expect("resolve canonical");
    let catalog::ReleaseResolution::Resolved(canonical_ref) = canonical else {
        panic!("expected a decisive resolution")
    };
    assert!(canonical_ref.created);

    // Edition decorations fold into it instead of creating new releases.
    for variant in [
        "The Stranger (2013 REMASTERED)",
        "The Stranger (RL)",
        "The Stranger (9086-11051-2)",
        "The Stranger (Deluxe Edition)",
    ] {
        let resolution = catalog::resolve_or_create_release(&db.pool, &input(variant, 1977))
            .await
            .expect("fold resolution");
        let catalog::ReleaseResolution::Resolved(reference) = resolution else {
            panic!("{variant} must fold decisively")
        };
        assert!(!reference.created, "{variant} must not create a release");
        assert_eq!(reference.id, canonical_ref.id, "{variant} must fold");
    }

    // The generated identity column carries the stripped key.
    let stored: String =
        sqlx::query_scalar("SELECT canonical_title_key FROM release WHERE id = $1")
            .bind(canonical_ref.id.raw())
            .fetch_one(&db.pool)
            .await
            .expect("canonical key");
    assert_eq!(stored, "the stranger");

    // Every fold is audited (ADR-0058-C03).
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM operations_audit WHERE action = 'release.edition_folded'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("audit count");
    assert_eq!(audits, 4, "one audit entry per fold");

    // ADR-0062-D2(b): a decorated variant with a later reissue year folds
    // onto the older original.
    let later_year =
        catalog::resolve_or_create_release(&db.pool, &input("The Stranger (RL)", 1978))
            .await
            .expect("later-year resolution");
    let catalog::ReleaseResolution::Resolved(later_ref) = later_year else {
        panic!("expected a decisive resolution")
    };
    assert!(
        !later_ref.created,
        "a decorated later-year reissue folds onto the original"
    );
    assert_eq!(later_ref.id, canonical_ref.id);

    // A decorated variant with an earlier year is not a reissue of the original
    // and must not fold backward.
    let earlier_year =
        catalog::resolve_or_create_release(&db.pool, &input("The Stranger [Deluxe Edition]", 1970))
            .await
            .expect("earlier-year resolution");
    let catalog::ReleaseResolution::Resolved(earlier_ref) = earlier_year else {
        panic!("expected a decisive resolution")
    };
    assert!(
        earlier_ref.created,
        "an earlier-year decorated release does not fold backward"
    );
    assert_ne!(earlier_ref.id, canonical_ref.id);

    // Performance markers are not stripped: a live album stays distinct.
    let studio = catalog::resolve_or_create_release(&db.pool, &input("Ummagumma", 1969))
        .await
        .expect("studio resolution");
    let catalog::ReleaseResolution::Resolved(studio_ref) = studio else {
        panic!("expected a decisive resolution")
    };
    let live = catalog::resolve_or_create_release(&db.pool, &input("Ummagumma (Live)", 1969))
        .await
        .expect("live resolution");
    let catalog::ReleaseResolution::Resolved(live_ref) = live else {
        panic!("expected a decisive resolution")
    };
    assert!(
        live_ref.created,
        "a live recording must not fold into the studio album"
    );
    assert_ne!(live_ref.id, studio_ref.id);

    // A different main Artist never folds.
    let other_artist = create_artist(&db.pool, "Other Fold Artist").await;
    let foreign = catalog::resolve_or_create_release(
        &db.pool,
        &NewRelease {
            title: "The Stranger",
            kind: ReleaseKind::Real,
            classification: ReleaseClassification::Studio,
            main_artist_id: other_artist.id(),
            year: year(1977),
        },
    )
    .await
    .expect("artist-guarded resolution");
    let catalog::ReleaseResolution::Resolved(foreign_ref) = foreign else {
        panic!("expected a decisive resolution")
    };
    assert!(foreign_ref.created);

    db.cleanup().await;
}

/// ADR-0058: the quality score preserves the ADR-0056 order (lossless tier,
/// then bitrate, then sample rate) and is strict about missing metadata.
#[tokio::test]
async fn asset_quality_score_orders_by_tier_then_bitrate_then_rate() {
    let db = TestDb::create().await;
    let row: (i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT melodee_asset_quality_score('mp3', NULL, NULL),
                melodee_asset_quality_score('flac', 1000, 96000),
                melodee_asset_quality_score('mp3', 320, 44100),
                melodee_asset_quality_score('flac', 0, 44100),
                melodee_asset_quality_score('mp3', 128, 44100),
                melodee_asset_quality_score('mp3', 320, 48000, 'verified_lossless'),
                melodee_asset_quality_score('mp3', 320, 48000, 'verified_encoded')",
    )
    .fetch_one(&db.pool)
    .await
    .expect("quality scores");
    assert_eq!(
        row.0, 1_000_000_000_000,
        "unknown bitrate/rate keeps the media format's lossy tier, matching the Rust tuple"
    );
    assert!(row.1 > row.2, "lossless beats lossy regardless of bitrate");
    assert!(row.3 > row.2, "the tier dominates the bitrate");
    assert!(row.2 > row.4, "within a tier the bitrate decides");
    assert_eq!(
        row.5, row.1,
        "a normalized lossless MP3 scores at the canonical copy profile"
    );
    assert!(
        row.5 > row.6,
        "verified_lossless lineage beats a lossy encoding of the same stored profile"
    );
    db.cleanup().await;
}

/// ADR-0062: the release canonical key folds parenthesized, bracketed and
/// dash-separated edition decoration and preserves performance markers.
#[tokio::test]
async fn release_canonical_key_folds_brackets_and_dashes_and_preserves_performance_markers() {
    let db = TestDb::create().await;
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT input, melodee_canonical_release_key(input) FROM (VALUES \
           ('the stranger [deluxe edition]'), \
           ('the stranger - 2013 remaster'), \
           ('the stranger - deluxe edition'), \
           ('the stranger (30th anniversary edition)'), \
           ('the stranger (1968)'), \
           ('the stranger (3984-15611-0)'), \
           ('the stranger (live)'), \
           ('the stranger [live]'), \
           ('the stranger - live'), \
           ('the stranger (live remaster)'), \
           ('the stranger [acoustic]') \
         ) AS t(input)",
    )
    .fetch_all(&db.pool)
    .await
    .expect("canonical release keys");
    let folded: Vec<&str> = rows.iter().map(|(_, key)| key.as_str()).collect();
    assert_eq!(
        &folded[0..6],
        &[
            "the stranger",
            "the stranger",
            "the stranger",
            "the stranger",
            "the stranger",
            "the stranger"
        ]
    );
    assert_eq!(folded[6], "the stranger (live)");
    assert_eq!(folded[7], "the stranger [live]");
    assert_eq!(folded[8], "the stranger - live");
    assert_eq!(folded[9], "the stranger (live remaster)");
    assert_eq!(folded[10], "the stranger [acoustic]");

    let generated: String = sqlx::query_scalar(
        "INSERT INTO release \
         (public_id, title, title_key, release_kind, classification, main_artist_id, \
          original_year, year_precision) \
         VALUES (gen_random_uuid(), 'The Stranger [Deluxe Edition]', \
                 'the stranger [deluxe edition]', 'real', 'studio', \
                 (SELECT id FROM artist WHERE system_key = 'various_artists'), 1977, 'year') \
         RETURNING canonical_title_key",
    )
    .fetch_one(&db.pool)
    .await
    .expect("generated canonical release key");
    assert_eq!(generated, "the stranger");

    db.cleanup().await;
}

/// ADR-0061: the Track canonical key folds edition decoration and preserves
/// performance, arrangement and numbered-part markers.
#[tokio::test]
async fn track_canonical_key_folds_editions_and_preserves_performance_markers() {
    let db = TestDb::create().await;
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT input, melodee_canonical_track_key(input) FROM (VALUES \
           ('vienna (2008 remaster)'), \
           ('vienna - remastered'), \
           ('vienna [2013 remastered]'), \
           ('vienna (bonus track)'), \
           ('vienna (live)'), \
           ('vienna (acoustic)'), \
           ('vienna (demo)'), \
           ('vienna (remix)'), \
           ('vienna (instrumental)'), \
           ('vienna (radio edit)'), \
           ('shine on you crazy diamond (part 1)'), \
           ('shine on you crazy diamond (part 2)') \
         ) AS t(input)",
    )
    .fetch_all(&db.pool)
    .await
    .expect("canonical track keys");
    let folded: Vec<&str> = rows.iter().map(|(_, key)| key.as_str()).collect();
    assert_eq!(&folded[0..4], &["vienna", "vienna", "vienna", "vienna"]);
    assert_eq!(folded[4], "vienna (live)");
    assert_eq!(folded[5], "vienna (acoustic)");
    assert_eq!(folded[6], "vienna (demo)");
    assert_eq!(folded[7], "vienna (remix)");
    assert_eq!(folded[8], "vienna (instrumental)");
    assert_eq!(folded[9], "vienna (radio edit)");
    assert_eq!(folded[10], "shine on you crazy diamond (part 1)");
    assert_eq!(folded[11], "shine on you crazy diamond (part 2)");

    let generated: String = sqlx::query_scalar(
        "INSERT INTO track (public_id, title, title_key) \
         VALUES (gen_random_uuid(), 'Vienna (2008 Remaster)', 'vienna (2008 remaster)') \
         RETURNING canonical_title_key",
    )
    .fetch_one(&db.pool)
    .await
    .expect("generated canonical key");
    assert_eq!(generated, "vienna");

    db.cleanup().await;
}

/// ADR-0058: when legacy data already holds several fold candidates, the
/// input resolves as Ambiguous for review rather than picking a winner.
#[tokio::test]
async fn ambiguous_legacy_fold_candidates_are_not_silently_chosen() {
    let db = TestDb::create().await;
    let artist = create_artist(&db.pool, "Legacy Fold Artist").await;
    // Simulate legacy duplicate rows created before edition folding existed.
    for (title, key) in [
        ("Song (Deluxe)", "song (deluxe)"),
        ("Song (Remastered)", "song (remastered)"),
    ] {
        sqlx::query(
            "INSERT INTO release (public_id, title, title_key, release_kind, classification, \
              main_artist_id, original_year, year_precision) \
             VALUES (gen_random_uuid(), $1, $2, 'real', 'studio', $3, 2001, 'year')",
        )
        .bind(title)
        .bind(key)
        .bind(artist.id().raw())
        .execute(&db.pool)
        .await
        .expect("legacy duplicate row");
    }
    let resolution = catalog::resolve_or_create_release(
        &db.pool,
        &NewRelease {
            title: "Song",
            kind: ReleaseKind::Real,
            classification: ReleaseClassification::Studio,
            main_artist_id: artist.id(),
            year: year(2001),
        },
    )
    .await
    .expect("ambiguous resolution");
    match resolution {
        catalog::ReleaseResolution::Ambiguous { candidates } => {
            assert_eq!(candidates.len(), 2, "both legacy candidates are reported");
        }
        catalog::ReleaseResolution::Resolved(unexpected) => {
            panic!("expected ambiguity, got {unexpected:?}")
        }
    }
    // No third release was created behind the ambiguity.
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM release")
        .fetch_one(&db.pool)
        .await
        .expect("release count");
    assert_eq!(count, 2);
    db.cleanup().await;
}

/// ADR-0058: the canonical-key derivation itself, including the fallback that
/// a title made entirely of decoration keeps its full key.
#[tokio::test]
async fn canonical_release_key_strips_only_approved_decorations() {
    let db = TestDb::create().await;
    let cases: &[(&str, &str)] = &[
        ("the stranger (2013 remastered)", "the stranger"),
        ("the stranger (rl)", "the stranger"),
        ("the stranger (deluxe edition)", "the stranger"),
        ("the stranger (9086-11051-2)", "the stranger"),
        ("fleetwood mac (1968)", "fleetwood mac"),
        (
            "roll the bones (2015 remastered pbthal 24/96)",
            "roll the bones",
        ),
        ("the cars (2016 remastered) (deluxe edition)", "the cars"),
        // Performance markers survive.
        ("ummagumma (live)", "ummagumma (live)"),
        ("songs in the attic (live)", "songs in the attic (live)"),
        ("chromatica (acoustic)", "chromatica (acoustic)"),
        // Interior and non-trailing parentheses survive.
        (
            "a night at the opera (live at the borealis)",
            "a night at the opera (live at the borealis)",
        ),
        // A fully decorative title keeps its key rather than folding to blank.
        ("(deluxe)", "(deluxe)"),
    ];
    for (source, expected) in cases {
        let stored: String = sqlx::query_scalar("SELECT melodee_canonical_release_key($1)")
            .bind(*source)
            .fetch_one(&db.pool)
            .await
            .unwrap_or_else(|error| panic!("canonical key of {source}: {error}"));
        assert_eq!(&stored, expected, "canonical key of {source:?}");
    }
    db.cleanup().await;
}

#[tokio::test]
async fn membership_positions_are_bounded_unique_and_repeatable() {
    let db = TestDb::create().await;
    let artist = create_artist(&db.pool, "Björk").await;
    let release = catalog::create_release(
        &db.pool,
        &NewRelease {
            title: "Homogenic",
            kind: ReleaseKind::Real,
            classification: ReleaseClassification::Studio,
            main_artist_id: artist.id(),
            year: year(1997),
        },
    )
    .await
    .expect("release");
    let track = catalog::create_track(&db.pool, "Jóga")
        .await
        .expect("track");

    let first = NewMembership {
        release_id: release.id(),
        track_id: track.id(),
        disc: DiscNumber::single(),
        position: TrackNumber::new(1).expect("position"),
        is_addition: false,
        display_title: None,
        source_edition: Some("source:cd".to_owned()),
    };
    catalog::add_release_membership(&db.pool, &first)
        .await
        .expect("first membership");

    let taken = catalog::add_release_membership(&db.pool, &first)
        .await
        .expect_err("one position holds one membership");
    assert_eq!(taken.reason_code(), "store.membership.position_taken");

    // The same Track may appear again at a different position.
    let repeat = NewMembership {
        position: TrackNumber::new(2).expect("position"),
        ..first.clone()
    };
    catalog::add_release_membership(&db.pool, &repeat)
        .await
        .expect("intentional repetition at another position");

    // Membership on a second Release reuses the same Track identity.
    let other_release = catalog::create_release(
        &db.pool,
        &NewRelease {
            title: "Greatest Hits",
            kind: ReleaseKind::Virtual,
            classification: ReleaseClassification::Compilation,
            main_artist_id: artist.id(),
            year: year(2002),
        },
    )
    .await
    .expect("virtual release");
    catalog::add_release_membership(
        &db.pool,
        &NewMembership {
            release_id: other_release.id(),
            ..first
        },
    )
    .await
    .expect("shared Track membership");

    let tracks: i64 = sqlx::query_scalar("SELECT count(*) FROM track")
        .fetch_one(&db.pool)
        .await
        .expect("track count");
    assert_eq!(tracks, 1, "memberships never create Tracks");

    db.cleanup().await;
}

#[tokio::test]
async fn membership_position_bounds_are_enforced_by_schema_and_domain() {
    let db = TestDb::create().await;
    let artist = create_artist(&db.pool, "Massive Attack").await;
    let release = catalog::create_release(
        &db.pool,
        &NewRelease {
            title: "Mezzanine",
            kind: ReleaseKind::Real,
            classification: ReleaseClassification::Studio,
            main_artist_id: artist.id(),
            year: year(1998),
        },
    )
    .await
    .expect("release");
    let track = catalog::create_track(&db.pool, "Teardrop")
        .await
        .expect("track");

    // Position zero and 5,001 are not positions.
    for position in [0, 5001] {
        expect_rejected(
            &db.pool,
            format!(
                "INSERT INTO release_membership (public_id, release_id, track_id, position) \
                 VALUES (gen_random_uuid(), {}, {}, {position})",
                release.id().raw(),
                track.id().raw()
            ),
            "23514",
        )
        .await;
    }
    assert!(TrackNumber::new(5001).is_err(), "domain rejects 5001 too");

    // The boundary value 5,000 is accepted.
    execute_dynamic(
        &db.pool,
        format!(
            "INSERT INTO release_membership (public_id, release_id, track_id, position) \
             VALUES (gen_random_uuid(), {}, {}, 5000)",
            release.id().raw(),
            track.id().raw()
        ),
    )
    .await
    .expect("position 5000 is valid");

    db.cleanup().await;
}

#[tokio::test]
async fn preferred_asset_must_belong_to_the_track_and_digest_is_metadata_only() {
    let db = TestDb::create().await;
    let artist = create_artist(&db.pool, "Aphex Twin").await;
    let release = catalog::create_release(
        &db.pool,
        &NewRelease {
            title: "Selected Ambient Works 85-92",
            kind: ReleaseKind::Real,
            classification: ReleaseClassification::Studio,
            main_artist_id: artist.id(),
            year: year(1992),
        },
    )
    .await
    .expect("release");
    let track = catalog::create_track(&db.pool, "Xtal")
        .await
        .expect("track");
    catalog::add_release_membership(
        &db.pool,
        &NewMembership {
            release_id: release.id(),
            track_id: track.id(),
            disc: DiscNumber::single(),
            position: TrackNumber::new(1).expect("position"),
            is_addition: false,
            display_title: None,
            source_edition: None,
        },
    )
    .await
    .expect("membership");

    let digest = "ab".repeat(32);
    let asset = catalog::create_media_asset(
        &db.pool,
        &NewMediaAsset {
            track_id: track.id(),
            digest_algorithm: "sha256",
            content_digest: &digest,
            byte_size: 8_421_337,
            media_format: "flac",
            sample_rate_hz: Some(44_100),
            channel_count: Some(2),
            duration_ms: Some(298_000),
        },
    )
    .await
    .expect("asset metadata");

    catalog::set_preferred_asset(&db.pool, track.id(), asset)
        .await
        .expect("preferred asset");

    let duplicate = catalog::create_media_asset(
        &db.pool,
        &NewMediaAsset {
            track_id: track.id(),
            digest_algorithm: "sha256",
            content_digest: &digest,
            byte_size: 8_421_337,
            media_format: "flac",
            sample_rate_hz: None,
            channel_count: None,
            duration_ms: None,
        },
    )
    .await
    .expect_err("identical bytes are one asset identity");
    assert_eq!(duplicate.reason_code(), "store.asset.duplicate");

    let other_track = catalog::create_track(&db.pool, "Ageispolis")
        .await
        .expect("track");
    let mismatch = catalog::set_preferred_asset(&db.pool, other_track.id(), asset)
        .await
        .expect_err("a Track cannot prefer another Track's asset");
    assert_eq!(mismatch.reason_code(), "store.asset.track_mismatch");

    // The digest is a validated hex scalar, not an encoded payload.
    expect_rejected(
        &db.pool,
        format!(
            "INSERT INTO media_asset (public_id, track_id, digest_algorithm, content_digest, \
             byte_size, media_format) VALUES (gen_random_uuid(), {}, 'sha256', 'zz', 10, 'mp3')",
            track.id().raw()
        ),
        "23514",
    )
    .await;

    db.cleanup().await;
}

#[tokio::test]
async fn unicode_and_quoted_titles_round_trip_through_bound_parameters() {
    let db = TestDb::create().await;
    let artist = create_artist(&db.pool, "Sigur Rós").await;
    let title = "Hoppípolla \"live\" — 🎵 日本語 \\ 'quoted'";
    let track = catalog::create_track(&db.pool, title).await.expect("track");

    let stored: String = sqlx::query_scalar("SELECT title FROM track WHERE id = $1")
        .bind(track.id().raw())
        .fetch_one(&db.pool)
        .await
        .expect("stored title");
    assert_eq!(stored, title);

    let release = catalog::create_release(
        &db.pool,
        &NewRelease {
            title,
            kind: ReleaseKind::Real,
            classification: ReleaseClassification::Studio,
            main_artist_id: artist.id(),
            year: year(2005),
        },
    )
    .await
    .expect("release");
    assert_eq!(release.title().as_str(), title);

    let too_long = "é".repeat(1_001);
    let rejected = catalog::create_track(&db.pool, &too_long)
        .await
        .expect_err("over-limit titles are refused, not truncated");
    assert_eq!(rejected.reason_code(), "store.invalid_input");

    db.cleanup().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_resolution_creates_one_identity() {
    let db = TestDb::create().await;
    let mut handles = Vec::new();
    for _ in 0..8 {
        let pool = db.pool.clone();
        handles.push(tokio::spawn(async move {
            catalog::resolve_or_create_artist(&pool, ArtistKind::Person, "Suzanne Vega", None).await
        }));
    }
    let mut ids = Vec::new();
    for handle in handles {
        match handle.await.expect("task").expect("resolution") {
            ArtistResolution::Created(artist) | ArtistResolution::Reused(artist) => {
                ids.push(artist.id());
            }
            ArtistResolution::Ambiguous { .. } => panic!("fresh key cannot be ambiguous"),
        }
    }
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 1, "competing workers must agree on one identity");

    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM artist WHERE name_key = 'suzanne vega'")
            .fetch_one(&db.pool)
            .await
            .expect("count");
    assert_eq!(count, 1, "no duplicate identity from concurrent creation");

    db.cleanup().await;
}

#[tokio::test]
async fn redirects_resolve_bounded_and_protect_the_system_artist() {
    let db = TestDb::create().await;
    let a = create_artist(&db.pool, "Artist A").await;
    let b = create_artist(&db.pool, "Artist B").await;
    let c = create_artist(&db.pool, "Artist C").await;

    catalog::create_artist_redirect(&db.pool, a.id(), b.id(), "duplicate of B")
        .await
        .expect("first redirect");
    catalog::create_artist_redirect(&db.pool, b.id(), c.id(), "duplicate of C")
        .await
        .expect("chain redirect");

    let resolved = catalog::resolve_artist_public_id(&db.pool, a.public_id())
        .await
        .expect("resolution")
        .expect("known Artist");
    assert_eq!(resolved, c.public_id());

    let cycle = catalog::create_artist_redirect(&db.pool, c.id(), a.id(), "loop")
        .await
        .expect_err("a loop is refused");
    assert_eq!(cycle.reason_code(), "store.redirect.cycle");

    let reserved = Artist::reserved_various_artists();
    let protected = catalog::create_artist_redirect(&db.pool, reserved.id(), a.id(), "nope")
        .await
        .expect_err("the system identity cannot be merged");
    assert_eq!(protected.reason_code(), "store.artist.reserved");

    let unknown = PublicId::<melodee_domain::kind::Artist>::generate();
    assert_eq!(
        catalog::resolve_artist_public_id(&db.pool, unknown)
            .await
            .expect("resolution runs"),
        None
    );

    db.cleanup().await;
}

#[tokio::test]
async fn schema_contains_no_binary_columns_or_large_objects() {
    let db = TestDb::create().await;
    let rows = sqlx::query(
        "SELECT table_name, column_name, data_type FROM information_schema.columns \
         WHERE table_schema = 'public' AND data_type IN ('bytea', 'oid')",
    )
    .fetch_all(&db.pool)
    .await
    .expect("column inventory");
    assert!(
        rows.is_empty(),
        "binary database columns are forbidden (D15/STO-01): {:?}",
        rows.iter()
            .map(|row| (
                row.get::<String, _>("table_name"),
                row.get::<String, _>("column_name"),
                row.get::<String, _>("data_type")
            ))
            .collect::<Vec<_>>()
    );

    // Content identity is a hex scalar, and asset metadata carries no body.
    let media_columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'media_asset' ORDER BY column_name",
    )
    .fetch_all(&db.pool)
    .await
    .expect("media asset columns");
    assert!(media_columns.contains(&"content_digest".to_owned()));
    for forbidden in ["bytes", "payload", "content", "blob"] {
        assert!(
            !media_columns.iter().any(|column| column == forbidden),
            "media_asset must not carry a {forbidden} column"
        );
    }

    db.cleanup().await;
}

#[tokio::test]
async fn credit_slots_are_unique_and_billing_does_not_create_artists() {
    let db = TestDb::create().await;
    let elton = create_artist(&db.pool, "Elton John").await;
    let dua = create_artist(&db.pool, "Dua Lipa").await;
    let track = catalog::create_track(&db.pool, "Cold Heart (Pnau Remix)")
        .await
        .expect("track");

    let billing = DisplayText::parse("Elton John ft. Dua Lipa").expect("billing text");
    let primary = TrackCredit::new(
        elton.id(),
        CreditRole::PrimaryArtist,
        CreditPosition::new(1).expect("position"),
        Some(billing.clone()),
    );
    catalog::add_track_credit(&db.pool, track.id(), &primary)
        .await
        .expect("primary credit");
    let featured = TrackCredit::new(
        dua.id(),
        CreditRole::FeaturedArtist,
        CreditPosition::new(1).expect("position"),
        Some(billing),
    );
    catalog::add_track_credit(&db.pool, track.id(), &featured)
        .await
        .expect("featured credit");

    let duplicate = catalog::add_track_credit(&db.pool, track.id(), &featured)
        .await
        .expect_err("duplicate credit slot");
    assert_eq!(duplicate.reason_code(), "store.credit.conflict");
    assert_eq!(
        catalog::add_track_credit(&db.pool, track.id(), &primary)
            .await
            .expect_err("duplicate Artist/role pair")
            .reason_code(),
        "store.credit.conflict"
    );

    let artists: i64 = sqlx::query_scalar("SELECT count(*) FROM artist WHERE kind <> 'system'")
        .fetch_one(&db.pool)
        .await
        .expect("artist count");
    assert_eq!(artists, 2, "a billing string never becomes a third Artist");
    db.cleanup().await;
}

fn capture_outcome() -> IngestionOutcome {
    IngestionOutcome {
        terminal: TerminalOutcome::NewPublication,
        audio: AudioDisposition::NewAsset,
        membership: MembershipAction::Added,
        metadata: MetadataEffect::Updated,
        reason: None,
        effects: CommittedEffects {
            tracks_created: 1,
            assets_created: 1,
            memberships_added: 2,
            ..CommittedEffects::default()
        },
    }
}

async fn commit_publication(
    pool: &sqlx::PgPool,
    operation: OperationId,
    attempt: AttemptId,
    effect: EffectId,
    outcome: &IngestionOutcome,
    generation: SourceGeneration,
    committed_at_ms: u64,
) -> Result<RecordOutcome<EffectId>, melodee_api::StoreError> {
    reporting::commit_effect(
        pool,
        &NewEffect {
            operation,
            attempt,
            effect,
            generation,
            outcome,
            policy_revision: 1,
            registry_version: 1,
            committed_at: Timestamp::from_millis(committed_at_ms),
        },
        None,
    )
    .await
}

#[tokio::test]
async fn committed_effects_are_idempotent_per_operation_generation() {
    let db = TestDb::create().await;
    let operation = OperationId::generate();
    let created = reporting::create_operation(
        &db.pool,
        &NewOperation {
            operation,
            kind: "ingest",
            source_namespace: "inbound-primary",
            generation: SourceGeneration::first(),
            discovered_at: Timestamp::from_millis(1_700_000_000_000),
        },
    )
    .await
    .expect("operation");
    assert!(matches!(created, RecordOutcome::Recorded(_)));

    let first_attempt = AttemptId::generate();
    reporting::start_attempt(
        &db.pool,
        operation,
        first_attempt,
        Timestamp::from_millis(1_700_000_001_000),
    )
    .await
    .expect("first attempt");

    let outcome = capture_outcome();
    let effect = EffectId::generate();
    assert_eq!(
        commit_publication(
            &db.pool,
            operation,
            first_attempt,
            effect,
            &outcome,
            SourceGeneration::first(),
            1_700_000_002_000,
        )
        .await
        .expect("first commit"),
        RecordOutcome::Recorded(effect)
    );

    // A retry is a new attempt with the same logical effect.
    let second_attempt = AttemptId::generate();
    reporting::start_attempt(
        &db.pool,
        operation,
        second_attempt,
        Timestamp::from_millis(1_700_000_003_000),
    )
    .await
    .expect("second attempt");
    assert_eq!(
        commit_publication(
            &db.pool,
            operation,
            second_attempt,
            effect,
            &outcome,
            SourceGeneration::first(),
            1_700_000_004_000,
        )
        .await
        .expect("replay"),
        RecordOutcome::AlreadyRecorded(effect)
    );

    let effects: i64 = sqlx::query_scalar("SELECT count(*) FROM ingestion_effect")
        .fetch_one(&db.pool)
        .await
        .expect("effect count");
    let attempts: i64 = sqlx::query_scalar("SELECT count(*) FROM ingestion_attempt")
        .fetch_one(&db.pool)
        .await
        .expect("attempt count");
    assert_eq!(effects, 1, "retry must not commit a second effect");
    assert_eq!(attempts, 2, "both attempts are recorded separately");

    db.cleanup().await;
}

#[tokio::test]
async fn changed_generation_and_conflicting_effect_are_distinguished() {
    let db = TestDb::create().await;
    let operation = OperationId::generate();
    reporting::create_operation(
        &db.pool,
        &NewOperation {
            operation,
            kind: "ingest",
            source_namespace: "inbound-primary",
            generation: SourceGeneration::first(),
            discovered_at: Timestamp::from_millis(1_700_000_000_000),
        },
    )
    .await
    .expect("operation");
    let attempt = AttemptId::generate();
    reporting::start_attempt(
        &db.pool,
        operation,
        attempt,
        Timestamp::from_millis(1_700_000_001_000),
    )
    .await
    .expect("attempt");
    let outcome = capture_outcome();
    let effect = EffectId::generate();
    commit_publication(
        &db.pool,
        operation,
        attempt,
        effect,
        &outcome,
        SourceGeneration::first(),
        1_700_000_002_000,
    )
    .await
    .expect("commit");

    // A different effect claiming the same generation is a conflict.
    let conflict = commit_publication(
        &db.pool,
        operation,
        attempt,
        EffectId::generate(),
        &outcome,
        SourceGeneration::first(),
        1_700_000_005_000,
    )
    .await
    .expect_err("conflicting effect");
    assert_eq!(conflict.reason_code(), "store.effect.conflict");

    // A changed source generation is a new operation subject.
    let next = SourceGeneration::first().next().expect("next generation");
    commit_publication(
        &db.pool,
        operation,
        attempt,
        EffectId::generate(),
        &outcome,
        next,
        1_700_000_006_000,
    )
    .await
    .expect("new generation commits a new effect");
    let effects: i64 = sqlx::query_scalar("SELECT count(*) FROM ingestion_effect")
        .fetch_one(&db.pool)
        .await
        .expect("effect count");
    assert_eq!(effects, 2);

    db.cleanup().await;
}

#[tokio::test]
async fn milestones_keep_the_first_durable_instant() {
    let db = TestDb::create().await;
    let operation = OperationId::generate();
    reporting::create_operation(
        &db.pool,
        &NewOperation {
            operation,
            kind: "ingest",
            source_namespace: "inbound-primary",
            generation: SourceGeneration::first(),
            discovered_at: Timestamp::from_millis(1_700_000_000_000),
        },
    )
    .await
    .expect("operation");

    let first = reporting::record_milestone(
        &db.pool,
        operation,
        SourceGeneration::first(),
        Milestone::Playable,
        Timestamp::from_millis(1_700_000_007_000),
    )
    .await
    .expect("milestone");
    assert_eq!(first, RecordOutcome::Recorded(()));
    let again = reporting::record_milestone(
        &db.pool,
        operation,
        SourceGeneration::first(),
        Milestone::Playable,
        Timestamp::from_millis(1_700_000_009_000),
    )
    .await
    .expect("milestone replay");
    assert_eq!(again, RecordOutcome::AlreadyRecorded(()));

    let occurred: String = sqlx::query_scalar(
        "SELECT to_char(occurred_at AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS') \
         FROM ingestion_milestone WHERE milestone = 'playable'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("milestone instant");
    assert_eq!(occurred, "2023-11-14 22:13:27", "first instant is retained");

    let key = EffectKey::new(operation, SourceGeneration::first());
    assert_eq!(key.generation, SourceGeneration(1));
    db.cleanup().await;
}

#[tokio::test]
async fn listening_events_are_idempotent_by_client_event_identity() {
    let db = TestDb::create().await;
    let track = catalog::create_track(&db.pool, "Teardrop")
        .await
        .expect("track");

    let event = NewListeningEvent {
        listener_namespace: "instance-local",
        listener_id: "user-1",
        event_namespace: "native-client-abc",
        event_value: "play-0001",
        track: track.id(),
        played_ms: 200_000,
        source: "native_api",
        completion: "completed",
        qualification: "qualified",
        policy_revision: 1,
        occurred_at: Timestamp::from_millis(1_700_000_000_000),
    };
    assert!(matches!(
        reporting::record_listening_event(&db.pool, &event)
            .await
            .expect("first event"),
        RecordOutcome::Recorded(_)
    ));
    assert!(matches!(
        reporting::record_listening_event(&db.pool, &event)
            .await
            .expect("replayed event"),
        RecordOutcome::AlreadyRecorded(_)
    ));

    // A different client event is a different play.
    let second = NewListeningEvent {
        event_value: "play-0002",
        ..event.clone()
    };
    reporting::record_listening_event(&db.pool, &second)
        .await
        .expect("second play");

    // The same client event id from a different listener is independent: event
    // identity is scoped to the listener, not global to the instance.
    let other_listener = NewListeningEvent {
        listener_id: "user-2",
        ..event.clone()
    };
    assert!(matches!(
        reporting::record_listening_event(&db.pool, &other_listener)
            .await
            .expect("other listener"),
        RecordOutcome::Recorded(_)
    ));

    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM listening_event")
        .fetch_one(&db.pool)
        .await
        .expect("event count");
    assert_eq!(
        count, 3,
        "a replay is not another play, but listeners are isolated"
    );

    // Unsolicited qualification values cannot be stored.
    expect_rejected(
        &db.pool,
        format!(
            "INSERT INTO listening_event (public_id, listener_namespace, listener_id, \
             event_namespace, event_value, track_id, occurred_at, played_ms, \
             playback_source, completion_status, qualification, policy_revision) \
             VALUES (gen_random_uuid(), 'ns', 'u', 'ev', 'x', {}, now(), 1, \
             'native_api', 'completed', 'maybe', 1)",
            track.id().raw()
        ),
        "23514",
    )
    .await;

    db.cleanup().await;
}

async fn a_media_asset(db: &TestDb, digest_byte: char) -> melodee_domain::MediaAssetId {
    let track = catalog::create_track(&db.pool, "Storage Test Track")
        .await
        .expect("track");
    let digest = digest_byte.to_string().repeat(64);
    catalog::create_media_asset(
        &db.pool,
        &NewMediaAsset {
            track_id: track.id(),
            digest_algorithm: "sha256",
            content_digest: &digest,
            byte_size: 1_048_576,
            media_format: "flac",
            sample_rate_hz: Some(44_100),
            channel_count: Some(2),
            duration_ms: Some(180_000),
        },
    )
    .await
    .expect("asset")
}

async fn setup_asset_and_volume(db: &TestDb) -> (melodee_domain::MediaAssetId, i64) {
    let asset = a_media_asset(db, 'a').await;
    let volume = storage_store::register_volume(
        &db.pool,
        &NewVolume {
            public_id: melodee_domain::public_id::PublicId::generate(),
            name: "primary",
            kind: "local",
            mount_path: "/srv/melodee",
            identity_marker: ".melodee-volume",
            filesystem_device: Some("8:1"),
        },
    )
    .await
    .expect("volume");
    let volume_id = match volume {
        RecordOutcome::Recorded(id) => id,
        RecordOutcome::AlreadyRecorded(_) => panic!("first registration must record"),
    };
    (asset, volume_id)
}

async fn record_first_location(
    db: &TestDb,
    asset: melodee_domain::MediaAssetId,
    volume_id: i64,
    path: &str,
) {
    assert!(matches!(
        storage_store::record_location(
            &db.pool,
            &NewLocation {
                asset,
                volume_id,
                relative_path: path,
                byte_size: 1_048_576,
                generation: 1,
                owner_epoch: 1,
            },
        )
        .await
        .expect("location"),
        RecordOutcome::Recorded(_)
    ));
}

#[tokio::test]
async fn storage_locations_are_relative_shareable_and_advance_forward_only() {
    let db = TestDb::create().await;
    let (asset, volume_id) = setup_asset_and_volume(&db).await;
    let path = "objects/sha256/aa/aa/aaaa.flac";
    record_first_location(&db, asset, volume_id, path).await;

    // Volume registration is idempotent by public id.
    let volume_public: (sqlx::types::Uuid,) =
        sqlx::query_as("SELECT public_id FROM storage_volume WHERE id = $1")
            .bind(volume_id)
            .fetch_one(&db.pool)
            .await
            .expect("volume public id");
    let volume_public = melodee_domain::public_id::PublicId::from_uuid(volume_public.0);
    assert!(matches!(
        storage_store::register_volume(
            &db.pool,
            &NewVolume {
                public_id: volume_public,
                name: "primary",
                kind: "local",
                mount_path: "/srv/melodee",
                identity_marker: ".melodee-volume",
                filesystem_device: Some("8:1"),
            },
        )
        .await
        .expect("idempotent registration"),
        RecordOutcome::AlreadyRecorded(_)
    ));

    // Recording the same generation again is idempotent, a different path conflicts.
    assert!(matches!(
        storage_store::record_location(
            &db.pool,
            &NewLocation {
                asset,
                volume_id,
                relative_path: path,
                byte_size: 1_048_576,
                generation: 1,
                owner_epoch: 1,
            },
        )
        .await
        .expect("idempotent location"),
        RecordOutcome::AlreadyRecorded(_)
    ));
    assert_eq!(
        storage_store::record_location(
            &db.pool,
            &NewLocation {
                asset,
                volume_id,
                relative_path: "objects/sha256/bb/bb/bbbb.flac",
                byte_size: 1_048_576,
                generation: 1,
                owner_epoch: 1,
            },
        )
        .await
        .expect_err("one generation has one path")
        .reason_code(),
        "store.location.conflict"
    );

    // A second reviewed distinct Track may reference the same physical object,
    // so one volume path is not globally unique; each asset still has one row
    // per generation.
    let other_asset = a_media_asset(&db, 'b').await;
    sqlx::query(
        "INSERT INTO asset_location (asset_id, volume_id, relative_path, byte_size, \
         state, generation, owner_epoch) VALUES ($1, $2, $3, 10, 'staged', 1, 1)",
    )
    .bind(other_asset.raw())
    .bind(volume_id)
    .bind(path)
    .execute(&db.pool)
    .await
    .expect("shared object reference");

    // A location path must stay relative to the object root.
    expect_rejected(
        &db.pool,
        format!(
            "INSERT INTO asset_location (asset_id, volume_id, relative_path, byte_size, \
             state, generation, owner_epoch) VALUES ({}, {}, '/etc/passwd', 10, 'staged', 2, 1)",
            other_asset.raw(),
            volume_id
        ),
        "23514",
    )
    .await;

    db.cleanup().await;
}

#[tokio::test]
async fn storage_locations_advance_forward_only() {
    let db = TestDb::create().await;
    let (asset, volume_id) = setup_asset_and_volume(&db).await;
    let path = "objects/sha256/aa/aa/aaaa.flac";
    record_first_location(&db, asset, volume_id, path).await;
    storage_store::advance_location(
        &db.pool,
        asset,
        1,
        LocationState::Staged,
        LocationState::Published,
        Timestamp::from_millis(1_700_000_000_000),
    )
    .await
    .expect("published");
    storage_store::advance_location(
        &db.pool,
        asset,
        1,
        LocationState::Published,
        LocationState::Verified,
        Timestamp::from_millis(1_700_000_001_000),
    )
    .await
    .expect("verified");
    assert_eq!(
        storage_store::advance_location(
            &db.pool,
            asset,
            1,
            LocationState::Staged,
            LocationState::Failed,
            Timestamp::from_millis(1_700_000_002_000),
        )
        .await
        .expect_err("backwards transition")
        .reason_code(),
        "store.not_found"
    );

    let latest = storage_store::latest_location(&db.pool, asset)
        .await
        .expect("latest location")
        .expect("recorded");
    assert_eq!(latest.0, path);
    assert_eq!(latest.1, "verified");
    assert_eq!(latest.2, 1);

    storage_store::set_volume_status(&db.pool, volume_id, StoredVolumeStatus::Locked, 2)
        .await
        .expect("lock volume");
    assert_eq!(
        storage_store::volume_owner_epoch(&db.pool, volume_id)
            .await
            .expect("epoch"),
        Some(2)
    );

    db.cleanup().await;
}

#[tokio::test]
async fn storage_pins_protect_reclamation_until_they_expire() {
    let db = TestDb::create().await;
    let (asset, volume_id) = setup_asset_and_volume(&db).await;
    record_first_location(&db, asset, volume_id, "objects/sha256/cc/cc/cccc.flac").await;

    let now = Timestamp::from_millis(1_700_000_003_000);
    assert_eq!(
        storage_store::reclaimability(&db.pool, asset, now)
            .await
            .expect("reclaimability"),
        storage_store::Reclaimability {
            pinned: false,
            active_playback: false
        }
    );
    storage_store::add_pin(&db.pool, asset, PinReason::Preferred, "preferred", None)
        .await
        .expect("preferred pin");
    storage_store::add_pin(&db.pool, asset, PinReason::Preferred, "preferred", None)
        .await
        .expect("idempotent pin");
    assert!(matches!(
        storage_store::reclaimability(&db.pool, asset, now)
            .await
            .expect("reclaimability"),
        storage_store::Reclaimability {
            pinned: true,
            active_playback: false
        }
    ));

    storage_store::add_pin(
        &db.pool,
        asset,
        PinReason::Playback,
        "session-1",
        Some(Timestamp::from_millis(1_700_000_100_000)),
    )
    .await
    .expect("playback pin");
    assert!(matches!(
        storage_store::reclaimability(&db.pool, asset, now)
            .await
            .expect("reclaimability"),
        storage_store::Reclaimability {
            pinned: true,
            active_playback: true
        }
    ));

    assert!(
        storage_store::remove_pin(&db.pool, asset, PinReason::Preferred, "preferred")
            .await
            .expect("unpin")
    );
    assert!(
        !storage_store::remove_pin(&db.pool, asset, PinReason::Preferred, "preferred")
            .await
            .expect("already unpinned")
    );

    // An expired playback pin no longer protects the asset.
    let later = Timestamp::from_millis(1_700_000_200_000);
    assert_eq!(
        storage_store::reclaimability(&db.pool, asset, later)
            .await
            .expect("reclaimability"),
        storage_store::Reclaimability {
            pinned: false,
            active_playback: false
        }
    );

    db.cleanup().await;
}

#[tokio::test]
async fn storage_volume_identity_and_status_are_constrained() {
    let db = TestDb::create().await;
    let public_id = melodee_domain::public_id::PublicId::generate();
    let volume = storage_store::register_volume(
        &db.pool,
        &NewVolume {
            public_id,
            name: "secondary",
            kind: "nas",
            mount_path: "/mnt/music",
            identity_marker: ".melodee-volume",
            filesystem_device: None,
        },
    )
    .await
    .expect("volume");
    let volume_id = match volume {
        RecordOutcome::Recorded(id) => id,
        RecordOutcome::AlreadyRecorded(_) => panic!("first registration"),
    };
    assert_eq!(
        storage_store::set_volume_status(&db.pool, volume_id, StoredVolumeStatus::Active, 0)
            .await
            .expect_err("epoch must be positive")
            .reason_code(),
        "store.invalid_input"
    );
    assert_eq!(
        storage_store::set_volume_status(
            &db.pool,
            volume_id + 10_000,
            StoredVolumeStatus::Active,
            1
        )
        .await
        .expect_err("unknown volume")
        .reason_code(),
        "store.not_found"
    );

    // One physical mount path belongs to one volume record.
    expect_rejected(
        &db.pool,
        "INSERT INTO storage_volume (public_id, name, kind, mount_path) \
         VALUES (gen_random_uuid(), 'duplicate', 'local', '/mnt/music')"
            .to_owned(),
        "23505",
    )
    .await;
    // Unknown statuses are rejected.
    expect_rejected(
        &db.pool,
        format!("UPDATE storage_volume SET status = 'offline' WHERE id = {volume_id}"),
        "23514",
    )
    .await;

    db.cleanup().await;
}

#[tokio::test]
async fn job_claims_are_unique_and_completion_is_fenced_by_epoch() {
    let db = TestDb::create().await;
    let first = JobId::generate();
    let second = JobId::generate();
    jobs_store::enqueue(
        &db.pool,
        first,
        JobKind::Ingest,
        10,
        &[ResourceClass::Cpu],
        Timestamp::from_millis(0),
    )
    .await
    .expect("enqueue");
    jobs_store::enqueue(
        &db.pool,
        second,
        JobKind::Ingest,
        0,
        &[ResourceClass::Cpu],
        Timestamp::from_millis(0),
    )
    .await
    .expect("enqueue");

    let now = Timestamp::from_millis(1_700_000_000_000);
    let claimed = jobs_store::claim_next(&db.pool, "worker-a", now, 30_000)
        .await
        .expect("claim")
        .expect("one job");
    assert_eq!(claimed.public_id, first, "higher priority is claimed first");
    let other = jobs_store::claim_next(&db.pool, "worker-b", now, 30_000)
        .await
        .expect("claim")
        .expect("second job");
    assert_ne!(other.id, claimed.id, "SKIP LOCKED prevents double claims");
    assert_eq!(other.public_id, second);

    // A stale epoch cannot complete the job.
    assert!(
        !jobs_store::complete(
            &db.pool,
            claimed.id,
            claimed.owner_epoch + 1,
            "succeeded",
            None,
            None
        )
        .await
        .expect("fenced completion")
    );
    assert!(
        jobs_store::complete(
            &db.pool,
            claimed.id,
            claimed.owner_epoch,
            "succeeded",
            None,
            None
        )
        .await
        .expect("current owner completes")
    );

    let attempts: i64 =
        sqlx::query_scalar("SELECT count(*) FROM job_attempt WHERE finished_at IS NOT NULL")
            .fetch_one(&db.pool)
            .await
            .expect("attempt count");
    assert_eq!(attempts, 1);

    db.cleanup().await;
}

#[tokio::test]
async fn job_limits_are_read_from_the_current_revision() {
    let db = TestDb::create().await;
    sqlx::query(
        "INSERT INTO job_limit_revision (revision, global_limit, paused) VALUES (2, 1, FALSE)",
    )
    .execute(&db.pool)
    .await
    .expect("limits revision");
    let first = JobId::generate();
    let second = JobId::generate();
    for (public_id, priority) in [(first, 5), (second, 1)] {
        jobs_store::enqueue(
            &db.pool,
            public_id,
            JobKind::Probe,
            priority,
            &[],
            Timestamp::from_millis(0),
        )
        .await
        .expect("enqueue");
    }
    let now = Timestamp::from_millis(1_700_000_000_000);
    let claimed = jobs_store::claim_next(&db.pool, "worker", now, 30_000)
        .await
        .expect("claim")
        .expect("first job");
    assert_eq!(
        jobs_store::claim_next(&db.pool, "worker", now, 30_000)
            .await
            .expect("claim"),
        None,
        "global limit 1 admits one job"
    );
    jobs_store::complete(
        &db.pool,
        claimed.id,
        claimed.owner_epoch,
        "succeeded",
        None,
        None,
    )
    .await
    .expect("complete");
    assert!(
        jobs_store::claim_next(&db.pool, "worker", now, 30_000)
            .await
            .expect("claim")
            .is_some(),
        "completing frees the permit"
    );

    db.cleanup().await;
}

/// Admission must be a single serialized decision per transaction. Without the
/// advisory lock, concurrent workers each read the pre-claim running counts and
/// can exceed the global, per-kind and per-resource ceilings even though
/// `SKIP LOCKED` gives each of them a distinct job.
#[tokio::test]
#[allow(clippy::too_many_lines)] // one concurrency fixture with explicit ceilings
async fn concurrent_admission_never_exceeds_configured_ceilings() {
    use std::sync::Arc;

    use tokio::sync::Barrier;

    let db = TestDb::create().await;
    sqlx::query(
        "INSERT INTO job_limit_revision (revision, global_limit, paused) VALUES (2, 4, FALSE)",
    )
    .execute(&db.pool)
    .await
    .expect("limits revision");
    for (kind, max_running) in [("probe", 2_i32), ("cleanup", 2_i32)] {
        sqlx::query("INSERT INTO job_type_limit (revision, kind, max_running) VALUES (2, $1, $2)")
            .bind(kind)
            .bind(max_running)
            .execute(&db.pool)
            .await
            .expect("type limit");
        sqlx::query("UPDATE job_type_control SET max_running = $1 WHERE kind = $2")
            .bind(max_running)
            .bind(kind)
            .execute(&db.pool)
            .await
            .expect("type control");
    }
    for (resource, max_in_use) in [("subprocess", 2_i32), ("cpu", 4_i32), ("io", 4_i32)] {
        sqlx::query(
            "INSERT INTO job_resource_limit (revision, resource, max_in_use) \
             VALUES (2, $1, $2)",
        )
        .bind(resource)
        .bind(max_in_use)
        .execute(&db.pool)
        .await
        .expect("resource limit");
    }

    let now = Timestamp::from_millis(1_700_000_000_000);
    for _ in 0..8 {
        jobs_store::enqueue(
            &db.pool,
            JobId::generate(),
            JobKind::Probe,
            0,
            &[ResourceClass::Cpu, ResourceClass::Subprocess],
            now,
        )
        .await
        .expect("enqueue probe");
        jobs_store::enqueue(
            &db.pool,
            JobId::generate(),
            JobKind::Cleanup,
            0,
            &[ResourceClass::Cpu, ResourceClass::Io],
            now,
        )
        .await
        .expect("enqueue cleanup");
    }

    let workers = 16;
    let barrier = Arc::new(Barrier::new(workers + 1));
    let mut claims = Vec::with_capacity(workers);
    for worker in 0..workers {
        let pool = db.pool.clone();
        let barrier = Arc::clone(&barrier);
        claims.push(tokio::spawn(async move {
            barrier.wait().await;
            jobs_store::claim_next(&pool, &format!("worker-{worker}"), now, 30_000)
                .await
                .expect("claim")
        }));
    }
    barrier.wait().await;
    let claimed: Vec<_> = futures_util::future::join_all(claims)
        .await
        .into_iter()
        .map(|result| result.expect("claim task"))
        .collect();
    let admitted: Vec<_> = claimed.into_iter().flatten().collect();
    assert_eq!(
        admitted.len(),
        4,
        "global 4, probe 2, cleanup 2 and subprocess 2 allow exactly four jobs"
    );
    let mut distinct: Vec<i64> = admitted.iter().map(|job| job.id).collect();
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(distinct.len(), admitted.len(), "no job is admitted twice");

    let by_kind: Vec<(String, i64)> = sqlx::query_as(
        "SELECT kind, count(*)::bigint FROM job WHERE state = 'running' \
         GROUP BY kind ORDER BY kind",
    )
    .fetch_all(&db.pool)
    .await
    .expect("running by kind");
    assert_eq!(
        by_kind,
        vec![("cleanup".to_owned(), 2), ("probe".to_owned(), 2)],
        "per-kind ceilings hold under concurrent claims"
    );
    let by_resource: Vec<(String, i64)> = sqlx::query_as(
        "SELECT r.resource, count(*)::bigint FROM job j \
         JOIN job_resource_requirement r ON r.job_id = j.id \
         WHERE j.state = 'running' GROUP BY r.resource ORDER BY r.resource",
    )
    .fetch_all(&db.pool)
    .await
    .expect("running by resource");
    assert_eq!(
        by_resource,
        vec![
            ("cpu".to_owned(), 4),
            ("io".to_owned(), 2),
            ("subprocess".to_owned(), 2),
        ],
        "resource ceilings hold under concurrent claims"
    );

    db.cleanup().await;
}

async fn setup_favorite(db: &TestDb) -> (melodee_domain::TrackId, i64) {
    let artist = create_artist(&db.pool, "Portishead").await;
    let release = catalog::create_release(
        &db.pool,
        &NewRelease {
            title: "Dummy",
            kind: ReleaseKind::Real,
            classification: ReleaseClassification::Studio,
            main_artist_id: artist.id(),
            year: year(1994),
        },
    )
    .await
    .expect("release");
    let track = catalog::create_track(&db.pool, "Roads")
        .await
        .expect("track");
    catalog::add_release_membership(
        &db.pool,
        &NewMembership {
            release_id: release.id(),
            track_id: track.id(),
            disc: DiscNumber::single(),
            position: TrackNumber::new(1).expect("position"),
            is_addition: false,
            display_title: None,
            source_edition: None,
        },
    )
    .await
    .expect("membership");
    let account = match favorites_store::ensure_account(
        &db.pool,
        melodee_domain::public_id::PublicId::generate(),
        "listener",
    )
    .await
    .expect("account")
    {
        RecordOutcome::Recorded(id) => id,
        RecordOutcome::AlreadyRecorded(_) => panic!("new account"),
    };
    (track.id(), account)
}

#[tokio::test]
async fn favorites_are_idempotent_and_removable() {
    let db = TestDb::create().await;
    let (track, account) = setup_favorite(&db).await;
    assert!(matches!(
        favorites_store::set_favorite(&db.pool, account, track, "native")
            .await
            .expect("favorite"),
        RecordOutcome::Recorded(())
    ));
    assert!(matches!(
        favorites_store::set_favorite(&db.pool, account, track, "native")
            .await
            .expect("idempotent favorite"),
        RecordOutcome::AlreadyRecorded(())
    ));
    assert!(
        favorites_store::remove_favorite(&db.pool, account, track)
            .await
            .expect("remove")
    );
    assert!(
        !favorites_store::remove_favorite(&db.pool, account, track)
            .await
            .expect("idempotent remove")
    );
    assert!(
        !favorites_store::is_favorite(&db.pool, account, track)
            .await
            .expect("state")
    );
    db.cleanup().await;
}

#[tokio::test]
async fn favorite_survives_asset_replacement_and_new_membership() {
    let db = TestDb::create().await;
    let (track, account) = setup_favorite(&db).await;
    favorites_store::set_favorite(&db.pool, account, track, "native")
        .await
        .expect("favorite");

    let asset = catalog::create_media_asset(
        &db.pool,
        &NewMediaAsset {
            track_id: track,
            digest_algorithm: "sha256",
            content_digest: &"d1".repeat(32),
            byte_size: 4_000_000,
            media_format: "mp3",
            sample_rate_hz: Some(48_000),
            channel_count: Some(2),
            duration_ms: Some(300_000),
        },
    )
    .await
    .expect("asset");
    catalog::set_preferred_asset(&db.pool, track, asset)
        .await
        .expect("preferred asset switch");

    let artist = create_artist(&db.pool, "Portishead Tribute").await;
    let compilation = catalog::create_release(
        &db.pool,
        &NewRelease {
            title: "Greatest Hits",
            kind: ReleaseKind::Virtual,
            classification: ReleaseClassification::Compilation,
            main_artist_id: artist.id(),
            year: year(2001),
        },
    )
    .await
    .expect("virtual release");
    catalog::add_release_membership(
        &db.pool,
        &NewMembership {
            release_id: compilation.id(),
            track_id: track,
            disc: DiscNumber::single(),
            position: TrackNumber::new(5).expect("position"),
            is_addition: false,
            display_title: None,
            source_edition: None,
        },
    )
    .await
    .expect("second membership");

    assert!(
        favorites_store::is_favorite(&db.pool, account, track)
            .await
            .expect("state"),
        "favorite survives asset replacement and new memberships"
    );
    assert_eq!(
        favorites_store::favorite_tracks(&db.pool, account)
            .await
            .expect("list"),
        vec![track]
    );
    db.cleanup().await;
}

#[tokio::test]
async fn favorites_are_unique_per_account_and_track() {
    let db = TestDb::create().await;
    let track = catalog::create_track(&db.pool, "Glory Box")
        .await
        .expect("track");
    let account = match favorites_store::ensure_account(
        &db.pool,
        melodee_domain::public_id::PublicId::generate(),
        "listener",
    )
    .await
    .expect("account")
    {
        RecordOutcome::Recorded(id) => id,
        RecordOutcome::AlreadyRecorded(_) => panic!("new account"),
    };
    favorites_store::set_favorite(&db.pool, account, track.id(), "native")
        .await
        .expect("favorite");
    expect_rejected(
        &db.pool,
        format!(
            "INSERT INTO track_favorite (account_id, track_id, source) VALUES ({account}, {}, 'import')",
            track.id().raw()
        ),
        "23505",
    )
    .await;
    expect_rejected(
        &db.pool,
        format!("INSERT INTO track_favorite (account_id, track_id) VALUES ({account}, 999999)"),
        "23503",
    )
    .await;
    db.cleanup().await;
}

// One lifecycle test: claim → effect → retry → transient → permanent. Keeping the
// sequence in one place makes the state transitions auditable; the length is
// inherent to the scenario, not duplicated setup.
#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn capture_job_commits_one_effect_and_retries_transient_failures() {
    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let capture = CaptureContext {
        operation: OperationId::generate(),
        generation: SourceGeneration::first(),
        policy_revision: 1,
        registry_version: 1,
    };

    let job_public = JobId::generate();
    jobs_store::enqueue(
        &db.pool,
        job_public,
        JobKind::Probe,
        5,
        &[ResourceClass::Subprocess],
        Timestamp::from_millis(0),
    )
    .await
    .expect("enqueue");
    let started = ingest::begin(&db.pool, "worker-a", capture, now, 30_000)
        .await
        .expect("begin")
        .expect("claimed job");
    assert_eq!(started.public_id, job_public);

    let outcome = IngestionOutcome {
        terminal: TerminalOutcome::NewPublication,
        audio: AudioDisposition::NewAsset,
        membership: MembershipAction::Added,
        metadata: MetadataEffect::Unchanged,
        reason: None,
        effects: CommittedEffects {
            tracks_created: 1,
            assets_created: 1,
            memberships_added: 1,
            ..CommittedEffects::default()
        },
    };
    let first = ingest::complete_success(&db.pool, &started, &outcome, now)
        .await
        .expect("commit");
    assert!(matches!(first, RecordOutcome::Recorded(effect) if effect == started.effect));
    let retry = ingest::complete_success(&db.pool, &started, &outcome, now)
        .await
        .expect("idempotent commit");
    assert_eq!(retry, RecordOutcome::AlreadyRecorded(started.effect));

    let effects: i64 = sqlx::query_scalar("SELECT count(*) FROM ingestion_effect")
        .fetch_one(&db.pool)
        .await
        .expect("effect count");
    assert_eq!(effects, 1, "retry must not commit a second effect");
    let state: String = sqlx::query_scalar("SELECT state FROM job WHERE id = $1")
        .bind(started.job_id)
        .fetch_one(&db.pool)
        .await
        .expect("job state");
    assert_eq!(state, "succeeded");

    // Transient failure: attempt finished, job requeued, epoch advanced.
    let failed_job = JobId::generate();
    jobs_store::enqueue(
        &db.pool,
        failed_job,
        JobKind::Normalize,
        0,
        &[ResourceClass::Subprocess],
        Timestamp::from_millis(0),
    )
    .await
    .expect("enqueue");
    let attempt = ingest::begin(&db.pool, "worker-a", capture, now, 30_000)
        .await
        .expect("begin")
        .expect("claimed");
    assert!(
        ingest::complete_failure(
            &db.pool,
            &attempt,
            JobFailure::Transient,
            "media.tool_failed",
            now
        )
        .await
        .expect("transient failure")
    );
    let state: String = sqlx::query_scalar("SELECT state FROM job WHERE id = $1")
        .bind(attempt.job_id)
        .fetch_one(&db.pool)
        .await
        .expect("state");
    assert_eq!(state, "queued", "transient failure retries");

    let retry_attempt = ingest::begin(&db.pool, "worker-b", capture, now, 30_000)
        .await
        .expect("begin")
        .expect("reclaimed");
    assert!(
        retry_attempt.owner_epoch > attempt.owner_epoch,
        "epoch advances"
    );
    assert!(
        ingest::complete_failure(
            &db.pool,
            &retry_attempt,
            JobFailure::Permanent,
            "media.unsupported",
            now
        )
        .await
        .expect("permanent failure")
    );
    let state: String = sqlx::query_scalar("SELECT state FROM job WHERE id = $1")
        .bind(retry_attempt.job_id)
        .fetch_one(&db.pool)
        .await
        .expect("state");
    assert_eq!(state, "failed");

    db.cleanup().await;
}

#[tokio::test]
async fn fingerprint_evidence_is_idempotent_and_similarity_is_not_identity() {
    let db = TestDb::create().await;
    let first_asset = a_media_asset(&db, 'b').await;

    let payload_digest = "ab".repeat(32);
    let path = format!("objects/aux/fingerprint/ab/ab/{payload_digest}.txt");
    let evidence = fingerprint_store::NewFingerprint {
        media_asset_id: first_asset,
        algorithm: "chromaprint",
        algorithm_version: "1.6.1",
        duration_ms: 180_000,
        payload_digest: &payload_digest,
        payload_relative_path: &path,
        payload_byte_size: 4_096,
    };
    assert!(matches!(
        fingerprint_store::record_fingerprint(&db.pool, &evidence)
            .await
            .expect("record"),
        RecordOutcome::Recorded(_)
    ));
    assert!(matches!(
        fingerprint_store::record_fingerprint(&db.pool, &evidence)
            .await
            .expect("replay"),
        RecordOutcome::AlreadyRecorded(_)
    ));

    let stored = fingerprint_store::fingerprint_for_asset(&db.pool, first_asset)
        .await
        .expect("read")
        .expect("evidence");
    assert_eq!(stored.payload_digest, payload_digest);
    assert_eq!(stored.algorithm, "chromaprint");

    // Changed evidence for the same asset is a conflict, not an overwrite.
    let changed_digest = "cd".repeat(32);
    let changed_path = format!("objects/aux/fingerprint/cd/cd/{changed_digest}.txt");
    let changed = fingerprint_store::NewFingerprint {
        payload_digest: &changed_digest,
        payload_relative_path: &changed_path,
        ..evidence
    };
    assert!(matches!(
        fingerprint_store::record_fingerprint(&db.pool, &changed).await,
        Err(melodee_api::StoreError::FingerprintConflict { .. })
    ));

    // A path outside the evidence subtree is refused before the insert.
    let outside = fingerprint_store::NewFingerprint {
        payload_relative_path: "objects/sha256/ab/ab/evil.mp3",
        ..evidence
    };
    assert!(matches!(
        fingerprint_store::record_fingerprint(&db.pool, &outside).await,
        Err(melodee_api::StoreError::InvalidInput(_))
    ));

    // A second, differently encoded asset may carry the same fingerprint. That is
    // similarity evidence for review, never an automatic merge.
    let second_asset = a_media_asset(&db, 'c').await;
    let similar = fingerprint_store::NewFingerprint {
        media_asset_id: second_asset,
        ..evidence
    };
    assert!(matches!(
        fingerprint_store::record_fingerprint(&db.pool, &similar)
            .await
            .expect("similar evidence"),
        RecordOutcome::Recorded(_)
    ));
    let candidates = fingerprint_store::candidates_by_payload_digest(&db.pool, &payload_digest, 10)
        .await
        .expect("candidates");
    assert_eq!(candidates.len(), 2);
    assert_ne!(
        candidates[0].track_id, candidates[1].track_id,
        "similarity candidates are separate canonical Tracks until reviewed"
    );

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn publication_recovers_across_a_crash_before_the_catalog_commit() {
    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let root = std::env::temp_dir().join(format!(
        "melodee-crash-publication-{}-{}",
        std::process::id(),
        PublicId::<melodee_domain::kind::StorageVolume>::generate()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let volume = Volume::initialise(&root, PublicId::generate()).expect("volume");
    let source = root.join("source.mp3");
    let bytes = b"published bytes survive a crash between file and database commit";
    std::fs::write(&source, bytes).expect("write source");
    let digest = digest_of(&source).expect("digest");
    assert_eq!(digest.len(), 64);

    // Step 1: publish the object. This is intentionally *before* any Catalog row.
    let (first, first_digest) =
        publish_file(&volume, volume.owner_epoch(), &source, MediaFormat::Mp3)
            .expect("publish before commit");
    assert_eq!(first_digest, digest);
    assert!(!first.reused);
    let committed_rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM media_asset WHERE content_digest = $1")
            .bind(&digest)
            .fetch_one(&db.pool)
            .await
            .expect("count assets");
    assert_eq!(
        committed_rows, 0,
        "the crash window has no catalog effect yet"
    );

    // Step 2: a restarted process reopens the volume and republishes. The
    // deterministic path reuses the surviving bytes instead of duplicating them.
    let reopened = Volume::open(
        &root,
        volume.public_id(),
        volume.owner_epoch(),
        VolumeStatus::Active,
    )
    .expect("reopen volume");
    let (recovered, _) = publish_file(&reopened, reopened.owner_epoch(), &source, MediaFormat::Mp3)
        .expect("recover publication");
    assert!(recovered.reused);
    assert_eq!(recovered.relative_path, first.relative_path);

    // Step 3: the recovered work registers the asset and location exactly once.
    let track = catalog::create_track(&db.pool, "Crash Recovery Track")
        .await
        .expect("track");
    let asset = catalog::create_media_asset(
        &db.pool,
        &NewMediaAsset {
            track_id: track.id(),
            digest_algorithm: "sha256",
            content_digest: &digest,
            byte_size: i64::try_from(bytes.len()).expect("size"),
            media_format: "mp3",
            sample_rate_hz: Some(48_000),
            channel_count: Some(2),
            duration_ms: Some(30_000),
        },
    )
    .await
    .expect("asset");
    let volume_id = match storage_store::register_volume(
        &db.pool,
        &NewVolume {
            public_id: volume.public_id(),
            name: "primary",
            kind: "local",
            mount_path: "/srv/melodee",
            identity_marker: ".melodee-volume",
            filesystem_device: Some("8:1"),
        },
    )
    .await
    .expect("volume")
    {
        RecordOutcome::Recorded(id) => id,
        RecordOutcome::AlreadyRecorded(_) => panic!("first registration must record"),
    };
    let location = NewLocation {
        asset,
        volume_id,
        relative_path: &recovered.relative_path,
        byte_size: i64::try_from(bytes.len()).expect("size"),
        generation: 1,
        owner_epoch: 1,
    };
    assert!(matches!(
        storage_store::record_location(&db.pool, &location)
            .await
            .expect("location"),
        RecordOutcome::Recorded(_)
    ));
    assert!(matches!(
        storage_store::record_location(&db.pool, &location)
            .await
            .expect("location replay"),
        RecordOutcome::AlreadyRecorded(_)
    ));

    // Step 4: claim, commit the effect, then replay after a simulated restart.
    let capture = CaptureContext {
        operation: OperationId::generate(),
        generation: SourceGeneration::first(),
        policy_revision: 1,
        registry_version: 1,
    };
    jobs_store::enqueue(
        &db.pool,
        JobId::generate(),
        JobKind::Probe,
        5,
        &[ResourceClass::Subprocess],
        Timestamp::from_millis(0),
    )
    .await
    .expect("enqueue");
    let started = ingest::begin(&db.pool, "worker-a", capture, now, 30_000)
        .await
        .expect("begin")
        .expect("claim");
    let outcome = IngestionOutcome {
        terminal: TerminalOutcome::NewPublication,
        audio: AudioDisposition::NewAsset,
        membership: MembershipAction::Added,
        metadata: MetadataEffect::Unchanged,
        reason: None,
        effects: CommittedEffects {
            tracks_created: 1,
            assets_created: 1,
            memberships_added: 1,
            ..CommittedEffects::default()
        },
    };
    assert!(matches!(
        ingest::complete_success(&db.pool, &started, &outcome, now)
            .await
            .expect("commit"),
        RecordOutcome::Recorded(_)
    ));
    assert!(matches!(
        ingest::complete_success(&db.pool, &started, &outcome, now)
            .await
            .expect("commit replay"),
        RecordOutcome::AlreadyRecorded(_)
    ));
    let effects: i64 = sqlx::query_scalar("SELECT count(*) FROM ingestion_effect")
        .fetch_one(&db.pool)
        .await
        .expect("effects");
    assert_eq!(
        effects, 1,
        "recovery must not duplicate the committed effect"
    );
    let locations: i64 =
        sqlx::query_scalar("SELECT count(*) FROM asset_location WHERE asset_id = $1")
            .bind(asset.raw())
            .fetch_one(&db.pool)
            .await
            .expect("locations");
    assert_eq!(locations, 1);

    db.cleanup().await;
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn an_explicit_asset_revision_remains_streamable_after_a_preferred_change() {
    let db = TestDb::create().await;
    let track = catalog::create_track(&db.pool, "Revision Song")
        .await
        .expect("track");
    let volume_id = match storage_store::register_volume(
        &db.pool,
        &NewVolume {
            public_id: melodee_domain::public_id::PublicId::generate(),
            name: "revision",
            kind: "local",
            mount_path: "/srv/revision",
            identity_marker: ".melodee-volume",
            filesystem_device: Some("8:3"),
        },
    )
    .await
    .expect("volume")
    {
        RecordOutcome::Recorded(id) => id,
        RecordOutcome::AlreadyRecorded(_) => panic!("new volume"),
    };
    let digest_a = "a1".repeat(32);
    let digest_b = "b2".repeat(32);
    let asset_a = catalog::create_media_asset(
        &db.pool,
        &NewMediaAsset {
            track_id: track.id(),
            digest_algorithm: "sha256",
            content_digest: &digest_a,
            byte_size: 1_048_576,
            media_format: "mp3",
            sample_rate_hz: Some(48_000),
            channel_count: Some(2),
            duration_ms: Some(200_000),
        },
    )
    .await
    .expect("asset a");
    let asset_b = catalog::create_media_asset(
        &db.pool,
        &NewMediaAsset {
            track_id: track.id(),
            digest_algorithm: "sha256",
            content_digest: &digest_b,
            byte_size: 1_100_000,
            media_format: "mp3",
            sample_rate_hz: Some(48_000),
            channel_count: Some(2),
            duration_ms: Some(200_000),
        },
    )
    .await
    .expect("asset b");
    storage_store::record_location(
        &db.pool,
        &NewLocation {
            asset: asset_a,
            volume_id,
            relative_path: "objects/sha256/a1/a1/a1.mp3",
            byte_size: 1_048_576,
            generation: 1,
            owner_epoch: 1,
        },
    )
    .await
    .expect("location a");
    storage_store::record_location(
        &db.pool,
        &NewLocation {
            asset: asset_b,
            volume_id,
            relative_path: "objects/sha256/b2/b2/b2.mp3",
            byte_size: 1_100_000,
            generation: 1,
            owner_epoch: 1,
        },
    )
    .await
    .expect("location b");
    for asset in [asset_a, asset_b] {
        storage_store::advance_location(
            &db.pool,
            asset,
            1,
            LocationState::Staged,
            LocationState::Published,
            Timestamp::from_millis(1_700_000_000_000),
        )
        .await
        .expect("publish location");
        storage_store::advance_location(
            &db.pool,
            asset,
            1,
            LocationState::Published,
            LocationState::Verified,
            Timestamp::from_millis(1_700_000_000_000),
        )
        .await
        .expect("verify location");
    }
    catalog::set_preferred_asset(&db.pool, track.id(), asset_b)
        .await
        .expect("preferred b");

    let track_public: Uuid = sqlx::query_scalar("SELECT public_id FROM track WHERE id = $1")
        .bind(track.id().raw())
        .fetch_one(&db.pool)
        .await
        .expect("track public");
    let asset_a_public: Uuid =
        sqlx::query_scalar("SELECT public_id FROM media_asset WHERE id = $1")
            .bind(asset_a.raw())
            .fetch_one(&db.pool)
            .await
            .expect("asset public");

    let current = melodee_api::store::query::playable_location(&db.pool, track_public)
        .await
        .expect("current")
        .expect("current location");
    assert_eq!(current.digest, digest_b, "new playback selects the upgrade");

    let pinned = melodee_api::store::query::playable_location_for_asset(
        &db.pool,
        track_public,
        asset_a_public,
    )
    .await
    .expect("explicit")
    .expect("old revision remains resolvable");
    assert_eq!(pinned.digest, digest_a);
    assert_eq!(pinned.relative_path, "objects/sha256/a1/a1/a1.mp3");

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn editorial_locks_are_active_scoped_and_released() {
    use melodee_api::store::correction;

    let db = TestDb::create().await;
    let artist = create_artist(&db.pool, "Lock Artist").await;
    let release = catalog::create_release(
        &db.pool,
        &NewRelease {
            title: "Lock Album",
            kind: ReleaseKind::Real,
            classification: ReleaseClassification::Studio,
            main_artist_id: artist.id(),
            year: year(2001),
        },
    )
    .await
    .expect("release");
    let track = catalog::create_track(&db.pool, "Locked Song")
        .await
        .expect("track");

    assert!(matches!(
        correction::lock_track_field(
            &db.pool,
            track.public_id(),
            "title",
            "Corrected Title",
            "editor",
            "manual correction"
        )
        .await
        .expect("lock"),
        RecordOutcome::Recorded(_)
    ));
    assert!(matches!(
        correction::lock_track_field(
            &db.pool,
            track.public_id(),
            "title",
            "Corrected Title",
            "editor",
            "manual correction"
        )
        .await
        .expect("replay"),
        RecordOutcome::AlreadyRecorded(_)
    ));
    assert!(matches!(
        correction::lock_track_field(
            &db.pool,
            track.public_id(),
            "title",
            "Another Value",
            "editor",
            "different value"
        )
        .await,
        Err(StoreError::LockConflict { .. })
    ));
    assert!(matches!(
        correction::lock_track_field(
            &db.pool,
            track.public_id(),
            "unsupported",
            "x",
            "editor",
            "reason"
        )
        .await,
        Err(StoreError::InvalidInput(_))
    ));
    let locks = correction::track_field_locks(&db.pool, track.public_id())
        .await
        .expect("locks");
    assert_eq!(locks.len(), 1);
    assert_eq!(locks[0].value, "Corrected Title");

    correction::release_track_field_lock(&db.pool, track.public_id(), "title")
        .await
        .expect("release lock");
    assert!(matches!(
        correction::release_track_field_lock(&db.pool, track.public_id(), "title").await,
        Err(StoreError::NotFound)
    ));

    assert!(matches!(
        correction::lock_track_field(
            &db.pool,
            track.public_id(),
            "title",
            "After Release",
            "editor",
            "new correction"
        )
        .await
        .expect("relock"),
        RecordOutcome::Recorded(_)
    ));

    assert!(matches!(
        correction::lock_release_field(
            &db.pool,
            release.public_id(),
            "classification",
            "live",
            "editor",
            "correct classification"
        )
        .await
        .expect("release lock"),
        RecordOutcome::Recorded(_)
    ));
    assert!(matches!(
        correction::lock_artist_field(
            &db.pool,
            artist.public_id(),
            "display_name",
            "Lock Artist",
            "editor",
            "protect name"
        )
        .await
        .expect("artist lock"),
        RecordOutcome::Recorded(_)
    ));

    assert!(matches!(
        correction::lock_track_asset(&db.pool, track.public_id(), "editor", "retain audio")
            .await
            .expect("asset lock"),
        RecordOutcome::Recorded(_)
    ));
    assert!(
        correction::track_asset_locked(&db.pool, track.public_id())
            .await
            .expect("locked")
    );
    correction::release_track_asset_lock(&db.pool, track.public_id())
        .await
        .expect("release asset lock");
    assert!(
        !correction::track_asset_locked(&db.pool, track.public_id())
            .await
            .expect("unlocked")
    );

    let decision = correction::NewMatchDecision {
        scope_namespace: "provider.musicbrainz",
        scope_value: "candidate-42",
        subject_kind: "track",
        subject_public_id: track.public_id().as_uuid(),
        decision: "reject",
        evidence_ref: Some("editorial-note-1"),
        actor: "editor",
        reason: "different live performance",
    };
    assert!(matches!(
        correction::record_match_decision(&db.pool, &decision)
            .await
            .expect("decision"),
        RecordOutcome::Recorded(_)
    ));
    assert!(matches!(
        correction::record_match_decision(&db.pool, &decision)
            .await
            .expect("replay"),
        RecordOutcome::AlreadyRecorded(_)
    ));
    let stored = correction::match_decision(
        &db.pool,
        "provider.musicbrainz",
        "candidate-42",
        "track",
        track.public_id().as_uuid(),
    )
    .await
    .expect("read")
    .expect("decision");
    assert_eq!(stored.decision, "reject");
    let conflicting = correction::NewMatchDecision {
        decision: "accept",
        ..decision
    };
    assert!(matches!(
        correction::record_match_decision(&db.pool, &conflicting).await,
        Err(StoreError::LockConflict { .. })
    ));

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn track_merge_preserves_state_and_split_restores_the_journaled_state() {
    use melodee_api::store::correction;

    let db = TestDb::create().await;
    let artist = create_artist(&db.pool, "Merge Artist").await;
    let release = catalog::create_release(
        &db.pool,
        &NewRelease {
            title: "Merge Album",
            kind: ReleaseKind::Real,
            classification: ReleaseClassification::Studio,
            main_artist_id: artist.id(),
            year: year(2001),
        },
    )
    .await
    .expect("release");
    let track_a = catalog::create_track(&db.pool, "Source Song")
        .await
        .expect("track a");
    let track_b = catalog::create_track(&db.pool, "Survivor Song")
        .await
        .expect("track b");
    catalog::add_release_membership(
        &db.pool,
        &NewMembership {
            release_id: release.id(),
            track_id: track_a.id(),
            disc: DiscNumber::single(),
            position: TrackNumber::new(1).expect("position"),
            is_addition: false,
            display_title: None,
            source_edition: None,
        },
    )
    .await
    .expect("membership a");
    catalog::add_release_membership(
        &db.pool,
        &NewMembership {
            release_id: release.id(),
            track_id: track_b.id(),
            disc: DiscNumber::single(),
            position: TrackNumber::new(2).expect("position"),
            is_addition: false,
            display_title: None,
            source_edition: None,
        },
    )
    .await
    .expect("membership b");
    catalog::add_track_credit(
        &db.pool,
        track_a.id(),
        &TrackCredit::new(
            artist.id(),
            CreditRole::PrimaryArtist,
            CreditPosition::new(1).expect("credit"),
            None,
        ),
    )
    .await
    .expect("credit a");
    catalog::add_track_credit(
        &db.pool,
        track_b.id(),
        &TrackCredit::new(
            artist.id(),
            CreditRole::PrimaryArtist,
            CreditPosition::new(1).expect("credit"),
            None,
        ),
    )
    .await
    .expect("credit b");

    let asset_a = catalog::create_media_asset(
        &db.pool,
        &NewMediaAsset {
            track_id: track_a.id(),
            digest_algorithm: "sha256",
            content_digest: &"a1".repeat(32),
            byte_size: 1_000,
            media_format: "mp3",
            sample_rate_hz: Some(48_000),
            channel_count: Some(2),
            duration_ms: Some(100_000),
        },
    )
    .await
    .expect("asset a");
    let asset_b = catalog::create_media_asset(
        &db.pool,
        &NewMediaAsset {
            track_id: track_b.id(),
            digest_algorithm: "sha256",
            content_digest: &"b2".repeat(32),
            byte_size: 2_000,
            media_format: "mp3",
            sample_rate_hz: Some(48_000),
            channel_count: Some(2),
            duration_ms: Some(100_000),
        },
    )
    .await
    .expect("asset b");
    catalog::set_preferred_asset(&db.pool, track_a.id(), asset_a)
        .await
        .expect("preferred a");
    catalog::set_preferred_asset(&db.pool, track_b.id(), asset_b)
        .await
        .expect("preferred b");

    let account_one = PublicId::<melodee_domain::kind::Account>::generate();
    let account_two = PublicId::<melodee_domain::kind::Account>::generate();
    let account_one_key = match favorites_store::ensure_account(&db.pool, account_one, "One")
        .await
        .expect("account one")
    {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };
    let account_two_key = match favorites_store::ensure_account(&db.pool, account_two, "Two")
        .await
        .expect("account two")
    {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };
    favorites_store::set_favorite(&db.pool, account_one_key, track_a.id(), "native")
        .await
        .expect("favorite one a");
    favorites_store::set_favorite(&db.pool, account_two_key, track_a.id(), "native")
        .await
        .expect("favorite two a");
    favorites_store::set_favorite(&db.pool, account_two_key, track_b.id(), "native")
        .await
        .expect("favorite two b");

    let event_a = NewListeningEvent {
        listener_namespace: "account",
        listener_id: "one",
        event_namespace: "native",
        event_value: "a",
        track: track_a.id(),
        played_ms: 60_000,
        source: "native_api",
        completion: "completed",
        qualification: "qualified",
        policy_revision: 1,
        occurred_at: Timestamp::from_millis(1_700_000_000_000),
    };
    let event_b = NewListeningEvent {
        listener_namespace: "account",
        listener_id: "two",
        event_namespace: "native",
        event_value: "b",
        track: track_b.id(),
        played_ms: 60_000,
        source: "native_api",
        completion: "completed",
        qualification: "qualified",
        policy_revision: 1,
        occurred_at: Timestamp::from_millis(1_700_000_000_000),
    };
    reporting::record_listening_event(&db.pool, &event_a)
        .await
        .expect("event a");
    reporting::record_listening_event(&db.pool, &event_b)
        .await
        .expect("event b");

    let merge = correction::merge_tracks(
        &db.pool,
        track_a.public_id(),
        track_b.public_id(),
        "editor",
        "same recording",
    )
    .await
    .expect("merge");
    assert_eq!(
        merge.memberships, 1,
        "one source membership moved; the survivor keeps its own"
    );
    assert_eq!(merge.assets, 1);
    assert_eq!(
        merge.credits, 0,
        "duplicate Artist/role credit is coalesced"
    );
    assert_eq!(merge.favorites, 2);
    assert_eq!(merge.events, 1);
    assert!(
        !merge.preferred_changed,
        "survivor keeps its own preferred asset"
    );

    let retired: bool =
        sqlx::query_scalar("SELECT retired_at IS NOT NULL FROM track WHERE id = $1")
            .bind(track_a.id().raw())
            .fetch_one(&db.pool)
            .await
            .expect("retired");
    assert!(retired);
    let redirect: Option<(i64,)> =
        sqlx::query_as("SELECT to_track_id FROM track_redirect WHERE from_track_id = $1")
            .bind(track_a.id().raw())
            .fetch_optional(&db.pool)
            .await
            .expect("redirect");
    assert_eq!(redirect.expect("redirect exists").0, track_b.id().raw());
    let memberships: i64 =
        sqlx::query_scalar("SELECT count(*) FROM release_membership WHERE track_id = $1")
            .bind(track_b.id().raw())
            .fetch_one(&db.pool)
            .await
            .expect("memberships");
    assert_eq!(memberships, 2, "intentional repeated occurrences survive");
    let favorites: Vec<i64> = sqlx::query_scalar(
        "SELECT account_id FROM track_favorite WHERE track_id = $1 ORDER BY account_id",
    )
    .bind(track_b.id().raw())
    .fetch_all(&db.pool)
    .await
    .expect("favorites");
    assert_eq!(favorites.len(), 2);
    let assets: i64 = sqlx::query_scalar("SELECT count(*) FROM media_asset WHERE track_id = $1")
        .bind(track_b.id().raw())
        .fetch_one(&db.pool)
        .await
        .expect("assets");
    assert_eq!(assets, 2);
    let events: i64 =
        sqlx::query_scalar("SELECT count(*) FROM listening_event WHERE track_id = $1")
            .bind(track_b.id().raw())
            .fetch_one(&db.pool)
            .await
            .expect("events");
    assert_eq!(events, 2);

    let split = correction::split_track_merge(&db.pool, merge.merge, "editor", "merge was wrong")
        .await
        .expect("split");
    assert_eq!(split.memberships, 1);
    assert_eq!(split.assets, 1);
    assert_eq!(split.credits, 1, "coalesced source credit is restored");
    assert_eq!(split.events, 1);
    assert_eq!(
        split.favorites, 1,
        "the account that lost its source row is restored"
    );

    let (retired_a, preferred_a): (bool, Option<i64>) = sqlx::query_as(
        "SELECT retired_at IS NOT NULL, preferred_asset_id FROM track WHERE id = $1",
    )
    .bind(track_a.id().raw())
    .fetch_one(&db.pool)
    .await
    .expect("restored a");
    assert!(!retired_a);
    assert_eq!(preferred_a, Some(asset_a.raw()));
    let redirect_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM track_redirect WHERE from_track_id = $1")
            .bind(track_a.id().raw())
            .fetch_one(&db.pool)
            .await
            .expect("redirect count");
    assert_eq!(redirect_count, 0);
    let memberships_a: i64 =
        sqlx::query_scalar("SELECT count(*) FROM release_membership WHERE track_id = $1")
            .bind(track_a.id().raw())
            .fetch_one(&db.pool)
            .await
            .expect("membership a");
    assert_eq!(memberships_a, 1);
    let memberships_b: i64 =
        sqlx::query_scalar("SELECT count(*) FROM release_membership WHERE track_id = $1")
            .bind(track_b.id().raw())
            .fetch_one(&db.pool)
            .await
            .expect("membership b");
    assert_eq!(memberships_b, 1);
    let source_assets: i64 =
        sqlx::query_scalar("SELECT count(*) FROM media_asset WHERE track_id = $1")
            .bind(track_a.id().raw())
            .fetch_one(&db.pool)
            .await
            .expect("assets a");
    assert_eq!(source_assets, 1);
    assert!(
        favorites_store::is_favorite(&db.pool, account_one_key, track_a.id())
            .await
            .expect("favorite one a")
    );
    assert!(
        favorites_store::is_favorite(&db.pool, account_two_key, track_a.id())
            .await
            .expect("favorite two a")
    );
    assert!(
        favorites_store::is_favorite(&db.pool, account_two_key, track_b.id())
            .await
            .expect("favorite two b")
    );
    assert!(matches!(
        correction::split_track_merge(&db.pool, merge.merge, "editor", "again").await,
        Err(StoreError::MergeNotEligible { .. })
    ));
    assert!(matches!(
        correction::merge_tracks(
            &db.pool,
            track_a.public_id(),
            track_a.public_id(),
            "editor",
            "self"
        )
        .await,
        Err(StoreError::MergeNotEligible { .. })
    ));

    db.cleanup().await;
}

#[tokio::test]
async fn review_cases_resolve_once_with_an_audit_note() {
    use melodee_api::store::review as review_store;

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let operation = OperationId::generate();
    reporting::create_operation(
        &db.pool,
        &NewOperation {
            operation,
            kind: "ingest",
            source_namespace: "test",
            generation: SourceGeneration::first(),
            discovered_at: now,
        },
    )
    .await
    .expect("operation");
    let recorded = review_store::record_review(
        &db.pool,
        &review_store::NewReview {
            operation,
            generation: SourceGeneration::first(),
            subject: "track 1: Missing Fields",
            source_path: Some("/inbound/track01.flac"),
            reason_code: "required_field_missing",
            missing_fields: &["track_title", "release_year"],
        },
    )
    .await
    .expect("review");
    let id = match recorded {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };
    let open = review_store::open_reviews(&db.pool, operation)
        .await
        .expect("open");
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].missing_fields, vec!["release_year", "track_title"]);

    review_store::resolve_review(&db.pool, id, "resolved", "editor supplied the year")
        .await
        .expect("resolve");
    assert_eq!(
        review_store::open_reviews(&db.pool, operation)
            .await
            .expect("open after resolve")
            .len(),
        0
    );
    assert!(matches!(
        review_store::resolve_review(&db.pool, id, "resolved", "again").await,
        Err(StoreError::NotFound)
    ));
    let state: (String, Option<String>) =
        sqlx::query_as("SELECT state, resolution_note FROM ingestion_review WHERE id = $1")
            .bind(id)
            .fetch_one(&db.pool)
            .await
            .expect("state");
    assert_eq!(state.0, "resolved");
    assert_eq!(state.1.as_deref(), Some("editor supplied the year"));

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn cross_volume_move_copies_verifies_switches_and_reclaims_the_old_generation() {
    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let source_root = std::env::temp_dir().join(format!(
        "melodee-move-source-{}-{}",
        std::process::id(),
        PublicId::<melodee_domain::kind::StorageVolume>::generate()
    ));
    let target_root = std::env::temp_dir().join(format!(
        "melodee-move-target-{}-{}",
        std::process::id(),
        PublicId::<melodee_domain::kind::StorageVolume>::generate()
    ));
    let _ = std::fs::remove_dir_all(&source_root);
    let _ = std::fs::remove_dir_all(&target_root);
    let source_volume = Volume::initialise(&source_root, PublicId::generate()).expect("source");
    let target_volume = Volume::initialise(&target_root, PublicId::generate()).expect("target");
    let source_mount = source_volume.root().to_string_lossy().to_string();
    let target_mount = target_volume.root().to_string_lossy().to_string();
    let source_id = match storage_store::register_volume(
        &db.pool,
        &NewVolume {
            public_id: source_volume.public_id(),
            name: "move-source",
            kind: "local",
            mount_path: &source_mount,
            identity_marker: ".melodee-volume",
            filesystem_device: Some("8:4"),
        },
    )
    .await
    .expect("register source")
    {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };
    let target_id = match storage_store::register_volume(
        &db.pool,
        &NewVolume {
            public_id: target_volume.public_id(),
            name: "move-target",
            kind: "local",
            mount_path: &target_mount,
            identity_marker: ".melodee-volume",
            filesystem_device: Some("8:4"),
        },
    )
    .await
    .expect("register target")
    {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };
    storage_store::set_volume_placement(&db.pool, source_id, 10, 0)
        .await
        .expect("source placement");
    storage_store::set_volume_placement(&db.pool, target_id, 20, 0)
        .await
        .expect("target placement");
    let placements = storage_store::placement_volumes(&db.pool)
        .await
        .expect("placements");
    assert_eq!(placements[0].id, source_id, "lower priority sorts first");
    assert_eq!(placements[0].priority, 10);

    let bytes = b"cross-volume move fixture bytes";
    let source_file = source_root.join("move.mp3");
    std::fs::write(&source_file, bytes).expect("write source");
    let (published, digest) = publish_file(
        &source_volume,
        source_volume.owner_epoch(),
        &source_file,
        MediaFormat::Mp3,
    )
    .expect("publish source");
    let track = catalog::create_track(&db.pool, "Move Song")
        .await
        .expect("track");
    let asset = catalog::create_media_asset(
        &db.pool,
        &NewMediaAsset {
            track_id: track.id(),
            digest_algorithm: "sha256",
            content_digest: &digest,
            byte_size: i64::try_from(bytes.len()).expect("size"),
            media_format: "mp3",
            sample_rate_hz: Some(48_000),
            channel_count: Some(2),
            duration_ms: Some(30_000),
        },
    )
    .await
    .expect("asset");
    storage_store::record_location(
        &db.pool,
        &NewLocation {
            asset,
            volume_id: source_id,
            relative_path: &published.relative_path,
            byte_size: i64::try_from(bytes.len()).expect("size"),
            generation: 1,
            owner_epoch: 1,
        },
    )
    .await
    .expect("location");
    storage_store::advance_location(
        &db.pool,
        asset,
        1,
        LocationState::Staged,
        LocationState::Published,
        now,
    )
    .await
    .expect("publish location");
    storage_store::advance_location(
        &db.pool,
        asset,
        1,
        LocationState::Published,
        LocationState::Verified,
        now,
    )
    .await
    .expect("verify location");

    let outcome = melodee_api::storage_lifecycle::move_asset(
        &db.pool,
        &source_volume,
        target_id,
        &target_volume,
        asset,
        target_volume.owner_epoch(),
        0,
        now,
        None,
    )
    .await
    .expect("move");
    assert_eq!(outcome.generation, 2);
    assert!(outcome.old_reclaimed);
    assert_eq!(outcome.target.relative_path, published.relative_path);
    let target_path = target_volume
        .object_path(&outcome.target.relative_path)
        .expect("target path");
    assert_eq!(std::fs::read(&target_path).expect("target bytes"), bytes);
    assert!(
        !source_volume
            .object_path(&published.relative_path)
            .expect("source path")
            .exists(),
        "old generation is removed after the switch"
    );
    let locations: Vec<(i32, String, i64)> = sqlx::query_as(
        "SELECT generation, state, volume_id FROM asset_location \
         WHERE asset_id = $1 ORDER BY generation",
    )
    .bind(asset.raw())
    .fetch_all(&db.pool)
    .await
    .expect("locations");
    assert_eq!(locations.len(), 2);
    assert_eq!(locations[0], (1, "reclaimed".to_owned(), source_id));
    assert_eq!(locations[1], (2, "verified".to_owned(), target_id));

    // Moving the asset again to the same volume reuses the content-addressed
    // object. The old generation must be marked reclaimed without unlinking the
    // path the new generation still references (an interrupted reclamation retry
    // takes exactly this path).
    let again = melodee_api::storage_lifecycle::move_asset(
        &db.pool,
        &target_volume,
        target_id,
        &target_volume,
        asset,
        target_volume.owner_epoch(),
        0,
        now,
        None,
    )
    .await
    .expect("same-volume move");
    assert_eq!(again.generation, 3);
    assert!(
        !again.old_reclaimed,
        "the object is retained because the new generation references it"
    );
    assert_eq!(
        std::fs::read(&target_path).expect("retained target bytes"),
        bytes
    );
    let locations: Vec<(i32, String)> = sqlx::query_as(
        "SELECT generation, state FROM asset_location \
         WHERE asset_id = $1 ORDER BY generation",
    )
    .bind(asset.raw())
    .fetch_all(&db.pool)
    .await
    .expect("locations after same-volume move");
    assert_eq!(locations.len(), 3);
    assert_eq!(locations[1], (2, "reclaimed".to_owned()));
    assert_eq!(locations[2], (3, "verified".to_owned()));

    let _ = std::fs::remove_dir_all(source_root);
    let _ = std::fs::remove_dir_all(target_root);
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn reclaim_claim_is_atomic_and_pins_or_preferred_references_win() {
    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let root = std::env::temp_dir().join(format!(
        "melodee-reclaim-{}-{}",
        std::process::id(),
        PublicId::<melodee_domain::kind::StorageVolume>::generate()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let volume = Volume::initialise(&root, PublicId::generate()).expect("volume");
    let volume_id = match storage_store::register_volume(
        &db.pool,
        &NewVolume {
            public_id: volume.public_id(),
            name: "reclaim",
            kind: "local",
            mount_path: volume.root().to_string_lossy().as_ref(),
            identity_marker: ".melodee-volume",
            filesystem_device: Some("8:5"),
        },
    )
    .await
    .expect("register")
    {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };
    let bytes = b"reclaim fixture bytes";
    let source_file = root.join("reclaim.mp3");
    std::fs::write(&source_file, bytes).expect("write");
    let (published, digest) = publish_file(
        &volume,
        volume.owner_epoch(),
        &source_file,
        MediaFormat::Mp3,
    )
    .expect("publish");
    let track = catalog::create_track(&db.pool, "Reclaim Song")
        .await
        .expect("track");
    let asset = catalog::create_media_asset(
        &db.pool,
        &NewMediaAsset {
            track_id: track.id(),
            digest_algorithm: "sha256",
            content_digest: &digest,
            byte_size: i64::try_from(bytes.len()).expect("size"),
            media_format: "mp3",
            sample_rate_hz: Some(48_000),
            channel_count: Some(2),
            duration_ms: Some(30_000),
        },
    )
    .await
    .expect("asset");
    storage_store::record_location(
        &db.pool,
        &NewLocation {
            asset,
            volume_id,
            relative_path: &published.relative_path,
            byte_size: i64::try_from(bytes.len()).expect("size"),
            generation: 1,
            owner_epoch: 1,
        },
    )
    .await
    .expect("location");
    storage_store::advance_location(
        &db.pool,
        asset,
        1,
        LocationState::Staged,
        LocationState::Published,
        now,
    )
    .await
    .expect("publish");
    storage_store::advance_location(
        &db.pool,
        asset,
        1,
        LocationState::Published,
        LocationState::Verified,
        now,
    )
    .await
    .expect("verify");

    storage_store::add_pin(
        &db.pool,
        asset,
        PinReason::Playback,
        "session-1",
        Some(Timestamp::from_millis(now.as_millis() + 60_000)),
    )
    .await
    .expect("pin");
    assert!(
        storage_store::claim_reclaim(&db.pool, asset, "reclaimer", now)
            .await
            .expect("claim")
            .is_none(),
        "a playback pin prevents the claim"
    );
    storage_store::remove_pin(&db.pool, asset, PinReason::Playback, "session-1")
        .await
        .expect("unpin");
    assert!(
        storage_store::claim_reclaim(&db.pool, asset, "reclaimer", now)
            .await
            .expect("claim")
            .is_some()
    );
    assert!(matches!(
        storage_store::add_pin(&db.pool, asset, PinReason::Review, "editor", None).await,
        Err(StoreError::AssetNotAvailable { .. })
    ));
    assert!(matches!(
        catalog::set_preferred_asset(&db.pool, track.id(), asset).await,
        Err(StoreError::AssetNotAvailable { .. })
    ));
    storage_store::release_reclaim(&db.pool, asset, "reclaimer")
        .await
        .expect("verified recovery releases the claim");

    let reclaimed = melodee_api::storage_lifecycle::reclaim_asset(
        &db.pool,
        &[(volume_id, volume.clone())],
        asset,
        "reclaimer",
        now,
    )
    .await
    .expect("reclaim")
    .expect("claimed");
    assert_eq!(reclaimed.locations, 1);
    assert_eq!(reclaimed.bytes, u64::try_from(bytes.len()).expect("size"));
    assert!(
        !volume
            .object_path(&published.relative_path)
            .expect("path")
            .exists()
    );
    let lifecycle: String =
        sqlx::query_scalar("SELECT lifecycle_state FROM media_asset WHERE id = $1")
            .bind(asset.raw())
            .fetch_one(&db.pool)
            .await
            .expect("lifecycle");
    assert_eq!(lifecycle, "reclaimed");
    assert!(
        storage_store::claim_reclaim(&db.pool, asset, "second", now)
            .await
            .expect("second")
            .is_none()
    );

    let _ = std::fs::remove_dir_all(root);
    db.cleanup().await;
}

#[tokio::test]
async fn provider_snapshot_activation_is_atomic_and_keeps_the_old_snapshot_on_failure() {
    use melodee_api::metadata::{
        ProviderCandidate, ProviderEntity, SCHEMA_VERSION, SnapshotDocument, activate_snapshot,
        active_snapshot, load_snapshot,
    };

    let db = TestDb::create().await;
    let root = std::env::temp_dir().join(format!(
        "melodee-provider-snapshot-{}-{}",
        std::process::id(),
        PublicId::<melodee_domain::kind::StorageVolume>::generate()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("snapshot dir");
    let write = |name: &str, document: &SnapshotDocument| {
        let path = root.join(name);
        std::fs::write(&path, serde_json::to_vec(document).expect("json")).expect("write");
        path
    };
    let document = |version: &str| SnapshotDocument {
        provider: "synthetic-local".to_owned(),
        snapshot_version: version.to_owned(),
        schema_version: SCHEMA_VERSION.to_owned(),
        candidates: vec![ProviderCandidate {
            entity: ProviderEntity::Artist,
            external_id: "synthetic-artist-1".to_owned(),
            name: "Synthetic Artist".to_owned(),
            artist: None,
            year: None,
            duration_ms: None,
        }],
    };

    let first = write("v1.json", &document("v1"));
    let (_, checksum) = load_snapshot(&first).expect("load v1");
    activate_snapshot(&db.pool, &first, "synthetic-local", "v1")
        .await
        .expect("activate v1");
    let active = active_snapshot(&db.pool, "synthetic-local")
        .await
        .expect("active")
        .expect("active v1");
    assert_eq!(active.snapshot_version, "v1");
    assert_eq!(active.checksum, checksum);

    // A provider/version mismatch is rejected before any transaction, so the
    // active snapshot remains untouched.
    assert!(matches!(
        activate_snapshot(&db.pool, &first, "synthetic-local", "v2").await,
        Err(melodee_api::metadata::ProviderError::SnapshotMismatch(_))
    ));
    let mut invalid = document("v2");
    invalid.schema_version = "999".to_owned();
    let invalid_path = write("invalid.json", &invalid);
    assert!(
        activate_snapshot(&db.pool, &invalid_path, "synthetic-local", "v2")
            .await
            .is_err()
    );
    assert_eq!(
        active_snapshot(&db.pool, "synthetic-local")
            .await
            .expect("active")
            .expect("still active")
            .snapshot_version,
        "v1"
    );

    let second = write("v2.json", &document("v2"));
    activate_snapshot(&db.pool, &second, "synthetic-local", "v2")
        .await
        .expect("activate v2");
    assert_eq!(
        active_snapshot(&db.pool, "synthetic-local")
            .await
            .expect("active")
            .expect("active v2")
            .snapshot_version,
        "v2"
    );
    let retired: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM provider_snapshot WHERE provider = 'synthetic-local' AND status = 'retired'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("retired");
    assert_eq!(retired, 1);

    let _ = std::fs::remove_dir_all(root);
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn provider_cache_budget_and_negative_decisions_are_enforced() {
    use melodee_api::metadata::{
        ProviderCandidate, ProviderEntity, ProviderError, ProviderPolicy, ProviderQuery,
        SCHEMA_VERSION, SnapshotDocument, activate_snapshot, filter_rejected, lookup_cached,
        purge_expired_cache,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    let db = TestDb::create().await;
    let root = std::env::temp_dir().join(format!(
        "melodee-provider-cache-{}-{}",
        std::process::id(),
        PublicId::<melodee_domain::kind::StorageVolume>::generate()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("snapshot dir");
    let document = SnapshotDocument {
        provider: "cache-provider".to_owned(),
        snapshot_version: "v1".to_owned(),
        schema_version: SCHEMA_VERSION.to_owned(),
        candidates: vec![ProviderCandidate {
            entity: ProviderEntity::Track,
            external_id: "track-provider-1".to_owned(),
            name: "Provider Song".to_owned(),
            artist: Some("Provider Artist".to_owned()),
            year: Some(2001),
            duration_ms: Some(180_000),
        }],
    };
    let path = root.join("snapshot.json");
    std::fs::write(&path, serde_json::to_vec(&document).expect("json")).expect("write");
    activate_snapshot(&db.pool, &path, "cache-provider", "v1")
        .await
        .expect("activate");

    let calls = std::sync::Arc::new(AtomicUsize::new(0));
    let policy = ProviderPolicy {
        positive_ttl_ms: 60_000,
        negative_ttl_ms: 10_000,
        window_ms: 60_000,
        max_requests: 2,
    };
    let now = Timestamp::from_millis(1_700_000_000_000);
    let query = ProviderQuery {
        entity: ProviderEntity::Track,
        name: "provider song".to_owned(),
        artist: Some("provider artist".to_owned()),
        year: Some(2001),
        external_id: None,
    };
    let call = {
        let calls = std::sync::Arc::clone(&calls);
        let candidate = document.candidates[0].clone();
        move || {
            calls.fetch_add(1, Ordering::Relaxed);
            async move { Ok(vec![candidate.clone()]) }
        }
    };
    let first = lookup_cached(&db.pool, "cache-provider", &query, "v1", &policy, now, call)
        .await
        .expect("first lookup");
    assert!(!first.cache_hit);
    assert_eq!(first.candidates.len(), 1);
    assert_eq!(calls.load(Ordering::Relaxed), 1);

    let second = lookup_cached(
        &db.pool,
        "cache-provider",
        &query,
        "v1",
        &policy,
        now,
        || async { panic!("a cache hit must not call the provider") },
    )
    .await
    .expect("cached lookup");
    assert!(second.cache_hit);
    assert!(!second.negative);
    assert_eq!(calls.load(Ordering::Relaxed), 1);

    // A different query consumes the remaining budget; the next one is rate
    // limited even though the cache is available for the first query.
    let other = ProviderQuery {
        name: "another song".to_owned(),
        ..query.clone()
    };
    lookup_cached(
        &db.pool,
        "cache-provider",
        &other,
        "v1",
        &policy,
        now,
        || async { Ok(Vec::new()) },
    )
    .await
    .expect("negative lookup");
    let third = ProviderQuery {
        name: "third song".to_owned(),
        ..query.clone()
    };
    assert!(matches!(
        lookup_cached(
            &db.pool,
            "cache-provider",
            &third,
            "v1",
            &policy,
            now,
            || async { Ok(Vec::new()) }
        )
        .await,
        Err(ProviderError::RateLimited { .. })
    ));

    let subject = PublicId::<melodee_domain::kind::Track>::generate();
    melodee_api::store::correction::record_match_decision(
        &db.pool,
        &melodee_api::store::correction::NewMatchDecision {
            scope_namespace: "cache-provider",
            scope_value: "track-provider-1",
            subject_kind: "track",
            subject_public_id: subject.as_uuid(),
            decision: "reject",
            evidence_ref: Some("editor-note"),
            actor: "editor",
            reason: "different performance",
        },
    )
    .await
    .expect("decision");
    let kept = filter_rejected(
        &db.pool,
        "cache-provider",
        first.candidates.clone(),
        "track",
        subject.as_uuid(),
    )
    .await
    .expect("filter");
    assert!(kept.is_empty(), "a rejected candidate is not offered again");
    let other_subject = PublicId::<melodee_domain::kind::Track>::generate();
    let kept = filter_rejected(
        &db.pool,
        "cache-provider",
        first.candidates,
        "track",
        other_subject.as_uuid(),
    )
    .await
    .expect("filter");
    assert_eq!(kept.len(), 1, "the decision is scoped to its subject");

    let purged = purge_expired_cache(&db.pool, Timestamp::from_millis(now.as_millis() + 120_000))
        .await
        .expect("purge");
    assert!(purged >= 1);

    let _ = std::fs::remove_dir_all(root);
    db.cleanup().await;
}

#[tokio::test]
async fn job_controls_capabilities_pause_claims_and_revision_conflicts() {
    use melodee_api::store::operations;

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account, "Operator")
        .await
        .expect("account");
    assert!(
        !operations::has_capability(&db.pool, 1, "admin_jobs")
            .await
            .expect("capability")
    );
    let account_key: i64 = sqlx::query_scalar("SELECT id FROM account WHERE public_id = $1")
        .bind(account.as_uuid())
        .fetch_one(&db.pool)
        .await
        .expect("account key");
    assert!(matches!(
        operations::grant_capability(&db.pool, account, "admin_jobs", "bootstrap")
            .await
            .expect("grant"),
        RecordOutcome::Recorded(_)
    ));
    assert!(
        operations::has_capability(&db.pool, account_key, "admin_jobs")
            .await
            .expect("capability")
    );
    assert!(
        operations::revoke_capability(&db.pool, account, "admin_jobs", "bootstrap")
            .await
            .expect("revoke")
    );
    assert!(
        !operations::has_capability(&db.pool, account_key, "admin_jobs")
            .await
            .expect("capability")
    );

    let controls = operations::job_controls(&db.pool).await.expect("controls");
    let probe = controls
        .iter()
        .find(|control| control.kind == "probe")
        .expect("probe control");
    let update = operations::JobControlUpdate {
        enabled: true,
        paused: true,
        max_running: 0,
        priority_delta: 0,
        timeout_ms: probe.timeout_ms,
        max_attempts: probe.max_attempts,
        retry_delay_ms: probe.retry_delay_ms,
        batch_size: probe.batch_size,
        expected_revision: probe.revision,
    };
    let revision = operations::set_job_control(&db.pool, "probe", &update, "operator")
        .await
        .expect("update");
    assert_eq!(revision, probe.revision + 1);
    assert!(matches!(
        operations::set_job_control(&db.pool, "probe", &update, "operator").await,
        Err(StoreError::RevisionConflict { .. })
    ));

    jobs_store::enqueue(
        &db.pool,
        JobId::generate(),
        JobKind::Probe,
        5,
        &[ResourceClass::Subprocess],
        Timestamp::from_millis(0),
    )
    .await
    .expect("probe job");
    jobs_store::enqueue(
        &db.pool,
        JobId::generate(),
        JobKind::Cleanup,
        5,
        &[ResourceClass::Io],
        Timestamp::from_millis(0),
    )
    .await
    .expect("cleanup job");
    let claimed = jobs_store::claim_next(&db.pool, "worker", now, 30_000)
        .await
        .expect("claim")
        .expect("cleanup claim");
    assert_eq!(
        claimed.kind,
        JobKind::Cleanup,
        "paused probe is not claimed"
    );

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn schedules_coalesce_runs_and_jobs_cancel_retry_and_report_progress() {
    use melodee_api::store::operations;

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let created = operations::create_schedule(
        &db.pool,
        &operations::NewJobSchedule {
            kind: "cleanup",
            interval_ms: 60_000,
            next_run_at: Timestamp::from_millis(now.as_millis() - 180_000),
            overlap_policy: "coalesce",
            payload: None,
            actor: "operator",
        },
    )
    .await
    .expect("schedule");
    let schedule = match created {
        RecordOutcome::Recorded(schedule) | RecordOutcome::AlreadyRecorded(schedule) => schedule,
    };
    assert_eq!(
        operations::enqueue_due_schedules(&db.pool, now, 10)
            .await
            .expect("enqueue"),
        1,
        "three missed intervals coalesce into one occurrence"
    );
    assert_eq!(
        operations::enqueue_due_schedules(&db.pool, now, 10)
            .await
            .expect("replay"),
        0,
        "the same instant is idempotent"
    );
    let schedules = operations::list_schedules(&db.pool).await.expect("list");
    let current = schedules
        .iter()
        .find(|candidate| candidate.public_id == schedule.public_id)
        .expect("schedule");
    assert_eq!(
        current.next_run_at_ms,
        i64::try_from(now.as_millis() + 60_000).unwrap()
    );
    let (job_public, job_state): (Uuid, String) =
        sqlx::query_as("SELECT public_id, state FROM job WHERE dedupe_key LIKE 'schedule:%'")
            .fetch_one(&db.pool)
            .await
            .expect("scheduled job");
    assert_eq!(job_state, "queued");
    let job = JobId::from_public(PublicId::from_uuid(job_public));

    assert_eq!(
        operations::cancel_job(&db.pool, job, "operator", "no longer needed")
            .await
            .expect("cancel"),
        operations::CancelOutcome::Cancelled
    );
    operations::retry_job(&db.pool, job, "operator", "run it later")
        .await
        .expect("retry");
    let snapshot = operations::job_snapshot(&db.pool, job)
        .await
        .expect("snapshot")
        .expect("job");
    assert_eq!(snapshot.state, "queued");
    operations::update_progress(&db.pool, job, "inspecting", Some(40), Some(1024), "worker")
        .await
        .expect("progress");
    let snapshot = operations::job_snapshot(&db.pool, job)
        .await
        .expect("snapshot")
        .expect("job");
    assert_eq!(snapshot.stage.as_deref(), Some("inspecting"));
    assert_eq!(snapshot.percent, Some(40));
    assert_eq!(snapshot.bytes_processed, Some(1024));

    assert!(
        operations::set_schedule_enabled(
            &db.pool,
            schedule.public_id,
            false,
            current.revision,
            "operator"
        )
        .await
        .is_ok()
    );
    assert!(matches!(
        operations::set_schedule_enabled(
            &db.pool,
            schedule.public_id,
            true,
            current.revision,
            "operator"
        )
        .await,
        Err(StoreError::RevisionConflict { .. })
    ));

    db.cleanup().await;
}

struct RecordingHandler {
    batch: std::sync::Arc<std::sync::atomic::AtomicI32>,
}

impl melodee_api::jobs_runtime::JobHandler for RecordingHandler {
    async fn handle(
        &self,
        context: &melodee_api::jobs_runtime::JobContext,
    ) -> melodee_api::jobs_runtime::HandlerOutcome {
        self.batch
            .store(context.batch_size, std::sync::atomic::Ordering::Relaxed);
        let _ = context.progress("handling", Some(10), Some(128)).await;
        melodee_api::jobs_runtime::HandlerOutcome::Succeeded
    }
}

struct FailHandler {
    permanent: bool,
}

impl melodee_api::jobs_runtime::JobHandler for FailHandler {
    async fn handle(
        &self,
        _context: &melodee_api::jobs_runtime::JobContext,
    ) -> melodee_api::jobs_runtime::HandlerOutcome {
        tokio::task::yield_now().await;
        if self.permanent {
            melodee_api::jobs_runtime::HandlerOutcome::PermanentFailure("test.permanent".to_owned())
        } else {
            melodee_api::jobs_runtime::HandlerOutcome::TransientFailure("test.transient".to_owned())
        }
    }
}

struct CancellableHandler;

impl melodee_api::jobs_runtime::JobHandler for CancellableHandler {
    async fn handle(
        &self,
        context: &melodee_api::jobs_runtime::JobContext,
    ) -> melodee_api::jobs_runtime::HandlerOutcome {
        for _ in 0..100 {
            if context.is_cancelled() {
                return melodee_api::jobs_runtime::HandlerOutcome::Cancelled;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        melodee_api::jobs_runtime::HandlerOutcome::PermanentFailure("test.not_cancelled".to_owned())
    }
}

struct BlockingHandler;

impl melodee_api::jobs_runtime::JobHandler for BlockingHandler {
    async fn handle(
        &self,
        context: &melodee_api::jobs_runtime::JobContext,
    ) -> melodee_api::jobs_runtime::HandlerOutcome {
        // A real handler hashes, probes or copies here. The point of this fixture
        // is that the sleep runs on the blocking pool, not on the task that owns
        // the lease heartbeat.
        let slept = context
            .run_blocking(|| std::thread::sleep(std::time::Duration::from_millis(500)))
            .await;
        if slept.is_err() {
            return melodee_api::jobs_runtime::HandlerOutcome::TransientFailure(
                "test.blocking_join".to_owned(),
            );
        }
        melodee_api::jobs_runtime::HandlerOutcome::Succeeded
    }
}

#[cfg(unix)]
struct SlowSubprocessHandler;

#[cfg(unix)]
impl melodee_api::jobs_runtime::JobHandler for SlowSubprocessHandler {
    async fn handle(
        &self,
        context: &melodee_api::jobs_runtime::JobContext,
    ) -> melodee_api::jobs_runtime::HandlerOutcome {
        let cancel = context.cancel_token();
        let result = context
            .run_blocking(move || {
                let mut command = std::process::Command::new("sh");
                command.args(["-c", "sleep 10"]);
                melodee_api::subprocess::run(
                    command,
                    melodee_api::subprocess::OutputLimits {
                        stdout: 1024,
                        stderr: 1024,
                    },
                    std::time::Duration::from_secs(30),
                    &|| cancel.is_cancelled(),
                )
            })
            .await;
        match result {
            Ok(Err(melodee_api::subprocess::BoundedError::Cancelled)) | Err(_)
                if context.is_cancelled() =>
            {
                melodee_api::jobs_runtime::HandlerOutcome::Cancelled
            }
            Ok(Err(error)) => melodee_api::jobs_runtime::HandlerOutcome::TransientFailure(format!(
                "test.subprocess: {error:?}"
            )),
            Ok(Ok(_)) => melodee_api::jobs_runtime::HandlerOutcome::Succeeded,
            Err(_) => melodee_api::jobs_runtime::HandlerOutcome::TransientFailure(
                "test.subprocess_join".to_owned(),
            ),
        }
    }
}

struct SlowHandler;

impl melodee_api::jobs_runtime::JobHandler for SlowHandler {
    async fn handle(
        &self,
        _context: &melodee_api::jobs_runtime::JobContext,
    ) -> melodee_api::jobs_runtime::HandlerOutcome {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        melodee_api::jobs_runtime::HandlerOutcome::Succeeded
    }
}

#[tokio::test]
async fn job_runtime_records_success_failure_batch_and_progress() {
    use std::sync::atomic::{AtomicI32, Ordering};

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let controls = melodee_api::store::operations::job_controls(&db.pool)
        .await
        .expect("controls");
    let probe = controls
        .iter()
        .find(|control| control.kind == "probe")
        .expect("probe");
    melodee_api::store::operations::set_job_control(
        &db.pool,
        "probe",
        &melodee_api::store::operations::JobControlUpdate {
            enabled: true,
            paused: false,
            max_running: 2,
            priority_delta: probe.priority_delta,
            timeout_ms: probe.timeout_ms,
            max_attempts: probe.max_attempts,
            retry_delay_ms: probe.retry_delay_ms,
            batch_size: 7,
            expected_revision: probe.revision,
        },
        "test",
    )
    .await
    .expect("batch control");

    let job_id = JobId::generate();
    jobs_store::enqueue(
        &db.pool,
        job_id,
        JobKind::Probe,
        0,
        &[ResourceClass::Subprocess],
        now,
    )
    .await
    .expect("enqueue");
    let batch = std::sync::Arc::new(AtomicI32::new(0));
    let handler = RecordingHandler {
        batch: std::sync::Arc::clone(&batch),
    };
    let report = melodee_api::jobs_runtime::run_once(&db.pool, "runner", &handler, now, 30_000)
        .await
        .expect("run")
        .expect("claimed");
    assert_eq!(report.state, "succeeded");
    assert_eq!(batch.load(Ordering::Relaxed), 7);
    let state: String = sqlx::query_scalar("SELECT state FROM job WHERE id = $1")
        .bind(1_i64)
        .fetch_one(&db.pool)
        .await
        .expect("state");
    assert_eq!(state, "succeeded");
    let progress: (String, Option<i16>) =
        sqlx::query_as("SELECT stage, percent FROM job_progress WHERE job_id = 1")
            .fetch_one(&db.pool)
            .await
            .expect("progress");
    assert_eq!(progress.0, "handling");
    assert_eq!(progress.1, Some(10));

    // Transient failure requeues; permanent failure ends failed.
    let transient = JobId::generate();
    jobs_store::enqueue(&db.pool, transient, JobKind::Cleanup, 0, &[], now)
        .await
        .expect("transient");
    let report = melodee_api::jobs_runtime::run_once(
        &db.pool,
        "runner",
        &FailHandler { permanent: false },
        now,
        30_000,
    )
    .await
    .expect("transient run")
    .expect("claimed");
    assert_eq!(report.state, "retry_scheduled");
    assert!(
        !report.terminal_failure,
        "a scheduled retry is not terminal"
    );
    let permanent = JobId::generate();
    jobs_store::enqueue(&db.pool, permanent, JobKind::Cleanup, 0, &[], now)
        .await
        .expect("permanent");
    let report = melodee_api::jobs_runtime::run_once(
        &db.pool,
        "runner",
        &FailHandler { permanent: true },
        now,
        30_000,
    )
    .await
    .expect("permanent run")
    .expect("claimed");
    assert_eq!(report.state, "failed");
    assert!(report.terminal_failure);

    db.cleanup().await;
}

#[tokio::test]
async fn retry_exhaustion_emits_one_terminal_failure_notification() {
    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);

    // A transient failure with attempts remaining is a retry, not a terminal
    // event, and must not notify.
    let retrying = JobId::generate();
    jobs_store::enqueue(&db.pool, retrying, JobKind::Cleanup, 0, &[], now)
        .await
        .expect("enqueue retrying");
    sqlx::query("UPDATE job SET max_attempts = 2 WHERE public_id = $1")
        .bind(retrying.public_id().as_uuid())
        .execute(&db.pool)
        .await
        .expect("retry budget");
    let report = melodee_api::jobs_runtime::run_once(
        &db.pool,
        "runner",
        &FailHandler { permanent: false },
        now,
        30_000,
    )
    .await
    .expect("retry run")
    .expect("claimed");
    assert_eq!(report.state, "retry_scheduled");
    let retry_key = format!("job:{}:failed", retrying.public_id().to_hyphenated());
    let deliveries: i64 =
        sqlx::query_scalar("SELECT count(*) FROM notification_delivery WHERE dedupe_key = $1")
            .bind(&retry_key)
            .fetch_one(&db.pool)
            .await
            .expect("retry notifications");
    assert_eq!(deliveries, 0, "a scheduled retry does not notify");

    // The second transient failure exhausts the budget and is terminal. The
    // retry run_after is a wall-clock instant, so claim with the current clock.
    let second_now = Timestamp::from_millis(
        u64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_millis(),
        )
        .expect("epoch millis"),
    );
    let report = melodee_api::jobs_runtime::run_once(
        &db.pool,
        "runner",
        &FailHandler { permanent: false },
        second_now,
        30_000,
    )
    .await
    .expect("exhausted run")
    .expect("claimed");
    assert_eq!(report.state, "failed");
    assert!(report.terminal_failure);
    let deliveries: i64 =
        sqlx::query_scalar("SELECT count(*) FROM notification_delivery WHERE dedupe_key = $1")
            .bind(&retry_key)
            .fetch_one(&db.pool)
            .await
            .expect("terminal notifications");
    assert_eq!(deliveries, 1, "retry exhaustion notifies exactly once");
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notification_event WHERE event_kind = 'job.failure' \
           AND dedupe_key = $1",
    )
    .bind(&retry_key)
    .fetch_one(&db.pool)
    .await
    .expect("terminal events");
    assert_eq!(events, 1, "duplicate terminal emission is suppressed");

    // An explicit duplicate emission must not create a second delivery.
    melodee_api::notify::emit_job_failure(&db.pool, retrying, "failed")
        .await
        .expect("duplicate emission");
    let deliveries: i64 =
        sqlx::query_scalar("SELECT count(*) FROM notification_delivery WHERE dedupe_key = $1")
            .bind(&retry_key)
            .fetch_one(&db.pool)
            .await
            .expect("duplicate notifications");
    assert_eq!(
        deliveries, 1,
        "duplicate terminal notification is suppressed"
    );

    db.cleanup().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn lease_heartbeat_continues_while_handler_blocks() {
    let db = TestDb::create().await;
    let now = Timestamp::from_millis(
        u64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_millis(),
        )
        .expect("epoch millis"),
    );
    let job = JobId::generate();
    jobs_store::enqueue(&db.pool, job, JobKind::Cleanup, 0, &[], now)
        .await
        .expect("enqueue");
    let controls = melodee_api::store::operations::job_controls(&db.pool)
        .await
        .expect("controls");
    let cleanup = controls
        .iter()
        .find(|control| control.kind == "cleanup")
        .expect("cleanup");
    melodee_api::store::operations::set_job_control(
        &db.pool,
        "cleanup",
        &melodee_api::store::operations::JobControlUpdate {
            enabled: true,
            paused: false,
            max_running: 1,
            priority_delta: cleanup.priority_delta,
            timeout_ms: 30_000,
            max_attempts: cleanup.max_attempts,
            retry_delay_ms: cleanup.retry_delay_ms,
            batch_size: 1,
            expected_revision: cleanup.revision,
        },
        "test",
    )
    .await
    .expect("control");

    let pool = db.pool.clone();
    let runner = tokio::spawn(async move {
        melodee_api::jobs_runtime::run_once(&pool, "worker-a", &BlockingHandler, now, 120).await
    });
    // Probe the lease from an independent OS thread with its own runtime. This
    // avoids coupling the assertion to tokio worker scheduling, which is exactly
    // what a blocked handler task would disturb.
    let job_public = job.public_id().as_uuid();
    let probe_pool = db.pool.clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("probe runtime");
        runtime.block_on(async move {
            tokio::time::sleep(std::time::Duration::from_millis(220)).await;
            let probe_now = Timestamp::from_millis(
                u64::try_from(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .expect("clock")
                        .as_millis(),
                )
                .expect("epoch millis"),
            );
            let expired = jobs_store::expire_leases(&probe_pool, probe_now)
                .await
                .expect("expire scan");
            let state: String = sqlx::query_scalar("SELECT state FROM job WHERE public_id = $1")
                .bind(job_public)
                .fetch_one(&probe_pool)
                .await
                .expect("probe state");
            sender.send((expired, state)).expect("probe result");
        });
    });
    let report = runner
        .await
        .expect("runner task")
        .expect("runner")
        .expect("claimed");
    let (expired, state_at_lease_probe) = receiver
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("lease probe result");
    assert_eq!(
        expired, 0,
        "the heartbeat must keep the lease live while the handler blocks"
    );
    assert_eq!(state_at_lease_probe, "running");
    assert_eq!(report.state, "succeeded");
    let state: String = sqlx::query_scalar("SELECT state FROM job WHERE public_id = $1")
        .bind(job.public_id().as_uuid())
        .fetch_one(&db.pool)
        .await
        .expect("state");
    assert_eq!(state, "succeeded");
    let attempts: i64 = sqlx::query_scalar("SELECT count(*) FROM job_attempt")
        .fetch_one(&db.pool)
        .await
        .expect("attempts");
    assert_eq!(attempts, 1, "the job was not reclaimed mid-execution");

    db.cleanup().await;
}

#[cfg(unix)]
#[tokio::test]
async fn cancellation_kills_a_slow_subprocess_while_heartbeating() {
    let db = TestDb::create().await;
    let now = Timestamp::from_millis(
        u64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_millis(),
        )
        .expect("epoch millis"),
    );
    let job = JobId::generate();
    jobs_store::enqueue(&db.pool, job, JobKind::Cleanup, 0, &[], now)
        .await
        .expect("enqueue");
    let pool = db.pool.clone();
    let runner = tokio::spawn(async move {
        melodee_api::jobs_runtime::run_once(&pool, "worker-a", &SlowSubprocessHandler, now, 200)
            .await
    });
    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
    melodee_api::store::operations::cancel_job(&db.pool, job, "operator", "stop")
        .await
        .expect("cancel requested");
    let started = std::time::Instant::now();
    let report = tokio::time::timeout(std::time::Duration::from_secs(5), runner)
        .await
        .expect("runner must stop promptly")
        .expect("runner task")
        .expect("runner")
        .expect("claimed");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "the slow subprocess is killed on cancellation"
    );
    assert_eq!(report.state, "cancelled");
    let state: String = sqlx::query_scalar("SELECT state FROM job WHERE public_id = $1")
        .bind(job.public_id().as_uuid())
        .fetch_one(&db.pool)
        .await
        .expect("state");
    assert_eq!(state, "cancelled");

    db.cleanup().await;
}

#[cfg(unix)]
#[tokio::test]
async fn process_shutdown_cancels_the_in_flight_handler() {
    let db = TestDb::create().await;
    let now = Timestamp::from_millis(
        u64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_millis(),
        )
        .expect("epoch millis"),
    );
    let job = JobId::generate();
    jobs_store::enqueue(&db.pool, job, JobKind::Cleanup, 0, &[], now)
        .await
        .expect("enqueue");
    let shutdown = melodee_api::cancel::CancellationToken::new();
    let task_shutdown = shutdown.clone();
    let pool = db.pool.clone();
    let runner = tokio::spawn(async move {
        melodee_api::jobs_runtime::run_once_kind_with_shutdown(
            &pool,
            "worker-a",
            &SlowSubprocessHandler,
            now,
            30_000,
            JobKind::Cleanup,
            &task_shutdown,
        )
        .await
    });
    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
    shutdown.cancel();
    let report = tokio::time::timeout(std::time::Duration::from_secs(5), runner)
        .await
        .expect("shutdown must stop the handler promptly")
        .expect("runner task")
        .expect("runner")
        .expect("claimed");
    assert_eq!(report.state, "cancelled");
    let state: String = sqlx::query_scalar("SELECT state FROM job WHERE public_id = $1")
        .bind(job.public_id().as_uuid())
        .fetch_one(&db.pool)
        .await
        .expect("state");
    assert_eq!(state, "cancelled");

    db.cleanup().await;
}

/// Regression for an idle-supervisor busy loop: when one attempt stays busy and
/// the remaining slots repeatedly find no work, the worker must back off instead
/// of spinning on claim/limit queries. Before the fix an idle API committed
/// thousands of transactions per second and pinned a CPU core.
#[tokio::test]
async fn idle_supervisor_backs_off_while_one_slot_stays_busy() {
    use std::sync::Arc;

    use melodee_api::jobs_runtime::{HandlerOutcome, JobContext, JobHandler, WorkerSettings};

    struct OneSlowHandler;
    impl JobHandler for OneSlowHandler {
        async fn handle(&self, context: &JobContext) -> HandlerOutcome {
            if context.kind == JobKind::Cleanup {
                tokio::time::sleep(std::time::Duration::from_millis(1_500)).await;
            }
            HandlerOutcome::Succeeded
        }
    }

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    jobs_store::enqueue(&db.pool, JobId::generate(), JobKind::Cleanup, 0, &[], now)
        .await
        .expect("enqueue busy job");
    let before: i64 = sqlx::query_scalar(
        "SELECT xact_commit FROM pg_stat_database WHERE datname = current_database()",
    )
    .fetch_one(&db.pool)
    .await
    .expect("transactions before");
    let shutdown = melodee_api::cancel::CancellationToken::new();
    let worker = tokio::spawn(melodee_api::jobs_runtime::run_worker(
        db.pool.clone(),
        "idle-backoff-worker",
        Arc::new(OneSlowHandler),
        shutdown.clone(),
        WorkerSettings {
            lease_ms: 5_000,
            idle_backoff: std::time::Duration::from_millis(25),
            scheduler_interval: std::time::Duration::from_secs(3_600),
            max_slots: 4,
            shutdown_grace: std::time::Duration::from_secs(5),
        },
    ));
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    shutdown.cancel();
    worker.await.expect("worker joins").expect("worker result");
    let after: i64 = sqlx::query_scalar(
        "SELECT xact_commit FROM pg_stat_database WHERE datname = current_database()",
    )
    .fetch_one(&db.pool)
    .await
    .expect("transactions after");
    let delta = after.saturating_sub(before);
    assert!(
        delta < 1_500,
        "an idle supervisor committed {delta} transactions in 500 ms; it is spinning"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn job_runtime_observes_cancellation_and_times_out_safely() {
    use melodee_api::store::operations;

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);

    let cancellable = JobId::generate();
    jobs_store::enqueue(&db.pool, cancellable, JobKind::Cleanup, 0, &[], now)
        .await
        .expect("enqueue cancellable");
    let pool = db.pool.clone();
    let job = cancellable;
    let canceller = tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(60)).await;
        operations::cancel_job(&pool, job, "operator", "stop")
            .await
            .expect("cancel requested");
    });
    let report =
        melodee_api::jobs_runtime::run_once(&db.pool, "runner", &CancellableHandler, now, 80)
            .await
            .expect("cancel run")
            .expect("claimed");
    canceller.await.expect("canceller");
    assert_eq!(report.state, "cancelled");
    let state: String = sqlx::query_scalar("SELECT state FROM job WHERE public_id = $1")
        .bind(cancellable.public_id().as_uuid())
        .fetch_one(&db.pool)
        .await
        .expect("state");
    assert_eq!(state, "cancelled");

    // Timeout with a grace-window success: the handler completed successfully
    // inside the bounded unwind window, so the real result is recorded rather
    // than being overwritten with a synthetic timeout.
    let controls = operations::job_controls(&db.pool).await.expect("controls");
    let cleanup = controls
        .iter()
        .find(|control| control.kind == "cleanup")
        .expect("cleanup");
    operations::set_job_control(
        &db.pool,
        "cleanup",
        &operations::JobControlUpdate {
            enabled: true,
            paused: false,
            max_running: 1,
            priority_delta: cleanup.priority_delta,
            timeout_ms: 50,
            max_attempts: cleanup.max_attempts,
            retry_delay_ms: cleanup.retry_delay_ms,
            batch_size: 1,
            expected_revision: cleanup.revision,
        },
        "test",
    )
    .await
    .expect("timeout control");
    let slow = JobId::generate();
    jobs_store::enqueue(&db.pool, slow, JobKind::Cleanup, 0, &[], now)
        .await
        .expect("slow");
    let report = melodee_api::jobs_runtime::run_once(&db.pool, "runner", &SlowHandler, now, 30_000)
        .await
        .expect("timeout run")
        .expect("claimed");
    assert_eq!(report.state, "succeeded_deferred_cancellation");
    assert!(!report.terminal_failure);
    let (state, reason): (String, Option<String>) =
        sqlx::query_as("SELECT state, reason_code FROM job WHERE public_id = $1")
            .bind(slow.public_id().as_uuid())
            .fetch_one(&db.pool)
            .await
            .expect("state");
    assert_eq!(state, "succeeded");
    assert_eq!(reason.as_deref(), Some("cancel_requested_deferred"));

    db.cleanup().await;
}

#[tokio::test]
async fn durable_sessions_rotate_replay_and_revoke_across_requests() {
    use melodee_api::auth::durable;
    use melodee_domain::reporting::Timestamp;

    let db = TestDb::create().await;
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account, "Durable User")
        .await
        .expect("account");
    let at = |ms| Timestamp::from_millis(ms);
    let issued = durable::issue(
        &db.pool,
        melodee_api::auth::AccountId::from_public(account),
        "test",
        at(1_700_000_000_000),
        60_000,
        3_600_000,
    )
    .await
    .expect("issue");
    assert_eq!(issued.session.generation, 0);
    let first_token = issued.token.expose().to_owned();
    let authenticated = durable::authenticate(&db.pool, &first_token, at(1_700_000_010_000))
        .await
        .expect("authenticate");
    assert_eq!(authenticated.account, issued.session.account);

    // Only the digest is stored.
    let stored: (String,) =
        sqlx::query_as("SELECT token_digest FROM auth_session WHERE public_id = $1")
            .bind(issued.session.id.public_id().as_uuid())
            .fetch_one(&db.pool)
            .await
            .expect("digest");
    assert_eq!(stored.0.len(), 64);
    assert_ne!(stored.0, first_token);

    let rotated = durable::rotate(&db.pool, &first_token, at(1_700_000_020_000), 60_000)
        .await
        .expect("rotate");
    assert_eq!(rotated.session.generation, 1);
    let replacement = rotated.token.expose().to_owned();
    // Replaying the old token is replay evidence and revokes the whole family.
    assert!(matches!(
        durable::authenticate(&db.pool, &first_token, at(1_700_000_030_000)).await,
        Err(durable::DurableAuthError::Auth(
            melodee_api::auth::AuthError::ReplayDetected
        ))
    ));
    assert!(matches!(
        durable::authenticate(&db.pool, &replacement, at(1_700_000_040_000)).await,
        Err(durable::DurableAuthError::Auth(
            melodee_api::auth::AuthError::Revoked
        ))
    ));

    let second = durable::issue(
        &db.pool,
        melodee_api::auth::AccountId::from_public(account),
        "test",
        at(1_700_000_100_000),
        60_000,
        3_600_000,
    )
    .await
    .expect("second session");
    let second_token = second.token.expose().to_owned();
    durable::revoke(&db.pool, &second_token, at(1_700_000_110_000))
        .await
        .expect("revoke");
    assert!(matches!(
        durable::authenticate(&db.pool, &second_token, at(1_700_000_120_000)).await,
        Err(durable::DurableAuthError::Auth(
            melodee_api::auth::AuthError::Revoked
        ))
    ));

    // Rotation deadline and absolute expiry are distinct failures.
    let expiry = durable::issue(
        &db.pool,
        melodee_api::auth::AccountId::from_public(account),
        "test",
        at(1_700_000_200_000),
        10_000,
        30_000,
    )
    .await
    .expect("expiry session");
    let token = expiry.token.expose().to_owned();
    assert!(matches!(
        durable::authenticate(&db.pool, &token, at(1_700_000_215_000)).await,
        Err(durable::DurableAuthError::Auth(
            melodee_api::auth::AuthError::RotationExpired
        ))
    ));
    assert!(matches!(
        durable::authenticate(&db.pool, &token, at(1_700_000_235_000)).await,
        Err(durable::DurableAuthError::Auth(
            melodee_api::auth::AuthError::Expired
        ))
    ));

    db.cleanup().await;
}

#[tokio::test]
async fn magic_links_are_one_time_bound_expiring_and_budgeted() {
    use melodee_api::auth::magic_link::{self, MagicLinkPolicy};

    let db = TestDb::create().await;
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account, "Magic User")
        .await
        .expect("account");
    magic_link::add_contact(
        &db.pool,
        melodee_api::auth::AccountId::from_public(account),
        "magic@example.test",
        true,
        Timestamp::from_millis(1_700_000_000_000),
    )
    .await
    .expect("contact");
    let policy = MagicLinkPolicy {
        link_ttl_ms: 60_000,
        window_ms: 3_600_000,
        max_requests: 5,
    };
    let now = Timestamp::from_millis(1_700_000_000_000);
    let Some((email, token, expires)) = magic_link::request_sign_in(
        &db.pool,
        "Magic@Example.Test",
        Some("verifier"),
        &policy,
        now,
    )
    .await
    .expect("request") else {
        panic!("verified contact must produce a link");
    };
    assert_eq!(email, "magic@example.test");
    assert_eq!(expires.as_millis(), now.as_millis() + 60_000);
    assert!(matches!(
        magic_link::confirm_sign_in(&db.pool, &token, Some("wrong"), now).await,
        Err(magic_link::MagicLinkError::Unauthorized)
    ));
    assert_eq!(
        magic_link::confirm_sign_in(&db.pool, &token, Some("verifier"), now)
            .await
            .expect("confirm"),
        melodee_api::auth::AccountId::from_public(account)
    );
    assert!(matches!(
        magic_link::confirm_sign_in(&db.pool, &token, Some("verifier"), now).await,
        Err(magic_link::MagicLinkError::Unauthorized)
    ));

    // Expiry is distinct from consumption.
    let (_, expiring, _) =
        magic_link::request_sign_in(&db.pool, "magic@example.test", None, &policy, now)
            .await
            .expect("request")
            .expect("link");
    assert!(matches!(
        magic_link::confirm_sign_in(
            &db.pool,
            &expiring,
            None,
            Timestamp::from_millis(now.as_millis() + 60_001)
        )
        .await,
        Err(magic_link::MagicLinkError::Unauthorized)
    ));

    // Fixed-window budget: five delivered, sixth declined without revealing it.
    let mut delivered = 0;
    for _ in 0..6 {
        if magic_link::request_sign_in(&db.pool, "magic@example.test", None, &policy, now)
            .await
            .expect("budget request")
            .is_some()
        {
            delivered += 1;
        }
    }
    assert_eq!(delivered, 3, "two requests already consumed this window");

    db.cleanup().await;
}

#[tokio::test]
async fn one_time_links_are_bound_to_their_intended_purpose() {
    use melodee_api::auth::AccountId;
    use melodee_api::auth::magic_link::{self, MagicLinkPolicy};

    let db = TestDb::create().await;
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account, "Purpose User")
        .await
        .expect("account");
    let account_id = AccountId::from_public(account);
    let now = Timestamp::from_millis(1_700_100_000_000);
    let policy = MagicLinkPolicy {
        link_ttl_ms: 60_000,
        window_ms: 3_600_000,
        max_requests: 5,
    };

    // A contact-verification link must not be usable as sign-in or recovery, and a
    // rejected wrong-purpose attempt must leave it valid for its real purpose.
    magic_link::add_contact(
        &db.pool,
        account_id,
        "purpose-verify@example.test",
        false,
        now,
    )
    .await
    .expect("contact");
    let (_, verify_token, _) = magic_link::request_contact_verification(
        &db.pool,
        account_id,
        "purpose-verify@example.test",
        &policy,
        now,
    )
    .await
    .expect("verification request")
    .expect("verification link");
    assert!(matches!(
        magic_link::confirm_sign_in(&db.pool, &verify_token, None, now).await,
        Err(magic_link::MagicLinkError::Unauthorized)
    ));
    assert!(matches!(
        magic_link::confirm_recovery(&db.pool, &verify_token, None, now).await,
        Err(magic_link::MagicLinkError::Unauthorized)
    ));
    assert_eq!(
        magic_link::confirm_contact_verification(&db.pool, &verify_token, now)
            .await
            .expect("verification still valid"),
        (account_id, "purpose-verify@example.test".to_owned())
    );

    // A recovery link must not be usable as sign-in or contact verification.
    let (_, recovery_token, _) =
        magic_link::request_recovery(&db.pool, "purpose-verify@example.test", None, &policy, now)
            .await
            .expect("recovery request")
            .expect("recovery link");
    assert!(matches!(
        magic_link::confirm_sign_in(&db.pool, &recovery_token, None, now).await,
        Err(magic_link::MagicLinkError::Unauthorized)
    ));
    assert!(matches!(
        magic_link::confirm_contact_verification(&db.pool, &recovery_token, now).await,
        Err(magic_link::MagicLinkError::Unauthorized)
    ));
    assert_eq!(
        magic_link::confirm_recovery(&db.pool, &recovery_token, None, now)
            .await
            .expect("recovery still valid"),
        account_id
    );

    // A sign-in link must not be usable as recovery or contact verification.
    let (_, sign_in_token, _) =
        magic_link::request_sign_in(&db.pool, "purpose-verify@example.test", None, &policy, now)
            .await
            .expect("sign-in request")
            .expect("sign-in link");
    assert!(matches!(
        magic_link::confirm_recovery(&db.pool, &sign_in_token, None, now).await,
        Err(magic_link::MagicLinkError::Unauthorized)
    ));
    assert!(matches!(
        magic_link::confirm_contact_verification(&db.pool, &sign_in_token, now).await,
        Err(magic_link::MagicLinkError::Unauthorized)
    ));
    assert_eq!(
        magic_link::confirm_sign_in(&db.pool, &sign_in_token, None, now)
            .await
            .expect("sign-in still valid"),
        account_id
    );

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn device_approval_binds_reviewed_client_scopes_and_delegation() {
    use melodee_api::auth::AccountId;
    use melodee_api::auth::device;
    use melodee_api::store::operations;

    let db = TestDb::create().await;
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account, "Device User")
        .await
        .expect("account");
    let account_id = AccountId::from_public(account);
    let now = Timestamp::from_millis(1_700_200_000_000);
    let catalog = vec!["catalog.read".to_owned()];

    let started = device::start(&db.pool, "melodee-cli", &catalog, now, 600_000)
        .await
        .expect("start");
    // User codes use the published unambiguous alphabet and fixed shape.
    assert_eq!(started.user_code.len(), 9);
    assert!(
        started
            .user_code
            .chars()
            .enumerate()
            .all(|(index, symbol)| {
                if index == 4 {
                    symbol == '-'
                } else {
                    "ABCDEFGHJKLMNPQRSTUVWXYZ23456789".contains(symbol)
                }
            })
    );

    // Changing the reviewed client or scope set invalidates the approval.
    assert!(matches!(
        device::approve(
            &db.pool,
            &started.user_code,
            Some("another-client"),
            Some(&catalog),
            account_id,
            now
        )
        .await,
        Err(device::DeviceError::Invalid(_))
    ));
    assert!(matches!(
        device::approve(
            &db.pool,
            &started.user_code,
            Some("melodee-cli"),
            Some(&["catalog.read".to_owned(), "operations.read".to_owned()]),
            account_id,
            now
        )
        .await,
        Err(device::DeviceError::Invalid(_))
    ));

    // An administrative scope cannot be approved without the capability.
    let admin_scopes = vec!["operations.read".to_owned()];
    let admin = device::start(&db.pool, "melodee-cli", &admin_scopes, now, 600_000)
        .await
        .expect("admin start");
    assert!(matches!(
        device::approve(
            &db.pool,
            &admin.user_code,
            Some("melodee-cli"),
            Some(&admin_scopes),
            account_id,
            now
        )
        .await,
        Err(device::DeviceError::Forbidden(_))
    ));
    assert!(
        device::describe(&db.pool, &admin.user_code, now)
            .await
            .expect("still pending")
            .is_some(),
        "a refused approval leaves the grant pending"
    );
    operations::grant_capability(&db.pool, account, "admin_jobs", "test")
        .await
        .expect("grant");
    assert_eq!(
        device::approve(
            &db.pool,
            &admin.user_code,
            Some("melodee-cli"),
            Some(&admin_scopes),
            account_id,
            now
        )
        .await
        .expect("approved after grant"),
        admin_scopes
    );

    // The reviewed ordinary grant is still approvable exactly as displayed.
    assert_eq!(
        device::approve(
            &db.pool,
            &started.user_code,
            Some("melodee-cli"),
            Some(&catalog),
            account_id,
            now
        )
        .await
        .expect("approved"),
        catalog
    );
    match device::poll(&db.pool, &started.device_code, now)
        .await
        .expect("poll")
    {
        device::Poll::Approved {
            account: polled,
            scopes,
        } => {
            assert_eq!(polled, account_id);
            assert_eq!(scopes, catalog);
        }
        other => panic!("expected approval, got {other:?}"),
    }
    assert!(matches!(
        device::poll(&db.pool, &started.device_code, now)
            .await
            .expect("second poll"),
        device::Poll::Expired
    ));

    db.cleanup().await;
}

#[tokio::test]
async fn auth_cleanup_removes_expired_metadata_without_touching_live_sessions() {
    use melodee_api::auth::AccountId;
    use melodee_api::auth::durable;
    use melodee_api::auth::management;

    let db = TestDb::create().await;
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account, "Cleanup User")
        .await
        .expect("account");
    let old = Timestamp::from_millis(1_700_000_000_000);
    let expired = durable::issue(
        &db.pool,
        AccountId::from_public(account),
        "test",
        old,
        1_000,
        2_000,
    )
    .await
    .expect("expired");
    let live = durable::issue(
        &db.pool,
        AccountId::from_public(account),
        "test",
        Timestamp::from_millis(1_800_000_000_000),
        3_600_000,
        86_400_000,
    )
    .await
    .expect("live");
    sqlx::query(
        "INSERT INTO auth_request_budget (scope, budget_key, window_start, requests) \
         VALUES ('magic_link_email', 'old', to_timestamp(1_600_000_000), 1)",
    )
    .execute(&db.pool)
    .await
    .expect("budget");
    let report = management::cleanup(&db.pool, Timestamp::from_millis(1_800_000_000_000))
        .await
        .expect("cleanup");
    assert!(report.sessions >= 1);
    assert!(report.budgets >= 1);
    assert!(
        durable::authenticate(
            &db.pool,
            expired.token.expose(),
            Timestamp::from_millis(1_800_000_000_000)
        )
        .await
        .is_err()
    );
    assert!(
        durable::authenticate(
            &db.pool,
            live.token.expose(),
            Timestamp::from_millis(1_800_000_000_000)
        )
        .await
        .is_ok()
    );

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn scoped_aliases_resolve_ingestion_names_and_report_ambiguity() {
    let db = TestDb::create().await;
    let first =
        match catalog::resolve_or_create_artist(&db.pool, ArtistKind::Group, "Canonical One", None)
            .await
            .expect("first")
        {
            ArtistResolution::Created(artist) | ArtistResolution::Reused(artist) => artist,
            ArtistResolution::Ambiguous { .. } => panic!("unexpected ambiguity"),
        };
    let second =
        match catalog::resolve_or_create_artist(&db.pool, ArtistKind::Group, "Canonical Two", None)
            .await
            .expect("second")
        {
            ArtistResolution::Created(artist) | ArtistResolution::Reused(artist) => artist,
            ArtistResolution::Ambiguous { .. } => panic!("unexpected ambiguity"),
        };
    catalog::add_artist_alias(
        &db.pool,
        &ArtistAlias::new(first.id(), "Shared Stage Name", "ingestion").expect("alias"),
    )
    .await
    .expect("alias");
    // The scoped alias reuses the curated artist.
    let resolved = catalog::resolve_or_create_artist_scoped(
        &db.pool,
        ArtistKind::Group,
        "shared stage name",
        None,
        Some("ingestion"),
    )
    .await
    .expect("scoped resolve");
    assert_eq!(
        resolved.artist().map(melodee_domain::Artist::public_id),
        Some(first.public_id())
    );
    // The same text without the scope is not globally aliased: it creates a new
    // canonical candidate rather than joining by string alone.
    let unscoped =
        catalog::resolve_or_create_artist(&db.pool, ArtistKind::Group, "Shared Stage Name", None)
            .await
            .expect("unscoped resolve");
    assert!(matches!(unscoped, ArtistResolution::Created(_)));
    // A different scope does not participate in ingestion.
    let other_scope = catalog::resolve_or_create_artist_scoped(
        &db.pool,
        ArtistKind::Group,
        "Shared Stage Name",
        None,
        Some("other"),
    )
    .await
    .expect("other scope");
    // No curated alias is consulted for another scope; exact normalized-name
    // resolution still applies.
    assert!(matches!(other_scope, ArtistResolution::Reused(_)));

    // Ordered scopes let an ingestion-global assertion win before a source-specific
    // one, or vice versa when the caller orders them differently.
    catalog::add_artist_alias(
        &db.pool,
        &ArtistAlias::new(first.id(), "Ordered Scope", "ingestion").expect("alias"),
    )
    .await
    .expect("global alias");
    catalog::add_artist_alias(
        &db.pool,
        &ArtistAlias::new(second.id(), "Ordered Scope", "inbound").expect("alias"),
    )
    .await
    .expect("source alias");
    let global_first = catalog::resolve_or_create_artist_scopes(
        &db.pool,
        ArtistKind::Group,
        "Ordered Scope",
        None,
        &["ingestion", "inbound"],
    )
    .await
    .expect("ordered global");
    assert_eq!(
        global_first.artist().map(Artist::public_id),
        Some(first.public_id())
    );
    let source_first = catalog::resolve_or_create_artist_scopes(
        &db.pool,
        ArtistKind::Group,
        "Ordered Scope",
        None,
        &["inbound", "ingestion"],
    )
    .await
    .expect("ordered source");
    assert_eq!(
        source_first.artist().map(Artist::public_id),
        Some(second.public_id())
    );

    // Two curated assertions for one scoped alias remain ambiguous; no third
    // Artist is created and no silent choice is made.
    catalog::add_artist_alias(
        &db.pool,
        &ArtistAlias::new(second.id(), "Shared Stage Name", "ingestion").expect("alias"),
    )
    .await
    .expect("second alias");
    let ambiguous = catalog::resolve_or_create_artist_scoped(
        &db.pool,
        ArtistKind::Group,
        "Shared Stage Name",
        None,
        Some("ingestion"),
    )
    .await
    .expect("ambiguous");
    match ambiguous {
        ArtistResolution::Ambiguous { candidates, .. } => {
            assert_eq!(candidates.len(), 2);
        }
        ArtistResolution::Created(_) | ArtistResolution::Reused(_) => {
            panic!("two scoped aliases must be ambiguous");
        }
    }

    db.cleanup().await;
}

#[tokio::test]
async fn external_identity_linking_is_subject_unique_and_preserves_a_sign_in_path() {
    use melodee_api::auth::AccountId;
    use melodee_api::auth::linking;

    let db = TestDb::create().await;
    let account_public = PublicId::<melodee_domain::kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account_public, "Linked User")
        .await
        .expect("account");
    let account = AccountId::from_public(account_public);
    let now = Timestamp::from_millis(1_700_000_000_000);
    let linked = linking::link_verified(
        &db.pool,
        account,
        "google",
        "https://accounts.google.com",
        "subject-123",
        now,
    )
    .await
    .expect("link");
    assert_eq!(linked.subject, "subject-123");
    // Idempotent for the same account/subject.
    let again = linking::link_verified(
        &db.pool,
        account,
        "google",
        "https://accounts.google.com",
        "subject-123",
        Timestamp::from_millis(1_700_000_010_000),
    )
    .await
    .expect("idempotent");
    assert_eq!(again.public_id, linked.public_id);
    assert_eq!(
        linking::list(&db.pool, account).await.expect("list").len(),
        1
    );
    assert_eq!(
        linking::usable_paths(&db.pool, account)
            .await
            .expect("paths"),
        1
    );

    // The only path cannot be unlinked.
    assert!(matches!(
        linking::unlink(&db.pool, account, linked.public_id, now).await,
        Err(linking::LinkError::LastUsablePath)
    ));
    // A verified contact provides a second path.
    melodee_api::auth::magic_link::add_contact(&db.pool, account, "linked@example.test", true, now)
        .await
        .expect("contact");
    linking::unlink(&db.pool, account, linked.public_id, now)
        .await
        .expect("unlink with contact");
    assert_eq!(
        linking::list(&db.pool, account).await.expect("list").len(),
        0
    );

    // A subject already linked to another account cannot be silently joined.
    let other_public = PublicId::<melodee_domain::kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, other_public, "Other User")
        .await
        .expect("other");
    let other = AccountId::from_public(other_public);
    linking::link_verified(
        &db.pool,
        other,
        "google",
        "https://accounts.google.com",
        "subject-other",
        now,
    )
    .await
    .expect("other link");
    assert!(matches!(
        linking::link_verified(
            &db.pool,
            account,
            "google",
            "https://accounts.google.com",
            "subject-other",
            now
        )
        .await,
        Err(linking::LinkError::Conflict)
    ));

    db.cleanup().await;
}

#[tokio::test]
async fn specialized_runner_claims_only_the_requested_job_kind() {
    use melodee_api::job_handlers::ReassessHandler;
    use melodee_api::jobs_runtime;

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let cleanup = JobId::generate();
    let reassess = JobId::generate();
    jobs_store::enqueue(&db.pool, cleanup, JobKind::Cleanup, 0, &[], now)
        .await
        .expect("cleanup");
    jobs_store::enqueue(&db.pool, reassess, JobKind::Reassess, 0, &[], now)
        .await
        .expect("reassess");
    let report = jobs_runtime::run_once_kind(
        &db.pool,
        "specialized",
        &ReassessHandler::new(),
        now,
        30_000,
        JobKind::Reassess,
    )
    .await
    .expect("run")
    .expect("claimed");
    assert_eq!(report.job, reassess);
    assert_eq!(report.state, "succeeded");
    let cleanup_state: String = sqlx::query_scalar("SELECT state FROM job WHERE public_id = $1")
        .bind(cleanup.public_id().as_uuid())
        .fetch_one(&db.pool)
        .await
        .expect("cleanup state");
    assert_eq!(cleanup_state, "queued", "unrelated job was not consumed");

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn cleanup_handler_runs_expired_auth_metadata_through_a_cleanup_job() {
    use melodee_api::auth::AccountId;
    use melodee_api::auth::durable;
    use melodee_api::job_handlers::CleanupHandler;
    use melodee_api::jobs_runtime;
    use sha2::{Digest, Sha256};

    let db = TestDb::create().await;
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account, "Cleanup Job User")
        .await
        .expect("account");
    let old = Timestamp::from_millis(1_700_000_000_000);
    durable::issue(
        &db.pool,
        AccountId::from_public(account),
        "test",
        old,
        1_000,
        2_000,
    )
    .await
    .expect("expired session");
    sqlx::query(
        "INSERT INTO auth_request_budget (scope, budget_key, window_start, requests) \
         VALUES ('magic_link_email', 'cleanup-job', to_timestamp(1_600_000_000), 1)",
    )
    .execute(&db.pool)
    .await
    .expect("budget");
    sqlx::query(
        "INSERT INTO report_rollup          (metric_id, bucket_start, scope, value, sample_count, dictionary_version, coverage)          VALUES ('ingestion.testRetention', DATE '2000-01-01', 'all', 1, 1, 1, 'complete')",
    )
    .execute(&db.pool)
    .await
    .expect("old rollup");
    sqlx::query(
        "INSERT INTO report_snapshot (public_id, kind, generated_at, dictionary_version, payload) \
         VALUES (gen_random_uuid(), 'quality', now() - interval '3 years', 1, '{}'::jsonb)",
    )
    .execute(&db.pool)
    .await
    .expect("old snapshot");
    sqlx::query(
        "INSERT INTO auth_google_nonce \
         (public_id, account_id, nonce_digest, created_at, expires_at) \
         SELECT gen_random_uuid(), id, encode(sha256('old-nonce'), 'hex'), \
                now() - interval '3 days', now() - interval '2 days' \
         FROM account LIMIT 1",
    )
    .execute(&db.pool)
    .await
    .expect("old google nonce");
    sqlx::query(
        "INSERT INTO auth_device_code \
         (public_id, device_code_digest, user_code_digest, client_id, created_at, expires_at, \
          interval_seconds) \
         VALUES (gen_random_uuid(), $1, $2, 'melodee-cli', \
                 now() - interval '41 days', now() - interval '40 days', 5)",
    )
    .bind(hex(&Sha256::digest(b"old-device")))
    .bind(hex(&Sha256::digest(b"OLDUSER")))
    .execute(&db.pool)
    .await
    .expect("old device code");
    let worker_now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let job = JobId::generate();
    jobs_store::enqueue(&db.pool, job, JobKind::Cleanup, 0, &[], worker_now)
        .await
        .expect("enqueue");
    let report = jobs_runtime::run_once_kind(
        &db.pool,
        "cleanup-worker",
        &CleanupHandler::new(),
        worker_now,
        30_000,
        JobKind::Cleanup,
    )
    .await
    .expect("run")
    .expect("claimed");
    assert_eq!(report.state, "succeeded");
    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM auth_session")
        .fetch_one(&db.pool)
        .await
        .expect("sessions");
    assert_eq!(sessions, 0);
    let budgets: i64 = sqlx::query_scalar("SELECT count(*) FROM auth_request_budget")
        .fetch_one(&db.pool)
        .await
        .expect("budgets");
    assert_eq!(budgets, 0);
    let rollups: i64 = sqlx::query_scalar("SELECT count(*) FROM report_rollup")
        .fetch_one(&db.pool)
        .await
        .expect("rollups");
    assert_eq!(rollups, 0);
    let snapshots: i64 = sqlx::query_scalar("SELECT count(*) FROM report_snapshot")
        .fetch_one(&db.pool)
        .await
        .expect("snapshots");
    assert_eq!(snapshots, 0);
    let nonces: i64 = sqlx::query_scalar("SELECT count(*) FROM auth_google_nonce")
        .fetch_one(&db.pool)
        .await
        .expect("nonces");
    assert_eq!(nonces, 0);
    let device_codes: i64 = sqlx::query_scalar("SELECT count(*) FROM auth_device_code")
        .fetch_one(&db.pool)
        .await
        .expect("device codes");
    assert_eq!(device_codes, 0);

    db.cleanup().await;
}

#[tokio::test]
async fn air_decisions_are_recorded_as_scoped_advisory_evidence() {
    use melodee_api::air;

    let db = TestDb::create().await;
    let candidate = PublicId::<melodee_domain::kind::Track>::generate();
    let subject = PublicId::<melodee_domain::kind::Track>::generate();
    let request = air::AirRequest {
        candidate_kind: air::AirKind::Track,
        candidate_id: candidate.to_hyphenated(),
        subject_kind: air::AirKind::Track,
        subject_id: subject.to_hyphenated(),
        evidence_refs: vec!["fingerprint:demo".to_owned()],
    };
    let decision = air::AirDecision {
        candidate_id: request.candidate_id.clone(),
        decision: air::AirDecisionKind::Reject,
        confidence_basis_points: 8_200,
        reason_code: "different_recording".to_owned(),
        evidence_refs: vec!["fingerprint:demo".to_owned()],
    };
    let public_id = air::record(
        &db.pool,
        &request,
        &decision,
        "synthetic-model-v1",
        Timestamp::from_millis(1_700_000_000_000),
    )
    .await
    .expect("record");
    let row: (String, i32, String) = sqlx::query_as(
        "SELECT decision, confidence_basis_points, model_ref FROM air_decision WHERE public_id = $1",
    )
    .bind(public_id.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("decision row");
    assert_eq!(row.0, "reject");
    assert_eq!(row.1, 8_200);
    assert_eq!(row.2, "synthetic-model-v1");
    // The decision is advisory and does not create or delete catalog identity.
    let tracks: i64 = sqlx::query_scalar("SELECT count(*) FROM track")
        .fetch_one(&db.pool)
        .await
        .expect("tracks");
    assert_eq!(tracks, 0);

    db.cleanup().await;
}

#[tokio::test]
async fn report_handler_materializes_bounded_rollup_coverage() {
    use melodee_api::job_handlers::ReportHandler;
    use melodee_api::jobs_runtime;

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let job = JobId::generate();
    jobs_store::enqueue(&db.pool, job, JobKind::Report, 0, &[], now)
        .await
        .expect("enqueue");
    let report = jobs_runtime::run_once_kind(
        &db.pool,
        "report-worker",
        &ReportHandler::new(),
        now,
        30_000,
        JobKind::Report,
    )
    .await
    .expect("run")
    .expect("claimed");
    assert_eq!(report.state, "succeeded");
    let coverage: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM report_rollup WHERE metric_id = 'ingestion.coverageDay'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("coverage");
    assert!(coverage >= 1);

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn passkey_public_keys_are_protected_files_with_revocable_credentials() {
    use melodee_api::auth::AccountId;
    use melodee_api::auth::passkey;

    let db = TestDb::create().await;
    let root = std::env::temp_dir().join(format!(
        "melodee-passkey-{}-{}",
        std::process::id(),
        PublicId::<melodee_domain::kind::StorageVolume>::generate()
    ));
    let volume = Volume::initialise(&root, PublicId::generate()).expect("volume");
    let mount = root.to_string_lossy().to_string();
    let volume_id = match storage_store::register_volume(
        &db.pool,
        &NewVolume {
            public_id: volume.public_id(),
            name: "passkey-volume",
            kind: "local",
            mount_path: &mount,
            identity_marker: ".melodee-volume",
            filesystem_device: Some("8:5"),
        },
    )
    .await
    .expect("register volume")
    {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };
    let account_public = PublicId::<melodee_domain::kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account_public, "Passkey User")
        .await
        .expect("account");
    let account = AccountId::from_public(account_public);
    let now = Timestamp::from_millis(1_700_000_000_000);
    let object = passkey::store_object(
        &db.pool,
        &volume,
        volume_id,
        account,
        b"demo-cose-public-key",
        now,
    )
    .await
    .expect("object");
    assert_eq!(object.byte_size, 20);
    let credential = passkey::register(
        &db.pool,
        account,
        "credential-id-abc_123",
        object.public_id,
        Some("internal"),
        None,
        false,
        0,
        now,
    )
    .await
    .expect("credential");
    assert_eq!(
        passkey::list(&db.pool, account).await.expect("list").len(),
        1
    );
    assert_eq!(
        melodee_api::auth::linking::usable_paths(&db.pool, account)
            .await
            .expect("paths"),
        1,
        "a registered passkey is a usable sign-in path"
    );
    // Another registration of the same credential id is a conflict, and another
    // account cannot bind the object.
    assert!(matches!(
        passkey::register(
            &db.pool,
            account,
            "credential-id-abc_123",
            object.public_id,
            None,
            None,
            false,
            0,
            now
        )
        .await,
        Err(passkey::PasskeyError::Conflict)
    ));
    let bytes = passkey::read_object(
        &db.pool,
        |id| (id == volume_id).then(|| volume.clone()),
        object.public_id,
    )
    .await
    .expect("read");
    assert_eq!(bytes, b"demo-cose-public-key");
    let stored: (String, String) = sqlx::query_as(
        "SELECT content_digest, relative_path FROM auth_protected_object WHERE public_id = $1",
    )
    .bind(object.public_id.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("reference");
    assert_eq!(stored.0.len(), 64);
    assert!(stored.1.starts_with("objects/aux/auth/"));

    // A sole passkey is the last usable path and cannot be revoked. A second
    // verified method makes revocation legal while preserving one path.
    assert!(matches!(
        passkey::revoke(&db.pool, account, credential.public_id, now).await,
        Err(passkey::PasskeyError::LastUsablePath)
    ));
    melodee_api::auth::magic_link::add_contact(
        &db.pool,
        account,
        "passkey-path@example.test",
        true,
        now,
    )
    .await
    .expect("contact");
    passkey::revoke(&db.pool, account, credential.public_id, now)
        .await
        .expect("revoke");
    assert_eq!(
        passkey::list(&db.pool, account).await.expect("list").len(),
        0
    );
    assert_eq!(
        melodee_api::auth::linking::usable_paths(&db.pool, account)
            .await
            .expect("paths"),
        1
    );

    let _ = std::fs::remove_dir_all(&root);
    db.cleanup().await;
}

#[tokio::test]
async fn google_linking_nonces_are_account_bound_one_time_and_expiring() {
    use melodee_api::auth::AccountId;
    use melodee_api::auth::google;

    let db = TestDb::create().await;
    let account_public = PublicId::<melodee_domain::kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account_public, "Google User")
        .await
        .expect("account");
    let other_public = PublicId::<melodee_domain::kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, other_public, "Other User")
        .await
        .expect("other account");
    let account = AccountId::from_public(account_public);
    let now = Timestamp::from_millis(1_700_000_000_000);
    let (nonce, expires) = google::create_nonce(&db.pool, account, now, 60_000)
        .await
        .expect("nonce");
    assert_eq!(expires.as_millis(), now.as_millis() + 60_000);
    // Another account cannot consume it.
    assert!(
        !google::consume_nonce(&db.pool, AccountId::from_public(other_public), &nonce, now)
            .await
            .expect("wrong account")
    );
    assert!(
        google::consume_nonce(&db.pool, account, &nonce, now)
            .await
            .expect("consume")
    );
    assert!(
        !google::consume_nonce(&db.pool, account, &nonce, now)
            .await
            .expect("replay")
    );
    let (expiring, _) = google::create_nonce(&db.pool, account, now, 1_000)
        .await
        .expect("expiring");
    assert!(
        !google::consume_nonce(
            &db.pool,
            account,
            &expiring,
            Timestamp::from_millis(now.as_millis() + 1_001)
        )
        .await
        .expect("expired")
    );

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn google_browser_flow_exchanges_code_verifies_nonce_and_consumes_state() {
    use axum::routing::get;
    use melodee_api::auth::AccountId;
    use melodee_api::auth::google;
    use melodee_api::config::{GoogleClientSecret, GoogleSettings};
    use sha2::{Digest, Sha256};

    const TOKEN: &str = "eyJhbGciOiJSUzI1NiIsImtpZCI6InRlc3Qta2V5IiwidHlwIjoiSldUIn0.eyJpc3MiOiJodHRwczovL2FjY291bnRzLmdvb2dsZS5jb20iLCJhdWQiOiJ0ZXN0LWNsaWVudCIsInN1YiI6Imdvb2dsZS1zdWJqZWN0LTEiLCJleHAiOjQxMDI0NDQ4MDAsImlhdCI6MTcwMDAwMDAwMCwibm9uY2UiOiJ0ZXN0LW5vbmNlLTEyMyJ9.JACzOA3bjOua8j4gj-VAIbY9VXguxZoZfvb_kYgHE4U-FOBlv1fcF22bXzYGNaxjPqzXX4o4YPm_QSBvSrgmWFpzSjwKUAXsqtwvGetoV3RNvyWfhUpMDus9oO5KI0xzN7br7ZYmf1JzMsf3yXywri8Qw7WFF6Avz39IKR0jyDGeuU5nNbL2Ip2JFCZmdp1tGNzjopHgZtOHdI5cPt_h-rRxViMs9eFccc7S1Y3ToQckj9XU-4wC4PQqRwZ_2uK0g3JM8v-E-izQk4P3EE_PHpPyPX9eWTWJ3kjFU5gqxSwlUbvnhA3UGInHj9AWmU6hmpYn0tO926IPoGJpCS3liw";
    const JWKS: &str = r#"{"keys":[{"kty":"RSA","kid":"test-key","use":"sig","alg":"RS256","n":"t0levdTA-xV-aIKqkMji_JHOVnP76w9tPbNdt5wUVsIeRbwHaX0GMcdzU4NwdJWAWXDP8HsjNeX3SEyLmGMfBPQgChf6IWftcBVfgc4ALiC0z8WFaU65fTGOILn7WVHvqXPGfLRgGhaczDdQ0Xo7TnDZriA8k1_bRMlh0W7ETU_4topvIeGgB78vyvDPBvj9ZyrLw6-abdyPRvBzJssIwdP0g9MDaw1m-fgNIHHhJtsO0lTPd2I8Fs7DzX2kPCPtRii-h5CU6IlNlG3HbYhk1IBcsFc5yPDfIRdWZKr-RYqe4F1Vj0OLoywuKJeplAgbO6HwUy9JjJ5NMG05I2c76w","e":"AQAB"}]}"#;

    let app = axum::Router::new()
        .route("/certs", get(|| async { JWKS }))
        .route(
            "/token",
            axum::routing::post(
                || async move { axum::Json(serde_json::json!({ "id_token": TOKEN })) },
            ),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener");
    let address = listener.local_addr().expect("address");
    tokio::spawn(async move { axum::serve(listener, app).await.expect("serve") });

    let db = TestDb::create().await;
    let account_public = PublicId::<melodee_domain::kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account_public, "OAuth User")
        .await
        .expect("account");
    let state = "state-1";
    let nonce_digest = hex(&Sha256::digest(b"test-nonce-123"));
    let state_digest = hex(&Sha256::digest(state.as_bytes()));
    let now = Timestamp::from_millis(1_700_000_000_000);
    sqlx::query(
        "INSERT INTO auth_google_flow \
         (public_id, account_id, state_digest, nonce_digest, redirect_uri, created_at, expires_at) \
         SELECT gen_random_uuid(), id, $1, $2, 'http://localhost/api/v1/auth/google/callback', \
                to_timestamp($3::bigint / 1000.0), to_timestamp($4::bigint / 1000.0) \
         FROM account WHERE public_id = $5",
    )
    .bind(&state_digest)
    .bind(&nonce_digest)
    .bind(1_700_000_000_000_i64)
    .bind(1_700_000_600_000_i64)
    .bind(account_public.as_uuid())
    .execute(&db.pool)
    .await
    .expect("flow");
    let settings = GoogleSettings {
        client_id: "test-client".to_owned(),
        issuer: "https://accounts.google.com".to_owned(),
        jwks_url: format!("http://{address}/certs"),
        client_secret: Some(GoogleClientSecret::new("test-secret")),
        redirect_uri: Some("http://localhost/api/v1/auth/google/callback".to_owned()),
        auth_url: format!("http://{address}/auth"),
        token_url: format!("http://{address}/token"),
    };
    let (account, identity) =
        google::complete_flow(&db.pool, &settings, "code-1", state, "verifier", now)
            .await
            .expect("complete flow");
    assert_eq!(account, AccountId::from_public(account_public));
    assert_eq!(identity.subject, "google-subject-1");
    assert_eq!(identity.nonce, "test-nonce-123");
    // Link the subject, then a separate sign-in flow may issue a session for it.
    melodee_api::auth::linking::link_verified(
        &db.pool,
        AccountId::from_public(account_public),
        "google",
        &identity.issuer,
        &identity.subject,
        now,
    )
    .await
    .expect("link identity");
    let sign_in_state = "sign-in-state";
    sqlx::query(
        "INSERT INTO auth_google_flow \
         (public_id, account_id, purpose, state_digest, nonce_digest, redirect_uri, \
          created_at, expires_at) \
         VALUES (gen_random_uuid(), NULL, 'sign_in', $1, $2, \
                 'http://localhost/api/v1/auth/google/callback', \
                 to_timestamp($3::bigint / 1000.0), to_timestamp($4::bigint / 1000.0))",
    )
    .bind(hex(&Sha256::digest(sign_in_state.as_bytes())))
    .bind(&nonce_digest)
    .bind(1_700_000_000_000_i64)
    .bind(1_700_000_600_000_i64)
    .execute(&db.pool)
    .await
    .expect("sign-in flow");
    let (signed_in, sign_in_identity) = google::complete_sign_in_flow(
        &db.pool,
        &settings,
        "code-2",
        sign_in_state,
        "verifier",
        now,
    )
    .await
    .expect("sign in");
    assert_eq!(signed_in, AccountId::from_public(account_public));
    assert_eq!(sign_in_identity.subject, "google-subject-1");
    // State is one-time.
    assert!(
        google::complete_flow(&db.pool, &settings, "code-1", state, "verifier", now)
            .await
            .is_err()
    );

    db.cleanup().await;
}

#[tokio::test]
async fn disposable_cli_test_credential_is_scoped_and_idempotent() {
    use melodee_api::auth::automation;

    let db = TestDb::create().await;
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    let token = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789";
    let now = Timestamp::from_millis(1_700_000_000_000);
    let account_id = automation::seed_test_credential(
        &db.pool,
        &account.to_hyphenated(),
        token,
        &["catalog.read".to_owned()],
        now,
    )
    .await
    .expect("seed");
    assert_eq!(account_id.public_id(), account);
    let auth = automation::authenticate(&db.pool, token, now)
        .await
        .expect("authenticate");
    assert_eq!(auth.scopes, vec!["catalog.read"]);
    assert_eq!(auth.account, account_id);
    // Re-running the bootstrap updates the same credential, not a duplicate.
    automation::seed_test_credential(
        &db.pool,
        &account.to_hyphenated(),
        token,
        &["catalog.read".to_owned()],
        now,
    )
    .await
    .expect("reseed");
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM auth_automation_token")
        .fetch_one(&db.pool)
        .await
        .expect("tokens");
    assert_eq!(count, 1);

    db.cleanup().await;
}

#[tokio::test]
async fn virtual_release_reuses_fifteen_tracks_and_three_exclusives_without_copies() {
    let db = TestDb::create().await;
    let artist = create_artist(&db.pool, "Virtual Collection Artist").await;
    let mut owned = Vec::new();
    for index in 1..=15 {
        owned.push(
            catalog::create_track(&db.pool, &format!("Owned {index}"))
                .await
                .expect("owned track"),
        );
    }
    let mut exclusives = Vec::new();
    for index in 1..=3 {
        exclusives.push(
            catalog::create_track(&db.pool, &format!("Exclusive {index}"))
                .await
                .expect("exclusive track"),
        );
    }
    let release = catalog::create_release(
        &db.pool,
        &NewRelease {
            title: "Missing Originals Collection",
            kind: ReleaseKind::Virtual,
            classification: ReleaseClassification::Compilation,
            main_artist_id: artist.id(),
            year: year(2026),
        },
    )
    .await
    .expect("virtual release");
    for (position, track) in (1_u16..).zip(owned.iter().chain(exclusives.iter())) {
        catalog::add_release_membership(
            &db.pool,
            &NewMembership {
                release_id: release.id(),
                track_id: track.id(),
                disc: DiscNumber::single(),
                position: TrackNumber::new(position).expect("bounded position"),
                is_addition: false,
                display_title: None,
                source_edition: None,
            },
        )
        .await
        .expect("membership");
    }
    let memberships: i64 =
        sqlx::query_scalar("SELECT count(*) FROM release_membership WHERE release_id = $1")
            .bind(release.id().raw())
            .fetch_one(&db.pool)
            .await
            .expect("memberships");
    assert_eq!(memberships, 18, "15 owned + 3 exclusives");
    let tracks: i64 = sqlx::query_scalar("SELECT count(*) FROM track")
        .fetch_one(&db.pool)
        .await
        .expect("tracks");
    assert_eq!(tracks, 18, "memberships never copy Track identities");
    let shared: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT track_id) FROM release_membership WHERE release_id = $1",
    )
    .bind(release.id().raw())
    .fetch_one(&db.pool)
    .await
    .expect("distinct");
    assert_eq!(shared, 18);
    db.cleanup().await;
}

#[tokio::test]
async fn provider_circuit_opens_after_repeated_failures_and_resets_on_success() {
    use melodee_api::store::provider_circuit;

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    assert!(
        provider_circuit::allow(&db.pool, "provider.example", now)
            .await
            .expect("allow")
    );
    for _ in 0..5 {
        provider_circuit::record_failure(&db.pool, "provider.example", now)
            .await
            .expect("failure");
    }
    assert!(
        !provider_circuit::allow(&db.pool, "provider.example", now)
            .await
            .expect("open")
    );
    let later = Timestamp::from_millis(now.as_millis() + provider_circuit::COOLDOWN_MS + 1);
    assert!(
        provider_circuit::allow(&db.pool, "provider.example", later)
            .await
            .expect("cooldown elapsed")
    );
    provider_circuit::record_success(&db.pool, "provider.example")
        .await
        .expect("success");
    assert!(
        provider_circuit::allow(&db.pool, "provider.example", now)
            .await
            .expect("reset")
    );
    db.cleanup().await;
}

#[tokio::test]
async fn scheduled_job_occurrence_copies_its_scalar_payload() {
    use melodee_api::store::operations;
    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    operations::create_schedule(
        &db.pool,
        &operations::NewJobSchedule {
            kind: "cleanup",
            interval_ms: 60_000,
            next_run_at: Timestamp::from_millis(now.as_millis() - 180_000),
            overlap_policy: "coalesce",
            payload: Some(r#"{"action":"move","asset":"x"}"#),
            actor: "operator",
        },
    )
    .await
    .expect("schedule");
    let enqueued = operations::enqueue_due_schedules(&db.pool, now, 10)
        .await
        .expect("enqueue due");
    assert_eq!(enqueued, 1);
    let payload: String = sqlx::query_scalar(
        "SELECT payload_json FROM job_argument ORDER BY created_at DESC LIMIT 1",
    )
    .fetch_one(&db.pool)
    .await
    .expect("payload");
    assert_eq!(payload, r#"{"action":"move","asset":"x"}"#);
    db.cleanup().await;
}

#[tokio::test]
async fn genre_registry_matches_the_versioned_baseline_and_alias_mapping() {
    let db = TestDb::create().await;
    let rows: Vec<(i32, String, bool)> =
        sqlx::query_as("SELECT id3_index, name, is_extension FROM genre ORDER BY id3_index")
            .fetch_all(&db.pool)
            .await
            .expect("genres");
    assert_eq!(rows.len(), 129, "128 baseline + Christmas extension");
    for (index, name) in melodee_api::genres::ID3_BASELINE.iter().enumerate() {
        let row = &rows[index];
        assert_eq!(
            row.0,
            i32::try_from(index).expect("index"),
            "registry index drift at {name}"
        );
        assert_eq!(row.1, *name, "registry name drift at {index}");
        assert!(!row.2, "{name} must not be an extension");
    }
    assert_eq!(rows[128].0, 128);
    assert_eq!(rows[128].1, "Christmas");
    assert!(rows[128].2);

    // Every controlled alias resolves to a seeded canonical genre and matches the
    // Rust mapping, so ingestion and the database cannot disagree.
    let aliases: Vec<(String, String)> = sqlx::query_as(
        "SELECT a.alias_key, g.name FROM genre_alias a JOIN genre g ON g.id = a.genre_id",
    )
    .fetch_all(&db.pool)
    .await
    .expect("aliases");
    assert_ne!(aliases.len(), 0, "the seed must publish controlled aliases");
    for (alias_key, canonical_name) in &aliases {
        assert_eq!(
            melodee_api::genres::normalize_key(alias_key),
            *alias_key,
            "alias key must be normalized"
        );
        let resolved = melodee_api::genres::canonical_for_tag(alias_key)
            .unwrap_or_else(|| panic!("alias {alias_key:?} resolved to None"));
        assert_eq!(
            melodee_api::genres::normalize_key(resolved),
            melodee_api::genres::normalize_key(canonical_name),
            "alias {alias_key:?} maps to {resolved:?} but the seed targets {canonical_name:?}"
        );
    }
    // An unknown tag cannot create a canonical genre.
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM genre")
        .fetch_one(&db.pool)
        .await
        .expect("count");
    assert!(melodee_api::genres::canonical_for_tag("Melodee Scrapecore").is_none());
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM genre")
        .fetch_one(&db.pool)
        .await
        .expect("count");
    assert_eq!(before, after);
    db.cleanup().await;
}

#[tokio::test]
async fn every_job_kind_has_persistent_controls_and_schedulable_bounds() {
    let db = TestDb::create().await;

    let mut expected: Vec<String> = JobKind::ALL
        .iter()
        .map(|kind| kind.as_str().to_owned())
        .collect();
    expected.sort();
    let mut controls: Vec<String> = sqlx::query_scalar("SELECT kind FROM job_type_control")
        .fetch_all(&db.pool)
        .await
        .expect("controls");
    controls.sort();
    assert_eq!(
        controls, expected,
        "every registered job kind must have a persistent control row"
    );

    for kind in JobKind::ALL {
        let row: (i32, i64, i32, i64, i32) = sqlx::query_as(
            "SELECT max_running, timeout_ms, max_attempts, retry_delay_ms, batch_size \
             FROM job_type_control WHERE kind = $1",
        )
        .bind(kind.as_str())
        .fetch_one(&db.pool)
        .await
        .expect("control row");
        assert!(row.0 >= 0, "max_running must not be negative");
        assert!(row.1 > 0, "timeout must be positive");
        assert!(row.2 >= 1, "max_attempts must be positive");
        assert!(row.3 >= 0, "retry delay must not be negative");
        assert!(row.4 >= 1, "batch size must be positive");
    }

    // Every kind is schedulable under the same bounded overlap policy.
    for kind in JobKind::ALL {
        sqlx::query(
            "INSERT INTO job_schedule (public_id, kind, interval_ms, next_run_at, updated_by) \
             VALUES (gen_random_uuid(), $1, 60000, now() + interval '1 minute', 'audit')",
        )
        .bind(kind.as_str())
        .execute(&db.pool)
        .await
        .expect("schedule every kind");
    }
    let scheduled: (i64,) =
        sqlx::query_as("SELECT count(*)::bigint FROM job_schedule WHERE updated_by = 'audit'")
            .fetch_one(&db.pool)
            .await
            .expect("schedules");
    assert_eq!(scheduled.0, i64::try_from(JobKind::ALL.len()).expect("len"));
    sqlx::query("DELETE FROM job_schedule WHERE updated_by = 'audit'")
        .execute(&db.pool)
        .await
        .expect("cleanup schedules");

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn session_inventory_lists_every_refreshable_family_once() {
    use melodee_api::auth::{AccountId, durable, management};

    let db = TestDb::create().await;
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account, "Inventory User")
        .await
        .expect("account");
    let account_id = AccountId::from_public(account);
    let now = Timestamp::from_millis(1_700_300_000_000);
    let rotation_ms = 15 * 60 * 1_000;
    let absolute_ms = 30 * 24 * 60 * 60 * 1_000;
    let first = durable::issue(
        &db.pool,
        account_id,
        "passkey",
        now,
        rotation_ms,
        absolute_ms,
    )
    .await
    .expect("first family");
    let second = durable::issue(
        &db.pool,
        account_id,
        "magic_link",
        now,
        rotation_ms,
        absolute_ms,
    )
    .await
    .expect("second family");

    // Rotation is one family, not a new device.
    let rotated = durable::rotate(
        &db.pool,
        second.token.expose(),
        Timestamp::from_millis(now.as_millis() + 60_000),
        rotation_ms,
    )
    .await
    .expect("rotate second");
    let sessions = management::list_sessions(
        &db.pool,
        account_id,
        Some(rotated.session.id),
        Timestamp::from_millis(now.as_millis() + 60_000),
    )
    .await
    .expect("list");
    assert_eq!(sessions.len(), 2, "one row per family: {sessions:?}");
    assert!(sessions.iter().any(|session| session.current));

    // A family whose access token has passed rotate_at is still a live,
    // refreshable sign-in and must remain listed and revocable.
    sqlx::query(
        "UPDATE auth_session SET rotate_at = to_timestamp($2::bigint / 1000.0) - interval '1 second' \
         WHERE family_id = (SELECT id FROM auth_session_family WHERE public_id = $1)",
    )
    .bind(first.session.family.public_id().as_uuid())
    .bind(i64::try_from(now.as_millis() + 120_000).unwrap_or(i64::MAX))
    .execute(&db.pool)
    .await
    .expect("expire access");
    let sessions = management::list_sessions(
        &db.pool,
        account_id,
        None,
        Timestamp::from_millis(now.as_millis() + 120_000),
    )
    .await
    .expect("list aged");
    assert_eq!(sessions.len(), 2);
    let aged = sessions
        .iter()
        .find(|session| session.family_public == first.session.family.public_id())
        .expect("aged family listed");
    assert!(!aged.access_valid);
    // The refresh credential still works before revocation.
    durable::rotate(
        &db.pool,
        first.token.expose(),
        Timestamp::from_millis(now.as_millis() + 120_000),
        rotation_ms,
    )
    .await
    .expect("aged family refreshes");

    // Selective revocation stops that family's refresh and ordinary requests
    // while leaving the other family usable.
    assert!(
        management::revoke_session(
            &db.pool,
            account_id,
            aged.public_id,
            Timestamp::from_millis(now.as_millis() + 180_000)
        )
        .await
        .expect("revoke aged")
    );
    assert!(matches!(
        durable::rotate(
            &db.pool,
            first.token.expose(),
            Timestamp::from_millis(now.as_millis() + 240_000),
            rotation_ms,
        )
        .await,
        Err(durable::DurableAuthError::Auth(_))
    ));
    assert!(
        durable::authenticate(
            &db.pool,
            rotated.token.expose(),
            Timestamp::from_millis(now.as_millis() + 90_000),
        )
        .await
        .is_ok()
    );
    let remaining = management::list_sessions(
        &db.pool,
        account_id,
        None,
        Timestamp::from_millis(now.as_millis() + 240_000),
    )
    .await
    .expect("list after revoke");
    assert_eq!(remaining.len(), 1);

    db.cleanup().await;
}

#[tokio::test]
async fn automation_provider_scope_requires_the_provider_capability() {
    use melodee_api::auth::AccountId;
    use melodee_api::auth::automation;
    use melodee_api::store::operations;

    let db = TestDb::create().await;
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account, "Provider Delegate")
        .await
        .expect("account");
    let account_id = AccountId::from_public(account);
    let now = Timestamp::from_millis(1_700_400_000_000);
    let expires = Timestamp::from_millis(now.as_millis() + 3_600_000);
    let scopes = vec!["providers.read".to_owned()];
    assert!(matches!(
        automation::issue(
            &db.pool, account_id, "provider", "circuits", &scopes, expires, "test", now
        )
        .await,
        Err(automation::AutomationError::Forbidden(_))
    ));
    operations::grant_capability(&db.pool, account, "admin_providers", "test")
        .await
        .expect("grant");
    let issued = automation::issue(
        &db.pool, account_id, "provider", "circuits", &scopes, expires, "test", now,
    )
    .await
    .expect("delegable after grant");
    assert_eq!(issued.scopes, scopes);
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn concurrent_administrator_removal_never_leaves_zero_usable() {
    use melodee_api::auth::AccountId;
    use melodee_api::store::{accounts, operations};

    let db = TestDb::create().await;
    let first = PublicId::<melodee_domain::kind::Account>::generate();
    let second = PublicId::<melodee_domain::kind::Account>::generate();
    for (account, name) in [(first, "Admin One"), (second, "Admin Two")] {
        favorites_store::ensure_account(&db.pool, account, name)
            .await
            .expect("account");
        operations::grant_capability(&db.pool, account, "admin_accounts", "test")
            .await
            .expect("grant");
    }
    assert_eq!(
        accounts::count_with_capability(&db.pool, "admin_accounts")
            .await
            .expect("count"),
        2
    );

    // Two administrators concurrently revoke each other. The advisory lock plus
    // in-transaction count makes exactly one commit and the other fail with the
    // last-administrator invariant.
    let (left, right) = tokio::join!(
        operations::revoke_capability(&db.pool, first, "admin_accounts", "test"),
        operations::revoke_capability(&db.pool, second, "admin_accounts", "test"),
    );
    let first_revoked = matches!(left, Ok(true));
    let outcomes = [left, right];
    assert_eq!(
        outcomes
            .iter()
            .filter(|outcome| matches!(outcome, Ok(true)))
            .count(),
        1,
        "{outcomes:?}"
    );
    assert_eq!(
        outcomes
            .iter()
            .filter(|outcome| matches!(outcome, Err(StoreError::LastAdministrator)))
            .count(),
        1,
        "{outcomes:?}"
    );
    assert_eq!(
        accounts::count_with_capability(&db.pool, "admin_accounts")
            .await
            .expect("count"),
        1
    );

    // Restore the second grant, then race a disablement against a revocation.
    let survivor = if first_revoked { second } else { first };
    let removed = if first_revoked { first } else { second };
    operations::grant_capability(&db.pool, removed, "admin_accounts", "test")
        .await
        .expect("regrant");
    let (disabled, revoked) = tokio::join!(
        accounts::set_status(&db.pool, survivor, "disabled", "test"),
        operations::revoke_capability(&db.pool, removed, "admin_accounts", "test"),
    );
    let outcomes = [disabled.map(|()| true), revoked];
    assert_eq!(
        outcomes
            .iter()
            .filter(|outcome| matches!(outcome, Ok(true)))
            .count(),
        1,
        "{outcomes:?}"
    );
    assert!(
        outcomes
            .iter()
            .any(|outcome| matches!(outcome, Err(StoreError::LastAdministrator))),
        "{outcomes:?}"
    );
    assert!(
        accounts::count_with_capability(&db.pool, "admin_accounts")
            .await
            .expect("count")
            >= 1
    );

    // A legitimate remaining administrator can still manage accounts.
    let _ = AccountId::from_public(survivor);
    db.cleanup().await;
}

#[tokio::test]
async fn every_session_method_round_trips_through_persisted_state() {
    use melodee_api::auth::{AccountId, durable};

    let db = TestDb::create().await;
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account, "Method User")
        .await
        .expect("account");
    let account_id = AccountId::from_public(account);
    let now = Timestamp::from_millis(1_700_500_000_000);
    for method in [
        "bootstrap",
        "magic_link",
        "passkey",
        "google",
        "device_code",
        "recovery",
        "test",
    ] {
        let issued = durable::issue(
            &db.pool,
            account_id,
            method,
            now,
            15 * 60 * 1_000,
            30 * 24 * 60 * 60 * 1_000,
        )
        .await
        .unwrap_or_else(|error| panic!("issue {method}: {error}"));
        let authenticated = durable::authenticate(&db.pool, issued.token.expose(), now)
            .await
            .unwrap_or_else(|error| panic!("authenticate {method}: {error}"));
        assert_eq!(authenticated.method, method);
        assert_eq!(authenticated.authenticated_at, now);
    }
    db.cleanup().await;
}

#[tokio::test]
async fn disabled_accounts_receive_no_sign_in_or_recovery_link() {
    use melodee_api::auth::AccountId;
    use melodee_api::auth::magic_link::{self, MagicLinkPolicy};

    let db = TestDb::create().await;
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account, "Disabled User")
        .await
        .expect("account");
    let account_id = AccountId::from_public(account);
    let now = Timestamp::from_millis(1_700_600_000_000);
    let policy = MagicLinkPolicy {
        link_ttl_ms: 60_000,
        window_ms: 3_600_000,
        max_requests: 5,
    };
    magic_link::add_contact(&db.pool, account_id, "disabled@example.test", true, now)
        .await
        .expect("contact");
    sqlx::query("UPDATE account SET status = 'disabled' WHERE public_id = $1")
        .bind(account.as_uuid())
        .execute(&db.pool)
        .await
        .expect("disable");
    assert!(
        magic_link::request_sign_in(&db.pool, "disabled@example.test", None, &policy, now)
            .await
            .expect("sign-in request")
            .is_none(),
        "a disabled account receives no sign-in mail"
    );
    assert!(
        magic_link::request_recovery(&db.pool, "disabled@example.test", None, &policy, now)
            .await
            .expect("recovery request")
            .is_none(),
        "a disabled account receives no recovery mail"
    );

    // Re-enabling restores the normal path, so the suppression is status-driven,
    // not a permanent lockout.
    sqlx::query("UPDATE account SET status = 'active' WHERE public_id = $1")
        .bind(account.as_uuid())
        .execute(&db.pool)
        .await
        .expect("enable");
    let (_, token, _) =
        magic_link::request_sign_in(&db.pool, "disabled@example.test", None, &policy, now)
            .await
            .expect("sign-in request")
            .expect("active account receives a link");
    // Disabling after delivery still prevents session issuance in the handler;
    // the one-time token itself is consumed and yields no usable session.
    sqlx::query("UPDATE account SET status = 'disabled' WHERE public_id = $1")
        .bind(account.as_uuid())
        .execute(&db.pool)
        .await
        .expect("disable again");
    assert!(
        melodee_api::auth::durable::issue(
            &db.pool,
            account_id,
            "magic_link",
            now,
            melodee_api::auth::DEFAULT_SESSION_ROTATION_MS,
            melodee_api::auth::DEFAULT_SESSION_ABSOLUTE_MS,
        )
        .await
        .is_err(),
        "a disabled account cannot receive an interactive session"
    );
    let _ = token;
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn track_merge_preserves_listener_state_and_split_restores_it() {
    use melodee_api::store::correction;
    use melodee_api::store::listener as listener_store;

    let db = TestDb::create().await;
    let track_a = catalog::create_track(&db.pool, "Source Listener Song")
        .await
        .expect("track a");
    let track_b = catalog::create_track(&db.pool, "Survivor Listener Song")
        .await
        .expect("track b");

    let account_one = PublicId::<melodee_domain::kind::Account>::generate();
    let account_two = PublicId::<melodee_domain::kind::Account>::generate();
    let account_one_key = match favorites_store::ensure_account(&db.pool, account_one, "One")
        .await
        .expect("account one")
    {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };
    let account_two_key = match favorites_store::ensure_account(&db.pool, account_two, "Two")
        .await
        .expect("account two")
    {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };

    // Ratings: one account only rates the source; another rates both with a
    // survivor conflict that must follow target precedence.
    listener_store::set_rating(&db.pool, account_one.as_uuid(), track_a.id(), 5, "native")
        .await
        .expect("rating one a");
    listener_store::set_rating(&db.pool, account_two.as_uuid(), track_a.id(), 4, "native")
        .await
        .expect("rating two a");
    listener_store::set_rating(&db.pool, account_two.as_uuid(), track_b.id(), 2, "native")
        .await
        .expect("rating two b");
    // Dislikes: independent facts, preserved per account.
    listener_store::set_dislike(&db.pool, account_one.as_uuid(), track_a.id(), "native")
        .await
        .expect("dislike one a");
    listener_store::set_dislike(&db.pool, account_two.as_uuid(), track_a.id(), "native")
        .await
        .expect("dislike two a");
    listener_store::set_dislike(&db.pool, account_two.as_uuid(), track_b.id(), "native")
        .await
        .expect("dislike two b");
    // Genres: source has a unique genre and one that overlaps the survivor.
    listener_store::set_track_genres(
        &db.pool,
        track_a.public_id().as_uuid(),
        &["Rock".to_owned(), "Jazz".to_owned()],
        "tag",
    )
    .await
    .expect("genres a");
    listener_store::set_track_genres(
        &db.pool,
        track_b.public_id().as_uuid(),
        &["Jazz".to_owned()],
        "tag",
    )
    .await
    .expect("genres b");

    // Historical cumulative summaries: a source-only row and a same-source
    // conflict that must be added, not double counted as events.
    for (account, track, namespace, instance, plays, played_ms) in [
        (
            account_one_key,
            track_a.id(),
            "legacy",
            "instance-a",
            10_i64,
            100_i64,
        ),
        (account_two_key, track_a.id(), "legacy", "instance-b", 3, 30),
        (account_two_key, track_b.id(), "legacy", "instance-b", 2, 20),
    ] {
        sqlx::query(
            "INSERT INTO historical_play_summary \
             (account_id, track_id, source_namespace, source_instance, play_count, played_ms) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(account)
        .bind(track.raw())
        .bind(namespace)
        .bind(instance)
        .bind(plays)
        .bind(played_ms)
        .execute(&db.pool)
        .await
        .expect("summary");
    }

    // Raw dated history is a separate fact from cumulative summaries; a merge
    // must reattribute it without creating synthetic events.
    reporting::record_listening_event(
        &db.pool,
        &NewListeningEvent {
            listener_namespace: "account",
            listener_id: "one",
            event_namespace: "native",
            event_value: "merge-history",
            track: track_a.id(),
            played_ms: 60_000,
            source: "native_api",
            completion: "completed",
            qualification: "qualified",
            policy_revision: 1,
            occurred_at: Timestamp::from_millis(1_700_000_000_000),
        },
    )
    .await
    .expect("source listening event");

    // Editorial locks: a conflicting survivor field lock wins; the source asset
    // lock moves because the survivor holds none.
    correction::lock_track_field(
        &db.pool,
        track_a.public_id(),
        "title",
        "Source Locked Title",
        "editor",
        "source decision",
    )
    .await
    .expect("source field lock");
    correction::lock_track_field(
        &db.pool,
        track_b.public_id(),
        "title",
        "Survivor Locked Title",
        "editor",
        "survivor decision",
    )
    .await
    .expect("survivor field lock");
    correction::lock_track_asset(&db.pool, track_a.public_id(), "editor", "keep source audio")
        .await
        .expect("source asset lock");

    let merge = correction::merge_tracks(
        &db.pool,
        track_a.public_id(),
        track_b.public_id(),
        "editor",
        "same recording",
    )
    .await
    .expect("merge");
    assert_eq!(merge.ratings, 2);
    assert_eq!(merge.dislikes, 2);
    assert_eq!(merge.genres, 2);
    assert_eq!(merge.historical_summaries, 2);
    assert_eq!(merge.field_locks, 1);
    assert!(merge.asset_lock);

    // A rated source remains rated on the survivor; the conflicting listener
    // keeps the survivor's value.
    let ratings: Vec<(i64, i16)> = sqlx::query_as(
        "SELECT account_id, rating FROM track_rating WHERE track_id = $1 ORDER BY account_id",
    )
    .bind(track_b.id().raw())
    .fetch_all(&db.pool)
    .await
    .expect("ratings");
    assert_eq!(
        ratings,
        vec![(account_one_key, 5), (account_two_key, 2)],
        "source rating moved, survivor conflict wins"
    );
    assert_eq!(
        listener_store::track_genres(&db.pool, track_b.id())
            .await
            .expect("genres b"),
        vec!["Jazz", "Rock"]
    );
    assert_eq!(
        listener_store::track_genres(&db.pool, track_a.id())
            .await
            .expect("genres a"),
        Vec::<String>::new(),
        "the retired identity must not keep the moved genres"
    );
    let summaries: Vec<(i64, String, i64, i64)> = sqlx::query_as(
        "SELECT account_id, source_instance, play_count, played_ms \
         FROM historical_play_summary WHERE track_id = $1 ORDER BY account_id, source_instance",
    )
    .bind(track_b.id().raw())
    .fetch_all(&db.pool)
    .await
    .expect("summaries");
    assert_eq!(
        summaries,
        vec![
            (account_one_key, "instance-a".to_owned(), 10, 100),
            (account_two_key, "instance-b".to_owned(), 5, 50),
        ],
        "conflicting summary counts are added without creating events"
    );
    let events: i64 =
        sqlx::query_scalar("SELECT count(*) FROM listening_event WHERE track_id = $1")
            .bind(track_b.id().raw())
            .fetch_one(&db.pool)
            .await
            .expect("events");
    assert_eq!(
        events, 1,
        "raw listening history moves without being synthesized"
    );
    let summaries_total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(play_count), 0)::bigint FROM historical_play_summary WHERE track_id = $1",
    )
    .bind(track_b.id().raw())
    .fetch_one(&db.pool)
    .await
    .expect("summary total");
    assert_eq!(
        summaries_total, 15,
        "summaries stay separate from raw event counts"
    );
    let survivor_locks = correction::track_field_locks(&db.pool, track_b.public_id())
        .await
        .expect("survivor locks");
    assert_eq!(survivor_locks.len(), 1);
    assert_eq!(survivor_locks[0].value, "Survivor Locked Title");
    assert!(
        correction::track_asset_locked(&db.pool, track_b.public_id())
            .await
            .expect("asset locked")
    );

    let split = correction::split_track_merge(&db.pool, merge.merge, "editor", "merge was wrong")
        .await
        .expect("split");
    assert_eq!(split.ratings, 2);
    assert_eq!(split.dislikes, 2);
    assert_eq!(split.genres, 2);
    assert_eq!(split.historical_summaries, 2);
    assert_eq!(
        split.field_locks, 1,
        "the dropped source field lock is restored"
    );
    assert!(split.asset_lock);

    let source_rating: (i16,) =
        sqlx::query_as("SELECT rating FROM track_rating WHERE account_id = $1 AND track_id = $2")
            .bind(account_two_key)
            .bind(track_a.id().raw())
            .fetch_one(&db.pool)
            .await
            .expect("restored source rating");
    assert_eq!(source_rating.0, 4);
    let survivor_rating: (i16,) =
        sqlx::query_as("SELECT rating FROM track_rating WHERE account_id = $1 AND track_id = $2")
            .bind(account_two_key)
            .bind(track_b.id().raw())
            .fetch_one(&db.pool)
            .await
            .expect("survivor rating");
    assert_eq!(survivor_rating.0, 2, "survivor keeps its pre-merge rating");
    assert_eq!(
        listener_store::track_genres(&db.pool, track_a.id())
            .await
            .expect("genres restored"),
        vec!["Jazz", "Rock"]
    );
    assert_eq!(
        listener_store::track_genres(&db.pool, track_b.id())
            .await
            .expect("survivor genres"),
        vec!["Jazz"]
    );
    let source_summary: (i64, i64) = sqlx::query_as(
        "SELECT play_count, played_ms FROM historical_play_summary \
         WHERE account_id = $1 AND track_id = $2 AND source_instance = $3",
    )
    .bind(account_two_key)
    .bind(track_a.id().raw())
    .bind("instance-b")
    .fetch_one(&db.pool)
    .await
    .expect("source summary restored");
    assert_eq!(source_summary, (3, 30));
    let survivor_summary: (i64, i64) = sqlx::query_as(
        "SELECT play_count, played_ms FROM historical_play_summary \
         WHERE account_id = $1 AND track_id = $2 AND source_instance = $3",
    )
    .bind(account_two_key)
    .bind(track_b.id().raw())
    .bind("instance-b")
    .fetch_one(&db.pool)
    .await
    .expect("survivor summary rolled back");
    assert_eq!(survivor_summary, (2, 20));
    let source_locks = correction::track_field_locks(&db.pool, track_a.public_id())
        .await
        .expect("source locks");
    assert_eq!(source_locks.len(), 1);
    assert_eq!(source_locks[0].value, "Source Locked Title");
    assert!(
        correction::track_asset_locked(&db.pool, track_a.public_id())
            .await
            .expect("source asset")
    );
    assert!(
        !correction::track_asset_locked(&db.pool, track_b.public_id())
            .await
            .expect("survivor asset")
    );

    db.cleanup().await;
}

#[tokio::test]
async fn concurrent_merge_retry_does_not_duplicate_or_discard_rating_state() {
    use melodee_api::store::correction;
    use melodee_api::store::listener as listener_store;

    let db = TestDb::create().await;
    let track_a = catalog::create_track(&db.pool, "Concurrent Source")
        .await
        .expect("a");
    let track_b = catalog::create_track(&db.pool, "Concurrent Survivor")
        .await
        .expect("b");
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    let account_key = match favorites_store::ensure_account(&db.pool, account, "Concurrent")
        .await
        .expect("account")
    {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };
    listener_store::set_rating(&db.pool, account.as_uuid(), track_a.id(), 5, "native")
        .await
        .expect("rating");

    let first = correction::merge_tracks(
        &db.pool,
        track_a.public_id(),
        track_b.public_id(),
        "editor",
        "concurrent merge",
    );
    let second = correction::merge_tracks(
        &db.pool,
        track_a.public_id(),
        track_b.public_id(),
        "editor",
        "concurrent merge",
    );
    let (first, second) = tokio::join!(first, second);
    let winner = match (first, second) {
        (Ok(summary), Err(StoreError::MergeNotEligible { .. }))
        | (Err(StoreError::MergeNotEligible { .. }), Ok(summary)) => summary,
        other => panic!("expected exactly one merge winner, got {other:?}"),
    };
    assert_eq!(winner.ratings, 1);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM track_rating WHERE track_id = $1")
        .bind(track_b.id().raw())
        .fetch_one(&db.pool)
        .await
        .expect("rating count");
    assert_eq!(count, 1, "a retry must not duplicate the listener rating");
    let rating: (i16,) = sqlx::query_as("SELECT rating FROM track_rating WHERE track_id = $1")
        .bind(track_b.id().raw())
        .fetch_one(&db.pool)
        .await
        .expect("rating");
    assert_eq!(rating.0, 5);

    correction::split_track_merge(&db.pool, winner.merge, "editor", "retry reversed")
        .await
        .expect("split");
    let restored: (i16,) =
        sqlx::query_as("SELECT rating FROM track_rating WHERE account_id = $1 AND track_id = $2")
            .bind(account_key)
            .bind(track_a.id().raw())
            .fetch_one(&db.pool)
            .await
            .expect("restored rating");
    assert_eq!(restored.0, 5);

    db.cleanup().await;
}

#[tokio::test]
async fn track_reference_policy_covers_every_live_track_foreign_key() {
    use melodee_api::store::correction;

    let db = TestDb::create().await;
    let unclassified = correction::unclassified_track_references(&db.pool)
        .await
        .expect("policy coverage");
    assert!(
        unclassified.is_empty(),
        "every Track reference needs a merge disposition, unclassified: {unclassified:?}"
    );

    // A new relation must fail coverage until it is classified, not silently
    // inherit an old disposition.
    sqlx::query(
        "CREATE TABLE unclassified_track_probe ( \
             id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY, \
             track_id BIGINT NOT NULL REFERENCES track (id) \
         )",
    )
    .execute(&db.pool)
    .await
    .expect("probe table");
    let detected = correction::unclassified_track_references(&db.pool)
        .await
        .expect("policy coverage with probe");
    assert!(
        detected
            .iter()
            .any(|(table, column)| table == "unclassified_track_probe" && column == "track_id"),
        "an unclassified relation must be reported: {detected:?}"
    );
    sqlx::query("DROP TABLE unclassified_track_probe")
        .execute(&db.pool)
        .await
        .expect("drop probe");

    db.cleanup().await;
}

#[tokio::test]
async fn track_identity_requires_the_exact_primary_artist_set() {
    let db = TestDb::create().await;
    let primary_a = create_artist(&db.pool, "Primary A").await;
    let primary_b = create_artist(&db.pool, "Primary B").await;
    let featured = create_artist(&db.pool, "Featured Guest").await;

    let track = catalog::create_track(&db.pool, "Shared Title")
        .await
        .expect("track");
    catalog::add_track_credit(
        &db.pool,
        track.id(),
        &TrackCredit::new(
            primary_a.id(),
            CreditRole::PrimaryArtist,
            CreditPosition::new(1).expect("position"),
            None,
        ),
    )
    .await
    .expect("primary credit");
    catalog::add_track_credit(
        &db.pool,
        track.id(),
        &TrackCredit::new(
            featured.id(),
            CreditRole::FeaturedArtist,
            CreditPosition::new(1).expect("position"),
            None,
        ),
    )
    .await
    .expect("featured credit");

    // The same primary Artist set converges (a different featured guest does not
    // create a second canonical Track).
    let same_primary = catalog::track_candidates(&db.pool, "Shared Title", &[primary_a.id()])
        .await
        .expect("same primary");
    assert_eq!(same_primary.len(), 1);
    assert_eq!(same_primary[0].id, track.id());

    // A different primary Artist that only shares the featured credit must not
    // reuse the Track.
    let different_primary = catalog::track_candidates(&db.pool, "Shared Title", &[primary_b.id()])
        .await
        .expect("different primary");
    assert!(
        different_primary.is_empty(),
        "a shared featured credit is not identity evidence"
    );
    let combined_primary =
        catalog::track_candidates(&db.pool, "Shared Title", &[primary_a.id(), primary_b.id()])
            .await
            .expect("combined primary");
    assert!(
        combined_primary.is_empty(),
        "a different primary set is a different Track"
    );
    let featured_only = catalog::track_candidates(&db.pool, "Shared Title", &[featured.id()])
        .await
        .expect("featured only");
    assert!(
        featured_only.is_empty(),
        "featured-only input has no identity candidate"
    );

    db.cleanup().await;
}

#[tokio::test]
async fn exact_bytes_can_back_distinct_reviewed_tracks_with_independent_state() {
    let db = TestDb::create().await;
    let digest = "c3".repeat(32);
    let track_a = catalog::create_track(&db.pool, "Byte Source")
        .await
        .expect("a");
    let track_b = catalog::create_track(&db.pool, "Byte Source (Live)")
        .await
        .expect("b");
    let asset_for = |track_id| NewMediaAsset {
        track_id,
        digest_algorithm: "sha256",
        content_digest: digest.as_str(),
        byte_size: 1_000,
        media_format: "mp3",
        sample_rate_hz: Some(48_000),
        channel_count: Some(2),
        duration_ms: Some(100_000),
    };

    let asset_a = catalog::create_media_asset(&db.pool, &asset_for(track_a.id()))
        .await
        .expect("asset a");
    // Same verified bytes, distinct semantic Track: the physical object may be
    // shared, but the asset association and listener state stay per Track.
    let asset_b = catalog::create_media_asset(&db.pool, &asset_for(track_b.id()))
        .await
        .expect("asset b");
    assert_ne!(asset_a, asset_b);

    let owners = catalog::digest_owners(&db.pool, "sha256", &digest)
        .await
        .expect("digest lookup");
    assert_eq!(
        owners.len(),
        2,
        "both Track associations reference the bytes"
    );
    assert!(owners.iter().any(|owner| owner.track == track_a.id()));
    assert!(owners.iter().any(|owner| owner.track == track_b.id()));

    catalog::set_preferred_asset(&db.pool, track_a.id(), asset_a)
        .await
        .expect("preferred a");
    catalog::set_preferred_asset(&db.pool, track_b.id(), asset_b)
        .await
        .expect("preferred b");
    let preferred_a: (i64,) = sqlx::query_as("SELECT preferred_asset_id FROM track WHERE id = $1")
        .bind(track_a.id().raw())
        .fetch_one(&db.pool)
        .await
        .expect("preferred a read");
    let preferred_b: (i64,) = sqlx::query_as("SELECT preferred_asset_id FROM track WHERE id = $1")
        .bind(track_b.id().raw())
        .fetch_one(&db.pool)
        .await
        .expect("preferred b read");
    assert_eq!(preferred_a.0, asset_a.raw());
    assert_eq!(preferred_b.0, asset_b.raw());

    // A Track still cannot own the same digest twice; only distinct Tracks may
    // share the physical bytes.
    let duplicate = catalog::create_media_asset(&db.pool, &asset_for(track_a.id())).await;
    assert!(duplicate.is_err(), "a Track owns a digest at most once");

    db.cleanup().await;
}

#[tokio::test]
async fn digest_owners_and_asset_facts_cover_published_source_and_duplicate_matches() {
    let db = TestDb::create().await;
    let published_digest = "a1".repeat(32);
    let source_digest = "b2".repeat(32);
    let retired_digest = "c3".repeat(32);
    let miss_digest = "d4".repeat(32);

    let active_track = catalog::create_track(&db.pool, "Active Song")
        .await
        .expect("active track");
    let retired_track = catalog::create_track(&db.pool, "Retired Song")
        .await
        .expect("retired track");

    let active_asset = catalog::create_media_asset(
        &db.pool,
        &NewMediaAsset {
            track_id: active_track.id(),
            digest_algorithm: "sha256",
            content_digest: &published_digest,
            byte_size: 2_000,
            media_format: "flac",
            sample_rate_hz: Some(44_100),
            channel_count: Some(2),
            duration_ms: Some(180_000),
        },
    )
    .await
    .expect("active asset");

    let _retired_asset = catalog::create_media_asset(
        &db.pool,
        &NewMediaAsset {
            track_id: retired_track.id(),
            digest_algorithm: "sha256",
            content_digest: &retired_digest,
            byte_size: 1_500,
            media_format: "mp3",
            sample_rate_hz: Some(44_100),
            channel_count: Some(2),
            duration_ms: Some(120_000),
        },
    )
    .await
    .expect("retired asset");
    sqlx::query("UPDATE track SET retired_at = now() WHERE id = $1")
        .bind(retired_track.id().raw())
        .execute(&db.pool)
        .await
        .expect("retire track");

    // Register both a distinct source digest and an identical source digest (to
    // verify UNION deduplicates identical matches for the same asset row).
    sqlx::query(
        "INSERT INTO media_asset_source_digest (media_asset_id, digest_algorithm, source_digest) \
         VALUES ($1, 'sha256', $2), ($1, 'sha256', $3)",
    )
    .bind(active_asset.raw())
    .bind(&source_digest)
    .bind(&published_digest)
    .execute(&db.pool)
    .await
    .expect("source digests");

    let pub_owners = catalog::digest_owners(&db.pool, "sha256", &published_digest)
        .await
        .expect("published owners");
    assert_eq!(pub_owners.len(), 1);
    assert_eq!(pub_owners[0].asset, active_asset);

    let src_owners = catalog::digest_owners(&db.pool, "sha256", &source_digest)
        .await
        .expect("source owners");
    assert_eq!(src_owners.len(), 1);
    assert_eq!(src_owners[0].asset, active_asset);

    assert_eq!(
        catalog::digest_owners(&db.pool, "sha256", &retired_digest)
            .await
            .expect("retired lookup"),
        Vec::new()
    );
    assert_eq!(
        catalog::digest_owners(&db.pool, "sha256", &miss_digest)
            .await
            .expect("miss lookup"),
        Vec::new()
    );

    let facts_pub = catalog::asset_facts_by_digest(&db.pool, "sha256", &published_digest)
        .await
        .expect("facts pub")
        .expect("present");
    assert_eq!(facts_pub.byte_size, 2_000);
    assert_eq!(facts_pub.media_format, "flac");
    assert!(facts_pub.source_digest_match);

    let facts_src = catalog::asset_facts_by_digest(&db.pool, "sha256", &source_digest)
        .await
        .expect("facts src")
        .expect("present");
    assert_eq!(facts_src.byte_size, 2_000);
    assert!(facts_src.source_digest_match);

    assert!(
        catalog::asset_facts_by_digest(&db.pool, "sha256", &miss_digest)
            .await
            .expect("facts miss")
            .is_none()
    );

    db.cleanup().await;
}

#[tokio::test]
async fn expired_auth_ceremonies_are_pruned_without_touching_active_state() {
    use melodee_api::store::operations;

    let db = TestDb::create().await;
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    let account_key = match favorites_store::ensure_account(&db.pool, account, "Ceremony")
        .await
        .expect("account")
    {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };
    let now = Timestamp::from_millis(1_800_000_000_000);
    let now_ms = i64::try_from(now.as_millis()).expect("epoch");
    // Expired beyond the review grace, still inside it, and active.
    for (purpose, expires_offset_hours) in
        [("register", -48_i64), ("authenticate", -1), ("register", 2)]
    {
        sqlx::query(
            "INSERT INTO auth_passkey_ceremony \
             (public_id, account_id, purpose, state_json, created_at, expires_at, consumed_at) \
             VALUES ($1, $2, $3, '{}', \
                     to_timestamp($4::bigint / 1000.0) + make_interval(hours => $5::int) \
                         - interval '7 days', \
                     to_timestamp($4::bigint / 1000.0) + make_interval(hours => $5::int), \
                     CASE WHEN $5::int < 0 \
                          THEN to_timestamp($4::bigint / 1000.0) + make_interval(hours => $5::int) \
                          ELSE NULL END)",
        )
        .bind(fresh_uuid())
        .bind(account_key)
        .bind(purpose)
        .bind(now_ms)
        .bind(i32::try_from(expires_offset_hours).expect("hours"))
        .execute(&db.pool)
        .await
        .expect("ceremony");
    }
    sqlx::query(
        "INSERT INTO auth_passkey_sign_in \
         (public_id, state_digest, state_json, created_at, expires_at) \
         VALUES ($1, $2, '{}', to_timestamp($3::bigint / 1000.0) - interval '40 hours', \
                 to_timestamp($3::bigint / 1000.0) - interval '30 hours')",
    )
    .bind(fresh_uuid())
    .bind("a".repeat(64))
    .bind(now_ms)
    .execute(&db.pool)
    .await
    .expect("sign-in ceremony");

    let first = operations::prune_expired_auth_ceremonies(&db.pool, now)
        .await
        .expect("prune");
    assert_eq!(first.passkey_ceremonies, 1);
    assert_eq!(first.passkey_sign_ins, 1);
    let remaining: Vec<String> =
        sqlx::query_scalar("SELECT purpose FROM auth_passkey_ceremony ORDER BY purpose")
            .fetch_all(&db.pool)
            .await
            .expect("remaining ceremonies");
    assert_eq!(
        remaining,
        vec!["authenticate".to_owned(), "register".to_owned()],
        "the in-grace and active ceremonies must remain usable"
    );
    let active: (bool,) = sqlx::query_as(
        "SELECT consumed_at IS NULL FROM auth_passkey_ceremony WHERE purpose = 'register'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("active ceremony");
    assert!(active.0, "an active registration ceremony is untouched");
    let again = operations::prune_expired_auth_ceremonies(&db.pool, now)
        .await
        .expect("idempotent prune");
    assert_eq!(again.total(), 0);

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn operational_retention_prunes_transient_rows_and_preserves_listener_history() {
    use melodee_api::store::operations;

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_800_000_000_000);
    let now_ms = i64::try_from(now.as_millis()).expect("epoch");
    let track = catalog::create_track(&db.pool, "Retained Listening Track")
        .await
        .expect("track");

    // Jobs: old terminal (pruned), recent terminal (kept), running (kept).
    let terminal_old = fresh_uuid();
    let terminal_recent = fresh_uuid();
    let running = fresh_uuid();
    for (public_id, state, age_days, owner) in [
        (terminal_old, "succeeded", 60_i32, None),
        (terminal_recent, "failed", 2, None),
        (running, "running", 0, Some("worker-1")),
    ] {
        sqlx::query(
            "INSERT INTO job (public_id, kind, state, lease_owner, lease_expires_at, updated_at) \
             VALUES ($1, 'cleanup', $2, $3, \
                     CASE WHEN $3::text IS NULL THEN NULL ELSE to_timestamp($4::bigint / 1000.0) END, \
                     to_timestamp($4::bigint / 1000.0) - make_interval(days => $5::int))",
        )
        .bind(public_id)
        .bind(state)
        .bind(owner)
        .bind(now_ms)
        .bind(age_days)
        .execute(&db.pool)
        .await
        .expect("job");
    }
    let (terminal_old_key,): (i64,) = sqlx::query_as("SELECT id FROM job WHERE public_id = $1")
        .bind(terminal_old)
        .fetch_one(&db.pool)
        .await
        .expect("old job key");
    sqlx::query(
        "INSERT INTO job_attempt (public_id, job_id, attempt_number, started_at, finished_at, outcome) \
         VALUES ($1, $2, 1, to_timestamp($3::bigint / 1000.0) - interval '60 days', \
                 to_timestamp($3::bigint / 1000.0) - interval '60 days', 'succeeded')",
    )
    .bind(fresh_uuid())
    .bind(terminal_old_key)
    .bind(now_ms)
    .execute(&db.pool)
    .await
    .expect("attempt");
    sqlx::query("INSERT INTO job_argument (job_id, payload_json) VALUES ($1, '{}')")
        .bind(terminal_old_key)
        .execute(&db.pool)
        .await
        .expect("argument");
    let schedule = fresh_uuid();
    let (schedule_key,): (i64,) = sqlx::query_as(
        "INSERT INTO job_schedule (public_id, kind, interval_ms, next_run_at, updated_by) \
         VALUES ($1, 'cleanup', 86400000, to_timestamp($2::bigint / 1000.0), 'system') RETURNING id",
    )
    .bind(schedule)
    .bind(now_ms)
    .fetch_one(&db.pool)
    .await
    .expect("schedule");
    sqlx::query(
        "INSERT INTO job_schedule_occurrence (schedule_id, occurrence_at, job_id) \
         VALUES ($1, to_timestamp($2::bigint / 1000.0) - interval '60 days', $3)",
    )
    .bind(schedule_key)
    .bind(now_ms)
    .bind(terminal_old_key)
    .execute(&db.pool)
    .await
    .expect("occurrence");

    // Notifications: old unlinked event, recent event with delivery.
    sqlx::query(
        "INSERT INTO notification_event (public_id, event_kind, severity, summary, created_at) \
         VALUES ($1, 'storage.warning', 'warning', 'old event', \
                 to_timestamp($2::bigint / 1000.0) - interval '200 days')",
    )
    .bind(fresh_uuid())
    .bind(now_ms)
    .execute(&db.pool)
    .await
    .expect("old event");
    let (recent_event,): (i64,) = sqlx::query_as(
        "INSERT INTO notification_event (public_id, event_kind, severity, summary, created_at) \
         VALUES ($1, 'storage.warning', 'warning', 'recent event', \
                 to_timestamp($2::bigint / 1000.0)) RETURNING id",
    )
    .bind(fresh_uuid())
    .bind(now_ms)
    .fetch_one(&db.pool)
    .await
    .expect("recent event");
    sqlx::query(
        "INSERT INTO notification_delivery \
         (public_id, event_kind, severity, summary, state, created_at, event_id) \
         VALUES ($1, 'storage.warning', 'warning', 'old delivery', 'sent', \
                 to_timestamp($2::bigint / 1000.0) - interval '60 days', $3)",
    )
    .bind(fresh_uuid())
    .bind(now_ms)
    .bind(recent_event)
    .execute(&db.pool)
    .await
    .expect("old delivery");

    // Ingestion: an old stage milestone is pruned; the attempt/effect reporting
    // facts and an old listening event are durable.
    let (operation_key,): (i64,) = sqlx::query_as(
        "INSERT INTO ingestion_operation \
         (public_id, operation_kind, source_namespace, source_generation, discovered_at) \
         VALUES ($1, 'ingest', 'retention', 1, to_timestamp($2::bigint / 1000.0) \
                 - interval '400 days') RETURNING id",
    )
    .bind(fresh_uuid())
    .bind(now_ms)
    .fetch_one(&db.pool)
    .await
    .expect("operation");
    sqlx::query(
        "INSERT INTO ingestion_milestone \
         (operation_id, source_generation, milestone, occurred_at) \
         VALUES ($1, 1, 'discovered', to_timestamp($2::bigint / 1000.0) - interval '400 days')",
    )
    .bind(operation_key)
    .bind(now_ms)
    .execute(&db.pool)
    .await
    .expect("milestone");
    sqlx::query(
        "INSERT INTO ingestion_attempt \
         (public_id, operation_id, started_at, finished_at, terminal_outcome) \
         VALUES ($1, $2, to_timestamp($3::bigint / 1000.0) - interval '400 days', \
                 to_timestamp($3::bigint / 1000.0) - interval '400 days', 'new_publication')",
    )
    .bind(fresh_uuid())
    .bind(operation_key)
    .bind(now_ms)
    .execute(&db.pool)
    .await
    .expect("attempt fact");
    reporting::record_listening_event(
        &db.pool,
        &NewListeningEvent {
            listener_namespace: "account",
            listener_id: "retention",
            event_namespace: "native",
            event_value: "old-play",
            track: track.id(),
            played_ms: 30_000,
            source: "native_api",
            completion: "completed",
            qualification: "qualified",
            policy_revision: 1,
            occurred_at: Timestamp::from_millis(1_700_000_000_000),
        },
    )
    .await
    .expect("durable listening event");
    sqlx::query(
        "INSERT INTO report_rollup \
         (metric_id, bucket_start, scope, value, sample_count, dictionary_version, coverage) \
         VALUES ('plays', (to_timestamp($1::bigint / 1000.0) - interval '400 days')::date, \
                 'all', 1, 1, 1, 'complete')",
    )
    .bind(now_ms)
    .execute(&db.pool)
    .await
    .expect("rollup");

    // Audit history: security events and administrative audit follow distinct
    // windows.
    sqlx::query(
        "INSERT INTO auth_event (actor, kind, outcome, created_at) \
         VALUES ('system', 'retention.old', 'success', \
                 to_timestamp($1::bigint / 1000.0) - interval '800 days')",
    )
    .bind(now_ms)
    .execute(&db.pool)
    .await
    .expect("old auth event");
    sqlx::query(
        "INSERT INTO auth_event (actor, kind, outcome, created_at) \
         VALUES ('system', 'retention.recent', 'success', \
                 to_timestamp($1::bigint / 1000.0) - interval '10 days')",
    )
    .bind(now_ms)
    .execute(&db.pool)
    .await
    .expect("recent auth event");
    sqlx::query(
        "INSERT INTO operations_audit (actor, action, target, detail, created_at) \
         VALUES ('system', 'retention.old', 't', 'old', \
                 to_timestamp($1::bigint / 1000.0) - interval '400 days')",
    )
    .bind(now_ms)
    .execute(&db.pool)
    .await
    .expect("old audit");
    sqlx::query(
        "INSERT INTO operations_audit (actor, action, target, detail, created_at) \
         VALUES ('system', 'retention.recent', 't', 'recent', \
                 to_timestamp($1::bigint / 1000.0) - interval '10 days')",
    )
    .bind(now_ms)
    .execute(&db.pool)
    .await
    .expect("recent audit");

    let report = operations::prune_operational_history(&db.pool, now)
        .await
        .expect("retention");
    assert_eq!(report.jobs, 1);
    assert_eq!(report.job_attempts, 1);
    assert_eq!(report.schedule_occurrences, 1);
    assert_eq!(report.notification_deliveries, 1);
    assert_eq!(report.notification_events, 1);
    assert_eq!(report.ingestion_milestones, 1);
    assert_eq!(report.auth_events, 1);
    assert_eq!(report.operations_audit, 1);

    // Recent terminal and running jobs survive.
    let states: Vec<(String,)> = sqlx::query_as("SELECT state FROM job ORDER BY state")
        .fetch_all(&db.pool)
        .await
        .expect("jobs");
    assert_eq!(
        states,
        vec![("failed".to_owned(),), ("running".to_owned(),)],
        "running and recent terminal jobs remain"
    );
    let attempts: i64 = sqlx::query_scalar("SELECT count(*) FROM job_attempt")
        .fetch_one(&db.pool)
        .await
        .expect("attempts");
    assert_eq!(attempts, 0, "the pruned job's attempts went with it");
    // Durable listener/report facts survive.
    let listening: i64 = sqlx::query_scalar("SELECT count(*) FROM listening_event")
        .fetch_one(&db.pool)
        .await
        .expect("listening");
    assert_eq!(listening, 1);
    let ingestion_attempts: i64 = sqlx::query_scalar("SELECT count(*) FROM ingestion_attempt")
        .fetch_one(&db.pool)
        .await
        .expect("ingestion attempts");
    assert_eq!(ingestion_attempts, 1);
    let rollups: i64 = sqlx::query_scalar("SELECT count(*) FROM report_rollup")
        .fetch_one(&db.pool)
        .await
        .expect("rollups");
    assert_eq!(rollups, 1);
    let milestones: i64 = sqlx::query_scalar("SELECT count(*) FROM ingestion_milestone")
        .fetch_one(&db.pool)
        .await
        .expect("milestones");
    assert_eq!(milestones, 0);
    let audit_actions: Vec<String> =
        sqlx::query_scalar("SELECT action FROM operations_audit ORDER BY action")
            .fetch_all(&db.pool)
            .await
            .expect("audit");
    assert_eq!(audit_actions, vec!["retention.recent".to_owned()]);
    let auth_kinds: Vec<String> = sqlx::query_scalar("SELECT kind FROM auth_event ORDER BY kind")
        .fetch_all(&db.pool)
        .await
        .expect("auth events");
    assert_eq!(auth_kinds, vec!["retention.recent".to_owned()]);
    let deliveries: i64 = sqlx::query_scalar("SELECT count(*) FROM notification_delivery")
        .fetch_one(&db.pool)
        .await
        .expect("deliveries");
    assert_eq!(deliveries, 0);
    let events: i64 = sqlx::query_scalar("SELECT count(*) FROM notification_event")
        .fetch_one(&db.pool)
        .await
        .expect("events");
    assert_eq!(
        events, 1,
        "the event linked to a surviving delivery must remain"
    );

    // A cleanup retry is a no-op and an invalid policy is rejected before any
    // mutation.
    let again = operations::prune_operational_history(&db.pool, now)
        .await
        .expect("idempotent retention");
    assert_eq!(again.total(), 0);
    let invalid = operations::RetentionPolicy {
        terminal_job_days: 0,
        ..operations::RetentionPolicy::default()
    };
    assert!(matches!(
        operations::prune_operational_history_with(&db.pool, now, invalid).await,
        Err(StoreError::InvalidInput(_))
    ));

    db.cleanup().await;
}

/// Generate a fresh non-typed public identifier for test-only rows whose kind is
/// not part of the domain surface.
fn fresh_uuid() -> Uuid {
    PublicId::<melodee_domain::kind::Job>::generate().as_uuid()
}

#[tokio::test]
async fn contact_retirement_is_last_path_safe_and_invalidates_pending_links() {
    use melodee_api::auth::AccountId;
    use melodee_api::auth::magic_link::{self, MagicLinkError, MagicLinkPolicy, RetireError};
    use melodee_domain::public_id::kind;

    let db = TestDb::create().await;
    let account_public = PublicId::<kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account_public, "Retirement Tester")
        .await
        .expect("account");
    let account = AccountId::from_public(account_public);
    let now = Timestamp::from_millis(1_700_000_000_000);
    let policy = MagicLinkPolicy::reference();

    let first = magic_link::add_contact(&db.pool, account, "retire-one@example.test", true, now)
        .await
        .expect("first contact");
    // The only verified path cannot be retired.
    assert!(matches!(
        magic_link::retire_contact(&db.pool, account, first, now).await,
        Err(RetireError::LastUsablePath)
    ));
    let second = magic_link::add_contact(&db.pool, account, "retire-two@example.test", true, now)
        .await
        .expect("second contact");

    // Pending one-time links exist before retirement.
    let (_, sign_in_token, _) =
        magic_link::request_sign_in(&db.pool, "retire-one@example.test", None, &policy, now)
            .await
            .expect("sign-in request")
            .expect("sign-in link");
    let (_, recovery_token, _) =
        magic_link::request_recovery(&db.pool, "retire-one@example.test", None, &policy, now)
            .await
            .expect("recovery request")
            .expect("recovery link");

    magic_link::retire_contact(&db.pool, account, first, now)
        .await
        .expect("retire first contact");

    // Every pending link for the retired contact stops working.
    assert!(matches!(
        magic_link::confirm_sign_in(&db.pool, &sign_in_token, None, now).await,
        Err(MagicLinkError::Unauthorized)
    ));
    assert!(matches!(
        magic_link::confirm_recovery(&db.pool, &recovery_token, None, now).await,
        Err(MagicLinkError::Unauthorized)
    ));
    // No new links are issued for a retired contact.
    assert!(
        magic_link::request_sign_in(&db.pool, "retire-one@example.test", None, &policy, now)
            .await
            .expect("retired sign-in request")
            .is_none()
    );
    assert!(
        magic_link::request_recovery(&db.pool, "retire-one@example.test", None, &policy, now)
            .await
            .expect("retired recovery request")
            .is_none()
    );
    // The active contact list hides the retired row but keeps the row for audit.
    let listed = magic_link::contacts(&db.pool, account)
        .await
        .expect("contacts");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].public_id, second);
    let retired: Option<(bool,)> =
        sqlx::query_as("SELECT retired_at IS NOT NULL FROM auth_contact WHERE public_id = $1")
            .bind(first.as_uuid())
            .fetch_optional(&db.pool)
            .await
            .expect("retired row");
    assert_eq!(retired, Some((true,)));
    let pending: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth_magic_link l JOIN auth_contact c ON c.id = l.contact_id \
         WHERE c.public_id = $1 AND l.consumed_at IS NULL",
    )
    .bind(first.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("pending links");
    assert_eq!(pending, 0, "retirement consumes every pending link");

    // Re-enrolling the same address revives the owning row and requires a fresh
    // verification; another account can never claim it.
    let revived = magic_link::ensure_contact(&db.pool, account, "retire-one@example.test", now)
        .await
        .expect("revive contact");
    assert_eq!(revived.public_id, first);
    assert!(!revived.verified);

    // Another account and an unknown id are both NotFound for retirement.
    let other_public = PublicId::<kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, other_public, "Other Tester")
        .await
        .expect("other account");
    assert!(matches!(
        magic_link::retire_contact(&db.pool, AccountId::from_public(other_public), second, now)
            .await,
        Err(RetireError::NotFound)
    ));
    assert!(matches!(
        magic_link::retire_contact(
            &db.pool,
            account,
            PublicId::<kind::Account>::generate(),
            now
        )
        .await,
        Err(RetireError::NotFound)
    ));

    db.cleanup().await;
}

#[tokio::test]
async fn retired_contacts_are_excluded_from_paths_admin_counts_and_bootstrap() {
    use melodee_api::auth::AccountId;
    use melodee_api::auth::linking::{self, LinkError};
    use melodee_api::auth::magic_link;
    use melodee_api::store::{accounts as accounts_store, bootstrap as bootstrap_store};
    use melodee_domain::public_id::kind;

    let db = TestDb::create().await;
    let account_public = PublicId::<kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account_public, "Retired Path Tester")
        .await
        .expect("account");
    let account = AccountId::from_public(account_public);
    let now = Timestamp::from_millis(1_700_000_000_000);

    let contact =
        magic_link::add_contact(&db.pool, account, "retired-path@example.test", true, now)
            .await
            .expect("contact");
    let identity = linking::link_verified(
        &db.pool,
        account,
        "google",
        "https://accounts.google.com",
        "retired-path-subject",
        now,
    )
    .await
    .expect("identity");
    assert_eq!(
        linking::usable_paths(&db.pool, account)
            .await
            .expect("paths"),
        2
    );

    magic_link::retire_contact(&db.pool, account, contact, now)
        .await
        .expect("retire contact");
    assert_eq!(
        linking::usable_paths(&db.pool, account)
            .await
            .expect("paths"),
        1,
        "a retired verified contact is not a usable path"
    );
    let summary = accounts_store::detail(&db.pool, account_public)
        .await
        .expect("summary")
        .expect("account");
    assert_eq!(
        summary.verified_contacts, 0,
        "admin account views must not count retired contacts"
    );

    // The sole remaining identity cannot be unlinked: counting the retired
    // contact would have allowed this and stranded the account.
    assert!(matches!(
        linking::unlink(&db.pool, account, identity.public_id, now).await,
        Err(LinkError::LastUsablePath)
    ));
    assert_eq!(
        linking::usable_paths(&db.pool, account)
            .await
            .expect("paths"),
        1
    );
    assert!(
        bootstrap_store::has_verified_sign_in_path(&db.pool)
            .await
            .expect("bootstrap path"),
        "the surviving identity is a durable sign-in path"
    );

    db.cleanup().await;
}

#[tokio::test]
async fn device_attempt_budget_is_atomic_under_concurrency() {
    use melodee_api::auth::AccountId;
    use melodee_api::auth::device::{self, DeviceError};
    use melodee_domain::public_id::kind;

    let db = TestDb::create().await;
    let account_public = PublicId::<kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account_public, "Device Budget Tester")
        .await
        .expect("account");
    let account = AccountId::from_public(account_public);
    let now = Timestamp::from_millis(1_700_000_000_000);
    let barrier = std::sync::Arc::new(tokio::sync::Barrier::new(25));
    let mut handles = Vec::new();
    for _ in 0..25 {
        let pool = db.pool.clone();
        let barrier = std::sync::Arc::clone(&barrier);
        handles.push(tokio::spawn(async move {
            barrier.wait().await;
            device::reserve_attempt(&pool, account, now).await
        }));
    }
    let mut admitted = 0_u32;
    let mut limited = 0_u32;
    for handle in handles {
        match handle.await.expect("task") {
            Ok(()) => admitted += 1,
            Err(DeviceError::RateLimited) => limited += 1,
            Err(other) => panic!("unexpected device budget error: {other:?}"),
        }
    }
    assert_eq!(admitted, 10, "the configured budget is exactly ten");
    assert_eq!(limited, 15, "concurrent callers cannot exceed the budget");

    db.cleanup().await;
}

#[tokio::test]
async fn concurrent_method_removal_cannot_remove_every_usable_path() {
    use melodee_api::auth::AccountId;
    use melodee_api::auth::linking::{self, LinkError};
    use melodee_api::auth::magic_link::{self, RetireError};
    use melodee_domain::public_id::kind;

    let db = TestDb::create().await;
    let account_public = PublicId::<kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account_public, "Concurrent Removal Tester")
        .await
        .expect("account");
    let account = AccountId::from_public(account_public);
    let now = Timestamp::from_millis(1_700_000_000_000);
    let contact = magic_link::add_contact(&db.pool, account, "race-remove@example.test", true, now)
        .await
        .expect("contact");
    let identity = linking::link_verified(
        &db.pool,
        account,
        "google",
        "https://accounts.google.com",
        "race-remove-subject",
        now,
    )
    .await
    .expect("identity");
    assert_eq!(
        linking::usable_paths(&db.pool, account)
            .await
            .expect("paths"),
        2
    );

    let (retired, unlinked) = tokio::join!(
        magic_link::retire_contact(&db.pool, account, contact, now),
        linking::unlink(&db.pool, account, identity.public_id, now),
    );
    let successes = usize::from(retired.is_ok()) + usize::from(unlinked.is_ok());
    assert_eq!(
        successes, 1,
        "exactly one of two concurrent removals may consume the last usable path"
    );
    assert!(matches!(retired, Ok(()) | Err(RetireError::LastUsablePath)));
    assert!(matches!(unlinked, Ok(()) | Err(LinkError::LastUsablePath)));
    assert_eq!(
        linking::usable_paths(&db.pool, account)
            .await
            .expect("paths"),
        1,
        "one usable authentication path remains"
    );

    db.cleanup().await;
}

#[tokio::test]
async fn bootstrap_ignores_retired_contacts_as_durable_authentication() {
    use melodee_api::auth::AccountId;
    use melodee_api::auth::magic_link;
    use melodee_api::store::bootstrap as bootstrap_store;
    use melodee_domain::public_id::kind;

    let db = TestDb::create().await;
    let account_public = PublicId::<kind::Account>::generate();
    favorites_store::ensure_account(&db.pool, account_public, "Bootstrap Tester")
        .await
        .expect("account");
    let account = AccountId::from_public(account_public);
    let now = Timestamp::from_millis(1_700_000_000_000);
    let contact = magic_link::add_contact(&db.pool, account, "bootstrap@example.test", true, now)
        .await
        .expect("contact");
    // Simulate a contact retired by an earlier failed flow: it must not be read
    // as proof of durable authentication readiness.
    sqlx::query("UPDATE auth_contact SET retired_at = now() WHERE public_id = $1")
        .bind(contact.as_uuid())
        .execute(&db.pool)
        .await
        .expect("retire");
    assert!(
        !bootstrap_store::has_verified_sign_in_path(&db.pool)
            .await
            .expect("bootstrap path"),
        "a retired contact is not a durable sign-in path"
    );

    db.cleanup().await;
}

#[tokio::test]
async fn mail_delivery_state_is_bounded_redacted_and_stale_aware() {
    use melodee_api::auth::mail_delivery::{self, STALE_AFTER_MS};

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);

    // Fresh database: configured but no delivery observed yet.
    let initial = mail_delivery::health(&db.pool, true, now)
        .await
        .expect("initial health");
    assert_eq!(initial.state, "unknown");
    assert!(!initial.degraded);
    assert!(!initial.stale);

    mail_delivery::record_failure(&db.pool, "mail.timeout", "sign_in", now)
        .await
        .expect("failure");
    let degraded = mail_delivery::health(&db.pool, true, now)
        .await
        .expect("degraded health");
    assert_eq!(degraded.state, "degraded");
    assert!(degraded.degraded);
    assert!(!degraded.stale);
    assert_eq!(
        degraded.last_failure_reason.as_deref(),
        Some("mail.timeout")
    );
    assert_eq!(degraded.last_failure_operation.as_deref(), Some("sign_in"));
    assert_eq!(degraded.last_success_at_ms, None);

    // A failure older than the threshold is identifiable as stale.
    let later = Timestamp::from_millis(1_700_000_000_000 + STALE_AFTER_MS + 1);
    let stale = mail_delivery::health(&db.pool, true, later)
        .await
        .expect("stale health");
    assert!(stale.degraded && stale.stale);

    // A successful delivery clears the degraded comparison and records a success.
    mail_delivery::record_success(&db.pool, later)
        .await
        .expect("success");
    let recovered = mail_delivery::health(&db.pool, true, later)
        .await
        .expect("recovered health");
    assert_eq!(recovered.state, "healthy");
    assert!(!recovered.degraded);
    assert!(!recovered.stale);
    assert_eq!(
        recovered.last_success_at_ms,
        Some(i64::try_from(later.as_millis()).expect("epoch millis fit in i64"))
    );

    // Arbitrary caller detail is reduced to a bounded known-shape code, and a
    // single state row bounds storage.
    mail_delivery::record_failure(
        &db.pool,
        "recipient listener@example.test",
        "bogus usage",
        later,
    )
    .await
    .expect("sanitized failure");
    let sanitized = mail_delivery::health(&db.pool, true, later)
        .await
        .expect("sanitized health");
    assert_eq!(
        sanitized.last_failure_reason.as_deref(),
        Some("mail.failed"),
        "reason must be a bounded code, never caller detail or an address"
    );
    assert_eq!(
        sanitized.last_failure_operation.as_deref(),
        Some("delivery")
    );
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM auth_mail_delivery_state")
        .fetch_one(&db.pool)
        .await
        .expect("state rows");
    assert_eq!(rows, 1, "delivery state is a single bounded row");
    let stored: (Option<String>,) =
        sqlx::query_as("SELECT last_failure_reason FROM auth_mail_delivery_state")
            .fetch_one(&db.pool)
            .await
            .expect("stored reason");
    assert!(!stored.0.as_deref().unwrap_or_default().contains('@'));

    // Without configured delivery the state reports unconfigured, not degraded.
    let unconfigured = mail_delivery::health(&db.pool, false, later)
        .await
        .expect("unconfigured health");
    assert_eq!(unconfigured.state, "unconfigured");
    assert!(!unconfigured.configured);

    db.cleanup().await;
}

async fn seed_export_rows(
    db: &TestDb,
    count: i64,
) -> (PublicId<melodee_domain::kind::Account>, i64) {
    use melodee_domain::kind::Account;
    let account = PublicId::<Account>::generate();
    let account_key = match favorites_store::ensure_account(&db.pool, account, "Stream Export")
        .await
        .expect("account")
    {
        RecordOutcome::Recorded(id) => id,
        RecordOutcome::AlreadyRecorded(_) => panic!("new account"),
    };
    sqlx::query(
        "INSERT INTO track (public_id, title, title_key) \
         SELECT gen_random_uuid(), 'Bulk Track ' || g, 'bulk track ' || g \
         FROM generate_series(1, $1) g",
    )
    .bind(count)
    .execute(&db.pool)
    .await
    .expect("tracks");
    sqlx::query(
        "INSERT INTO track_favorite (account_id, track_id, source) \
         SELECT $1, id, 'stream-test' FROM track ORDER BY id",
    )
    .bind(account_key)
    .execute(&db.pool)
    .await
    .expect("favorites");
    (account, account_key)
}

async fn collect_export(db: &TestDb, account: PublicId<melodee_domain::kind::Account>) -> Vec<u8> {
    let (tx, mut rx) = mpsc::channel(4);
    let pool = db.pool.clone();
    let handle = tokio::spawn(async move {
        portability::stream_export(
            &pool,
            account.as_uuid(),
            "stream-test",
            Timestamp::from_millis(1_700_000_000_000),
            tx,
        )
        .await
    });
    let mut body = Vec::new();
    while let Some(item) = rx.recv().await {
        body.extend(item.expect("chunk"));
    }
    handle.await.expect("task").expect("export");
    body
}

fn assert_stream_document(body: &[u8], expected_rows: usize) {
    use sha2::{Digest, Sha256};
    let text = std::str::from_utf8(body).expect("utf8");
    let value: serde_json::Value = serde_json::from_str(text).expect("json");
    assert_eq!(
        value["document"]["favorites"]
            .as_array()
            .expect("favorites")
            .len(),
        expected_rows
    );
    let digest = value["digest"].as_str().expect("digest");
    assert_eq!(digest.len(), 64);
    let prefix = "{\"document\":";
    let suffix = ",\"digest\":\"";
    assert!(text.starts_with(prefix));
    let end = text.rfind(suffix).expect("digest suffix");
    let document = &body[prefix.len()..end];
    let mut hasher = Sha256::new();
    hasher.update(document);
    let mut hex = String::new();
    for byte in hasher.finalize() {
        use core::fmt::Write;
        let _ = write!(hex, "{byte:02x}");
    }
    assert_eq!(
        hex, digest,
        "digest covers exactly the streamed document bytes"
    );
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn streamed_export_supports_more_than_two_hundred_thousand_rows() {
    let db = TestDb::create().await;
    let (account, _) = seed_export_rows(&db, 200_001).await;
    let body = collect_export(&db, account).await;
    assert_stream_document(&body, 200_001);
    db.cleanup().await;
}

#[tokio::test]
#[ignore = "550K-row scale qualification; run explicitly"]
async fn streamed_export_supports_five_hundred_fifty_thousand_rows() {
    let db = TestDb::create().await;
    let (account, _) = seed_export_rows(&db, 550_000).await;
    let body = collect_export(&db, account).await;
    assert_stream_document(&body, 550_000);
    db.cleanup().await;
}

#[tokio::test]
async fn streamed_export_disconnect_releases_the_transaction_and_connection() {
    let db = TestDb::create().await;
    let (account, _) = seed_export_rows(&db, 20_000).await;
    let (tx, mut rx) = mpsc::channel(1);
    let pool = db.pool.clone();
    let handle = tokio::spawn(async move {
        portability::stream_export(
            &pool,
            account.as_uuid(),
            "stream-test",
            Timestamp::from_millis(1_700_000_000_000),
            tx,
        )
        .await
    });
    let first = rx.recv().await.expect("first chunk");
    assert!(first.is_ok());
    drop(rx);
    let result = handle.await.expect("task");
    assert!(
        result.is_err(),
        "producer must fail when the client goes away"
    );
    let one: (i32,) = sqlx::query_as("SELECT 1")
        .fetch_one(&db.pool)
        .await
        .expect("pool usable");
    assert_eq!(one.0, 1);
    db.cleanup().await;
}

#[tokio::test]
async fn stale_reviews_with_missing_sources_are_reaped_not_resolved() {
    // ADR-0083: a review whose source path no longer exists can never be
    // resolved, so it is closed as rejected with an audit note. Fresh reviews and
    // reviews whose evidence still exists are untouched.
    use melodee_api::store::review as review_store;

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let operation = OperationId::generate();
    reporting::create_operation(
        &db.pool,
        &NewOperation {
            operation,
            kind: "ingest",
            source_namespace: "test",
            generation: SourceGeneration::first(),
            discovered_at: now,
        },
    )
    .await
    .expect("operation");

    let make = |subject: &'static str, path: &'static str| review_store::NewReview {
        operation,
        generation: SourceGeneration::first(),
        subject,
        source_path: Some(path),
        reason_code: "source.incomplete",
        missing_fields: &["release_year"],
    };

    review_store::record_review(&db.pool, &make("gone", "/nonexistent/inbound/gone.flac"))
        .await
        .expect("gone review");
    review_store::record_review(&db.pool, &make("fresh", "/nonexistent/inbound/fresh.flac"))
        .await
        .expect("fresh review");

    // Age the first review past the threshold; leave the second recent.
    sqlx::query("UPDATE ingestion_review SET created_at = now() - interval '30 days' WHERE subject = 'gone'")
        .execute(&db.pool)
        .await
        .expect("backdate");

    let candidates =
        review_store::reaper_candidates(&db.pool, review_store::REAP_MIN_AGE_DAYS, 100)
            .await
            .expect("candidates");
    assert_eq!(
        candidates,
        vec!["/nonexistent/inbound/gone.flac".to_owned()],
        "only aged reviews are candidates"
    );

    let reaped = review_store::reap_unresolvable(
        &db.pool,
        &["/nonexistent/inbound/gone.flac"],
        "source no longer exists; closed automatically",
    )
    .await
    .expect("reap");
    assert_eq!(reaped, 1);

    let states: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT subject, state, resolution_note FROM ingestion_review ORDER BY subject",
    )
    .fetch_all(&db.pool)
    .await
    .expect("states");
    let fresh_row = states
        .iter()
        .find(|(subject, _, _)| subject == "fresh")
        .expect("fresh row");
    assert_eq!(fresh_row.1, "open", "a recent review stays open");
    let gone_row = states
        .iter()
        .find(|(subject, _, _)| subject == "gone")
        .expect("gone row");
    assert_eq!(
        gone_row.1, "rejected",
        "the vanished-evidence review is closed"
    );
    assert!(
        gone_row
            .2
            .as_deref()
            .unwrap_or_default()
            .contains("no longer exists"),
        "the closure reason is recorded"
    );

    db.cleanup().await;
}

#[tokio::test]
async fn close_reviews_for_source_closes_every_open_case_and_retains_history() {
    // ADR-0089 close-on-success primitive: a successful ingest closes every open
    // review for the source — as `rejected` with a note, never `resolved`, which
    // stays reserved for an operator decision — retains the rows as history and
    // leaves unrelated sources untouched.
    use melodee_api::store::review as review_store;

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let source = "incoming/Album [1]/[2020] Album";

    // Two operations each open a distinct subject case for the SAME source
    // path (identical subject/reason cases are deduplicated by ADR-0094).
    for subject in ["stale case a", "stale case b"] {
        let operation = OperationId::generate();
        reporting::create_operation(
            &db.pool,
            &NewOperation {
                operation,
                kind: "ingest",
                source_namespace: "test",
                generation: SourceGeneration::first(),
                discovered_at: now,
            },
        )
        .await
        .expect("operation");
        review_store::record_review(
            &db.pool,
            &review_store::NewReview {
                operation,
                generation: SourceGeneration::first(),
                subject,
                source_path: Some(source),
                reason_code: "source.incomplete",
                missing_fields: &["release_year"],
            },
        )
        .await
        .expect("review");
    }
    // A review for a DIFFERENT source must stay open.
    let other = OperationId::generate();
    reporting::create_operation(
        &db.pool,
        &NewOperation {
            operation: other,
            kind: "ingest",
            source_namespace: "test",
            generation: SourceGeneration::first(),
            discovered_at: now,
        },
    )
    .await
    .expect("operation");
    review_store::record_review(
        &db.pool,
        &review_store::NewReview {
            operation: other,
            generation: SourceGeneration::first(),
            subject: "other",
            source_path: Some("incoming/Other [2]/[2021] Other"),
            reason_code: "source.incomplete",
            missing_fields: &["release_year"],
        },
    )
    .await
    .expect("other review");

    let closed = review_store::close_reviews_for_source(
        &db.pool,
        source,
        "release ingested successfully; review closed automatically (ADR-0089)",
    )
    .await
    .expect("close");
    assert_eq!(closed, 2, "both open cases for the source are closed");

    let rows: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT subject, state, resolution_note FROM ingestion_review ORDER BY subject",
    )
    .fetch_all(&db.pool)
    .await
    .expect("rows");
    assert_eq!(
        rows.len(),
        3,
        "closed rows are retained as history, never deleted"
    );
    for (subject, state, note) in &rows {
        if subject == "other" {
            assert_eq!(state, "open", "an unrelated source stays open");
        } else {
            assert_eq!(
                state, "rejected",
                "the healed case is closed as rejected, not resolved"
            );
            assert!(
                note.as_deref().unwrap_or_default().contains("ADR-0089"),
                "the closure reason is recorded"
            );
        }
    }

    db.cleanup().await;
}

#[allow(clippy::too_many_lines)] // one end-to-end reconciliation state fixture
#[tokio::test]
async fn review_reconciliation_state_drives_candidates_backoff_dedup_and_supersede() {
    // ADR-0089 reconciliation state: candidates dedupe to one row per source and
    // are due when fresh; recording an attempt stores the signature and the
    // backoff count (reset on a signature change, accumulated otherwise) and puts
    // the source on backoff; supersede keeps only the newest open case.
    use melodee_api::store::review as review_store;

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let source = "incoming/Album [1]/[2020] Album";

    // Two open reviews for the SAME source plus one for another source.
    for subject in ["case a", "case b"] {
        let operation = OperationId::generate();
        reporting::create_operation(
            &db.pool,
            &NewOperation {
                operation,
                kind: "ingest",
                source_namespace: "test",
                generation: SourceGeneration::first(),
                discovered_at: now,
            },
        )
        .await
        .expect("operation");
        review_store::record_review(
            &db.pool,
            &review_store::NewReview {
                operation,
                generation: SourceGeneration::first(),
                subject,
                source_path: Some(source),
                reason_code: "source.incomplete",
                missing_fields: &["release_year"],
            },
        )
        .await
        .expect("review");
    }
    let other = OperationId::generate();
    reporting::create_operation(
        &db.pool,
        &NewOperation {
            operation: other,
            kind: "ingest",
            source_namespace: "test",
            generation: SourceGeneration::first(),
            discovered_at: now,
        },
    )
    .await
    .expect("operation");
    review_store::record_review(
        &db.pool,
        &review_store::NewReview {
            operation: other,
            generation: SourceGeneration::first(),
            subject: "other",
            source_path: Some("incoming/Other [2]/[2021] Other"),
            reason_code: "source.incomplete",
            missing_fields: &["release_year"],
        },
    )
    .await
    .expect("other review");

    // Fresh sources are candidates, due immediately, one per distinct source.
    let candidates = review_store::reconciliation_candidates(&db.pool, 100)
        .await
        .expect("candidates");
    assert_eq!(
        candidates.len(),
        2,
        "one candidate per distinct source path"
    );
    assert!(
        candidates.iter().all(|candidate| candidate.due),
        "fresh sources are due"
    );
    assert!(
        candidates
            .iter()
            .all(|candidate| candidate.last_signature.is_none()),
        "no signature recorded yet"
    );

    // An unchanged attempt accumulates the backoff count; a change resets it.
    review_store::record_reconciliation_attempt(&db.pool, source, "sig-1", true)
        .await
        .expect("attempt");
    review_store::record_reconciliation_attempt(&db.pool, source, "sig-1", false)
        .await
        .expect("attempt");
    let (count, signature): (i32, Option<String>) = sqlx::query_as(
        "SELECT reevaluation_count, last_signature FROM review_reconciliation_state \
         WHERE source_path = $1",
    )
    .bind(source)
    .fetch_one(&db.pool)
    .await
    .expect("state");
    assert_eq!(count, 2, "unchanged attempts accumulate");
    assert_eq!(signature.as_deref(), Some("sig-1"));

    review_store::record_reconciliation_attempt(&db.pool, source, "sig-2", true)
        .await
        .expect("attempt");
    let (count, signature): (i32, Option<String>) = sqlx::query_as(
        "SELECT reevaluation_count, last_signature FROM review_reconciliation_state \
         WHERE source_path = $1",
    )
    .bind(source)
    .fetch_one(&db.pool)
    .await
    .expect("state");
    assert_eq!(count, 1, "a signature change resets the backoff count");
    assert_eq!(signature.as_deref(), Some("sig-2"));

    // A recent attempt puts the source on backoff; the fresh source stays due.
    let candidates = review_store::reconciliation_candidates(&db.pool, 100)
        .await
        .expect("candidates");
    let source_candidate = candidates
        .iter()
        .find(|candidate| candidate.source_path == source)
        .expect("source candidate");
    assert!(
        !source_candidate.due,
        "a recent attempt puts the source on backoff"
    );
    assert_eq!(
        source_candidate.last_signature.as_deref(),
        Some("sig-2"),
        "the candidate carries the recorded signature for change detection"
    );

    // Supersede keeps only the newest open case for the source.
    let superseded = review_store::supersede_older_reviews_for_source(
        &db.pool,
        source,
        "superseded by ADR-0089 re-evaluation",
    )
    .await
    .expect("supersede");
    assert_eq!(superseded, 1, "the older duplicate is closed");
    let (open_for_source,): (i64,) = sqlx::query_as(
        "SELECT count(*)::bigint FROM ingestion_review \
         WHERE state = 'open' AND source_path = $1",
    )
    .bind(source)
    .fetch_one(&db.pool)
    .await
    .expect("open count");
    assert_eq!(
        open_for_source, 1,
        "exactly one open case remains for the source"
    );

    db.cleanup().await;
}

#[tokio::test]
async fn review_reconciliation_skips_missing_sources_and_active_ingest_jobs() {
    use melodee_api::store::review as review_store;

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let missing = "complete/Missing [1]/[2020] Missing";
    let active = "complete/Active [2]/[2021] Active";
    for (source, subject) in [(missing, "missing case"), (active, "active case")] {
        let operation = OperationId::generate();
        reporting::create_operation(
            &db.pool,
            &NewOperation {
                operation,
                kind: "ingest",
                source_namespace: "test",
                generation: SourceGeneration::first(),
                discovered_at: now,
            },
        )
        .await
        .expect("operation");
        review_store::record_review(
            &db.pool,
            &review_store::NewReview {
                operation,
                generation: SourceGeneration::first(),
                subject,
                source_path: Some(source),
                reason_code: "source.incomplete",
                missing_fields: &["release_year"],
            },
        )
        .await
        .expect("review");
    }

    // Missing source attempts are recorded on the same backoff state so they
    // cannot occupy the front of every bounded reconciliation batch forever.
    review_store::record_reconciliation_unresolved(&db.pool, missing)
        .await
        .expect("unresolved attempt");
    let (count, signature): (i32, Option<String>) = sqlx::query_as(
        "SELECT reevaluation_count, last_signature FROM review_reconciliation_state \
         WHERE source_path = $1",
    )
    .bind(missing)
    .fetch_one(&db.pool)
    .await
    .expect("unresolved state");
    assert_eq!(count, 1, "unresolved attempt starts the backoff counter");
    assert_eq!(
        signature, None,
        "no signature is recorded for a missing source"
    );
    let candidates = review_store::reconciliation_candidates(&db.pool, 100)
        .await
        .expect("candidates");
    let missing_candidate = candidates
        .iter()
        .find(|candidate| candidate.source_path == missing)
        .expect("missing source remains visible on backoff");
    assert!(!missing_candidate.due, "unresolved source is on backoff");
    assert_eq!(missing_candidate.last_signature, None);
    let active_candidate = candidates
        .iter()
        .find(|candidate| candidate.source_path == active)
        .expect("present source is due");
    assert!(active_candidate.due);

    // A queued/running ingest job removes the source from the candidate batch
    // (ADR-0089-C06), and it returns after the job reaches a terminal state.
    jobs_store::enqueue_with_argument(
        &db.pool,
        JobId::generate(),
        JobKind::Ingest,
        0,
        &[],
        now,
        &serde_json::json!({"action": "ingest", "sourcePath": active}).to_string(),
    )
    .await
    .expect("active ingest job");
    let candidates = review_store::reconciliation_candidates(&db.pool, 100)
        .await
        .expect("candidates with active job");
    assert!(
        candidates
            .iter()
            .all(|candidate| candidate.source_path != active),
        "a queued/running ingest job is not re-enqueued"
    );
    sqlx::query("UPDATE job SET state = 'failed' WHERE kind = 'ingest' AND state = 'queued'")
        .execute(&db.pool)
        .await
        .expect("finish active job");
    let candidates = review_store::reconciliation_candidates(&db.pool, 100)
        .await
        .expect("candidates after job");
    assert!(
        candidates
            .iter()
            .any(|candidate| candidate.source_path == active),
        "the source is eligible again after its job terminates"
    );

    db.cleanup().await;
}
