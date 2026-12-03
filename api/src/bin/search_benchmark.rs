//! Disposable search-API benchmark (synthetic metadata only).
//!
//! Requires a `melodee_test*` database and `MELODEE_ALLOW_BENCH=1`. This measures
//! the actual published `/api/v1/search` endpoint over loopback HTTP; it is not a
//! real-media or production qualification.

use std::sync::Arc;
use std::time::Instant;

use futures_util::StreamExt;
use melodee_api::Database;
use melodee_api::http::{AppState, BuildInfo, NativeApi, VolumeRegistry, router_with_state};
use melodee_domain::public_id::PublicId;
use reqwest::Client;
use serde_json::json;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};

const DEFAULT_TRACKS: i64 = 40_000;
const MAX_TRACKS: i64 = 600_000;

async fn create_database() -> (PgPool, PgPool, String) {
    let base = std::env::var("MELODEE_TEST_DATABASE_URL")
        .expect("MELODEE_TEST_DATABASE_URL must point at a disposable database");
    let options: PgConnectOptions = base.parse().expect("database URL");
    let base_name = options.get_database().unwrap_or_default().to_owned();
    assert!(
        base_name.starts_with("melodee_test"),
        "refusing non-disposable database {base_name:?}"
    );
    let unique = format!(
        "{}_{}_{}",
        base_name,
        std::process::id(),
        PublicId::<melodee_domain::kind::StorageVolume>::generate().to_hyphenated()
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
        .expect("benchmark database");
    Database::from_pool(pool.clone())
        .apply_migrations()
        .await
        .expect("migrations");
    (admin, pool, unique)
}

async fn seed(pool: &PgPool, tracks: i64) -> u128 {
    let started = Instant::now();
    let artists = (tracks / 4).max(1);
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO artist (public_id, kind, display_name, name_key) \
         SELECT gen_random_uuid(), 'group', 'Search Artist ' || g, 'search artist ' || g \
         FROM generate_series(1, {artists}) g"
    )))
    .execute(pool)
    .await
    .expect("artists");
    let releases = (tracks / 4).max(1);
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO release \
         (public_id, title, title_key, release_kind, classification, main_artist_id, \
          original_year, year_precision) \
         SELECT gen_random_uuid(), 'Search Release ' || g, 'search release ' || g, \
                'real', 'studio', ((g - 1) % {artists}) + 1, 2024, 'year' \
         FROM generate_series(1, {releases}) g"
    )))
    .execute(pool)
    .await
    .expect("releases");
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO track (public_id, title, title_key) \
         SELECT gen_random_uuid(), \
                CASE WHEN g % 997 = 0 THEN 'Love Song ' || g \
                     WHEN g % 1013 = 0 THEN 'Café Münchén ' || g \
                     WHEN g % 4999 = 0 THEN 'The Long And Winding Road Remastered ' || g \
                     ELSE 'Search Track ' || g END, \
                CASE WHEN g % 997 = 0 THEN 'love song ' || g \
                     WHEN g % 1013 = 0 THEN 'café münchén ' || g \
                     WHEN g % 4999 = 0 THEN 'the long and winding road remastered ' || g \
                     ELSE 'search track ' || g END \
         FROM generate_series(1, {tracks}) g"
    )))
    .execute(pool)
    .await
    .expect("tracks");
    started.elapsed().as_millis()
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation
)]
fn percentile(values: &mut [f64], fraction: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f64::total_cmp);
    let index = ((values.len() - 1) as f64 * fraction).round() as usize;
    values[index]
}

fn proc_value(key: &str) -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix(key))
                .and_then(|line| line.split_whitespace().next())
                .and_then(|value| value.parse().ok())
        })
        .unwrap_or(0)
}

fn cpu_ticks() -> u64 {
    let fields: Vec<String> = std::fs::read_to_string("/proc/self/stat").map_or_else(
        |_| Vec::new(),
        |text| text.split_whitespace().map(str::to_owned).collect(),
    );
    let utime = fields
        .get(13)
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let stime = fields
        .get(14)
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    utime.saturating_add(stime)
}

/// Status-aware request for validation cases (empty/over-long query) where a
/// deliberate 400 is the correct result, not a failure.
async fn request_status(
    client: &Client,
    base: &str,
    token: &str,
    query: &str,
) -> (u16, usize, f64) {
    let started = Instant::now();
    let response = client
        .get(format!("{base}/api/v1/search"))
        .bearer_auth(token)
        .query(&[("q", query), ("limit", "25")])
        .send()
        .await;
    let elapsed = started.elapsed().as_secs_f64() * 1000.0;
    match response {
        Ok(response) => {
            let status = response.status().as_u16();
            let bytes = response.text().await.map_or(0, |body| body.len());
            (status, bytes, elapsed)
        }
        Err(_) => (0, 0, elapsed),
    }
}

async fn request(
    client: &Client,
    base: &str,
    token: &str,
    query: &str,
) -> (Result<usize, String>, f64) {
    let started = Instant::now();
    let response = client
        .get(format!("{base}/api/v1/search"))
        .bearer_auth(token)
        .query(&[("q", query), ("limit", "25")])
        .send()
        .await;
    let elapsed = started.elapsed().as_secs_f64() * 1000.0;
    match response {
        Ok(response) if response.status().is_success() => match response.text().await {
            Ok(text) => (Ok(text.len()), elapsed),
            Err(error) => (Err(error.to_string()), elapsed),
        },
        Ok(response) => {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            let body: String = body.chars().take(200).collect();
            (Err(format!("status {status}: {body}")), elapsed)
        }
        Err(error) => (Err(error.to_string()), elapsed),
    }
}

#[tokio::main]
#[allow(clippy::too_many_lines)]
async fn main() {
    assert_eq!(
        std::env::var("MELODEE_ALLOW_BENCH").as_deref(),
        Ok("1"),
        "set MELODEE_ALLOW_BENCH=1"
    );
    let tracks = std::env::var("MELODEE_BENCH_TRACKS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(DEFAULT_TRACKS)
        .clamp(1, MAX_TRACKS);
    let (admin, pool, database) = create_database().await;
    let seed_ms = seed(&pool, tracks).await;
    sqlx::query("ANALYZE")
        .execute(&pool)
        .await
        .expect("analyze");
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    melodee_api::store::favorites::ensure_account(&pool, account, "Search Benchmark")
        .await
        .expect("account");
    if std::env::var("MELODEE_BENCH_DEBUG").as_deref() == Ok("1") {
        let account_key = melodee_api::store::query::account_key(&pool, account.as_uuid())
            .await
            .expect("account key")
            .expect("account row");
        if let Err(error) =
            melodee_api::store::query::search(&pool, account_key, "search track", 25).await
        {
            eprintln!("SEARCH_DEBUG: {error:?}");
        }
    }
    let api = NativeApi::new(pool.clone(), VolumeRegistry::new());
    let issued = api
        .issue_session(account, "benchmark", 3_600_000, 86_400_000)
        .await
        .expect("session");
    let token = issued.token.expose().to_owned();
    let state = AppState::with_api(BuildInfo::new("melodee-api", "search-bench"), Arc::new(api));
    let app = router_with_state(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener");
    let address = listener.local_addr().expect("address");
    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("serve");
    });
    let base = format!("http://{address}");
    let client = Client::new();
    let queries = [
        ("rare", format!("Search Track {tracks}")),
        ("rare-mid", format!("Search Track {}", tracks / 2)),
        ("high-frequency", "Search Track".to_owned()),
        ("common-word", "Love Song".to_owned()),
        ("artist", format!("Search Artist {}", (tracks / 4).max(1))),
        ("release", format!("Search Release {}", (tracks / 4).max(1))),
        ("prefix", format!("Search Track {}", tracks / 10)),
        ("unicode", "Café Münchén".to_owned()),
        ("accent-folded", "cafe munchen".to_owned()),
        ("long", "a".repeat(180)),
        (
            "multiword",
            "the long and winding road remastered".to_owned(),
        ),
        ("miss", "zzzz-no-result".to_owned()),
        ("apostrophe", "Hoppípolla 'live'".to_owned()),
    ];
    let mut results = serde_json::Map::new();
    for (label, query) in queries {
        // One cold request, then 40 warm requests.
        let _ = request(&client, &base, &token, &query).await;
        let mut latencies = Vec::new();
        let mut failures = 0;
        let mut bytes = 0;
        for _ in 0..40 {
            let (result, ms) = request(&client, &base, &token, &query).await;
            match result {
                Ok(len) => {
                    latencies.push(ms);
                    bytes += len;
                }
                Err(_) => failures += 1,
            }
        }
        let avg = if latencies.is_empty() {
            0.0
        } else {
            let count = u32::try_from(latencies.len()).unwrap_or(u32::MAX);
            latencies.iter().sum::<f64>() / f64::from(count)
        };
        results.insert(
            label.to_owned(),
            json!({
                "query": query,
                "requests": latencies.len(),
                "failures": failures,
                "bytes": bytes,
                "avgMs": avg,
                "p50Ms": percentile(&mut latencies.clone(), 0.50),
                "p95Ms": percentile(&mut latencies.clone(), 0.95),
                "p99Ms": percentile(&mut latencies.clone(), 0.99),
            }),
        );
    }
    // Empty and over-long terms must be rejected with 400, not scanned.
    let mut validation = serde_json::Map::new();
    for (label, query) in [
        ("empty", String::new()),
        ("blank", "   ".to_owned()),
        ("over-long", "a".repeat(201)),
    ] {
        let (status, bytes, ms) = request_status(&client, &base, &token, &query).await;
        validation.insert(
            label.to_owned(),
            json!({"status": status, "bytes": bytes, "ms": ms}),
        );
    }
    // Query plans for the three native search shapes (prefix, substring, unicode).
    let plan_sql = "EXPLAIN (ANALYZE, BUFFERS) SELECT public_id, title, duration_ms, favorite, title_key, rank FROM ( \
           SELECT t.public_id, t.title, a.duration_ms, \
                  EXISTS (SELECT 1 FROM track_favorite f \
                          WHERE f.track_id = t.id AND f.account_id = $9) AS favorite, \
                  t.title_key, t.id, \
                  CASE WHEN t.title_key = $1 THEN 0 \
                       WHEN t.title_key LIKE $2 ESCAPE '\\' THEN 1 ELSE 2 END AS rank \
           FROM track t LEFT JOIN media_asset a ON a.id = t.preferred_asset_id \
           WHERE t.retired_at IS NULL \
             AND (t.title_key = $1 OR t.title_key LIKE $2 ESCAPE '\\' \
                  OR ($3::bool AND t.title_key LIKE $4 ESCAPE '\\')) \
         ) x \
         WHERE ($5::int IS NULL OR (rank, title_key COLLATE \"C\", public_id) > ($5, $6::text COLLATE \"C\", $7::uuid)) \
         ORDER BY rank, title_key COLLATE \"C\", public_id LIMIT $8";
    let account_key: i64 = sqlx::query_scalar("SELECT id FROM account WHERE public_id = $1")
        .bind(account.as_uuid())
        .fetch_one(&pool)
        .await
        .expect("account key");
    let mut plans = serde_json::Map::new();
    for (label, key, prefix, allow_substring) in [
        (
            "prefix",
            format!("search track {}", tracks / 10),
            format!("search track {}%", tracks / 10),
            true,
        ),
        (
            "substring",
            "search track".to_owned(),
            "search track%".to_owned(),
            true,
        ),
        (
            "unicode",
            "café münchén".to_owned(),
            "café münchén%".to_owned(),
            true,
        ),
    ] {
        let pattern = format!("%{key}%");
        let rows: Vec<(String,)> = sqlx::query_as(AssertSqlSafe(plan_sql.to_owned()))
            .bind(&key)
            .bind(&prefix)
            .bind(allow_substring)
            .bind(&pattern)
            .bind(None::<i32>)
            .bind(None::<String>)
            .bind(None::<sqlx::types::Uuid>)
            .bind(25_i64)
            .bind(account_key)
            .fetch_all(&pool)
            .await
            .expect("search plan");
        plans.insert(
            label.to_owned(),
            json!(rows.into_iter().map(|(line,)| line).collect::<Vec<_>>()),
        );
    }
    // Bounded concurrent high-frequency throughput.
    let started = Instant::now();
    let outcomes: Vec<Result<usize, String>> = futures_util::stream::iter(0..200)
        .map(|_| {
            let client = client.clone();
            let base = base.clone();
            let token = token.clone();
            async move { request(&client, &base, &token, "Search Track").await.0 }
        })
        .buffer_unordered(16)
        .collect()
        .await;
    let concurrency_ms = started.elapsed().as_secs_f64() * 1000.0;
    let failures: Vec<String> = outcomes
        .iter()
        .filter_map(|outcome| outcome.as_ref().err().cloned())
        .collect();
    println!(
        "{}",
        json!({
            "scope": "synthetic_search_api",
            "tracks": tracks,
            "seedMs": seed_ms,
            "queries": results,
            "validation": validation,
            "plans": plans,
            "rssKb": proc_value("VmRSS:"),
            "peakRssKb": proc_value("VmHWM:"),
            "processCpuTicks": cpu_ticks(),
            "concurrentRequests": outcomes.len(),
            "concurrentFailures": failures.len(),
            "concurrentFailureSamples": failures.iter().take(3).collect::<Vec<_>>(),
            "concurrentMs": concurrency_ms,
            "database": database,
        })
    );
    pool.close().await;
    if std::env::var("MELODEE_BENCH_KEEP").as_deref() != Ok("1") {
        let _ = sqlx::query(AssertSqlSafe(format!("DROP DATABASE \"{database}\"")))
            .execute(&admin)
            .await;
    }
    admin.close().await;
}
