//! Disposable S4/S5/S6 benchmark: MQL, playlists, history/charts, user-state
//! export and the compatibility adapters over synthetic metadata.
//!
//! Requires `MELODEE_TEST_DATABASE_URL` (name starting `melodee_test`) and
//! `MELODEE_ALLOW_BENCH=1`. It measures the real loopback HTTP endpoints, not
//! production capacity, and never uses real media or listener data.

use std::sync::Arc;
use std::time::Instant;

use futures_util::StreamExt;
use melodee_api::Database;
use melodee_api::http::{AppState, BuildInfo, NativeApi, VolumeRegistry, router_with_state};
use melodee_domain::public_id::PublicId;
use reqwest::Client;
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};

/// Mirrors `SONG_SELECT` in `src/compat/subsonic.rs`; the benchmark records the
/// plan for the exact projection the adapter sorts with `ORDER BY random()`.
const RANDOM_SONGS_SQL: &str = "SELECT t.public_id AS track_id, t.title, \
     m.duration_ms, m.byte_size, m.media_format, \
     r.public_id AS release_id, r.title AS release_title, r.original_year AS year, \
     ar.public_id AS artist_id, ar.display_name AS artist_name, mbr.position, \
     (SELECT g.name FROM track_genre tg JOIN genre g ON g.id = tg.genre_id \
       WHERE tg.track_id = t.id ORDER BY g.name LIMIT 1) AS genre, \
     aw.public_id AS artwork_id, \
     (f.track_id IS NOT NULL) AS starred, \
     (EXTRACT(EPOCH FROM f.favorited_at) * 1000)::bigint::text AS favorited_at, \
     tr.rating \
     FROM track t \
     LEFT JOIN LATERAL (SELECT mbr.* FROM release_membership mbr \
                         WHERE mbr.track_id = t.id ORDER BY mbr.release_id, mbr.position \
                         LIMIT 1) mbr ON TRUE \
     LEFT JOIN release r ON r.id = mbr.release_id \
     LEFT JOIN artist ar ON ar.id = r.main_artist_id \
     LEFT JOIN media_asset m ON m.id = t.preferred_asset_id \
     LEFT JOIN artwork aw ON aw.owner_kind = 'track' \
          AND aw.owner_public_id = t.public_id AND aw.retired_at IS NULL \
     LEFT JOIN track_favorite f ON f.track_id = t.id AND f.account_id = $1 \
     LEFT JOIN track_rating tr ON tr.track_id = t.id AND tr.account_id = $1 \
     WHERE t.retired_at IS NULL";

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
        .max_connections(16)
        .connect_with(options.database(&unique))
        .await
        .expect("benchmark database");
    Database::from_pool(pool.clone())
        .apply_migrations()
        .await
        .expect("migrations");
    // Optional statement statistics for the authentication read-cost section;
    // absent when the disposable server did not preload the extension.
    let _ = sqlx::query("CREATE EXTENSION IF NOT EXISTS pg_stat_statements")
        .execute(&pool)
        .await;
    (admin, pool, unique)
}

#[allow(
    clippy::too_many_lines,
    clippy::useless_format,
    clippy::cast_possible_truncation
)]
async fn seed(
    pool: &PgPool,
    tracks: i64,
    account: PublicId<melodee_domain::kind::Account>,
) -> u128 {
    let started = Instant::now();
    melodee_api::store::favorites::ensure_account(pool, account, "Listener Benchmark")
        .await
        .expect("account");
    let releases = (tracks / 5_000).max(1);
    let artists = (releases / 10).max(1);
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO artist (public_id, kind, display_name, name_key) \
         SELECT gen_random_uuid(), 'group', 'Bench Artist ' || g, 'bench artist ' || g \
         FROM generate_series(1, {artists}) g"
    )))
    .execute(pool)
    .await
    .expect("artists");
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO release \
         (public_id, title, title_key, release_kind, classification, main_artist_id, \
          original_year, year_precision) \
         SELECT gen_random_uuid(), 'Bench Release ' || g, 'bench release ' || g, \
                'real', 'studio', ((g - 1) % {artists}) + 1, 2024, 'year' \
         FROM generate_series(1, {releases}) g"
    )))
    .execute(pool)
    .await
    .expect("releases");
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO track (public_id, title, title_key) \
         SELECT gen_random_uuid(), 'Bench Track ' || g, 'bench track ' || g \
         FROM generate_series(1, {tracks}) g"
    )))
    .execute(pool)
    .await
    .expect("tracks");
    sqlx::query(AssertSqlSafe(format!(
        "WITH t AS (SELECT id, row_number() OVER (ORDER BY id) rn FROM track), \
              r AS (SELECT id, row_number() OVER (ORDER BY id) rn FROM release) \
         INSERT INTO release_membership \
         (public_id, release_id, track_id, disc_number, position) \
         SELECT gen_random_uuid(), r.id, t.id, 1, ((t.rn - 1) % 5000)::smallint + 1 \
         FROM t JOIN r ON r.rn = ((t.rn - 1) / 5000) + 1"
    )))
    .execute(pool)
    .await
    .expect("memberships");
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO track_favorite (account_id, track_id, source) \
         SELECT a.id, t.id, 'benchmark' FROM account a, \
         (SELECT id, row_number() OVER (ORDER BY id) rn FROM track) t \
         WHERE a.public_id = $1 AND t.rn % 10 = 1",
    )))
    .bind(account.as_uuid())
    .execute(pool)
    .await
    .expect("favorites");
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO track_rating (account_id, track_id, rating, source) \
         SELECT a.id, t.id, 2 + (t.rn % 4)::smallint, 'benchmark' FROM account a, \
         (SELECT id, row_number() OVER (ORDER BY id) rn FROM track) t \
         WHERE a.public_id = $1 AND t.rn % 20 = 1"
    )))
    .bind(account.as_uuid())
    .execute(pool)
    .await
    .expect("ratings");
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO listening_event \
         (public_id, listener_namespace, listener_id, event_namespace, event_value, \
          track_id, occurred_at, played_ms, playback_source, completion_status, \
          qualification, policy_revision) \
         SELECT gen_random_uuid(), 'account', $1::text, 'benchmark', 'event-' || t.rn, \
                t.id, now() - make_interval(days => (t.rn % 365)::int), 30000, \
                'native_api', 'completed', 'qualified', 1 \
         FROM (SELECT id, row_number() OVER (ORDER BY id) rn FROM track) t \
         WHERE t.rn % 2 = 0"
    )))
    .bind(account.to_hyphenated())
    .execute(pool)
    .await
    .expect("listening events");
    sqlx::query(AssertSqlSafe(format!(
        "WITH a AS (SELECT id FROM account WHERE public_id = $1), \
              t AS (SELECT id, row_number() OVER (ORDER BY id) rn FROM track) \
         INSERT INTO playlist (public_id, account_id, title, title_key, kind, visibility, revision) \
         SELECT gen_random_uuid(), a.id, 'Bench Static', 'bench static', 'static', 'private', 1 \
         FROM a"
    )))
    .bind(account.as_uuid())
    .execute(pool)
    .await
    .expect("static playlist");
    sqlx::query(
        "WITH p AS (SELECT id FROM playlist WHERE title_key = 'bench static'), \
              t AS (SELECT id, row_number() OVER (ORDER BY id) rn FROM track) \
         INSERT INTO playlist_entry (public_id, playlist_id, track_id, position) \
         SELECT gen_random_uuid(), p.id, t.id, (t.rn % 200 + 1)::int \
         FROM p, t CROSS JOIN generate_series(1, 1) WHERE t.rn <= 200",
    )
    .execute(pool)
    .await
    .expect("static entries");
    sqlx::query(
        "INSERT INTO playlist \
         (public_id, account_id, title, title_key, kind, visibility, mql_query, mql_version, revision) \
         SELECT gen_random_uuid(), a.id, 'Bench Dynamic', 'bench dynamic', 'dynamic', 'private', \
                'preference.favorite = true', 'mql/1', 1 FROM account a WHERE a.public_id = $1",
    )
    .bind(account.as_uuid())
    .execute(pool)
    .await
    .expect("dynamic playlist");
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

/// Read one `/proc/self/status` value in KiB (or the field's native unit).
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

/// Reset `VmHWM` so the next peak sample covers a single measured operation.
fn reset_peak_rss() {
    let _ = std::fs::write("/proc/self/clear_refs", "5");
}

fn fd_count() -> u64 {
    std::fs::read_dir("/proc/self/fd")
        .map_or(0, |entries| u64::try_from(entries.count()).unwrap_or(0))
}

/// Live database transaction counter, used to attribute one authentication to
/// one read transaction rather than guessing from source.
async fn xact_commits(pool: &PgPool) -> i64 {
    let row: (i64,) = sqlx::query_as(
        "SELECT xact_commit FROM pg_stat_database WHERE datname = current_database()",
    )
    .fetch_one(pool)
    .await
    .expect("database statistics");
    row.0
}

/// Request that also returns the parsed JSON body (distribution checks).
async fn request_value(client: &Client, base: &str, path: &str) -> (Result<Value, String>, f64) {
    let started = Instant::now();
    let result = client.get(format!("{base}{path}")).send().await;
    let elapsed = started.elapsed().as_secs_f64() * 1000.0;
    match result {
        Ok(response) if response.status().is_success() => match response.json::<Value>().await {
            Ok(value) => (Ok(value), elapsed),
            Err(error) => (Err(error.to_string()), elapsed),
        },
        Ok(response) => {
            let status = response.status();
            let body: String = response
                .text()
                .await
                .unwrap_or_default()
                .chars()
                .take(200)
                .collect();
            (Err(format!("status {status}: {body}")), elapsed)
        }
        Err(error) => (Err(error.to_string()), elapsed),
    }
}

async fn request(
    client: &Client,
    base: &str,
    token: &str,
    method: reqwest::Method,
    path: &str,
    body: Option<Value>,
    headers: &[(&str, String)],
) -> (Result<usize, String>, f64) {
    let started = Instant::now();
    let mut builder = client
        .request(method, format!("{base}{path}"))
        .bearer_auth(token);
    for (name, value) in headers {
        builder = builder.header(*name, value);
    }
    if let Some(body) = body {
        builder = builder.json(&body);
    }
    let response = builder.send().await;
    let elapsed = started.elapsed().as_secs_f64() * 1000.0;
    match response {
        Ok(response) if response.status().is_success() => match response.text().await {
            Ok(text) => (Ok(text.len()), elapsed),
            Err(error) => (Err(error.to_string()), elapsed),
        },
        Ok(response) => {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            let body: String = body.chars().take(240).collect();
            (Err(format!("status {status}: {body}")), elapsed)
        }
        Err(error) => (Err(error.to_string()), elapsed),
    }
}

#[allow(clippy::too_many_arguments, clippy::cast_precision_loss)]
async fn measure(
    client: &Client,
    base: &str,
    token: &str,
    label: &str,
    method: reqwest::Method,
    path: &str,
    body: Option<Value>,
    headers: &[(&str, String)],
    iterations: usize,
) -> Value {
    let _ = request(
        client,
        base,
        token,
        method.clone(),
        path,
        body.clone(),
        headers,
    )
    .await;
    let mut latencies = Vec::new();
    let mut failures = 0;
    let mut bytes = 0;
    for _ in 0..iterations {
        let (result, ms) = request(
            client,
            base,
            token,
            method.clone(),
            path,
            body.clone(),
            headers,
        )
        .await;
        match result {
            Ok(len) => {
                latencies.push(ms);
                bytes += len;
            }
            Err(_) => failures += 1,
        }
    }
    let count = if latencies.is_empty() {
        0.0
    } else {
        latencies.iter().sum::<f64>() / latencies.len() as f64
    };
    json!({
        "label": label,
        "requests": latencies.len(),
        "failures": failures,
        "bytes": bytes,
        "avgMs": count,
        "p50Ms": percentile(&mut latencies.clone(), 0.50),
        "p95Ms": percentile(&mut latencies.clone(), 0.95),
        "p99Ms": percentile(&mut latencies.clone(), 0.99),
    })
}

#[tokio::main]
#[allow(clippy::too_many_lines, clippy::cast_precision_loss)]
async fn main() {
    assert_eq!(
        std::env::var("MELODEE_ALLOW_BENCH").as_deref(),
        Ok("1"),
        "set MELODEE_ALLOW_BENCH=1 to run synthetic benchmarks"
    );
    let tracks = std::env::var("MELODEE_BENCH_TRACKS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(DEFAULT_TRACKS)
        .clamp(1_000, MAX_TRACKS);
    let iterations = std::env::var("MELODEE_BENCH_ITERATIONS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(20)
        .clamp(1, 200);
    let (admin, pool, database) = create_database().await;
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    let seed_ms = seed(&pool, tracks, account).await;
    // Seed is excluded from `seed_ms`; the planner must see representative
    // statistics before any query plan or latency is recorded.
    sqlx::query("ANALYZE")
        .execute(&pool)
        .await
        .expect("analyze");
    eprintln!("seed complete: {tracks} tracks in {seed_ms} ms");
    let static_playlist: (sqlx::types::Uuid,) =
        sqlx::query_as("SELECT public_id FROM playlist WHERE title_key = 'bench static'")
            .fetch_one(&pool)
            .await
            .expect("static playlist id");
    let dynamic_playlist: (sqlx::types::Uuid,) =
        sqlx::query_as("SELECT public_id FROM playlist WHERE title_key = 'bench dynamic'")
            .fetch_one(&pool)
            .await
            .expect("dynamic playlist id");
    let subsonic = melodee_api::store::compat::create(
        &pool,
        account.as_uuid(),
        "subsonic",
        "bench",
        melodee_domain::reporting::Timestamp::from_millis(1_800_000_000_000),
    )
    .await
    .expect("subsonic credential");
    let jellyfin = melodee_api::store::compat::create(
        &pool,
        account.as_uuid(),
        "jellyfin",
        "bench",
        melodee_domain::reporting::Timestamp::from_millis(1_800_000_000_000),
    )
    .await
    .expect("jellyfin credential");
    let api = NativeApi::new(pool.clone(), VolumeRegistry::new());
    let issued = api
        .issue_session(account, "benchmark", 3_600_000, 86_400_000)
        .await
        .expect("session");
    let token = issued.token.expose().to_owned();
    let state = AppState::with_api(
        BuildInfo::new("melodee-api", "listener-bench"),
        Arc::new(api),
    );
    let app = router_with_state(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener");
    let address = listener.local_addr().expect("address");
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.expect("serve");
    });
    let base = format!("http://{address}");
    let client = Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .expect("client");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis());
    let window = |days: u128| now.saturating_sub(days * 24 * 60 * 60 * 1_000);
    let mut scenarios = Vec::new();
    eprintln!("measuring scenarios");
    eprintln!("scenario start");
    scenarios.push(
        measure(
            &client,
            &base,
            &token,
            "mql_favorite",
            reqwest::Method::POST,
            "/api/v1/mql/execute",
            Some(json!({"query": "preference.favorite = true", "limit": 50})),
            &[],
            iterations,
        )
        .await,
    );
    eprintln!("scenario start");
    scenarios.push(
        measure(
            &client,
            &base,
            &token,
            "mql_artist",
            reqwest::Method::POST,
            "/api/v1/mql/execute",
            Some(json!({"query": "artist.name = 'Bench Artist 1'", "limit": 50})),
            &[],
            iterations,
        )
        .await,
    );
    eprintln!("scenario start");
    scenarios.push(
        measure(
            &client,
            &base,
            &token,
            "static_playlist",
            reqwest::Method::GET,
            &format!(
                "/api/v1/playlists/{}",
                PublicId::<melodee_domain::kind::Playlist>::from_uuid(static_playlist.0)
                    .to_hyphenated()
            ),
            None,
            &[],
            iterations,
        )
        .await,
    );
    eprintln!("scenario start");
    scenarios.push(
        measure(
            &client,
            &base,
            &token,
            "dynamic_playlist",
            reqwest::Method::GET,
            &format!(
                "/api/v1/playlists/{}",
                PublicId::<melodee_domain::kind::Playlist>::from_uuid(dynamic_playlist.0)
                    .to_hyphenated()
            ),
            None,
            &[],
            iterations,
        )
        .await,
    );
    eprintln!("scenario start");
    let from = window(90);
    scenarios.push(
        measure(
            &client,
            &base,
            &token,
            "history",
            reqwest::Method::GET,
            &format!("/api/v1/history?fromMillis={from}&toMillis={now}&limit=50"),
            None,
            &[],
            iterations,
        )
        .await,
    );
    eprintln!("scenario start");
    for (label, days) in [
        ("charts_2d", 2_u128),
        ("charts_30d", 30),
        ("charts_365d", 365),
    ] {
        let from = window(days);
        scenarios.push(
            measure(
                &client,
                &base,
                &token,
                label,
                reqwest::Method::GET,
                &format!(
                    "/api/v1/stats/listening?fromMillis={from}&toMillis={now}&timezone=UTC&limit=25"
                ),
                None,
                &[],
                iterations,
            )
            .await,
        );
    }
    eprintln!("scenario start");
    scenarios.push(
        measure(
            &client,
            &base,
            &token,
            "user_state_export",
            reqwest::Method::GET,
            "/api/v1/user-state/export",
            None,
            &[],
            iterations.min(5),
        )
        .await,
    );
    eprintln!("scenario start");
    scenarios.push(
        measure(
            &client,
            &base,
            &token,
            "subsonic_search3",
            reqwest::Method::GET,
            &format!(
                "/rest/search3.view?c=bench&v=1.16.1&query=Bench&songCount=50&apiKey={}&f=json",
                subsonic.secret
            ),
            None,
            &[],
            iterations,
        )
        .await,
    );
    eprintln!("scenario start");
    scenarios.push(
        measure(
            &client,
            &base,
            &token,
            "subsonic_random_songs",
            reqwest::Method::GET,
            &format!(
                "/rest/getRandomSongs.view?c=bench&v=1.16.1&size=50&apiKey={}&f=json",
                subsonic.secret
            ),
            None,
            &[],
            iterations,
        )
        .await,
    );
    eprintln!("scenario start");
    scenarios.push(
        measure(
            &client,
            &base,
            &token,
            "subsonic_random_albums",
            reqwest::Method::GET,
            &format!(
                "/rest/getAlbumList2.view?c=bench&v=1.16.1&type=random&size=50&apiKey={}&f=json",
                subsonic.secret
            ),
            None,
            &[],
            iterations,
        )
        .await,
    );
    eprintln!("scenario start");
    scenarios.push(
        measure(
            &client,
            &base,
            &token,
            "jellyfin_items",
            reqwest::Method::GET,
            "/Items?searchTerm=Bench&includeItemTypes=Audio&limit=50",
            None,
            &[("x-emby-token", jellyfin.secret.clone())],
            iterations,
        )
        .await,
    );
    eprintln!("random sample distribution");
    // Draw 10 random Tracks per request and compare the id-decile histogram with
    // the uniform expectation. A sampler that systematically excludes high or low
    // ids shows a clearly empty decile; duplicates within one response are a
    // defect regardless of the histogram.
    let random_rounds = std::env::var("MELODEE_BENCH_RANDOM_ROUNDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(100)
        .clamp(10, 1000);
    let deciles: Vec<(sqlx::types::Uuid, i32)> =
        sqlx::query_as("SELECT public_id, ntile(10) OVER (ORDER BY id) FROM track ORDER BY id")
            .fetch_all(&pool)
            .await
            .expect("deciles");
    let decile_of: std::collections::HashMap<sqlx::types::Uuid, i32> =
        deciles.into_iter().collect();
    let mut histogram = [0_u64; 10];
    let mut unique: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut draws = 0_u64;
    let mut duplicates_inside = 0_u64;
    let mut random_failures = 0_u64;
    let mut random_latency = Vec::new();
    for _ in 0..random_rounds {
        let (result, ms) = request_value(
            &client,
            &base,
            &format!(
                "/rest/getRandomSongs.view?c=bench&v=1.16.1&size=10&apiKey={}&f=json",
                subsonic.secret
            ),
        )
        .await;
        let Ok(value) = result else {
            random_failures += 1;
            continue;
        };
        random_latency.push(ms);
        let songs = value["subsonic-response"]["randomSongs"]["song"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let mut seen = std::collections::HashSet::new();
        for song in songs {
            let Some(id) = song["id"].as_str() else {
                continue;
            };
            draws += 1;
            if !seen.insert(id.to_owned()) {
                duplicates_inside += 1;
            }
            unique.insert(id.to_owned());
            if let Some(decile) = sqlx::types::Uuid::parse_str(id)
                .ok()
                .and_then(|uuid| decile_of.get(&uuid).copied())
            {
                histogram[usize::try_from(decile - 1).unwrap_or(0)] += 1;
            }
        }
    }
    let expected = f64::from(u32::try_from(draws / 10).unwrap_or(0));
    let max_deviation = histogram
        .iter()
        .map(|count| (f64::from(u32::try_from(*count).unwrap_or(0)) - expected).abs())
        .fold(0.0_f64, f64::max);
    let distribution = json!({
        "rounds": random_rounds,
        "failures": random_failures,
        "draws": draws,
        "uniqueIds": unique.len(),
        "duplicatesInsideResponse": duplicates_inside,
        "decileHistogram": histogram,
        "expectedPerDecile": expected,
        "maxDecileDeviation": max_deviation,
        "p50Ms": percentile(&mut random_latency.clone(), 0.50),
        "p95Ms": percentile(&mut random_latency.clone(), 0.95),
    });
    eprintln!("authentication read cost");
    // One direct authentication transaction per call: BEGIN + SELECT + COMMIT.
    // `pg_stat_statements` (when the disposable server preloads it) attributes
    // the exact statement counts; the database transaction counter is also kept.
    let stats_available: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pg_extension WHERE extname = 'pg_stat_statements')",
    )
    .fetch_one(&pool)
    .await
    .unwrap_or(false);
    if stats_available {
        let _ = sqlx::query("SELECT pg_stat_statements_reset()")
            .execute(&pool)
            .await;
    }
    let auth_rounds = 2000_u32;
    let auth_now =
        melodee_domain::reporting::Timestamp::from_millis(u64::try_from(now).unwrap_or(u64::MAX));
    let xact_before = xact_commits(&pool).await;
    let mut auth_latency = Vec::with_capacity(usize::try_from(auth_rounds).unwrap_or(0));
    for _ in 0..auth_rounds {
        let started = Instant::now();
        let session = melodee_api::auth::durable::authenticate(&pool, &token, auth_now)
            .await
            .expect("authenticate");
        assert_eq!(session.account.public_id(), account);
        auth_latency.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    let auth_xacts = xact_commits(&pool).await.saturating_sub(xact_before);
    let auth_statements: i64 = if stats_available {
        sqlx::query_scalar(
            "SELECT COALESCE(sum(calls), 0)::bigint FROM pg_stat_statements \
             WHERE query LIKE '%JOIN auth_session_family%' AND query NOT LIKE '%FOR UPDATE%'",
        )
        .fetch_one(&pool)
        .await
        .unwrap_or(0)
    } else {
        0
    };
    // Per-request overhead on a normal authenticated endpoint, counting the
    // authentication statement rather than inferring it from source.
    let http_auth_requests = 200_usize;
    if stats_available {
        let _ = sqlx::query("SELECT pg_stat_statements_reset()")
            .execute(&pool)
            .await;
    }
    let mut http_latency = Vec::with_capacity(http_auth_requests);
    for _ in 0..http_auth_requests {
        let (result, ms) = request(
            &client,
            &base,
            &token,
            reqwest::Method::GET,
            "/api/v1/history?limit=1",
            None,
            &[],
        )
        .await;
        assert!(result.is_ok(), "authenticated request failed");
        http_latency.push(ms);
    }
    let (http_auth_calls, http_begin_calls, http_commit_calls): (i64, i64, i64) = if stats_available
    {
        sqlx::query_as(
                "SELECT COALESCE(sum(calls) FILTER (WHERE query LIKE '%JOIN auth_session_family%' \
                                                      AND query NOT LIKE '%FOR UPDATE%'), 0)::bigint, \
                        COALESCE(sum(calls) FILTER (WHERE query = 'BEGIN'), 0)::bigint, \
                        COALESCE(sum(calls) FILTER (WHERE query = 'COMMIT'), 0)::bigint \
                 FROM pg_stat_statements",
            )
            .fetch_one(&pool)
            .await
            .unwrap_or((0, 0, 0))
    } else {
        (0, 0, 0)
    };
    let authentication = json!({
        "statsAvailable": stats_available,
        "authStatements": auth_statements,
        "rounds": auth_rounds,
        "transactionDelta": auth_xacts,
        "transactionsPerCall": if auth_rounds == 0 { 0.0 } else {
            auth_xacts as f64 / f64::from(auth_rounds)
        },
        "avgMs": if auth_latency.is_empty() { 0.0 } else {
            auth_latency.iter().sum::<f64>() / auth_latency.len() as f64
        },
        "p50Ms": percentile(&mut auth_latency.clone(), 0.50),
        "p95Ms": percentile(&mut auth_latency.clone(), 0.95),
        "p99Ms": percentile(&mut auth_latency.clone(), 0.99),
        "httpRequests": http_auth_requests,
        "httpAuthStatements": http_auth_calls,
        "httpBeginStatements": http_begin_calls,
        "httpCommitStatements": http_commit_calls,
        "httpAuthStatementsPerRequest": if http_auth_requests == 0 { 0.0 } else {
            http_auth_calls as f64 / http_auth_requests as f64
        },
        "httpP50Ms": percentile(&mut http_latency.clone(), 0.50),
        "httpP95Ms": percentile(&mut http_latency.clone(), 0.95),
    });
    eprintln!("export resource");
    // Peak RSS for one whole-state export. `/proc/self/clear_refs=5` resets the
    // kernel high-water mark so the sample is scoped to the export call.
    reset_peak_rss();
    let export_rss_before = proc_value("VmRSS:");
    let export_started = Instant::now();
    let (export_result, _) = request(
        &client,
        &base,
        &token,
        reqwest::Method::GET,
        "/api/v1/user-state/export",
        None,
        &[],
    )
    .await;
    let export_ms = export_started.elapsed().as_secs_f64() * 1000.0;
    let export_peak = proc_value("VmHWM:");
    let export_bytes = export_result.unwrap_or(0);
    let export_resource = json!({
        "bytes": export_bytes,
        "ms": export_ms,
        "rssBeforeKb": export_rss_before,
        "peakRssKb": export_peak,
        "peakDeltaKb": export_peak.saturating_sub(export_rss_before),
        "fds": fd_count(),
    });
    eprintln!("plans");
    let account_key: i64 = sqlx::query_scalar("SELECT id FROM account WHERE public_id = $1")
        .bind(account.as_uuid())
        .fetch_one(&pool)
        .await
        .expect("account key");
    let random_plan: Vec<(String,)> = sqlx::query_as(AssertSqlSafe(format!(
        "EXPLAIN (ANALYZE, BUFFERS) {RANDOM_SONGS_SQL} ORDER BY random() LIMIT $2"
    )))
    .bind(account_key)
    .bind(50_i64)
    .fetch_all(&pool)
    .await
    .expect("random plan");
    let selection_plan: Vec<(String,)> = sqlx::query_as(
        "EXPLAIN (ANALYZE, BUFFERS) SELECT id FROM track \
         WHERE retired_at IS NULL ORDER BY random() LIMIT 50",
    )
    .fetch_all(&pool)
    .await
    .expect("selection plan");
    let picked: Vec<(i64,)> =
        sqlx::query_as("SELECT id FROM track WHERE retired_at IS NULL ORDER BY random() LIMIT 50")
            .fetch_all(&pool)
            .await
            .expect("picked ids");
    let ids = picked
        .iter()
        .map(|(id,)| id.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let hydration_plan: Vec<(String,)> = sqlx::query_as(AssertSqlSafe(format!(
        "EXPLAIN (ANALYZE, BUFFERS) {RANDOM_SONGS_SQL} \
         AND t.id = ANY(ARRAY[{ids}]::bigint[]) ORDER BY random()"
    )))
    .bind(account_key)
    .fetch_all(&pool)
    .await
    .expect("hydration plan");
    let chart_from = i64::try_from(window(365)).unwrap_or(i64::MAX);
    let chart_to = i64::try_from(now).unwrap_or(i64::MAX);
    let chart_plan: Vec<(String,)> = sqlx::query_as(
        "EXPLAIN (ANALYZE, BUFFERS) SELECT count(*)::bigint, \
                COALESCE(sum(e.played_ms), 0)::bigint FROM listening_event e \
         WHERE e.listener_namespace = 'account' AND e.listener_id = $1 \
           AND e.qualification = 'qualified' \
           AND e.occurred_at >= to_timestamp($2::bigint / 1000.0) \
           AND e.occurred_at < to_timestamp($3::bigint / 1000.0)",
    )
    .bind(account.to_hyphenated())
    .bind(chart_from)
    .bind(chart_to)
    .fetch_all(&pool)
    .await
    .expect("chart plan");
    eprintln!("measuring concurrent workload");
    // Concurrent mixed workload over the same services.
    let started = Instant::now();
    let paths = [
        (
            "mql",
            "/api/v1/mql/execute",
            Some(json!({"query": "preference.favorite = true", "limit": 25})),
        ),
        ("history", "/api/v1/history?limit=25", None),
        (
            "charts",
            "/api/v1/stats/listening?timezone=UTC&limit=25",
            None,
        ),
        ("playlist", "/api/v1/playlists?limit=25", None),
    ];
    let outcomes: Vec<Result<usize, String>> = futures_util::stream::iter(0..80)
        .map(|index| {
            let client = client.clone();
            let base = base.clone();
            let token = token.clone();
            let paths = paths.clone();
            async move {
                let (_, path, body) = &paths[index % paths.len()];
                let method = if body.is_some() {
                    reqwest::Method::POST
                } else {
                    reqwest::Method::GET
                };
                request(&client, &base, &token, method, path, body.clone(), &[])
                    .await
                    .0
            }
        })
        .buffer_unordered(8)
        .collect()
        .await;
    let concurrent_ms = started.elapsed().as_secs_f64() * 1000.0;
    let failures = outcomes.iter().filter(|outcome| outcome.is_err()).count();
    let database_size: (i64,) =
        sqlx::query_as("SELECT pg_database_size(current_database())::bigint")
            .fetch_one(&pool)
            .await
            .expect("database size");
    let mut relations = Vec::new();
    for table in [
        "track",
        "release_membership",
        "listening_event",
        "track_favorite",
        "track_rating",
        "playlist_entry",
        "notification_delivery",
    ] {
        let row: (i64, i64) = sqlx::query_as(
            "SELECT pg_total_relation_size($1::regclass)::bigint, \
                    pg_indexes_size($1::regclass)::bigint",
        )
        .bind(table)
        .fetch_one(&pool)
        .await
        .expect("relation size");
        relations.push(json!({"table": table, "totalBytes": row.0, "indexBytes": row.1}));
    }
    let history_plan: Vec<(String,)> = sqlx::query_as(
        "EXPLAIN (FORMAT TEXT) SELECT e.id FROM listening_event e \
         WHERE e.listener_namespace = 'account' AND e.listener_id = $1 \
           AND e.qualification = 'qualified' \
           AND e.occurred_at >= now() - interval '30 days' \
         ORDER BY e.occurred_at DESC, e.id DESC LIMIT 51",
    )
    .bind(account.to_hyphenated())
    .fetch_all(&pool)
    .await
    .expect("history plan");
    let playlist_plan: Vec<(String,)> = sqlx::query_as(
        "EXPLAIN (FORMAT TEXT) SELECT e.id, e.position FROM playlist_entry e \
         JOIN playlist p ON p.id = e.playlist_id WHERE p.public_id = $1 \
         ORDER BY e.position LIMIT 500",
    )
    .bind(static_playlist.0)
    .fetch_all(&pool)
    .await
    .expect("playlist plan");
    println!(
        "{}",
        json!({
            "scope": "synthetic_listener_compatibility_benchmark",
            "tracks": tracks,
            "seedMs": seed_ms,
            "iterations": iterations,
            "database": database,
            "databaseBytes": database_size.0,
            "relations": relations,
            "scenarios": scenarios,
            "randomSample": distribution,
            "authentication": authentication,
            "exportResource": export_resource,
            "concurrentRequests": outcomes.len(),
            "concurrentFailures": failures,
            "concurrentMs": concurrent_ms,
            "historyPlan": history_plan.into_iter().map(|(line,)| line).collect::<Vec<_>>(),
            "playlistPlan": playlist_plan.into_iter().map(|(line,)| line).collect::<Vec<_>>(),
            "randomPlan": random_plan.into_iter().map(|(line,)| line).collect::<Vec<_>>(),
            "randomSelectionPlan": selection_plan.into_iter().map(|(line,)| line).collect::<Vec<_>>(),
            "randomHydrationPlan": hydration_plan.into_iter().map(|(line,)| line).collect::<Vec<_>>(),
            "chartPlan": chart_plan.into_iter().map(|(line,)| line).collect::<Vec<_>>(),
        })
    );
    let _ = std::io::Write::flush(&mut std::io::stdout());
    server.abort();
    let _ = server.await;
    drop(pool);
    if std::env::var("MELODEE_BENCH_KEEP").as_deref() != Ok("1") {
        let _ = sqlx::query(AssertSqlSafe(format!(
            "DROP DATABASE IF EXISTS \"{database}\" WITH (FORCE)"
        )))
        .execute(&admin)
        .await;
    }
    drop(admin);
}
