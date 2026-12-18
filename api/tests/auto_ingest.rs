//! Auto-ingest watcher persistence suite.
//!
//! Requires a disposable PostgreSQL database (`MELODEE_TEST_DATABASE_URL`).
//! These tests cover watcher seeding and durable per-directory scan state; the
//! scan filesystem semantics are unit-tested in `job_handlers`.

use melodee_api::store::Database;
use melodee_api::store::auto_ingest;
use melodee_api::store::jobs;
use melodee_api::store::reporting::{self, NewEffect, NewOperation};
use melodee_api::store::storage::{NewVolume, register_volume};
use melodee_domain::jobs::JobId;
use melodee_domain::jobs::JobKind;
use melodee_domain::public_id::PublicId;
use melodee_domain::reporting::{
    AttemptId, AudioDisposition, CommittedEffects, EffectId, IngestionOutcome, MembershipAction,
    MetadataEffect, OperationId, SourceGeneration, TerminalOutcome, Timestamp,
};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::types::Uuid;
use sqlx::{AssertSqlSafe, PgPool};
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
             (run `make test-database` or `scripts/dev-db.sh run --test auto_ingest`)",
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

async fn register(
    db: &TestDb,
    name: &str,
    mount: &str,
) -> PublicId<melodee_domain::public_id::kind::StorageVolume> {
    let public_id = PublicId::generate();
    let _ = register_volume(
        &db.pool,
        &NewVolume {
            public_id,
            name,
            kind: "local",
            mount_path: mount,
            identity_marker: ".melodee-volume",
            filesystem_device: None,
        },
    )
    .await
    .expect("register volume");
    public_id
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

#[tokio::test]
async fn watchers_are_seeded_once_per_active_volume_and_never_recreated() {
    let db = TestDb::create().await;
    let first = register(&db, "first", "/srv/first").await;
    let second = register(&db, "second", "/srv/second").await;

    assert_eq!(
        auto_ingest::ensure_volume_watchers(&db.pool, now())
            .await
            .expect("seed"),
        2
    );
    // Repeat seeds install nothing.
    assert_eq!(
        auto_ingest::ensure_volume_watchers(&db.pool, now())
            .await
            .expect("reseed"),
        0
    );

    let rows: Vec<(String, String, i64, String, bool)> = sqlx::query_as(
        "SELECT payload_json::jsonb ->> 'volume', payload_json::jsonb ->> 'action', interval_ms, overlap_policy, enabled \
         FROM job_schedule WHERE kind = 'auto_ingest' ORDER BY payload_json::jsonb ->> 'volume'",
    )
    .fetch_all(&db.pool)
    .await
    .expect("watchers");
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|(_, action, interval, policy, enabled)| {
        action == "autoIngest"
            && interval == &auto_ingest::AUTO_INGEST_INTERVAL_MS
            && policy == "coalesce"
            && *enabled
    }));
    let mut volumes: Vec<String> = rows.iter().map(|row| row.0.clone()).collect();
    volumes.sort();
    let mut expected = vec![first.to_hyphenated(), second.to_hyphenated()];
    expected.sort();
    assert_eq!(volumes, expected);

    // A locked volume is not seeded.
    sqlx::query("UPDATE storage_volume SET status = 'locked' WHERE mount_path = '/srv/second'")
        .execute(&db.pool)
        .await
        .expect("lock volume");
    assert_eq!(
        auto_ingest::ensure_volume_watchers(&db.pool, now())
            .await
            .expect("reseed"),
        0
    );

    // Retiring a watcher is a durable opt-out: the seeder never recreates it.
    let retired: (i64,) = sqlx::query_as(
        "UPDATE job_schedule SET retired_at = now(), retired_by = 'test', enabled = FALSE \
         WHERE kind = 'auto_ingest' AND payload_json::jsonb ->> 'volume' = $1 RETURNING id",
    )
    .bind(first.to_hyphenated())
    .fetch_one(&db.pool)
    .await
    .expect("retire");
    assert_eq!(
        auto_ingest::ensure_volume_watchers(&db.pool, now())
            .await
            .expect("reseed"),
        0
    );
    let count: (i64,) = sqlx::query_as(
        "SELECT count(*)::bigint FROM job_schedule WHERE kind = 'auto_ingest' AND id = $1",
    )
    .bind(retired.0)
    .fetch_one(&db.pool)
    .await
    .expect("count");
    assert_eq!(count.0, 1);

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one durable round trip: seed, occurrence, state, scope
async fn scan_state_is_durable_scoped_and_joinable_to_its_job_and_watcher() {
    let db = TestDb::create().await;
    let volume = register(&db, "library", "/srv/library").await;
    assert_eq!(
        auto_ingest::ensure_volume_watchers(&db.pool, now())
            .await
            .expect("seed"),
        1
    );
    let (schedule_id, _schedule_public): (i64, Uuid) =
        sqlx::query_as("SELECT id, public_id FROM job_schedule WHERE kind = 'auto_ingest'")
            .fetch_one(&db.pool)
            .await
            .expect("watcher");

    // A scan job runs under its schedule occurrence.
    let scan_job = JobId::generate();
    jobs::enqueue_with_argument(
        &db.pool,
        scan_job,
        JobKind::AutoIngest,
        0,
        &[],
        now(),
        &format!(
            "{{\"action\":\"autoIngest\",\"volume\":\"{}\"}}",
            volume.to_hyphenated()
        ),
    )
    .await
    .expect("enqueue scan job");
    let scan_internal: i64 = sqlx::query_scalar("SELECT id FROM job WHERE public_id = $1")
        .bind(scan_job.public_id().as_uuid())
        .fetch_one(&db.pool)
        .await
        .expect("scan job id");
    sqlx::query(
        "INSERT INTO job_schedule_occurrence (schedule_id, occurrence_at, job_id) \
         VALUES ($1, now(), $2)",
    )
    .bind(schedule_id)
    .bind(scan_internal)
    .execute(&db.pool)
    .await
    .expect("occurrence");
    let watcher = auto_ingest::watcher_for_job(&db.pool, scan_internal)
        .await
        .expect("watcher lookup")
        .expect("watcher present");
    assert_eq!(watcher.schedule_id, schedule_id);
    assert!(!watcher.retired);
    assert!(
        auto_ingest::watcher_for_job(&db.pool, 999_999_999)
            .await
            .expect("miss")
            .is_none()
    );

    // Per-directory state is an upsert and reports the enqueueing job's state.
    let child = JobId::generate();
    let child_internal: i64 = jobs::enqueue_with_argument(
        &db.pool,
        child,
        JobKind::Ingest,
        0,
        &[],
        now(),
        &format!(
            "{{\"action\":\"ingest\",\"volume\":\"{}\",\"sourcePath\":\"incoming/Album\",\"generation\":1,\"currentYear\":2026,\"mainArtistKind\":\"group\",\"creditKind\":\"group\"}}",
            volume.to_hyphenated()
        ),
    )
    .await
    .expect("enqueue child")
    .value()
    .to_owned();
    auto_ingest::record_album_state(
        &db.pool,
        schedule_id,
        "incoming/Album",
        &"a".repeat(64),
        child_internal,
    )
    .await
    .expect("record");
    auto_ingest::record_album_state(
        &db.pool,
        schedule_id,
        "incoming/Album",
        &"b".repeat(64),
        child_internal,
    )
    .await
    .expect("upsert");
    let states = auto_ingest::load_album_states(&db.pool, schedule_id)
        .await
        .expect("states");
    assert_eq!(states.len(), 1);
    assert_eq!(states[0].source_path, "incoming/Album");
    assert_eq!(states[0].signature, "b".repeat(64));
    assert_eq!(states[0].last_job_state.as_deref(), Some("queued"));
    assert_eq!(
        states[0].last_job_public_id,
        Some(child.public_id()),
        "the watcher keeps the public job identity it can resolve an effect from"
    );

    sqlx::query("UPDATE job SET state = 'succeeded' WHERE id = $1")
        .bind(child_internal)
        .execute(&db.pool)
        .await
        .expect("succeed child");
    let states = auto_ingest::load_album_states(&db.pool, schedule_id)
        .await
        .expect("states");
    assert_eq!(states[0].last_job_state.as_deref(), Some("succeeded"));

    auto_ingest::delete_album_state(&db.pool, schedule_id, "incoming/Album")
        .await
        .expect("forget consumed state");
    assert!(
        auto_ingest::load_album_states(&db.pool, schedule_id)
            .await
            .expect("states after delete")
            .is_empty(),
        "a consumed directory is discovered again if the same path is re-dropped"
    );

    // State is scoped per watcher: a second watcher sees none of it.
    let other = register(&db, "second", "/srv/second").await;
    let _ = other;
    assert_eq!(
        auto_ingest::ensure_volume_watchers(&db.pool, now())
            .await
            .expect("seed"),
        1
    );
    let (other_schedule_id,): (i64,) =
        sqlx::query_as("SELECT id FROM job_schedule WHERE kind = 'auto_ingest' AND id <> $1")
            .bind(schedule_id)
            .fetch_one(&db.pool)
            .await
            .expect("other watcher");
    let other_states = auto_ingest::load_album_states(&db.pool, other_schedule_id)
        .await
        .expect("states");
    assert!(other_states.is_empty(), "watchers do not share scan state");

    db.cleanup().await;
}

#[tokio::test]
async fn committed_track_count_resolves_the_watched_jobs_effect() {
    let db = TestDb::create().await;
    // The ingest handler records its reporting operation under the job's public
    // identity, so the watcher can resolve the effect through the job.
    let job = JobId::generate();
    let operation = OperationId::parse(&job.public_id().to_hyphenated()).expect("operation id");
    reporting::create_operation(
        &db.pool,
        &NewOperation {
            operation,
            kind: "ingest",
            source_namespace: "inbound-job",
            generation: SourceGeneration::first(),
            discovered_at: now(),
        },
    )
    .await
    .expect("operation");
    let attempt = AttemptId::generate();
    reporting::start_attempt(&db.pool, operation, attempt, now())
        .await
        .expect("attempt");
    assert_eq!(
        auto_ingest::committed_track_count(&db.pool, job.public_id())
            .await
            .expect("count before effect"),
        None,
        "a job with no committed effect is not complete"
    );

    let outcome = IngestionOutcome {
        terminal: TerminalOutcome::NewPublication,
        audio: AudioDisposition::NewAsset,
        membership: MembershipAction::Added,
        metadata: MetadataEffect::Unchanged,
        reason: None,
        effects: CommittedEffects {
            tracks_created: 3,
            tracks_reused: 1,
            ..CommittedEffects::default()
        },
    };
    reporting::commit_effect(
        &db.pool,
        &NewEffect {
            operation,
            attempt,
            effect: EffectId::generate(),
            generation: SourceGeneration::first(),
            outcome: &outcome,
            policy_revision: 1,
            registry_version: 1,
            committed_at: now(),
        },
        None,
    )
    .await
    .expect("effect");
    assert_eq!(
        auto_ingest::committed_track_count(&db.pool, job.public_id())
            .await
            .expect("count after effect"),
        Some(4),
        "created and reused Tracks both account for a discovered audio file"
    );

    db.cleanup().await;
}

#[tokio::test]
async fn drop_janitors_are_seeded_once_per_active_volume_and_never_recreated() {
    let db = TestDb::create().await;
    let first = register(&db, "first", "/srv/first").await;
    let _second = register(&db, "second", "/srv/second").await;

    assert_eq!(
        auto_ingest::ensure_volume_janitors(&db.pool, now())
            .await
            .expect("seed janitors"),
        2
    );
    assert_eq!(
        auto_ingest::ensure_volume_janitors(&db.pool, now())
            .await
            .expect("reseed janitors"),
        0
    );
    let rows: Vec<(String, String, i64, String, bool)> = sqlx::query_as(
        "SELECT payload_json::jsonb ->> 'volume', payload_json::jsonb ->> 'action', interval_ms, \
                overlap_policy, enabled \
         FROM job_schedule WHERE kind = 'drop_janitor' ORDER BY payload_json::jsonb ->> 'volume'",
    )
    .fetch_all(&db.pool)
    .await
    .expect("janitor schedules");
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|(_, action, interval, policy, enabled)| {
        action == "dropJanitor"
            && interval == &auto_ingest::DROP_JANITOR_INTERVAL_MS
            && policy == "coalesce"
            && *enabled
    }));
    // The dry-run default is visible in the seeded payload: no enforce opt-in.
    let payloads: Vec<(String,)> =
        sqlx::query_as("SELECT payload_json FROM job_schedule WHERE kind = 'drop_janitor'")
            .fetch_all(&db.pool)
            .await
            .expect("payloads");
    assert!(
        payloads
            .iter()
            .all(|(payload,)| !payload.contains("\"enforce\":true")),
        "the seeded janitor must never request enforce mode"
    );

    // The internal kind is limited to one running instance.
    let (max_running,): (i32,) =
        sqlx::query_as("SELECT max_running FROM job_type_control WHERE kind = 'drop_janitor'")
            .fetch_one(&db.pool)
            .await
            .expect("control row");
    assert_eq!(max_running, 1);

    // A retired janitor is a durable opt-out: the seeder never recreates it.
    sqlx::query(
        "UPDATE job_schedule SET retired_at = now(), retired_by = 'test', enabled = FALSE \
         WHERE kind = 'drop_janitor' AND payload_json::jsonb ->> 'volume' = $1",
    )
    .bind(first.to_hyphenated())
    .execute(&db.pool)
    .await
    .expect("retire janitor");
    assert_eq!(
        auto_ingest::ensure_volume_janitors(&db.pool, now())
            .await
            .expect("reseed after retire"),
        0
    );

    db.cleanup().await;
}

#[tokio::test]
async fn drop_janitors_are_seeded_with_the_watcher_drop_directory() {
    let db = TestDb::create().await;
    let first = register(&db, "first", "/srv/first").await;
    let second = register(&db, "second", "/srv/second").await;
    auto_ingest::ensure_volume_watchers(&db.pool, now())
        .await
        .expect("seed watchers");
    // The production shape: an operator configured the volume's watcher to scan
    // `complete`, not the default `incoming`.
    sqlx::query(
        "UPDATE job_schedule \
         SET payload_json = jsonb_set(payload_json::jsonb, '{dropDirectory}', '\"complete\"'::jsonb)::text \
         WHERE kind = 'auto_ingest' AND payload_json::jsonb ->> 'volume' = $1",
    )
    .bind(first.to_hyphenated())
    .execute(&db.pool)
    .await
    .expect("configure watcher drop");

    assert_eq!(
        auto_ingest::ensure_volume_janitors(&db.pool, now())
            .await
            .expect("seed janitors"),
        2
    );
    let janitor_drop: String = sqlx::query_scalar(
        "SELECT payload_json::jsonb ->> 'dropDirectory' FROM job_schedule \
         WHERE kind = 'drop_janitor' AND payload_json::jsonb ->> 'volume' = $1",
    )
    .bind(first.to_hyphenated())
    .fetch_one(&db.pool)
    .await
    .expect("janitor payload");
    assert_eq!(
        janitor_drop, "complete",
        "the janitor must be seeded with the watcher's drop, not a hardcoded default"
    );
    let default_drop: String = sqlx::query_scalar(
        "SELECT payload_json::jsonb ->> 'dropDirectory' FROM job_schedule \
         WHERE kind = 'drop_janitor' AND payload_json::jsonb ->> 'volume' = $1",
    )
    .bind(second.to_hyphenated())
    .fetch_one(&db.pool)
    .await
    .expect("janitor payload");
    assert_eq!(
        default_drop,
        auto_ingest::DEFAULT_DROP_DIRECTORY,
        "a watcher on the default drop keeps the documented default"
    );

    db.cleanup().await;
}

#[tokio::test]
async fn album_state_ignore_revision_refresh_and_rearm_round_trip() {
    let db = TestDb::create().await;
    let volume = register(&db, "library", "/srv/library").await;
    assert_eq!(
        auto_ingest::ensure_volume_watchers(&db.pool, now())
            .await
            .expect("seed"),
        1
    );
    let (schedule_id,): (i64,) =
        sqlx::query_as("SELECT id FROM job_schedule WHERE kind = 'auto_ingest'")
            .fetch_one(&db.pool)
            .await
            .expect("watcher");
    let signature = "c".repeat(64);
    auto_ingest::record_seen_signature(&db.pool, schedule_id, "complete/Album", &signature)
        .await
        .expect("seen");
    let states = auto_ingest::load_album_states(&db.pool, schedule_id)
        .await
        .expect("states");
    assert_eq!(states.len(), 1);
    assert!(states[0].is_current_revision());
    assert!(!states[0].is_ignored());

    auto_ingest::mark_ignored(
        &db.pool,
        schedule_id,
        "complete/Album",
        &signature,
        "operator",
        "needs retag",
    )
    .await
    .expect("ignore");
    let states = auto_ingest::load_album_states(&db.pool, schedule_id)
        .await
        .expect("states");
    assert!(states[0].is_ignored());
    assert_eq!(states[0].ignored_by.as_deref(), Some("operator"));
    assert_eq!(states[0].ignore_reason.as_deref(), Some("needs retag"));

    let child = JobId::generate();
    let child_internal: i64 = jobs::enqueue_with_argument(
        &db.pool,
        child,
        JobKind::Ingest,
        0,
        &[],
        now(),
        &format!(
            "{{\"action\":\"ingest\",\"volume\":\"{}\",\"sourcePath\":\"complete/Album\",\"generation\":1,\"currentYear\":2026,\"mainArtistKind\":\"group\",\"creditKind\":\"group\"}}",
            volume.to_hyphenated()
        ),
    )
    .await
    .expect("enqueue")
    .value()
    .to_owned();
    assert_eq!(
        auto_ingest::refresh_album_state_after_ingest(
            &db.pool,
            "complete/Album",
            Some(&signature),
            child_internal
        )
        .await
        .expect("refresh"),
        1
    );
    let states = auto_ingest::load_album_states(&db.pool, schedule_id)
        .await
        .expect("states");
    assert!(!states[0].is_ignored(), "a completed refresh clears ignore");
    assert_eq!(states[0].last_job_public_id, Some(child.public_id()));

    auto_ingest::reset_stale_album_state(&db.pool, schedule_id, "complete/Album", &signature)
        .await
        .expect("reset stale");
    let states = auto_ingest::load_album_states(&db.pool, schedule_id)
        .await
        .expect("states");
    assert!(states[0].last_job_public_id.is_none());
    assert!(states[0].is_current_revision());

    let rearmed = auto_ingest::rearm_source_paths(&db.pool, &["complete/Album".to_owned()])
        .await
        .expect("rearm");
    assert_eq!(rearmed, 1);
    assert_eq!(
        auto_ingest::load_album_states(&db.pool, schedule_id)
            .await
            .expect("states")
            .len(),
        0
    );
    db.cleanup().await;
}

#[tokio::test]
async fn duplicate_open_reviews_reuse_the_current_case() {
    use melodee_api::store::review::{self, NewReview};
    let db = TestDb::create().await;
    let source = "complete/Bad English";
    let first_job = JobId::generate();
    let second_job = JobId::generate();
    let first_op = OperationId::parse(&first_job.public_id().to_hyphenated()).expect("op");
    let second_op = OperationId::parse(&second_job.public_id().to_hyphenated()).expect("op");
    for operation in [first_op, second_op] {
        reporting::create_operation(
            &db.pool,
            &NewOperation {
                operation,
                kind: "ingest",
                source_namespace: "inbound-job",
                generation: SourceGeneration::first(),
                discovered_at: now(),
            },
        )
        .await
        .expect("operation");
    }
    let first = review::record_review(
        &db.pool,
        &NewReview {
            operation: first_op,
            generation: SourceGeneration::first(),
            subject: source,
            source_path: Some(source),
            reason_code: "source.incomplete",
            missing_fields: &["release_title"],
        },
    )
    .await
    .expect("first review");
    let second = review::record_review(
        &db.pool,
        &NewReview {
            operation: second_op,
            generation: SourceGeneration::first(),
            subject: source,
            source_path: Some(source),
            reason_code: "source.incomplete",
            missing_fields: &["release_title", "release_year"],
        },
    )
    .await
    .expect("second review");
    match (first, second) {
        (
            reporting::RecordOutcome::Recorded(first_id),
            reporting::RecordOutcome::AlreadyRecorded(second_id),
        ) => assert_eq!(first_id, second_id),
        other => panic!("unexpected review outcomes: {other:?}"),
    }
    let open: (i64,) = sqlx::query_as(
        "SELECT count(*)::bigint FROM ingestion_review WHERE state = 'open' AND source_path = $1",
    )
    .bind(source)
    .fetch_one(&db.pool)
    .await
    .expect("count");
    assert_eq!(open.0, 1, "only one current open case exists per source");
    let fields: Vec<String> = sqlx::query_scalar(
        "SELECT field::text FROM ingestion_review_field f \
         JOIN ingestion_review r ON r.id = f.review_id WHERE r.source_path = $1 ORDER BY field",
    )
    .bind(source)
    .fetch_all(&db.pool)
    .await
    .expect("fields");
    assert_eq!(fields, vec!["release_title", "release_year"]);
    db.cleanup().await;
}
