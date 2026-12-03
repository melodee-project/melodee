//! Independent DATA-08 stale-attempt reproduction using the real MoveHandler.
//! A row lock pauses quarantine, the job epoch is replaced, then the lock is
//! released. A correctly fenced handler must not quarantine the asset.
use melodee_api::store::{Database, catalog, jobs};
use melodee_domain::jobs::{JobId, JobKind};
use melodee_domain::public_id::PublicId;
use melodee_domain::reporting::Timestamp;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};

struct TestDb { name: String, admin: PgPool, pool: PgPool }
impl TestDb {
    async fn create() -> Self {
        let base = std::env::var("MELODEE_TEST_DATABASE_URL").expect("disposable database URL");
        let options: PgConnectOptions = base.parse().expect("database URL");
        let base_name = options.get_database().unwrap_or_default().to_owned();
        assert!(base_name.starts_with("melodee_test"), "non-disposable database");
        let unique = format!("{}_independent_stale_{}", base_name, std::process::id());
        let admin = PgPoolOptions::new().max_connections(2)
            .connect_with(options.clone().database("postgres")).await.expect("admin DB");
        sqlx::query(AssertSqlSafe(format!("CREATE DATABASE \"{unique}\"")))
            .execute(&admin).await.expect("create DB");
        let pool = PgPoolOptions::new().max_connections(8)
            .connect_with(options.database(&unique)).await.expect("test DB");
        Database::from_pool(pool.clone()).apply_migrations().await.expect("migrations");
        Self { name: unique, admin, pool }
    }
    async fn cleanup(self) {
        self.pool.close().await;
        sqlx::query(AssertSqlSafe(format!("DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)", self.name)))
            .execute(&self.admin).await.expect("drop DB");
        self.admin.close().await;
    }
}

#[tokio::main]
async fn main() {
    let db = TestDb::create().await;
    let track = catalog::create_track(&db.pool, "Stale worker fixture").await.expect("track");
    let digest = "ab".repeat(32);
    let asset = catalog::create_media_asset(&db.pool, &catalog::NewMediaAsset {
        track_id: track.id(), digest_algorithm: "sha256", content_digest: &digest,
        byte_size: 1000, media_format: "mp3", sample_rate_hz: Some(44100),
        channel_count: Some(2), duration_ms: Some(1000),
    }).await.expect("asset");
    let asset_public: sqlx::types::Uuid = sqlx::query_scalar("SELECT public_id FROM media_asset WHERE id = $1")
        .bind(asset.raw()).fetch_one(&db.pool).await.expect("asset public id");
    let job = JobId::generate();
    let payload = serde_json::json!({"asset": asset_public.to_string(), "action": "quarantine"}).to_string();
    jobs::enqueue_with_argument(&db.pool, job, JobKind::Publish, 0, &[], Timestamp::from_millis(0), &payload)
        .await.expect("enqueue");

    // Hold the asset row so the real handler cannot commit its mutation until
    // the attempt has been replaced by a newer owner epoch.
    let mut blocker = db.pool.begin().await.expect("blocker transaction");
    let _: (i64,) = sqlx::query_as("SELECT id FROM media_asset WHERE id = $1 FOR UPDATE")
        .bind(asset.raw()).fetch_one(&mut *blocker).await.expect("lock asset");
    let run_pool = db.pool.clone();
    let run = tokio::spawn(async move {
        melodee_api::jobs_runtime::run_once(&run_pool, "independent-stale-worker",
            &melodee_api::job_handlers::MoveHandler::new(), Timestamp::from_millis(1_700_000_000_000), 60_000).await
    });
    let job_internal: i64 = sqlx::query_scalar("SELECT id FROM job WHERE public_id = $1")
        .bind(job.public_id().as_uuid()).fetch_one(&db.pool).await.expect("job id");
    for _ in 0..100 {
        let state: String = sqlx::query_scalar("SELECT state FROM job WHERE id = $1")
            .bind(job_internal).fetch_one(&db.pool).await.expect("job state");
        if state == "running" { break; }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    sqlx::query("UPDATE job SET owner_epoch = owner_epoch + 1 WHERE id = $1")
        .bind(job_internal).execute(&db.pool).await.expect("replace attempt");
    blocker.commit().await.expect("release asset lock");
    let run_result = run.await.expect("join");
    let lifecycle: String = sqlx::query_scalar("SELECT lifecycle_state FROM media_asset WHERE id = $1")
        .bind(asset.raw()).fetch_one(&db.pool).await.expect("lifecycle");
    let audit: i64 = sqlx::query_scalar("SELECT count(*) FROM operations_audit WHERE action = 'storage.asset.quarantine_job'")
        .fetch_one(&db.pool).await.expect("audit");
    let result = serde_json::json!({
        "runResult": format!("{run_result:?}"),
        "lifecycleAfterStaleAttempt": lifecycle,
        "quarantineAuditRows": audit,
        "expected": "stale attempt has no externally visible quarantine or audit mutation",
        "actualRequirementMet": lifecycle == "available" && audit == 0,
    });
    println!("{}", serde_json::to_string_pretty(&result).unwrap());
    let passed = result["actualRequirementMet"].as_bool().unwrap();
    db.cleanup().await;
    if !passed { std::process::exit(1); }
}
