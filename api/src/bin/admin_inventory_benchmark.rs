//! Disposable administrative inventory benchmark (synthetic metadata only).

use std::sync::Arc;
use std::time::Instant;

use melodee_api::Database;
use melodee_api::http::{AppState, BuildInfo, NativeApi, VolumeRegistry, router_with_state};
use melodee_domain::public_id::PublicId;
use reqwest::Client;
use serde_json::json;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};

const DEFAULT_TRACKS: i64 = 40_000;

async fn create_database() -> (PgPool, PgPool, String) {
    let base = std::env::var("MELODEE_TEST_DATABASE_URL")
        .expect("MELODEE_TEST_DATABASE_URL must point at a disposable database");
    let options: PgConnectOptions = base.parse().expect("database URL");
    let base_name = options.get_database().unwrap_or_default().to_owned();
    assert!(
        base_name.starts_with("melodee_test"),
        "refusing non-disposable"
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
        .expect("admin");
    sqlx::query(AssertSqlSafe(format!("CREATE DATABASE \"{unique}\"")))
        .execute(&admin)
        .await
        .expect("create");
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect_with(options.database(&unique))
        .await
        .expect("pool");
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
         SELECT gen_random_uuid(), 'group', 'Inventory Artist ' || g, 'inventory artist ' || g \
         FROM generate_series(1, {artists}) g"
    )))
    .execute(pool)
    .await
    .expect("artists");
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO track (public_id, title, title_key) \
         SELECT gen_random_uuid(), 'Inventory Track ' || g, 'inventory track ' || g \
         FROM generate_series(1, {tracks}) g"
    )))
    .execute(pool)
    .await
    .expect("tracks");
    let (volume,): (i64,) = sqlx::query_as(
        "INSERT INTO storage_volume (public_id, name, kind, mount_path) \
         VALUES (gen_random_uuid(), 'bench', 'local', '/tmp/melodee-inventory-bench') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .expect("volume");
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO media_asset \
         (public_id, track_id, digest_algorithm, content_digest, byte_size, media_format, \
          sample_rate_hz, channel_count, duration_ms) \
         SELECT gen_random_uuid(), t.id, 'sha256', \
                encode(sha256(convert_to(t.id::text, 'UTF8')), 'hex'), 1000, 'mp3', \
                44100, 2, 1000 \
         FROM track t ORDER BY t.id LIMIT {tracks}"
    )))
    .execute(pool)
    .await
    .expect("assets");
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO asset_location \
         (asset_id, volume_id, relative_path, byte_size, state, generation, owner_epoch, \
          published_at, verified_at) \
         SELECT a.id, {volume}, 'objects/sha256/' || a.id || '.mp3', 1000, 'verified', 1, 1, \
                now(), now() \
         FROM media_asset a ORDER BY a.id LIMIT {tracks}"
    )))
    .execute(pool)
    .await
    .expect("locations");
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO job (public_id, kind, state, attempts, max_attempts, run_after) \
         SELECT gen_random_uuid(), 'cleanup', 'succeeded', 1, 3, now() \
         FROM generate_series(1, {tracks})"
    )))
    .execute(pool)
    .await
    .expect("jobs");
    sqlx::query("ANALYZE").execute(pool).await.expect("analyze");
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
    values[((values.len() - 1) as f64 * fraction).round() as usize]
}

async fn request(client: &Client, base: &str, token: &str, path: &str) -> Result<f64, String> {
    let started = Instant::now();
    let response = client
        .get(format!("{base}{path}"))
        .bearer_auth(token)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let status = response.status();
    let body = response.text().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(format!(
            "{status}: {}",
            body.chars().take(160).collect::<String>()
        ));
    }
    Ok(started.elapsed().as_secs_f64() * 1000.0)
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
        .clamp(1, 600_000);
    let (admin, pool, database) = create_database().await;
    let seed_ms = seed(&pool, tracks).await;
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    melodee_api::store::favorites::ensure_account(&pool, account, "Inventory Benchmark")
        .await
        .expect("account");
    for capability in ["admin_jobs", "admin_storage"] {
        melodee_api::store::operations::grant_capability(&pool, account, capability, "benchmark")
            .await
            .expect("capability");
    }
    let api = NativeApi::new(pool.clone(), VolumeRegistry::new());
    let issued = api
        .issue_session(account, "benchmark", 3_600_000, 86_400_000)
        .await
        .expect("session");
    let token = issued.token.expose().to_owned();
    let state = AppState::with_api(
        BuildInfo::new("melodee-api", "inventory-bench"),
        Arc::new(api),
    );
    let app = router_with_state(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener");
    let address = listener.local_addr().expect("address");
    tokio::spawn(async move { axum::serve(listener, app).await.expect("serve") });
    let base = format!("http://{address}");
    let client = Client::new();
    let mut result = serde_json::Map::new();
    for (label, path) in [
        ("assets", "/api/v1/admin/storage/assets?limit=25"),
        ("jobs", "/api/v1/admin/jobs?limit=25"),
    ] {
        let _ = request(&client, &base, &token, path).await;
        let mut latencies = Vec::new();
        let mut failures = 0;
        for _ in 0..20 {
            match request(&client, &base, &token, path).await {
                Ok(ms) => latencies.push(ms),
                Err(_) => failures += 1,
            }
        }
        let mut sorted = latencies.clone();
        result.insert(
            label.to_owned(),
            json!({
                "requests": latencies.len(),
                "failures": failures,
                "p50Ms": percentile(&mut sorted, 0.50),
                "p95Ms": percentile(&mut sorted, 0.95),
                "p99Ms": percentile(&mut sorted, 0.99),
            }),
        );
    }
    let database_bytes: i64 = sqlx::query_scalar("SELECT pg_database_size(current_database())")
        .fetch_one(&pool)
        .await
        .expect("db size");
    let index_bytes: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(pg_relation_size(indexrelid)), 0)::bigint FROM pg_index",
    )
    .fetch_one(&pool)
    .await
    .expect("index size");
    println!(
        "{}",
        json!({
            "scope": "synthetic_admin_inventory",
            "tracks": tracks,
            "seedMs": seed_ms,
            "databaseBytes": database_bytes,
            "indexBytes": index_bytes,
            "operations": result,
        })
    );
    pool.close().await;
    let _ = sqlx::query(AssertSqlSafe(format!("DROP DATABASE \"{database}\"")))
        .execute(&admin)
        .await;
    admin.close().await;
}
