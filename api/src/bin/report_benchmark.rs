//! Disposable 40K report-cost rehearsal (S2-06/V27).
//!
//! **Not** a production/representative-corpus qualification. Seeding and report
//! queries run only against a disposable database whose name contains
//! `melodee_test`, with `MELODEE_ALLOW_BENCH=1` explicitly set.
//!
//! ```text
//! MELODEE_ALLOW_BENCH=1 MELODEE_TEST_DATABASE_URL=postgres://.../melodee_test_x \
//!   cargo run --bin report_benchmark
//! ```

use std::time::Instant;

use melodee_api::store::{Database, reports};
use melodee_domain::reporting::Timestamp;

const DEFAULT_TRACKS: i64 = 40_000;
const MAX_TRACKS: i64 = 600_000;

fn now() -> Timestamp {
    Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| {
                u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
            }),
    )
}

#[tokio::main]
#[allow(clippy::too_many_lines)] // guarded seed/measure sequence is intentionally linear
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let url = std::env::var("MELODEE_TEST_DATABASE_URL")?;
    if !url.contains("melodee_test") {
        return Err(
            "MELODEE_TEST_DATABASE_URL must name a disposable melodee_test database".into(),
        );
    }
    if std::env::var("MELODEE_ALLOW_BENCH").as_deref() != Ok("1") {
        return Err("set MELODEE_ALLOW_BENCH=1 to run the 40K rehearsal".into());
    }
    let tracks: i64 = std::env::var("MELODEE_BENCH_TRACKS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(DEFAULT_TRACKS);
    if !(1..=MAX_TRACKS).contains(&tracks) {
        return Err(format!("MELODEE_BENCH_TRACKS must be 1..={MAX_TRACKS}").into());
    }
    let db = Database::connect(&url).await?;
    db.apply_migrations().await?;
    let started = Instant::now();
    sqlx::query(
        "INSERT INTO track (public_id, title, title_key, created_at, updated_at) \
         SELECT gen_random_uuid(), 'Bench Track ' || i, 'bench track ' || i, now(), now() \
         FROM generate_series(1, $1) i",
    )
    .bind(tracks)
    .execute(db.pool())
    .await?;
    sqlx::query(
        "WITH numbered AS ( \
            SELECT id, row_number() OVER (ORDER BY id) AS rn FROM track ORDER BY id LIMIT $1 \
         ), n AS (SELECT count(*) AS total FROM numbered) \
         INSERT INTO listening_event \
         (public_id, listener_namespace, listener_id, event_namespace, event_value, track_id, \
          occurred_at, received_at, played_ms, playback_source, completion_status, qualification, \
          policy_revision) \
         SELECT gen_random_uuid(), 'bench', 'listener-1', 'bench', 'event-' || i, numbered.id, \
                now() - make_interval(secs => i * 86400.0 / $1), now(), 1000, 'native_api', 'completed', \
                'qualified', 1 \
         FROM generate_series(1, $1) i \
         JOIN numbered ON numbered.rn = ((i - 1) % (SELECT total FROM n)) + 1",
    )
    .bind(tracks)
    .execute(db.pool())
    .await?;
    sqlx::query(
        "INSERT INTO ingestion_operation \
         (public_id, operation_kind, source_namespace, source_generation, discovered_at, ready_at) \
         SELECT gen_random_uuid(), 'ingest', 'bench', 1, \
                now() - make_interval(secs => i * 86400.0 / $1), \
                now() - make_interval(secs => i * 86400.0 / $1) \
         FROM generate_series(1, $1) i",
    )
    .bind(tracks)
    .execute(db.pool())
    .await?;
    sqlx::query(
        "INSERT INTO ingestion_attempt \
         (public_id, operation_id, started_at, finished_at, terminal_outcome) \
         SELECT gen_random_uuid(), id, discovered_at, discovered_at + interval '1 second', \
                'new_publication' \
         FROM ingestion_operation",
    )
    .execute(db.pool())
    .await?;
    sqlx::query(
        "INSERT INTO ingestion_effect \
         (public_id, operation_id, attempt_id, source_generation, terminal_outcome, \
          audio_disposition, membership_action, metadata_effect, reason_code, tracks_created, \
          tracks_reused, artists_created, releases_created, memberships_added, assets_created, \
          assets_reused, metadata_fields_updated, policy_revision, registry_version, committed_at) \
         SELECT gen_random_uuid(), o.id, a.id, 1, 'new_publication', 'new_asset', 'added', \
                'updated', 'bench', 1, 0, 1, 1, 1, 1, 0, 1, 1, 1, o.discovered_at \
         FROM ingestion_operation o JOIN ingestion_attempt a ON a.operation_id = o.id",
    )
    .execute(db.pool())
    .await?;
    let seed_ms = started.elapsed().as_millis();
    let contention_workers: i64 = std::env::var("MELODEE_BENCH_CONTENTION")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let mut contention = Vec::new();
    if contention_workers > 0 {
        let mut workers = Vec::new();
        for worker in 0..contention_workers {
            let pool = db.pool().clone();
            workers.push(tokio::spawn(async move {
                sqlx::query(
                    "INSERT INTO listening_event \
                     (public_id, listener_namespace, listener_id, event_namespace, event_value, \
                      track_id, occurred_at, received_at, played_ms, playback_source, \
                      completion_status, qualification, policy_revision) \
                     SELECT gen_random_uuid(), 'bench-contention', 'w' || $1, 'bench', \
                            'cont-' || $1 || '-' || i, (SELECT id FROM track LIMIT 1), \
                            now() - make_interval(secs => i * 86400.0 / $2), now(), 1000, \
                            'native_api', 'completed', 'qualified', 1 \
                     FROM generate_series(1, $2) i",
                )
                .bind(worker)
                .bind(tracks)
                .execute(&pool)
                .await
            }));
        }
        contention = workers;
    }
    let at = now();
    let started = Instant::now();
    let catalog = reports::catalog_summary(db.pool()).await?;
    let catalog_ms = started.elapsed().as_millis();
    let started = Instant::now();
    let from = Timestamp::from_millis(at.as_millis().saturating_sub(24 * 60 * 60 * 1_000));
    let ingestion = reports::ingestion_report(db.pool(), from, at, "UTC").await?;
    let ingestion_ms = started.elapsed().as_millis();
    // Long reporting windows: the first read may pay for the rollup, a repeated
    // read of unchanged data must not. Each window is measured twice.
    let mut windows = serde_json::Map::new();
    for days in [2_u64, 30, 366] {
        let window_from = Timestamp::from_millis(
            at.as_millis()
                .saturating_sub(days.saturating_mul(24 * 60 * 60 * 1_000)),
        );
        let mut reads = Vec::new();
        let mut totals = serde_json::Value::Null;
        for _ in 0..2 {
            let read_started = Instant::now();
            let report = reports::ingestion_report(db.pool(), window_from, at, "UTC").await?;
            reads.push(read_started.elapsed().as_millis());
            totals = serde_json::to_value(&report.totals)?;
        }
        let recompute_started = Instant::now();
        let written = reports::recompute_ingestion(db.pool(), window_from, at, "UTC", None).await?;
        let recompute_ms = recompute_started.elapsed().as_millis();
        windows.insert(
            format!("{days}d"),
            serde_json::json!({
                "read1Ms": reads.first().copied().unwrap_or(0),
                "read2Ms": reads.get(1).copied().unwrap_or(0),
                "explicitRecomputeMs": recompute_ms,
                "rollupRowsWritten": written,
                "totals": totals,
            }),
        );
    }
    let started = Instant::now();
    let jobs = reports::job_summary(db.pool()).await?;
    let jobs_ms = started.elapsed().as_millis();
    let started = Instant::now();
    let storage = reports::storage_summary(db.pool()).await?;
    let storage_ms = started.elapsed().as_millis();
    let contention_started = Instant::now();
    for worker in contention {
        worker.await??;
    }
    let contention_ms = contention_started.elapsed().as_millis();
    println!(
        "{}",
        serde_json::json!({
            "scope": "synthetic_disposable",
            "requestedTracks": tracks,
            "tracks": catalog.tracks,
            "seedMs": seed_ms,
            "catalogMs": catalog_ms,
            "ingestionDays": ingestion.days.len(),
            "ingestionTotals": ingestion.totals,
            "ingestionMs": ingestion_ms,
            "ingestionWindows": windows,
            "jobsMs": jobs_ms,
            "storageMs": storage_ms,
            "contentionWorkers": contention_workers,
            "contentionWaitMs": contention_ms,
            "jobStates": jobs.by_state,
            "storageAssets": storage.assets_by_lifecycle,
        })
    );
    Ok(())
}
