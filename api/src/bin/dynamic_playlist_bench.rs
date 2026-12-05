//! Disposable dynamic-playlist performance probe (DP-09).
//!
//! Requires `MELODEE_TEST_DATABASE_URL` (name starting `melodee_test`) and
//! `MELODEE_ALLOW_BENCH=1`. Seeds a synthetic catalog, then measures bounded
//! builds, page reads, snapshots and batched summaries. It never uses real media
//! or listener data.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use std::time::Instant;

use melodee_api::playlist::authorization::Actor;
use melodee_api::playlist::{definition, evaluation};
use melodee_api::store::Database;
use melodee_api::store::playlists::{ManagementScope, ResultOrder, ResultPolicy, Visibility};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use serde_json::json;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};

fn now() -> Timestamp {
    Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| {
                u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
            }),
    )
}

fn now_ms() -> i64 {
    i64::try_from(now().as_millis()).unwrap_or(i64::MAX)
}

fn summary(mut samples: Vec<f64>) -> serde_json::Value {
    samples.sort_by(f64::total_cmp);
    let percentile = |p: f64| {
        if samples.is_empty() {
            0.0
        } else {
            samples[((samples.len() - 1) as f64 * p).round() as usize]
        }
    };
    json!({
        "count": samples.len(),
        "medianMs": percentile(0.5),
        "p95Ms": percentile(0.95),
        "maxMs": samples.last().copied().unwrap_or(0.0),
    })
}

async fn isolated_db() -> (PgPool, PgPool, String) {
    let base = std::env::var("MELODEE_TEST_DATABASE_URL")
        .expect("MELODEE_TEST_DATABASE_URL must point at a disposable database");
    let options: PgConnectOptions = base.parse().expect("database URL");
    let base_name = options.get_database().unwrap_or_default().to_owned();
    assert!(
        base_name.starts_with("melodee_test"),
        "refusing {base_name:?}"
    );
    let unique = format!(
        "{}_{}_{}",
        base_name,
        std::process::id(),
        PublicId::<kind::StorageVolume>::generate().to_hyphenated()
    );
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options.clone().database("postgres"))
        .await
        .expect("admin");
    sqlx::query(AssertSqlSafe(format!("CREATE DATABASE \"{unique}\"")))
        .execute(&admin)
        .await
        .expect("create database");
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect_with(options.database(&unique))
        .await
        .expect("pool");
    Database::from_pool(pool.clone())
        .apply_migrations()
        .await
        .expect("migrations");
    (pool, admin, unique)
}

#[tokio::main]
#[allow(clippy::too_many_lines)]
async fn main() {
    assert!(
        std::env::var("MELODEE_ALLOW_BENCH").as_deref() == Ok("1"),
        "set MELODEE_ALLOW_BENCH=1 to run the disposable benchmark"
    );
    let tracks: i64 = std::env::var("MELODEE_BENCH_TRACKS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(40_000);
    let vary_summary_queries = std::env::var("MELODEE_BENCH_SUMMARY_VARY").as_deref() == Ok("1");
    let summary_definitions: usize = std::env::var("MELODEE_BENCH_SUMMARY_DEFINITIONS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    let iterations: usize = std::env::var("MELODEE_BENCH_ITERATIONS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(20);
    let (pool, admin, name) = isolated_db().await;

    let account_public = PublicId::<kind::Account>::generate();
    let (account_key,): (i64,) = sqlx::query_as(
        "INSERT INTO account (public_id, display_name) VALUES ($1, 'bench') RETURNING id",
    )
    .bind(account_public.as_uuid())
    .fetch_one(&pool)
    .await
    .expect("account");

    let seed_started = Instant::now();
    sqlx::query(
        "INSERT INTO track (public_id, title, title_key) \
         SELECT gen_random_uuid(), 'Synthetic ' || lpad(g::text, 6, '0'), \
                'synthetic ' || lpad(g::text, 6, '0') FROM generate_series(1, $1) g",
    )
    .bind(tracks)
    .execute(&pool)
    .await
    .expect("tracks");
    sqlx::query("INSERT INTO track_favorite (account_id, track_id) SELECT $1, id FROM track")
        .bind(account_key)
        .execute(&pool)
        .await
        .expect("favorites");
    let seed_ms = seed_started.elapsed().as_secs_f64() * 1_000.0;

    let actor = Actor {
        account: account_public,
        account_key,
        admin_catalog: false,
        scopes: None,
    };
    let definition = definition::create(
        &pool,
        &actor,
        now(),
        ManagementScope::Personal,
        &definition::DefinitionInput {
            title: "Benchmark favorites".to_owned(),
            description: None,
            visibility: Visibility::Private,
            mql_version: "mql/1".to_owned(),
            mql_query: "preference.favorite = true".to_owned(),
            result_policy: ResultPolicy {
                order: ResultOrder::Random,
                max_tracks: 100,
            },
        },
        true,
    )
    .await
    .expect("definition");

    let mut build_ms = Vec::new();
    let mut page_ms = Vec::new();
    let mut snapshot_ms = Vec::new();
    let mut evaluation_id = None;
    for index in 0..iterations {
        let started = Instant::now();
        let opened = evaluation::begin_saved(
            &pool,
            &actor,
            now_ms(),
            definition.public_id,
            1,
            None,
            Some(25),
            None,
        )
        .await
        .expect("build");
        build_ms.push(started.elapsed().as_secs_f64() * 1_000.0);
        if index == iterations - 1 {
            evaluation_id = Some(opened.header.public_id);
            let page_started = Instant::now();
            evaluation::read_page(
                &pool,
                &actor,
                now_ms(),
                opened.header.public_id,
                Some(100),
                None,
            )
            .await
            .expect("page");
            page_ms.push(page_started.elapsed().as_secs_f64() * 1_000.0);
            let snapshot_started = Instant::now();
            let snapshot = evaluation::snapshot(&pool, &actor, now_ms(), opened.header.public_id)
                .await
                .expect("snapshot");
            assert_eq!(snapshot.items.len(), 100, "complete bounded snapshot");
            snapshot_ms.push(snapshot_started.elapsed().as_secs_f64() * 1_000.0);
        }
        evaluation::cancel(&pool, &actor, opened.header.public_id)
            .await
            .expect("cancel");
    }

    // Concurrent admission is bounded by the five-live-session account limit.
    let mut concurrent_build_ms = Vec::new();
    let mut tasks = Vec::new();
    for _ in 0..5 {
        let pool = pool.clone();
        let actor = actor.clone();
        let playlist = definition.public_id;
        tasks.push(tokio::spawn(async move {
            let started = Instant::now();
            let opened =
                evaluation::begin_saved(&pool, &actor, now_ms(), playlist, 1, None, Some(25), None)
                    .await
                    .expect("concurrent build");
            let elapsed = started.elapsed().as_secs_f64() * 1_000.0;
            evaluation::cancel(&pool, &actor, opened.header.public_id)
                .await
                .expect("cancel");
            (opened.header.public_id, elapsed)
        }));
    }
    for task in tasks {
        let (_session, elapsed) = task.await.expect("join");
        concurrent_build_ms.push(elapsed);
    }
    // Concurrent page reads against one fresh frozen session.
    let mut concurrent_page_ms = Vec::new();
    let page_session = evaluation::begin_saved(
        &pool,
        &actor,
        now_ms(),
        definition.public_id,
        1,
        None,
        Some(100),
        None,
    )
    .await
    .expect("page session");
    let mut readers = Vec::new();
    for _ in 0..10 {
        let pool = pool.clone();
        let actor = actor.clone();
        let session = page_session.header.public_id;
        readers.push(tokio::spawn(async move {
            let started = Instant::now();
            evaluation::read_page(&pool, &actor, now_ms(), session, Some(100), None)
                .await
                .expect("concurrent page");
            started.elapsed().as_secs_f64() * 1_000.0
        }));
    }
    for reader in readers {
        concurrent_page_ms.push(reader.await.expect("join"));
    }
    evaluation::cancel(&pool, &actor, page_session.header.public_id)
        .await
        .expect("cancel page session");

    let program = melodee_api::mql::parse("preference.favorite = true").expect("program");
    let policy = ResultPolicy {
        order: ResultOrder::Random,
        max_tracks: 100,
    };
    let targets = vec![(definition.public_id, program, policy)];
    let mut summary_ms = Vec::new();
    for _ in 0..iterations {
        let started = Instant::now();
        let summaries = evaluation::bounded_summaries(&pool, &actor, &targets)
            .await
            .expect("summary");
        summary_ms.push(started.elapsed().as_secs_f64() * 1_000.0);
        assert_eq!(summaries[&definition.public_id].result_count, 100);
    }
    // Protocol-list projection: N definitions in one batched summary request.
    let mut many_targets = Vec::with_capacity(summary_definitions);
    for index in 0..summary_definitions {
        let created = definition::create(
            &pool,
            &actor,
            now(),
            ManagementScope::Personal,
            &definition::DefinitionInput {
                title: format!("Benchmark summary {index:04}"),
                description: None,
                visibility: Visibility::Private,
                mql_version: "mql/1".to_owned(),
                mql_query: if vary_summary_queries {
                    format!("track.title contains 'Synthetic {:06}'", index + 1)
                } else {
                    "preference.favorite = true".to_owned()
                },
                result_policy: ResultPolicy {
                    order: ResultOrder::Random,
                    max_tracks: 100,
                },
            },
            true,
        )
        .await
        .expect("summary definition");
        let program = if vary_summary_queries {
            melodee_api::mql::parse(&format!(
                "track.title contains 'Synthetic {:06}'",
                index + 1
            ))
            .expect("program")
        } else {
            melodee_api::mql::parse("preference.favorite = true").expect("program")
        };
        many_targets.push((
            created.public_id,
            program,
            ResultPolicy {
                order: ResultOrder::Random,
                max_tracks: 100,
            },
        ));
    }
    let mut many_summary_ms = Vec::new();
    for _ in 0..3 {
        let started = Instant::now();
        let summaries = evaluation::bounded_summaries(&pool, &actor, &many_targets)
            .await
            .expect("many summaries");
        many_summary_ms.push(started.elapsed().as_secs_f64() * 1_000.0);
        assert_eq!(summaries.len(), summary_definitions);
    }

    // Bounded Cleanup reclamation of expired headers.
    let mut expired = Vec::new();
    for _ in 0..5 {
        let opened = evaluation::begin_saved(
            &pool,
            &actor,
            now_ms(),
            definition.public_id,
            1,
            None,
            Some(25),
            None,
        )
        .await
        .expect("cleanup seed");
        expired.push(opened.header.public_id);
    }
    let ids: Vec<sqlx::types::Uuid> = expired.iter().map(|id| id.as_uuid()).collect();
    sqlx::query(
        "UPDATE playlist_evaluation SET created_at = now() - interval '20 minutes', \
                expires_at = now() - interval '1 second' WHERE public_id = ANY($1)",
    )
    .bind(&ids)
    .execute(&pool)
    .await
    .expect("expire");
    let cleanup_started = Instant::now();
    let removed = melodee_api::store::playlist_evaluations::cleanup(&pool, now_ms(), 20)
        .await
        .expect("cleanup");
    let cleanup_ms = cleanup_started.elapsed().as_secs_f64() * 1_000.0;
    assert!(removed >= 5);

    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "schema": "melodee-dynamic-playlist-benchmark/1",
            "tracks": tracks,
            "iterations": iterations,
            "seedMs": seed_ms,
            "buildCap100": summary(build_ms),
            "pageRead100": summary(page_ms),
            "snapshotCap100": summary(snapshot_ms),
            "batchedSummaryOneDefinition": summary(summary_ms),
            "batchedSummaryDefinitions": summary_definitions,
            "batchedSummaryMany": summary(many_summary_ms),
            "concurrentBuilds5": summary(concurrent_build_ms),
            "concurrentPageReads10": summary(concurrent_page_ms),
            "cleanupExpiredHeadersMs": cleanup_ms,
            "cleanupRemoved": removed,
            "evaluationId": evaluation_id.map(melodee_domain::public_id::PublicId::to_hyphenated),
        }))
        .expect("json")
    );

    pool.close().await;
    sqlx::query(AssertSqlSafe(format!(
        "DROP DATABASE IF EXISTS \"{name}\" WITH (FORCE)"
    )))
    .execute(&admin)
    .await
    .expect("drop");
    admin.close().await;
}
