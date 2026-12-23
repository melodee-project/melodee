//! Drop-janitor suite: ADR-0067 C01–C12 verification (V01–V12).
//!
//! Requires a disposable PostgreSQL database (`MELODEE_TEST_DATABASE_URL`) and,
//! for the automatic-ingest receipt and artwork-harvest tests, real
//! `ffmpeg`/`ffprobe`. All media is generated synthetic sine tones and flat
//! colour images; no real library, NAS or production drop is touched.

use melodee_api::ingest::janitor::{self, JanitorPolicy};
use melodee_api::ingest::receipt::{self, ProcessingReceipt, ReceiptFile};
use melodee_api::job_handlers::{DropJanitorHandler, IngestHandler};
use melodee_api::jobs_runtime;
use melodee_api::storage::Volume;
use melodee_api::store::Database;
use melodee_api::store::auto_ingest;
use melodee_api::store::jobs;
use melodee_api::store::reporting::RecordOutcome;
use melodee_api::store::storage::{self as storage_store, NewVolume};
use melodee_domain::jobs::{JobId, JobKind};
use melodee_domain::public_id::PublicId;
use melodee_domain::reporting::Timestamp;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TestDb {
    name: String,
    admin: PgPool,
    pool: PgPool,
}

impl TestDb {
    async fn create() -> Self {
        let base = std::env::var("MELODEE_TEST_DATABASE_URL").expect(
            "MELODEE_TEST_DATABASE_URL must point at a disposable PostgreSQL database \
             (run `make test-database` or `scripts/dev-db.sh run --test drop_janitor`)",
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
            .connect_with(admin_options)
            .await
            .expect("connect to the harness database");
        sqlx::query(AssertSqlSafe(format!("CREATE DATABASE \"{unique}\"")))
            .execute(&admin)
            .await
            .expect("create isolated test database");
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect_with(options.database(&unique))
            .await
            .expect("connect to isolated test database");
        Database::from_pool(pool.clone())
            .apply_migrations()
            .await
            .expect("apply migrations");
        Self {
            name: unique,
            admin,
            pool,
        }
    }

    async fn cleanup(self) {
        self.pool.close().await;
        let drop = format!("DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)", self.name);
        let mut last_error = None;
        for attempt in 0..3 {
            match sqlx::query(AssertSqlSafe(drop.clone()))
                .execute(&self.admin)
                .await
            {
                Ok(_) => {
                    last_error = None;
                    break;
                }
                Err(error) => {
                    last_error = Some(error);
                    if attempt < 2 {
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    }
                }
            }
        }
        if let Some(error) = last_error {
            panic!("drop isolated test database: {error}");
        }
        self.admin.close().await;
    }
}

fn now() -> Timestamp {
    Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| {
                u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
            }),
    )
}

struct Space {
    root: PathBuf,
    volume: Volume,
    volume_id: i64,
}

impl Space {
    async fn create(db: &TestDb, tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "melodee-janitor-{tag}-{}-{}",
            std::process::id(),
            PublicId::<melodee_domain::public_id::kind::StorageVolume>::generate()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("library")).expect("fixture root");
        let volume =
            Volume::initialise(root.join("library"), PublicId::generate()).expect("volume");
        let mount = root.join("library").to_string_lossy().into_owned();
        let volume_id = match storage_store::register_volume(
            &db.pool,
            &NewVolume {
                public_id: volume.public_id(),
                name: "janitor-test",
                kind: "local",
                mount_path: &mount,
                identity_marker: ".melodee-volume",
                filesystem_device: Some("8:1"),
            },
        )
        .await
        .expect("register volume")
        {
            RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
        };
        std::fs::create_dir_all(root.join("inbound/incoming")).expect("drop");
        Self {
            root,
            volume,
            volume_id,
        }
    }

    fn drop_path(&self) -> PathBuf {
        self.root.join("inbound/incoming")
    }

    fn write(&self, relative: &str, bytes: &[u8]) -> PathBuf {
        let path = self.drop_path().join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("parent");
        }
        std::fs::write(&path, bytes).expect("write");
        path
    }

    fn volume_text(&self) -> String {
        self.volume.public_id().to_hyphenated()
    }
}

impl Drop for Space {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn test_policy(enforce: bool) -> JanitorPolicy {
    let mut policy = JanitorPolicy::report_only();
    policy.enforce = enforce;
    // Age settling is not the subject of these tests; quiescence still requires
    // the signature to have been observed by the previous janitor report.
    policy.settle_ms = 0;
    policy
}

fn write_receipt(directory: &Path, files: Vec<ReceiptFile>) {
    let signature = melodee_api::job_handlers::auto_ingest_signature(directory).expect("signature");
    let mut visited = 0_usize;
    let subtree_signature = janitor::subtree_signature(
        directory,
        0,
        janitor::DEFAULT_MAX_DEPTH,
        &mut visited,
        100_000,
    )
    .expect("subtree signature");
    let receipt = ProcessingReceipt {
        schema_version: receipt::RECEIPT_SCHEMA_VERSION,
        signature,
        subtree_signature,
        job_id: JobId::generate().public_id().to_hyphenated(),
        source_path: "incoming".to_owned(),
        drop_directory: "incoming".to_owned(),
        processed_at_ms: now().as_millis(),
        melodee_version: env!("CARGO_PKG_VERSION").to_owned(),
        files,
    };
    receipt::write(directory, &receipt).expect("receipt");
}

/// Insert one committed catalog asset and return its Track, Release and Artist.
async fn insert_asset(
    db: &TestDb,
    space: &Space,
    digest: &str,
) -> (sqlx::types::Uuid, sqlx::types::Uuid, sqlx::types::Uuid) {
    let artist_public = PublicId::<melodee_domain::public_id::kind::Artist>::generate().as_uuid();
    let release_public = PublicId::<melodee_domain::public_id::kind::Release>::generate().as_uuid();
    let track_public = PublicId::<melodee_domain::public_id::kind::Track>::generate().as_uuid();
    let artist: i64 = sqlx::query_scalar(
        "INSERT INTO artist (public_id, kind, display_name, name_key) \
         VALUES ($1, 'group', 'Janitor Artist', 'janitor artist') RETURNING id",
    )
    .bind(artist_public)
    .fetch_one(&db.pool)
    .await
    .expect("artist");
    let release: i64 = sqlx::query_scalar(
        "INSERT INTO release \
         (public_id, title, title_key, release_kind, classification, main_artist_id, original_year) \
         VALUES ($1, 'Janitor Album', 'janitor album', 'real', 'studio', $2, 2024) RETURNING id",
    )
    .bind(release_public)
    .bind(artist)
    .fetch_one(&db.pool)
    .await
    .expect("release");
    let track: i64 = sqlx::query_scalar(
        "INSERT INTO track (public_id, title, title_key) \
         VALUES ($1, 'Janitor Track', 'janitor track') RETURNING id",
    )
    .bind(track_public)
    .fetch_one(&db.pool)
    .await
    .expect("track");
    sqlx::query(
        "INSERT INTO release_membership (public_id, release_id, track_id, position) \
         VALUES (gen_random_uuid(), $1, $2, 1)",
    )
    .bind(release)
    .bind(track)
    .execute(&db.pool)
    .await
    .expect("membership");
    sqlx::query(
        "INSERT INTO media_asset \
         (public_id, track_id, digest_algorithm, content_digest, byte_size, media_format) \
         VALUES (gen_random_uuid(), $1, 'sha256', $2, 128, 'flac')",
    )
    .bind(track)
    .bind(digest)
    .execute(&db.pool)
    .await
    .expect("asset");
    let _ = space;
    (track_public, release_public, artist_public)
}

async fn run_janitor(
    db: &TestDb,
    space: &Space,
    policy: JanitorPolicy,
    enforce: bool,
) -> (JobId, JanitorReport) {
    let payload = serde_json::json!({
        "action": "dropJanitor",
        "volume": space.volume_text(),
        "dropDirectory": "incoming",
        "enforce": enforce,
    });
    run_janitor_payload(db, &space.volume_text(), payload, None, policy).await
}

/// Run one janitor attempt from an explicit payload, optionally linked to a
/// schedule occurrence so the handler sees the seeded-schedule shape.
async fn run_janitor_payload(
    db: &TestDb,
    volume: &str,
    payload: serde_json::Value,
    schedule_id: Option<i64>,
    policy: JanitorPolicy,
) -> (JobId, JanitorReport) {
    let job = JobId::generate();
    jobs::enqueue_with_argument(
        &db.pool,
        job,
        JobKind::DropJanitor,
        0,
        &[],
        now(),
        &payload.to_string(),
    )
    .await
    .expect("enqueue janitor");
    if let Some(schedule_id) = schedule_id {
        let internal: i64 = sqlx::query_scalar("SELECT id FROM job WHERE public_id = $1")
            .bind(job.public_id().as_uuid())
            .fetch_one(&db.pool)
            .await
            .expect("janitor id");
        sqlx::query(
            "INSERT INTO job_schedule_occurrence (schedule_id, occurrence_at, job_id) \
             VALUES ($1, now(), $2)",
        )
        .bind(schedule_id)
        .bind(internal)
        .execute(&db.pool)
        .await
        .expect("janitor occurrence");
    }
    let report = jobs_runtime::run_once_kind(
        &db.pool,
        "janitor-test",
        &DropJanitorHandler::with_policy(policy),
        now(),
        60_000,
        JobKind::DropJanitor,
    )
    .await
    .expect("run janitor")
    .expect("janitor claimed");
    if report.state != "succeeded" {
        let failure: (Option<String>, Option<String>) =
            sqlx::query_as("SELECT failure_class, reason_code FROM job WHERE public_id = $1")
                .bind(report.job.public_id().as_uuid())
                .fetch_one(&db.pool)
                .await
                .expect("job failure row");
        panic!("janitor did not succeed: {report:?} failure={failure:?}");
    }
    let report = melodee_api::store::janitor::latest_report(&db.pool, volume)
        .await
        .expect("latest report")
        .expect("report snapshot");
    (job, report)
}

/// Insert a durable schedule with a caller-supplied payload.
async fn insert_schedule(db: &TestDb, kind: &str, payload: serde_json::Value) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO job_schedule \
         (public_id, kind, interval_ms, next_run_at, overlap_policy, payload_json, updated_by) \
         VALUES ($1, $2, 3600000, now(), 'coalesce', $3, 'test') RETURNING id",
    )
    .bind(JobId::generate().public_id().as_uuid())
    .bind(kind)
    .bind(payload.to_string())
    .fetch_one(&db.pool)
    .await
    .expect("schedule")
}

use janitor::JanitorReport;

fn entry<'a>(report: &'a JanitorReport, path: &str) -> &'a janitor::ReportEntry {
    report
        .entries
        .iter()
        .find(|entry| entry.path == path)
        .unwrap_or_else(|| panic!("report entry {path}; entries={:?}", report.entries))
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one classification matrix over a synthetic drop
async fn report_only_classifies_and_deletes_nothing() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "report-only").await;
    let digest = "a".repeat(64);
    let (track, _release, _artist) = insert_asset(&db, &space, &digest).await;

    // Case 1: valid receipt and a digest that resolves in the catalog.
    let processed = space.drop_path().join("Processed");
    std::fs::create_dir_all(&processed).expect("processed");
    std::fs::write(processed.join("01.flac"), b"audio").expect("audio");
    write_receipt(
        &processed,
        vec![ReceiptFile {
            path: "01.flac".to_owned(),
            digest: digest.clone(),
            size: 5,
            disposition: receipt::disposition_track(&track.to_string()),
        }],
    );

    // Case 2: a stale receipt.
    let stale = space.drop_path().join("Stale");
    std::fs::create_dir_all(&stale).expect("stale");
    std::fs::write(stale.join("01.flac"), b"audio").expect("audio");
    let mut stale_receipt = ProcessingReceipt {
        schema_version: receipt::RECEIPT_SCHEMA_VERSION,
        signature: "f".repeat(64),
        subtree_signature: "f".repeat(64),
        job_id: JobId::generate().public_id().to_hyphenated(),
        source_path: "incoming/Stale".to_owned(),
        drop_directory: "incoming".to_owned(),
        processed_at_ms: 1,
        melodee_version: "1.7.0".to_owned(),
        files: Vec::new(),
    };
    stale_receipt.signature = "f".repeat(64);
    receipt::write(&stale, &stale_receipt).expect("stale receipt");

    // Case 3: a corrupt receipt.
    let corrupt = space.drop_path().join("Corrupt");
    std::fs::create_dir_all(&corrupt).expect("corrupt");
    std::fs::write(corrupt.join(".melodee-processed.json"), b"{not json").expect("corrupt");

    // Case 5: an empty directory.
    std::fs::create_dir_all(space.drop_path().join("Empty")).expect("empty");
    // Case 7: report-only non-media.
    space.write("Docs/magazine.pdf", b"pdf");
    // Case 6: held-incomplete.
    space.write("Held/source.incomplete", b"incomplete");

    // First sighting: every directory is observed and its signature recorded.
    let (_first_job, first) = run_janitor(&db, &space, test_policy(false), false).await;
    assert!(!first.enforce);
    assert_eq!(first.entries.len(), 6, "{:?}", first.entries);
    for path in ["Processed", "Stale", "Corrupt", "Empty", "Docs", "Held"] {
        assert!(space.drop_path().join(path).is_dir(), "{path} disappeared");
    }
    // Report-only must never delete, even before quiescence is established.
    assert!(space.drop_path().join("Processed/01.flac").is_file());
    assert!(
        space
            .drop_path()
            .join("Processed/.melodee-processed.json")
            .is_file()
    );
    assert!(
        space
            .drop_path()
            .join("Stale/.melodee-processed.json")
            .is_file()
    );
    assert!(space.drop_path().join("Corrupt").is_dir());
    assert!(space.drop_path().join("Empty").is_dir());
    assert!(space.drop_path().join("Docs/magazine.pdf").is_file());
    assert!(space.drop_path().join("Held/source.incomplete").is_file());

    // Second run: the previous report makes every directory quiescent and the
    // dry-run report names exactly what enforce mode would do.
    let (_second_job, second) = run_janitor(&db, &space, test_policy(false), false).await;
    assert_eq!(
        entry(&second, "incoming/Processed").classification,
        "reclaim"
    );
    assert_eq!(entry(&second, "incoming/Processed").action, "would_reclaim");
    assert!(entry(&second, "incoming/Processed").quiescent);
    assert_eq!(
        entry(&second, "incoming/Stale").classification,
        "invalidate"
    );
    assert_eq!(entry(&second, "incoming/Stale").action, "would_invalidate");
    assert_eq!(
        entry(&second, "incoming/Corrupt").classification,
        "fail_closed"
    );
    assert_eq!(entry(&second, "incoming/Corrupt").action, "none");
    assert_eq!(entry(&second, "incoming/Empty").classification, "empty");
    assert_eq!(
        entry(&second, "incoming/Docs").classification,
        "report_only"
    );
    assert_eq!(
        entry(&second, "incoming/Held").classification,
        "held_incomplete"
    );
    // V12: report-only still deleted nothing.
    assert!(space.drop_path().join("Processed/01.flac").is_file());
    assert!(space.drop_path().join("Empty").is_dir());
    assert!(
        space
            .drop_path()
            .join("Stale/.melodee-processed.json")
            .is_file()
    );
    // The dry-run report is persisted as a bounded report snapshot.
    let (kind,): (String,) =
        sqlx::query_as("SELECT kind FROM report_snapshot WHERE kind = 'drop_janitor' LIMIT 1")
            .fetch_one(&db.pool)
            .await
            .expect("snapshot");
    assert_eq!(kind, "drop_janitor");

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one enforce matrix over a synthetic drop
async fn enforce_reclaims_only_verified_directories() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "enforce").await;
    let digest = "b".repeat(64);
    let (track, _release, _artist) = insert_asset(&db, &space, &digest).await;

    // Reclaimable processed directory with a sidecar.
    let processed = space.drop_path().join("Processed");
    std::fs::create_dir_all(&processed).expect("processed");
    std::fs::write(processed.join("01.flac"), b"audio").expect("audio");
    std::fs::write(processed.join("release.nfo"), b"nfo").expect("nfo");
    write_receipt(
        &processed,
        vec![
            ReceiptFile {
                path: "01.flac".to_owned(),
                digest: digest.clone(),
                size: 5,
                disposition: receipt::disposition_track(&track.to_string()),
            },
            ReceiptFile {
                path: "release.nfo".to_owned(),
                digest: "c".repeat(64),
                size: 3,
                disposition: receipt::disposition_sidecar(),
            },
        ],
    );

    // Stale receipt: invalidate, never delete.
    let stale = space.drop_path().join("Stale");
    std::fs::create_dir_all(&stale).expect("stale");
    std::fs::write(stale.join("01.flac"), b"audio").expect("audio");
    let stale_receipt = ProcessingReceipt {
        schema_version: receipt::RECEIPT_SCHEMA_VERSION,
        signature: "f".repeat(64),
        subtree_signature: "f".repeat(64),
        job_id: JobId::generate().public_id().to_hyphenated(),
        source_path: "incoming/Stale".to_owned(),
        drop_directory: "incoming".to_owned(),
        processed_at_ms: 1,
        melodee_version: "1.7.0".to_owned(),
        files: Vec::new(),
    };
    receipt::write(&stale, &stale_receipt).expect("stale receipt");

    // A valid receipt whose digest no longer resolves (hard-deleted catalog).
    let unresolved = space.drop_path().join("Unresolved");
    std::fs::create_dir_all(&unresolved).expect("unresolved");
    std::fs::write(unresolved.join("01.flac"), b"audio").expect("audio");
    write_receipt(
        &unresolved,
        vec![ReceiptFile {
            path: "01.flac".to_owned(),
            digest: "d".repeat(64),
            size: 5,
            disposition: receipt::disposition_track(&track.to_string()),
        }],
    );

    // Empty and protected directories.
    std::fs::create_dir_all(space.drop_path().join("Empty")).expect("empty");
    std::fs::create_dir_all(space.drop_path().join("Marker")).expect("marker");
    std::fs::write(space.drop_path().join("Marker/.melodee-volume"), b"volume").expect("marker");

    // A valid receipt but a visible symlink inside: fail closed.
    let symlinked = space.drop_path().join("Symlinked");
    std::fs::create_dir_all(&symlinked).expect("symlinked");
    std::fs::write(symlinked.join("01.flac"), b"audio").expect("audio");
    write_receipt(
        &symlinked,
        vec![ReceiptFile {
            path: "01.flac".to_owned(),
            digest: digest.clone(),
            size: 5,
            disposition: receipt::disposition_track(&track.to_string()),
        }],
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink("/etc/hostname", symlinked.join("link")).expect("symlink");

    // Observe, then enforce.
    let (_first_job, _first) = run_janitor(&db, &space, test_policy(false), false).await;
    let (_job, report) = run_janitor(&db, &space, test_policy(true), true).await;
    assert!(report.enforce);

    // Case 1: reclaimed through the guarded `.consumed` mechanism.
    assert!(
        !processed.exists(),
        "a verified processed directory is reclaimed: {:?}",
        entry(&report, "incoming/Processed")
    );
    // Case 2: invalidated, directory and audio retained.
    assert!(stale.join("01.flac").is_file());
    assert!(stale.join(".melodee-processed.invalid.json").is_file());
    assert!(!stale.join(".melodee-processed.json").exists());
    // Case 3: unresolved digest fails closed.
    assert!(unresolved.join("01.flac").is_file());
    assert_eq!(
        entry(&report, "incoming/Unresolved").classification,
        "fail_closed"
    );
    // Case 5: empty directory deleted; drop root never touched.
    assert!(!space.drop_path().join("Empty").exists());
    assert!(space.drop_path().is_dir(), "the drop root is never deleted");
    // Marker directory protected.
    assert!(space.drop_path().join("Marker/.melodee-volume").is_file());
    // Symlink directory fails closed.
    assert!(symlinked.join("01.flac").is_file());
    // The consumed area exists and the reclaim is idempotent on a recreated path.
    assert!(space.drop_path().join(".consumed").is_dir());
    std::fs::create_dir_all(space.drop_path().join("Empty")).expect("recreate");
    let (_third_job, _third) = run_janitor(&db, &space, test_policy(true), true).await;
    assert!(
        !space.drop_path().join("Empty").exists(),
        "a second reclaim of the same path is a no-op, not an error"
    );
    // C10: every run audits as ingest.janitor, including a summary row.
    let (audits,): (i64,) = sqlx::query_as(
        "SELECT count(*)::bigint FROM operations_audit WHERE action = 'ingest.janitor'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("audits");
    assert!(audits > 0, "no ingest.janitor audit rows");
    let (max_running,): (i32,) =
        sqlx::query_as("SELECT max_running FROM job_type_control WHERE kind = 'drop_janitor'")
            .fetch_one(&db.pool)
            .await
            .expect("control");
    assert_eq!(
        max_running, 1,
        "the janitor is limited to one running instance"
    );

    db.cleanup().await;
}

#[tokio::test]
async fn pending_video_provenance_report_only_and_queued_are_never_touched() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "held").await;
    space.write("Pending/01.flac", b"unprocessed");
    space.write("Pending/notes.nfo", b"sidecar");
    space.write("Video/movie.mkv", b"video");
    space.write("Held/source.incomplete", b"incomplete");
    space.write("Resume/album.resume", b"resume");
    space.write("Pdf/magazine.pdf", b"pdf");
    let queued = space.write("Queued/01.flac", b"queued");

    // A live ingest job references the directory and must block every action.
    let queued_job = JobId::generate();
    jobs::enqueue_with_argument(
        &db.pool,
        queued_job,
        JobKind::Ingest,
        0,
        &[],
        now(),
        &serde_json::json!({
            "action": "ingest",
            "volume": space.volume_text(),
            "sourcePath": "incoming/Queued",
            "generation": 1,
            "currentYear": 2026,
            "mainArtistKind": "group",
            "creditKind": "group",
        })
        .to_string(),
    )
    .await
    .expect("queued ingest");

    let (_first_job, _first) = run_janitor(&db, &space, test_policy(false), false).await;
    let (_job, report) = run_janitor(&db, &space, test_policy(true), true).await;

    assert_eq!(entry(&report, "incoming/Pending").classification, "pending");
    assert_eq!(entry(&report, "incoming/Pending").action, "none");
    assert_eq!(entry(&report, "incoming/Video").classification, "pending");
    assert_eq!(
        entry(&report, "incoming/Held").classification,
        "held_incomplete"
    );
    assert_eq!(
        entry(&report, "incoming/Resume").classification,
        "report_only"
    );
    assert_eq!(entry(&report, "incoming/Pdf").classification, "report_only");
    assert_eq!(
        entry(&report, "incoming/Queued").classification,
        "held_incomplete"
    );
    assert_eq!(
        entry(&report, "incoming/Queued").reason,
        "janitor.held.in_flight"
    );
    // Nothing was deleted; the sidecar in the pending release stayed put.
    for path in [
        "Pending/01.flac",
        "Pending/notes.nfo",
        "Video/movie.mkv",
        "Held/source.incomplete",
        "Resume/album.resume",
        "Pdf/magazine.pdf",
    ] {
        assert!(space.drop_path().join(path).is_file(), "{path} was touched");
    }
    assert!(queued.is_file());

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // two harvest/reclaim scenarios share one fixture
async fn harvest_attaches_artist_artwork_before_reclaim() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "harvest").await;
    let digest = "e".repeat(64);
    let (track, _release, artist) = insert_asset(&db, &space, &digest).await;

    let harvest_dir = space.drop_path().join("Harvest");
    std::fs::create_dir_all(&harvest_dir).expect("harvest");
    std::fs::write(harvest_dir.join("01.flac"), b"audio").expect("audio");
    let image = harvest_dir.join("Band 01.jpg");
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=400x400:d=1,drawbox=x=0:y=0:w=200:h=200:color=gray:t=fill",
            "-frames:v",
            "1",
        ])
        .arg(&image)
        .status()
        .expect("ffmpeg must be installed for the harness");
    assert!(status.success(), "generate artist image");
    let image_digest = receipt::digest_file(&image).expect("image digest");
    write_receipt(
        &harvest_dir,
        vec![
            ReceiptFile {
                path: "01.flac".to_owned(),
                digest: digest.clone(),
                size: 5,
                disposition: receipt::disposition_track(&track.to_string()),
            },
            ReceiptFile {
                path: "Band 01.jpg".to_owned(),
                digest: image_digest,
                size: std::fs::metadata(&image).expect("image").len(),
                disposition: receipt::disposition_skipped("unmatched-artwork"),
            },
        ],
    );

    let (_first_job, _first) = run_janitor(&db, &space, test_policy(false), false).await;
    let (artwork,): (i64,) = sqlx::query_as(
        "SELECT count(*)::bigint FROM artwork WHERE owner_kind = 'artist' AND owner_public_id = $1",
    )
    .bind(artist)
    .fetch_one(&db.pool)
    .await
    .expect("artwork before");
    assert_eq!(artwork, 0, "report-only must not harvest");
    assert!(harvest_dir.is_dir());

    let (_job, report) = run_janitor(&db, &space, test_policy(true), true).await;
    let (artwork, digest): (i64, String) = sqlx::query_as(
        "SELECT count(*)::bigint, min(content_digest) FROM artwork \
         WHERE owner_kind = 'artist' AND owner_public_id = $1",
    )
    .bind(artist)
    .fetch_one(&db.pool)
    .await
    .expect("artwork after");
    assert!(artwork >= 1, "artist artwork was harvested: {report:?}");
    assert_eq!(digest.len(), 64);
    assert!(!harvest_dir.exists(), "the residue directory was reclaimed");
    let primary_before: (String,) = sqlx::query_as(
        "SELECT content_digest FROM artwork          WHERE owner_kind = 'artist' AND owner_public_id = $1 AND role = 'primary'",
    )
    .bind(artist)
    .fetch_one(&db.pool)
    .await
    .expect("primary artwork");

    // A second residue directory with different artwork must not replace the
    // now owner-populated primary artwork (ADR-0067 C09 / ADR-0066).
    let second = space.drop_path().join("Harvest Again");
    std::fs::create_dir_all(&second).expect("second");
    std::fs::write(second.join("01.flac"), b"audio").expect("audio");
    let image = second.join("Band 02.jpg");
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=401x401:d=1,drawbox=x=0:y=0:w=200:h=200:color=gray:t=fill",
            "-frames:v",
            "1",
        ])
        .arg(&image)
        .status()
        .expect("ffmpeg must be installed for the harness");
    assert!(status.success(), "generate second artist image");
    let image_digest = receipt::digest_file(&image).expect("image digest");
    write_receipt(
        &second,
        vec![
            ReceiptFile {
                path: "01.flac".to_owned(),
                digest: digest.clone(),
                size: 5,
                disposition: receipt::disposition_track(&track.to_string()),
            },
            ReceiptFile {
                path: "Band 02.jpg".to_owned(),
                digest: image_digest,
                size: std::fs::metadata(&image).expect("image").len(),
                disposition: receipt::disposition_skipped("unmatched-artwork"),
            },
        ],
    );
    let (_second_observe, _) = run_janitor(&db, &space, test_policy(false), false).await;
    let (_second_job, _) = run_janitor(&db, &space, test_policy(true), true).await;
    let primary_after: (String,) = sqlx::query_as(
        "SELECT content_digest FROM artwork          WHERE owner_kind = 'artist' AND owner_public_id = $1 AND role = 'primary'",
    )
    .bind(artist)
    .fetch_one(&db.pool)
    .await
    .expect("primary artwork after");
    assert_eq!(
        primary_before.0, primary_after.0,
        "owner-set primary artwork was replaced"
    );
    assert!(!second.exists());

    db.cleanup().await;
}

#[tokio::test]
async fn per_cycle_budget_is_fair_and_audited() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "budget").await;
    for name in ["A", "B", "C"] {
        std::fs::create_dir_all(space.drop_path().join(name)).expect("directory");
    }
    let mut policy = test_policy(false);
    policy.max_directories = 1;

    let (_first_job, first) = run_janitor(&db, &space, policy.clone(), false).await;
    assert!(first.truncated, "the per-cycle budget must truncate");
    assert_eq!(first.entries.len(), 1);
    let first_cursor = first.next_cursor.clone().expect("cursor");
    let (_second_job, second) = run_janitor(&db, &space, policy, false).await;
    assert!(second.truncated);
    assert_eq!(second.entries.len(), 1);
    assert_ne!(
        second.next_cursor,
        Some(first_cursor),
        "the cursor advances fairly"
    );
    let (_third_job, third) = run_janitor(&db, &space, test_policy(false), false).await;
    assert!(!third.truncated);
    assert_eq!(third.entries.len(), 1, "the last directory is reached");

    let (audits,): (i64,) = sqlx::query_as(
        "SELECT count(*)::bigint FROM operations_audit WHERE action = 'ingest.janitor'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("audits");
    assert!(audits > 0);

    db.cleanup().await;
}

#[tokio::test]
async fn ledger_verified_directory_is_backfilled_then_reclaimed() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "backfill").await;
    let directory = space.drop_path().join("Backfill");
    std::fs::create_dir_all(&directory).expect("backfill");
    let audio = directory.join("01.flac");
    std::fs::write(&audio, b"ledger-audio").expect("audio");
    let digest = receipt::digest_file(&audio).expect("digest");
    let (track, _release, _artist) = insert_asset(&db, &space, &digest).await;

    // First report-only run observes and records the signature.
    let (_first_job, first) = run_janitor(&db, &space, test_policy(false), false).await;
    assert_eq!(entry(&first, "incoming/Backfill").action, "none");
    // Second run has ledger evidence (no receipt) and names the backfill.
    let (_second_job, second) = run_janitor(&db, &space, test_policy(false), false).await;
    assert_eq!(
        entry(&second, "incoming/Backfill").classification,
        "backfill"
    );
    assert_eq!(entry(&second, "incoming/Backfill").action, "would_reclaim");
    assert!(
        entry(&second, "incoming/Backfill")
            .reason
            .starts_with("janitor.ledger"),
        "{:?}",
        entry(&second, "incoming/Backfill")
    );
    assert!(directory.is_dir(), "report-only must not reclaim");
    // Enforce writes the retroactive receipt and reclaims the residue.
    let (_job, third) = run_janitor(&db, &space, test_policy(true), true).await;
    assert_eq!(
        entry(&third, "incoming/Backfill").classification,
        "backfill"
    );
    assert_eq!(entry(&third, "incoming/Backfill").action, "reclaimed");
    assert!(
        !directory.exists(),
        "the ledger-verified directory was reclaimed"
    );
    let (backfills,): (i64,) = sqlx::query_as(
        "SELECT count(*)::bigint FROM operations_audit          WHERE action = 'ingest.janitor.backfill' AND detail = 'receipt=written'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("backfill audit");
    assert_eq!(backfills, 1, "the backfill write is audited");
    let _ = track;

    db.cleanup().await;
}

fn tagged_mp3(directory: &Path, name: &str) -> PathBuf {
    std::fs::create_dir_all(directory).expect("tag directory");
    let path = directory.join(name);
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=1:sample_rate=44100",
            "-ac",
            "2",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "192k",
            "-metadata",
            "title=Receipt Song",
            "-metadata",
            "artist=Receipt Artist",
            "-metadata",
            "album=Receipt Album",
            "-metadata",
            "album_artist=Receipt Artist",
            "-metadata",
            "track=1/1",
            "-metadata",
            "date=2024",
        ])
        .arg(&path)
        .status()
        .expect("ffmpeg must be installed for the receipt suite");
    assert!(status.success(), "generate tagged mp3");
    path
}

async fn enqueue_and_run_scan(db: &TestDb, space: &Space, at: Timestamp) {
    let schedule_id: i64 =
        sqlx::query_scalar("SELECT id FROM job_schedule WHERE kind = 'auto_ingest'")
            .fetch_one(&db.pool)
            .await
            .expect("watcher schedule");
    let job = JobId::generate();
    jobs::enqueue_with_argument(
        &db.pool,
        job,
        JobKind::AutoIngest,
        0,
        &[],
        at,
        &serde_json::json!({
            "action": "autoIngest",
            "volume": space.volume_text(),
        })
        .to_string(),
    )
    .await
    .expect("scan");
    let internal: i64 = sqlx::query_scalar("SELECT id FROM job WHERE public_id = $1")
        .bind(job.public_id().as_uuid())
        .fetch_one(&db.pool)
        .await
        .expect("scan id");
    sqlx::query(
        "INSERT INTO job_schedule_occurrence (schedule_id, occurrence_at, job_id) \
         VALUES ($1, now(), $2)",
    )
    .bind(schedule_id)
    .bind(internal)
    .execute(&db.pool)
    .await
    .expect("occurrence");
    jobs_runtime::run_once_kind(
        &db.pool,
        "watcher-worker",
        &melodee_api::job_handlers::AutoIngestHandler::new(),
        at,
        60_000,
        JobKind::AutoIngest,
    )
    .await
    .expect("scan run")
    .expect("scan claimed");
}

#[tokio::test]
async fn automatic_ingest_writes_a_hidden_signature_bound_receipt() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "receipt").await;
    // The volume mount is <root>/library; the watcher's drop is the sibling
    // <root>/inbound (ADR-0047).
    let mount = space.root.join("library").to_string_lossy().to_string();
    sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
        .bind(&mount)
        .bind(space.volume_id)
        .execute(&db.pool)
        .await
        .expect("mount path");
    auto_ingest::ensure_volume_watchers(&db.pool, Timestamp::from_millis(1_700_000_000_000))
        .await
        .expect("seed watcher");
    let album = space.drop_path().join("Receipt Artist - Receipt Album");
    tagged_mp3(&album, "01 - Receipt Song.mp3");

    // Two consecutive scans observe quiescence and enqueue one ingest job.
    enqueue_and_run_scan(&db, &space, Timestamp::from_millis(1_700_000_060_000)).await;
    enqueue_and_run_scan(&db, &space, Timestamp::from_millis(1_700_000_120_000)).await;
    let ingest = jobs_runtime::run_once_kind(
        &db.pool,
        "ingest-worker",
        &IngestHandler::new(),
        now(),
        120_000,
        JobKind::Ingest,
    )
    .await
    .expect("ingest run")
    .expect("ingest claimed");
    assert_eq!(ingest.state, "succeeded", "{ingest:?}");

    let receipt_path = album.join(".melodee-processed.json");
    assert!(receipt_path.is_file(), "the hidden receipt was written");
    assert!(
        receipt_path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with('.')),
        "the receipt is hidden"
    );
    let value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&receipt_path).expect("receipt"))
            .expect("receipt json");
    assert_eq!(value["schemaVersion"], 1);
    assert_eq!(value["jobId"], ingest.job.public_id().to_hyphenated());
    assert_eq!(
        value["sourcePath"],
        "incoming/Receipt Artist - Receipt Album"
    );
    assert_eq!(value["melodeeVersion"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        value["signature"].as_str().expect("signature").len(),
        64,
        "the receipt binds the ADR-0051 content signature"
    );
    assert_eq!(
        value["signature"],
        melodee_api::job_handlers::auto_ingest_signature(&album)
            .expect("current signature")
            .as_str(),
        "the receipt is bound to the signature the watcher accepted, not a later recomputation"
    );
    assert_eq!(
        value["subtreeSignature"].as_str().expect("subtree").len(),
        64
    );
    assert!(value["processedAtMs"].as_u64().is_some());
    let files = value["files"].as_array().expect("files");
    assert!(
        files.iter().any(|file| file["disposition"]
            .as_str()
            .is_some_and(|d| d.starts_with("track:"))),
        "the per-file list records the committed Track: {files:?}"
    );
    // Consumption later removes the directory and the receipt with it.
    enqueue_and_run_scan(&db, &space, Timestamp::from_millis(1_700_000_180_000)).await;
    assert!(!album.exists(), "the completed directory left the drop");

    db.cleanup().await;
}

#[cfg(unix)]
#[tokio::test]
async fn receipt_write_failure_does_not_fail_ingestion() {
    use std::os::unix::fs::PermissionsExt as _;

    let db = TestDb::create().await;
    let space = Space::create(&db, "receipt-fail").await;
    let mount = space.root.join("library").to_string_lossy().to_string();
    sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
        .bind(&mount)
        .bind(space.volume_id)
        .execute(&db.pool)
        .await
        .expect("mount path");
    auto_ingest::ensure_volume_watchers(&db.pool, Timestamp::from_millis(1_700_000_000_000))
        .await
        .expect("seed watcher");
    let album = space.drop_path().join("No Write - No Receipt");
    tagged_mp3(&album, "01 - No Receipt.mp3");
    enqueue_and_run_scan(&db, &space, Timestamp::from_millis(1_700_000_060_000)).await;
    enqueue_and_run_scan(&db, &space, Timestamp::from_millis(1_700_000_120_000)).await;
    // The directory stays readable but not writable, so the best-effort receipt
    // write fails while ingestion itself must still succeed (ADR-0067 C01).
    let mode = std::fs::metadata(&album)
        .expect("album")
        .permissions()
        .mode();
    std::fs::set_permissions(&album, std::fs::Permissions::from_mode(0o555))
        .expect("read-only album");
    let ingest = jobs_runtime::run_once_kind(
        &db.pool,
        "ingest-worker",
        &IngestHandler::new(),
        now(),
        120_000,
        JobKind::Ingest,
    )
    .await
    .expect("ingest run")
    .expect("ingest claimed");
    std::fs::set_permissions(&album, std::fs::Permissions::from_mode(mode)).expect("restore album");
    assert_eq!(
        ingest.state, "succeeded",
        "a receipt write failure must not fail ingestion: {ingest:?}"
    );
    assert!(!album.join(".melodee-processed.json").exists());
    let (audits,): (i64,) = sqlx::query_as(
        "SELECT count(*)::bigint FROM operations_audit WHERE action = 'ingest.receipt'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("audit");
    assert!(audits > 0, "the best-effort failure is audited");

    db.cleanup().await;
}

#[tokio::test]
async fn one_off_run_resolves_the_volume_by_name() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "by-name").await;
    std::fs::create_dir_all(space.drop_path().join("Empty")).expect("empty");
    let job = JobId::generate();
    let payload = serde_json::json!({
        "action": "dropJanitor",
        // The CLI's transient schedule names the volume instead of pinning its
        // id, so the per-volume seeding query never mistakes it for the
        // periodic janitor.
        "volumeName": "janitor-test",
        "dropDirectory": "incoming",
        "enforce": false,
    })
    .to_string();
    jobs::enqueue_with_argument(&db.pool, job, JobKind::DropJanitor, 0, &[], now(), &payload)
        .await
        .expect("enqueue one-off janitor");
    let report = jobs_runtime::run_once_kind(
        &db.pool,
        "janitor-test",
        &DropJanitorHandler::with_policy(test_policy(false)),
        now(),
        60_000,
        JobKind::DropJanitor,
    )
    .await
    .expect("run one-off janitor")
    .expect("claimed");
    assert_eq!(report.state, "succeeded", "{report:?}");
    let stored = melodee_api::store::janitor::latest_report(&db.pool, &space.volume_text())
        .await
        .expect("latest report")
        .expect("report");
    assert_eq!(stored.job_id, job.public_id().to_hyphenated());
    assert!(!stored.enforce);
    db.cleanup().await;
}

fn create_complete_drop(space: &Space, relative: &str) -> PathBuf {
    let path = space.root.join("inbound/complete").join(relative);
    std::fs::create_dir_all(&path).expect("complete drop");
    path
}

fn janitor_payload(volume: &str, drop_directory: &str) -> serde_json::Value {
    serde_json::json!({
        "action": "dropJanitor",
        "volume": volume,
        "dropDirectory": drop_directory,
    })
}

/// The janitor must scan the directory the volume's watcher actually scans.
/// This is the production regression: a historical hardcoded `incoming` seed
/// beside a watcher on `complete` classified nothing.
#[tokio::test]
async fn janitor_scans_the_watcher_drop_and_repoints_a_missing_drop_once() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "repoint").await;
    create_complete_drop(&space, "Empty Album");
    // The production shape: the janitor was seeded with the hardcoded default,
    // but this volume's drop tree only has the watcher's `complete` directory.
    std::fs::remove_dir_all(space.drop_path()).expect("remove the unused default drop");
    let volume = space.volume_text();
    let _watcher = insert_schedule(
        &db,
        "auto_ingest",
        serde_json::json!({
            "action": "autoIngest",
            "volume": volume,
            "dropDirectory": "complete",
        }),
    )
    .await;
    let janitor = insert_schedule(&db, "drop_janitor", janitor_payload(&volume, "incoming")).await;

    let (_job, report) = run_janitor_payload(
        &db,
        &volume,
        janitor_payload(&volume, "incoming"),
        Some(janitor),
        test_policy(false),
    )
    .await;
    assert_eq!(
        report.drop_directory, "complete",
        "the janitor must scan the watcher's drop, never a hardcoded default"
    );
    assert_eq!(
        entry(&report, "complete/Empty Album").classification,
        "empty",
        "a directory below the watcher drop was classified"
    );
    assert!(
        report
            .entries
            .iter()
            .all(|entry| !entry.path.starts_with("incoming")),
        "the missing drop is never scanned: {:?}",
        report.entries
    );
    let stored: String = sqlx::query_scalar("SELECT payload_json FROM job_schedule WHERE id = $1")
        .bind(janitor)
        .fetch_one(&db.pool)
        .await
        .expect("janitor payload");
    let stored: serde_json::Value =
        serde_json::from_str(&stored).expect("the schedule payload is JSON");
    assert_eq!(
        stored
            .get("dropDirectory")
            .and_then(serde_json::Value::as_str),
        Some("complete"),
        "the schedule was repointed: {stored}"
    );
    let repoints: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint FROM operations_audit \
         WHERE action = 'ingest.janitor.repoint' AND target = $1",
    )
    .bind(&volume)
    .fetch_one(&db.pool)
    .await
    .expect("repoint audit");
    assert_eq!(repoints, 1, "the repoint is audited exactly once");

    // A later occurrence to the same (now repointed) drop is a normal run and
    // must not audit another repoint.
    let (_job, report) = run_janitor_payload(
        &db,
        &volume,
        janitor_payload(&volume, "complete"),
        Some(janitor),
        test_policy(false),
    )
    .await;
    assert_eq!(report.drop_directory, "complete");
    let repoints: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint FROM operations_audit \
         WHERE action = 'ingest.janitor.repoint'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("repoint audit count");
    assert_eq!(repoints, 1, "reconciliation runs once, not on every cycle");

    db.cleanup().await;
}

/// A configured janitor drop that exists is operator intent: the watcher's
/// different drop never overwrites it.
#[tokio::test]
async fn janitor_keeps_an_existing_configured_drop() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "keep-drop").await;
    std::fs::create_dir_all(space.drop_path().join("Empty Incoming")).expect("incoming dir");
    create_complete_drop(&space, "Empty Complete");
    let volume = space.volume_text();
    let _watcher = insert_schedule(
        &db,
        "auto_ingest",
        serde_json::json!({
            "action": "autoIngest",
            "volume": volume,
            "dropDirectory": "complete",
        }),
    )
    .await;
    let janitor = insert_schedule(&db, "drop_janitor", janitor_payload(&volume, "incoming")).await;

    let (_job, report) = run_janitor_payload(
        &db,
        &volume,
        janitor_payload(&volume, "incoming"),
        Some(janitor),
        test_policy(false),
    )
    .await;
    assert_eq!(
        report.drop_directory, "incoming",
        "an existing configured drop is never overwritten"
    );
    assert_eq!(
        entry(&report, "incoming/Empty Incoming").classification,
        "empty"
    );
    assert!(
        report
            .entries
            .iter()
            .all(|entry| !entry.path.starts_with("complete")),
        "the watcher drop is not scanned while the configured drop exists"
    );
    let repoints: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint FROM operations_audit \
         WHERE action = 'ingest.janitor.repoint'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("repoint audit");
    assert_eq!(repoints, 0, "no silent or unnecessary repoint");
    let stored: String = sqlx::query_scalar("SELECT payload_json FROM job_schedule WHERE id = $1")
        .bind(janitor)
        .fetch_one(&db.pool)
        .await
        .expect("janitor payload");
    let stored: serde_json::Value =
        serde_json::from_str(&stored).expect("the schedule payload is JSON");
    assert_eq!(
        stored
            .get("dropDirectory")
            .and_then(serde_json::Value::as_str),
        Some("incoming"),
        "{stored}"
    );

    db.cleanup().await;
}

/// A payload that omits `dropDirectory` defaults to the volume's watcher drop,
/// so a CLI one-off (or an older schedule) follows the same directory.
#[tokio::test]
async fn janitor_defaults_to_the_watcher_drop_when_the_payload_omits_it() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "default-drop").await;
    create_complete_drop(&space, "Empty Album");
    let volume = space.volume_text();
    let _watcher = insert_schedule(
        &db,
        "auto_ingest",
        serde_json::json!({
            "action": "autoIngest",
            "volume": volume,
            "dropDirectory": "complete",
        }),
    )
    .await;

    let (_job, report) = run_janitor_payload(
        &db,
        &volume,
        serde_json::json!({
            "action": "dropJanitor",
            "volumeName": "janitor-test",
        }),
        None,
        test_policy(false),
    )
    .await;
    assert_eq!(report.drop_directory, "complete");
    assert_eq!(
        entry(&report, "complete/Empty Album").classification,
        "empty"
    );

    db.cleanup().await;
}
