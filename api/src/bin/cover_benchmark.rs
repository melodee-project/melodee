//! Disposable 100-cover derivative/grid rehearsal (S2-05/V13).
//!
//! Direct storage/service measurement, not an HTTP reverse-proxy benchmark.
//! Requires a disposable `melodee_test` database and `MELODEE_ALLOW_BENCH=1`.

use std::process::Command;
use std::sync::Arc;
use std::time::Instant;

use futures_util::StreamExt;
use melodee_api::http::{AppState, BuildInfo, NativeApi, VolumeRegistry, router_with_state};

use melodee_api::artwork::{self, OwnerKind};
use melodee_api::storage::Volume;
use melodee_api::store::Database;
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;

const COVERS: i64 = 100;
const SIZES: [u32; 3] = [100, 250, 500];

async fn http_measure(client: &reqwest::Client, urls: Vec<String>) -> (f64, usize) {
    let started = Instant::now();
    let results: Vec<Result<usize, String>> = futures_util::stream::iter(urls)
        .map(|url| {
            let client = client.clone();
            async move {
                match client.get(url).send().await {
                    Ok(response) if response.status().is_success() => response
                        .bytes()
                        .await
                        .map(|bytes| bytes.len())
                        .map_err(|error| error.to_string()),
                    Ok(response) => Err(format!("status {}", response.status())),
                    Err(error) => Err(error.to_string()),
                }
            }
        })
        .buffer_unordered(16)
        .collect()
        .await;
    let elapsed = started.elapsed().as_secs_f64() * 1000.0;
    let failures = results.iter().filter(|result| result.is_err()).count();
    (elapsed, failures)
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

#[tokio::main]
#[allow(clippy::too_many_lines)] // guarded setup/measure sequence is intentionally linear
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let url = std::env::var("MELODEE_TEST_DATABASE_URL")?;
    if !url.contains("melodee_test") {
        return Err(
            "MELODEE_TEST_DATABASE_URL must name a disposable melodee_test database".into(),
        );
    }
    if std::env::var("MELODEE_ALLOW_BENCH").as_deref() != Ok("1") {
        return Err("set MELODEE_ALLOW_BENCH=1 to run the cover rehearsal".into());
    }
    let db = Database::connect(&url).await?;
    db.apply_migrations().await?;
    let root = std::env::temp_dir().join(format!(
        "melodee-cover-bench-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos())
    ));
    let volume_public = PublicId::<kind::StorageVolume>::generate();
    let volume = Volume::initialise(&root, volume_public)?;
    let (volume_id,): (i64,) = sqlx::query_as(
        "INSERT INTO storage_volume (public_id, name, kind, mount_path) \
         VALUES ($1, 'cover-bench', 'local', $2) RETURNING id",
    )
    .bind(volume_public.as_uuid())
    .bind(root.to_string_lossy().as_ref())
    .fetch_one(db.pool())
    .await?;

    let started = Instant::now();
    let artists: Vec<(sqlx::types::Uuid,)> = sqlx::query_as(
        "INSERT INTO artist (public_id, kind, display_name, name_key) \
         SELECT gen_random_uuid(), 'group', 'Bench Artist ' || i, 'bench artist ' || i \
         FROM generate_series(1, $1) i RETURNING public_id",
    )
    .bind(COVERS)
    .fetch_all(db.pool())
    .await?;
    let seed_started = Instant::now();
    let mut records = Vec::with_capacity(artists.len());
    for (index, (artist,)) in artists.iter().enumerate() {
        let source = root.join(format!("bench-{index}.png"));
        let color = format!(
            "0x{:06x}",
            (u32::try_from(index).unwrap_or(0) * 0x9e37) & 0xff_ffff
        );
        let status = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                &format!("color=c={color}:s=800x600:d=1"),
            ])
            .args(["-frames:v", "1"])
            .arg(&source)
            .status()?;
        if !status.success() {
            return Err("ffmpeg cover generation failed".into());
        }
        let bytes = std::fs::read(&source)?;
        let prepared = artwork::prepare(&bytes, "image/png")?;
        let record = artwork::import(
            db.pool(),
            &volume,
            volume_id,
            OwnerKind::Artist,
            *artist,
            &prepared,
            "upload",
            now(),
        )
        .await?;
        records.push(record);
    }
    let seed_ms = seed_started.elapsed().as_millis();

    let mut cold = Vec::new();
    for record in &records {
        for size in SIZES {
            let started = Instant::now();
            let variant =
                artwork::variant(db.pool(), record.public_id, record.revision, size).await?;
            let path = volume.object_path(&variant.relative_path)?;
            let bytes = std::fs::read(path)?;
            cold.push((started.elapsed().as_secs_f64() * 1000.0, bytes.len()));
        }
    }
    let mut warm = Vec::new();
    for record in &records {
        for size in SIZES {
            let started = Instant::now();
            let variant =
                artwork::variant(db.pool(), record.public_id, record.revision, size).await?;
            let path = volume.object_path(&variant.relative_path)?;
            let bytes = std::fs::read(path)?;
            warm.push((started.elapsed().as_secs_f64() * 1000.0, bytes.len()));
        }
    }
    let total: f64 = cold.iter().map(|(ms, _)| ms).sum();
    let warm_total: f64 = warm.iter().map(|(ms, _)| ms).sum();
    let http = if std::env::var("MELODEE_BENCH_HTTP").as_deref() == Ok("1") {
        let mut volumes = VolumeRegistry::new();
        volumes.register(volume_id, volume.clone());
        let api = Arc::new(NativeApi::new(db.pool().clone(), volumes));
        let state = AppState::with_api(BuildInfo::new("melodee-api", "cover-bench"), api);
        let app = router_with_state(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let client = reqwest::Client::new();
        let mut urls = Vec::new();
        for record in &records {
            for size in SIZES {
                urls.push(format!(
                    "http://{}/api/v1/artworks/{}/{}/{size}",
                    address,
                    record.public_id.to_hyphenated(),
                    record.revision
                ));
            }
        }
        let (cold_http, cold_failures) = http_measure(&client, urls.clone()).await;
        let (warm_http, warm_failures) = http_measure(&client, urls).await;
        Some(serde_json::json!({
            "httpColdMs": cold_http,
            "httpWarmMs": warm_http,
            "httpFailures": cold_failures + warm_failures,
        }))
    } else {
        None
    };
    println!(
        "{}",
        serde_json::json!({
            "scope": "synthetic_100_covers_direct_storage",
            "covers": records.len(),
            "variants": cold.len(),
            "seedMs": seed_ms,
            "setupMs": started.elapsed().as_millis(),
            "coldTotalMs": total,
            "coldAvgMs": total / f64::from(u32::try_from(cold.len()).unwrap_or(u32::MAX)),
            "warmTotalMs": warm_total,
            "warmAvgMs": warm_total / f64::from(u32::try_from(warm.len()).unwrap_or(u32::MAX)),
            "bytes": cold.iter().map(|(_, bytes)| bytes).sum::<usize>(),
            "root": root.display().to_string(),
            "http": http,
        })
    );
    let _ = std::fs::remove_dir_all(&root);
    Ok(())
}
