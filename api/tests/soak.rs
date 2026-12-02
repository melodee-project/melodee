//! Bounded soak regression (S6).
//!
//! This is a short deterministic repetition test for connection/session/job/report
//! churn. It is **not** a 24-hour endurance or resource-leak qualification; the
//! real soak/endurance run remains S6 work. It runs in the ordinary gate against a
//! disposable database and fails on any operation error or panic.

use std::time::Instant;

use melodee_api::auth::{AccountId, durable};
use melodee_api::store::Database;
use melodee_api::store::favorites;
use melodee_api::store::jobs as jobs_store;
use melodee_api::store::reports;
use melodee_domain::jobs::JobId;
use melodee_domain::jobs::JobKind;
use melodee_domain::reporting::Timestamp;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};

struct TestDb {
    name: String,
    admin: PgPool,
    pool: PgPool,
}

impl TestDb {
    async fn create() -> Self {
        let base = std::env::var("MELODEE_TEST_DATABASE_URL").expect(
            "MELODEE_TEST_DATABASE_URL must point at a disposable PostgreSQL database \
             (run `scripts/dev-db.sh run --test soak`)",
        );
        let options: PgConnectOptions = base.parse().expect("database URL");
        let base_name = options.get_database().unwrap_or_default().to_owned();
        assert!(base_name.starts_with("melodee_test"), "refusing database");
        let unique = format!(
            "{}_{}_{}",
            base_name,
            std::process::id(),
            melodee_domain::public_id::PublicId::<melodee_domain::public_id::kind::StorageVolume>::generate()
                .to_hyphenated()
        );
        let admin = PgPoolOptions::new()
            .max_connections(2)
            .connect_with(options.clone().database("postgres"))
            .await
            .expect("admin database");
        sqlx::query(AssertSqlSafe(format!("CREATE DATABASE \"{unique}\"")))
            .execute(&admin)
            .await
            .expect("create database");
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect_with(options.database(&unique))
            .await
            .expect("test database");
        Database::from_pool(pool.clone())
            .apply_migrations()
            .await
            .expect("migrations");
        Self {
            name: unique,
            admin,
            pool,
        }
    }

    async fn cleanup(self) {
        self.pool.close().await;
        sqlx::query(AssertSqlSafe(format!(
            "DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)",
            self.name
        )))
        .execute(&self.admin)
        .await
        .expect("drop database");
        self.admin.close().await;
    }
}

fn now() -> Timestamp {
    Timestamp::from_millis(1_700_000_000_000)
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // bounded churn sequence
async fn bounded_soak_repeats_auth_jobs_and_reports_without_failure() {
    let db = TestDb::create().await;
    let account = AccountId::from_public(melodee_domain::public_id::PublicId::generate());
    favorites::ensure_account(&db.pool, account.public_id(), "Soak Tester")
        .await
        .expect("account");
    let started = Instant::now();
    for index in 0..200_u64 {
        let at = Timestamp::from_millis(now().as_millis().saturating_add(index));
        let issued = durable::issue(&db.pool, account, "soak", at, 60_000, 3_600_000)
            .await
            .expect("issue");
        let raw = issued.token.expose();
        let authenticated = durable::authenticate(&db.pool, raw, at)
            .await
            .expect("authenticate");
        assert_eq!(authenticated.account, account);
        durable::revoke(&db.pool, raw, at).await.expect("revoke");
    }
    for index in 0..200_u32 {
        let job = JobId::generate();
        jobs_store::enqueue(
            &db.pool,
            job,
            JobKind::Cleanup,
            0,
            &[],
            Timestamp::from_millis(now().as_millis().saturating_add(u64::from(index))),
        )
        .await
        .expect("enqueue");
        let claimed = jobs_store::claim_next(
            &db.pool,
            "soak-worker",
            Timestamp::from_millis(now().as_millis().saturating_add(u64::from(index))),
            30_000,
        )
        .await
        .expect("claim")
        .expect("queued job must be claimable");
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
    }
    for _ in 0..50 {
        let summary = reports::catalog_summary(&db.pool).await.expect("summary");
        assert_eq!(summary.artists, 1, "system + soak artist");
        let _ = reports::storage_summary(&db.pool).await.expect("storage");
        let _ = reports::job_summary(&db.pool).await.expect("jobs");
    }
    let elapsed = started.elapsed();
    // Bounded regression budget: generous enough for a loaded CI runner but
    // small enough that an accidental blocking path is visible.
    assert!(
        elapsed.as_secs() < 60,
        "bounded soak exceeded 60 s: {elapsed:?}"
    );
    println!("bounded soak: 200 auth cycles, 200 job cycles, 50 report cycles in {elapsed:?}");
    db.cleanup().await;
}
