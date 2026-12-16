//! Disposable sustained ingest/normalize/report soak harness.
//!
//! Requires `MELODEE_ALLOW_SOAK=1`, `MELODEE_TEST_DATABASE_URL` and ffmpeg.
//! It samples process RSS, thread count and open FDs between cycles. This is a
//! practical disposable soak, not an endurance or production qualification.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use melodee_api::Database;
use melodee_api::http::{AppState, BuildInfo, NativeApi, VolumeRegistry, router_with_state};
use melodee_api::ingest::pipeline::{self, CreditLine, MainArtistInput, ReleaseInput, TrackInput};
use melodee_api::media::{self, WorkDir};
use melodee_api::storage::Volume;
use melodee_api::store::favorites;
use melodee_api::store::reporting::RecordOutcome;
use melodee_api::store::reports;
use melodee_api::store::storage::{self, NewVolume};
use melodee_domain::artist::ArtistKind;
use melodee_domain::credit::CreditRole;
use melodee_domain::membership::{DiscNumber, TrackNumber};
use melodee_domain::public_id::PublicId;
use melodee_domain::release::{ReleaseClassification, ReleaseKind, ReleaseYear};
use melodee_domain::reporting::{OperationId, SourceGeneration, Timestamp};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};

fn now() -> Timestamp {
    Timestamp::from_millis(
        u64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_millis(),
        )
        .unwrap_or(u64::MAX),
    )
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

fn fd_count() -> u64 {
    std::fs::read_dir("/proc/self/fd")
        .map_or(0, |entries| u64::try_from(entries.count()).unwrap_or(0))
}

/// Reconnect a fresh pool to the same disposable database, simulating an API
/// process restart without losing durable state.
async fn reconnect(database: &str) -> PgPool {
    let base = std::env::var("MELODEE_TEST_DATABASE_URL").expect("database URL");
    let options: PgConnectOptions = base.parse().expect("database URL");
    PgPoolOptions::new()
        .max_connections(8)
        .connect_with(options.database(database))
        .await
        .expect("reconnected pool")
}

async fn issue_token(pool: &PgPool, account: PublicId<melodee_domain::kind::Account>) -> String {
    let api = NativeApi::new(pool.clone(), VolumeRegistry::new());
    api.issue_session(account, "soak-mixed", 3_600_000, 86_400_000)
        .await
        .expect("session")
        .token
        .expose()
        .to_owned()
}

async fn start_api(pool: &PgPool) -> (tokio::task::JoinHandle<()>, String) {
    let api = NativeApi::new(pool.clone(), VolumeRegistry::new());
    let state = AppState::with_api(BuildInfo::new("melodee-api", "soak-mixed"), Arc::new(api));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener");
    let address = listener.local_addr().expect("address");
    let handle = tokio::spawn(async move {
        axum::serve(listener, router_with_state(state))
            .await
            .expect("serve");
    });
    (handle, format!("http://{address}"))
}

#[allow(clippy::too_many_arguments, clippy::needless_pass_by_value)]
fn spawn_loaders(
    base: String,
    token: String,
    track_ids: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    latencies: Arc<Mutex<Vec<f64>>>,
    errors: Arc<AtomicU64>,
    play_unavailable: Arc<AtomicU64>,
    loaders: usize,
) -> Vec<tokio::task::JoinHandle<()>> {
    (0..loaders)
        .map(|worker| {
            let base = base.clone();
            let token = token.clone();
            let track_ids = track_ids.clone();
            let stop = stop.clone();
            let latencies = latencies.clone();
            let errors = errors.clone();
            let play_unavailable = play_unavailable.clone();
            tokio::spawn(async move {
                let client = reqwest::Client::new();
                let mut index = 0_u64;
                while !stop.load(Ordering::Relaxed) {
                    let started = Instant::now();
                    let result = if index % 4 == 3 {
                        let track = {
                            let ids = track_ids.lock().expect("track ids");
                            if ids.is_empty() {
                                None
                            } else {
                                ids.get(usize::try_from(index).unwrap_or(0) % ids.len())
                                    .cloned()
                            }
                        };
                        match track {
                            Some(track) => Some(
                                client
                                    .post(format!("{base}/api/v1/plays"))
                                    .bearer_auth(&token)
                                    .json(&serde_json::json!({
                                        "eventId": format!("soak-{worker}-{index}"),
                                        "trackId": track,
                                        "playedMs": 500,
                                        "completion": "completed"
                                    }))
                                    .send()
                                    .await,
                            ),
                            None => None,
                        }
                    } else {
                        let path = match index % 4 {
                            0 => "/api/v1/search?q=Soak&limit=10",
                            1 => "/api/v1/history?limit=10",
                            _ => "/api/v1/stats/listening?timezone=UTC&limit=10",
                        };
                        Some(
                            client
                                .get(format!("{base}{path}"))
                                .bearer_auth(&token)
                                .send()
                                .await,
                        )
                    };
                    match result {
                        None => {}
                        Some(Ok(response)) if response.status().is_success() => {
                            let _ = response.bytes().await;
                            latencies
                                .lock()
                                .expect("latencies")
                                .push(started.elapsed().as_secs_f64() * 1000.0);
                        }
                        Some(Ok(response))
                            if response.status() == reqwest::StatusCode::CONFLICT =>
                        {
                            play_unavailable.fetch_add(1, Ordering::Relaxed);
                        }
                        Some(Ok(_) | Err(_)) => {
                            errors.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    index = index.saturating_add(1);
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                }
            })
        })
        .collect()
}

async fn create_database() -> (PgPool, PgPool, String) {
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
    (admin, pool, unique)
}

fn generate_mp3(path: &Path, frequency: u32, title: &str) {
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            &format!("sine=frequency={frequency}:duration=1:sample_rate=44100"),
            "-ac",
            "2",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "192k",
            "-metadata",
            &format!("title={title}"),
            "-metadata",
            "artist=Soak Artist",
            "-metadata",
            "album_artist=Soak Artist",
            "-metadata",
            "album=Soak Album",
            "-metadata",
            "date=2024",
        ])
        .arg(path)
        .status()
        .expect("ffmpeg");
    assert!(status.success());
}

fn generate_wav(path: &Path, frequency: u32) {
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            &format!("sine=frequency={frequency}:duration=1:sample_rate=44100"),
            "-ac",
            "2",
        ])
        .arg(path)
        .status()
        .expect("ffmpeg");
    assert!(status.success());
}

fn release_input(source: PathBuf, title: String, cycle: usize) -> ReleaseInput {
    ReleaseInput {
        operation: OperationId::generate(),
        generation: SourceGeneration::first(),
        source_namespace: "soak".to_owned(),
        title: format!("Soak Album {cycle}"),
        kind: ReleaseKind::Real,
        classification: ReleaseClassification::Studio,
        main_artist: MainArtistInput::Billing {
            name: "Soak Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        year: ReleaseYear::year_only(2024, 2026).expect("year"),
        source_root: source.parent().expect("source parent").to_path_buf(),
        tracks: vec![TrackInput {
            source,
            source_identity: None,
            title,
            disc: DiscNumber::single(),
            position: TrackNumber::new(1).expect("position"),
            credits: vec![CreditLine {
                billing: "Soak Artist".to_owned(),
                role: CreditRole::PrimaryArtist,
                kind: ArtistKind::Group,
            }],
            is_addition: false,
            display_title: None,
            source_edition: None,
            segment: None,
        }],
    }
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

#[tokio::main]
#[allow(clippy::too_many_lines)]
async fn main() {
    assert_eq!(
        std::env::var("MELODEE_ALLOW_SOAK").as_deref(),
        Ok("1"),
        "set MELODEE_ALLOW_SOAK=1"
    );
    let cycles = std::env::var("MELODEE_SOAK_CYCLES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(10)
        .clamp(1, 2000);
    let (admin, mut pool, database) = create_database().await;
    let root = std::env::temp_dir().join(format!(
        "melodee-soak-{}-{}",
        std::process::id(),
        PublicId::<melodee_domain::kind::StorageVolume>::generate()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("root");
    let volume = Volume::initialise(&root, PublicId::generate()).expect("volume");
    let volume_id = match storage::register_volume(
        &pool,
        &NewVolume {
            public_id: volume.public_id(),
            name: "soak",
            kind: "local",
            mount_path: volume.root().to_string_lossy().as_ref(),
            identity_marker: ".melodee-volume",
            filesystem_device: Some("soak"),
        },
    )
    .await
    .expect("register")
    {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };
    let workspace = WorkDir::create("soak").expect("workspace");
    let source_dir = root.join("source");
    std::fs::create_dir_all(&source_dir).expect("source");
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    favorites::ensure_account(&pool, account, "Soak Listener")
        .await
        .expect("soak account");
    let mixed = std::env::var("MELODEE_SOAK_MIXED").as_deref() != Ok("0");
    let loaders = std::env::var("MELODEE_SOAK_LOADERS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(4)
        .clamp(1, 16);
    let stop = Arc::new(AtomicBool::new(false));
    let track_ids: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let latencies: Arc<Mutex<Vec<f64>>> = Arc::new(Mutex::new(Vec::new()));
    let load_errors = Arc::new(AtomicU64::new(0));
    let play_unavailable = Arc::new(AtomicU64::new(0));
    let mut restarts = 0_u32;
    let (mut server, mut base) = start_api(&pool).await;
    let mut token = issue_token(&pool, account).await;
    let mut load_handles = if mixed {
        spawn_loaders(
            base.clone(),
            token.clone(),
            track_ids.clone(),
            stop.clone(),
            latencies.clone(),
            load_errors.clone(),
            play_unavailable.clone(),
            loaders,
        )
    } else {
        Vec::new()
    };
    let start_rss = proc_value("VmRSS:");
    let mut samples = Vec::new();
    let started = Instant::now();
    for cycle in 0..cycles {
        let path = source_dir.join(format!("cycle-{cycle}.mp3"));
        generate_mp3(
            &path,
            300 + u32::try_from(cycle).unwrap_or(0),
            &format!("Soak Song {cycle}"),
        );
        let report = pipeline::ingest_release(
            &pool,
            &volume,
            volume_id,
            volume.owner_epoch(),
            &release_input(path.clone(), format!("Soak Song {cycle}"), cycle),
            &workspace,
            now(),
        )
        .await
        .expect("ingest");
        assert_eq!(report.tracks.len(), 1);
        let _ = std::fs::remove_file(path);
        let wav = source_dir.join(format!("cycle-{cycle}.wav"));
        let out = source_dir.join(format!("cycle-{cycle}-normalized.mp3"));
        generate_wav(&wav, 400 + u32::try_from(cycle).unwrap_or(0));
        media::normalize(&wav, &out).expect("normalize");
        let _ = std::fs::remove_file(wav);
        let _ = std::fs::remove_file(out);
        let _ = reports::catalog_summary(&pool).await.expect("report");
        let _ = reports::job_summary(&pool).await.expect("jobs");
        let ids: Vec<(sqlx::types::Uuid,)> =
            sqlx::query_as("SELECT public_id FROM track ORDER BY id DESC LIMIT 50")
                .fetch_all(&pool)
                .await
                .expect("track ids");
        *track_ids.lock().expect("track ids") =
            ids.into_iter().map(|(id,)| id.to_string()).collect();
        let connections: (i64,) = sqlx::query_as(
            "SELECT count(*)::bigint FROM pg_stat_activity WHERE datname = current_database()",
        )
        .fetch_one(&pool)
        .await
        .expect("connections");
        if mixed && cycle + 1 == cycles / 2 {
            // Simulated API process interruption: stop loaders and the server,
            // close the pool, reconnect, re-issue a session and resume.
            stop.store(true, Ordering::Relaxed);
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            server.abort();
            let _ = server.await;
            for handle in load_handles.drain(..) {
                let _ = handle.await;
            }
            pool.close().await;
            pool = reconnect(&database).await;
            token = issue_token(&pool, account).await;
            let (restarted, address) = start_api(&pool).await;
            server = restarted;
            base = address;
            stop.store(false, Ordering::Relaxed);
            load_handles = spawn_loaders(
                base.clone(),
                token.clone(),
                track_ids.clone(),
                stop.clone(),
                latencies.clone(),
                load_errors.clone(),
                play_unavailable.clone(),
                loaders,
            );
            restarts = restarts.saturating_add(1);
        }
        samples.push(serde_json::json!({
            "cycle": cycle + 1,
            "rssKb": proc_value("VmRSS:"),
            "peakRssKb": proc_value("VmHWM:"),
            "threads": proc_value("Threads:"),
            "fds": fd_count(),
            "idleConnections": pool.size(),
            "pgConnections": connections.0,
            "tracks": cycle + 1,
        }));
    }
    stop.store(true, Ordering::Relaxed);
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    for handle in load_handles.drain(..) {
        let _ = handle.await;
    }
    server.abort();
    let _ = server.await;
    let elapsed = started.elapsed().as_millis();
    let observed = latencies.lock().expect("latencies").clone();
    let mixed_report = serde_json::json!({
        "enabled": mixed,
        "loaders": loaders,
        "requests": observed.len(),
        "errors": load_errors.load(Ordering::Relaxed),
        "playUnavailable": play_unavailable.load(Ordering::Relaxed),
        "p50Ms": percentile(&mut observed.clone(), 0.50),
        "p95Ms": percentile(&mut observed.clone(), 0.95),
        "p99Ms": percentile(&mut observed.clone(), 0.99),
        "restarts": restarts,
    });
    let track_count: (i64,) = sqlx::query_as("SELECT count(*)::bigint FROM track")
        .fetch_one(&pool)
        .await
        .expect("track count");
    println!(
        "{}",
        serde_json::json!({
            "scope": "disposable_mixed_soak",
            "cycles": cycles,
            "elapsedMs": elapsed,
            "startRssKb": start_rss,
            "finalRssKb": proc_value("VmRSS:"),
            "finalThreads": proc_value("Threads:"),
            "finalFds": fd_count(),
            "tracks": track_count.0,
            "mixed": mixed_report,
            "peaks": samples,
            "database": database,
        })
    );
    drop(workspace);
    let _ = std::fs::remove_dir_all(&root);
    pool.close().await;
    let _ = sqlx::query(AssertSqlSafe(format!("DROP DATABASE \"{database}\"")))
        .execute(&admin)
        .await;
    admin.close().await;
}
