//! Bounded synthetic ingest/normalization benchmark (not scale qualification).
//!
//! Requires a disposable `melodee_test*` database and explicit
//! `MELODEE_ALLOW_BENCH=1`. Generates tiny media with ffmpeg, ingests one Release
//! through the real pipeline, and reports latency/throughput, database bytes and
//! process RSS. This is measured synthetic infrastructure, not production or
//! real-corpus evidence.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use futures_util::StreamExt;
use melodee_api::Database;
use melodee_api::http::{AppState, BuildInfo, NativeApi, VolumeRegistry, router_with_state};
use melodee_api::ingest::pipeline::{self, CreditLine, MainArtistInput, ReleaseInput, TrackInput};
use melodee_api::media::{self, WorkDir};
use melodee_api::storage::Volume;
use melodee_api::store::reporting::RecordOutcome;
use melodee_api::store::storage::{self, NewVolume};
use melodee_domain::artist::ArtistKind;
use melodee_domain::credit::CreditRole;
use melodee_domain::membership::{DiscNumber, TrackNumber};
use melodee_domain::public_id::PublicId;
use melodee_domain::release::{ReleaseClassification, ReleaseKind, ReleaseYear};
use melodee_domain::reporting::{OperationId, SourceGeneration, Timestamp};
use reqwest::Client;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};

const DEFAULT_TRACKS: usize = 40;
const MAX_TRACKS: usize = 250;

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

fn cpu_ticks() -> u64 {
    let Ok(stat) = std::fs::read_to_string("/proc/self/stat") else {
        return 0;
    };
    let Some((_, rest)) = stat.rsplit_once(')') else {
        return 0;
    };
    let fields: Vec<&str> = rest.split_whitespace().collect();
    // After the comm field, utime/stime are fields 14/15 (1-based procfs).
    let utime = fields
        .get(11)
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    let stime = fields
        .get(12)
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    utime.saturating_add(stime)
}

fn rss_kb() -> (u64, u64) {
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
        return (0, 0);
    };
    let value = |key: &str| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .and_then(|line| line.split_whitespace().next())
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0)
    };
    (value("VmRSS:"), value("VmHWM:"))
}

fn generate_mp3(path: &Path, frequency: u32) {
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
        ])
        .arg(path)
        .status()
        .expect("ffmpeg must be installed");
    assert!(status.success(), "ffmpeg failed generating media");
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
        .expect("ffmpeg must be installed");
    assert!(status.success(), "ffmpeg failed generating WAV");
}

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
    (admin, pool, unique.clone())
}

#[tokio::main]
#[allow(clippy::too_many_lines)] // one visible benchmark setup/measurement sequence
async fn main() {
    assert_eq!(
        std::env::var("MELODEE_ALLOW_BENCH").as_deref(),
        Ok("1"),
        "set MELODEE_ALLOW_BENCH=1 to run the benchmark"
    );
    let tracks = std::env::var("MELODEE_BENCH_TRACKS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(DEFAULT_TRACKS)
        .clamp(1, MAX_TRACKS);
    let (admin, pool, database_name) = create_database().await;
    let root = std::env::temp_dir().join(format!(
        "melodee-ingest-bench-{}-{}",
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
            name: "ingest-bench",
            kind: "local",
            mount_path: volume.root().to_string_lossy().as_ref(),
            identity_marker: ".melodee-volume",
            filesystem_device: Some("bench"),
        },
    )
    .await
    .expect("register volume")
    {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };

    let source_dir = root.join("source");
    std::fs::create_dir_all(&source_dir).expect("source dir");
    let generation_start = Instant::now();
    let mut track_inputs = Vec::with_capacity(tracks);
    for index in 0..tracks {
        let path = source_dir.join(format!("{:04}.mp3", index + 1));
        generate_mp3(&path, 300 + u32::try_from(index).unwrap_or(0));
        track_inputs.push(TrackInput {
            source: path,
            source_identity: None,
            title: format!("Benchmark Song {}", index + 1),
            disc: DiscNumber::single(),
            position: TrackNumber::new(u16::try_from(index + 1).unwrap_or(1)).expect("position"),
            credits: vec![CreditLine {
                billing: "Benchmark Artist".to_owned(),
                role: CreditRole::PrimaryArtist,
                kind: ArtistKind::Group,
            }],
            is_addition: false,
            display_title: None,
            source_edition: None,
            segment: None,
        });
    }
    let generation_ms = generation_start.elapsed().as_millis();

    let input = ReleaseInput {
        operation: OperationId::generate(),
        generation: SourceGeneration::first(),
        source_namespace: "ingest-benchmark".to_owned(),
        title: "Benchmark Album".to_owned(),
        kind: ReleaseKind::Real,
        classification: ReleaseClassification::Studio,
        main_artist: MainArtistInput::Billing {
            name: "Benchmark Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        year: ReleaseYear::year_only(2024, 2026).expect("year"),
        source_root: track_inputs
            .first()
            .expect("track")
            .source
            .parent()
            .expect("source parent")
            .to_path_buf(),
        tracks: track_inputs,
    };
    let workspace = WorkDir::create("ingest-benchmark").expect("workspace");
    let contention = std::env::var("MELODEE_BENCH_CONTENTION").as_deref() == Ok("1");
    let stop = Arc::new(AtomicBool::new(false));
    let reporter = if contention {
        let pool = pool.clone();
        let stop = Arc::clone(&stop);
        Some(tokio::spawn(async move {
            let mut latencies = Vec::new();
            while !stop.load(Ordering::Relaxed) {
                let started = Instant::now();
                let _ = melodee_api::store::reports::catalog_summary(&pool).await;
                latencies.push(started.elapsed().as_micros());
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            let average = if latencies.is_empty() {
                0
            } else {
                latencies.iter().sum::<u128>() / u128::try_from(latencies.len()).unwrap_or(1)
            };
            let maximum = latencies.iter().copied().max().unwrap_or(0);
            (latencies.len(), average, maximum)
        }))
    } else {
        None
    };
    let cpu_start = cpu_ticks();
    melodee_api::metrics::WORK.reset();
    let started = Instant::now();
    let report = pipeline::ingest_release(
        &pool,
        &volume,
        volume_id,
        volume.owner_epoch(),
        &input,
        &workspace,
        now(),
    )
    .await
    .expect("ingest");
    let ingest_ms = started.elapsed().as_millis();
    let work = melodee_api::metrics::WORK.snapshot();
    let cpu_ms = cpu_ticks().saturating_sub(cpu_start).saturating_mul(10);
    let interactive = if let Some(reporter) = reporter {
        stop.store(true, Ordering::Relaxed);
        reporter.await.expect("reporter")
    } else {
        (0, 0, 0)
    };
    let stream_active = std::env::var("MELODEE_BENCH_STREAM_ACTIVE").as_deref() == Ok("1");
    let stream = if stream_active || std::env::var("MELODEE_BENCH_STREAM").as_deref() == Ok("1") {
        let account = PublicId::<melodee_domain::kind::Account>::generate();
        melodee_api::store::favorites::ensure_account(&pool, account, "Benchmark Listener")
            .await
            .expect("benchmark account");
        let mut volumes = VolumeRegistry::new();
        volumes.register(volume_id, volume.clone());
        let api = NativeApi::new(pool.clone(), volumes);
        let issued = api
            .issue_session(account, "benchmark", 3_600_000, 86_400_000)
            .await
            .expect("benchmark session");
        let token = issued.token.expose().to_owned();
        let state =
            AppState::with_api(BuildInfo::new("melodee-api", "ingest-bench"), Arc::new(api));
        let app = router_with_state(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("listener");
        let address = listener.local_addr().expect("address");
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let track_ids: Vec<String> = report
            .tracks
            .iter()
            .filter_map(|track| track.track.as_ref())
            .map(|track| track.public_id.to_hyphenated().clone())
            .collect();
        let mut urls = Vec::new();
        for _ in 0..5 {
            for track in &track_ids {
                urls.push(format!("http://{address}/api/v1/tracks/{track}/stream"));
            }
        }
        let client = Client::new();
        if stream_active {
            let urls = std::sync::Arc::new(urls);
            let stop = std::sync::Arc::new(AtomicBool::new(false));
            let stream_stop = std::sync::Arc::clone(&stop);
            let stream_urls = std::sync::Arc::clone(&urls);
            let stream_client = client.clone();
            let stream_token = token.clone();
            let stream_task = tokio::spawn(async move {
                let mut requests = 0_u64;
                let mut failures = 0_u64;
                let mut latencies = Vec::new();
                while !stream_stop.load(Ordering::Relaxed) {
                    let outcomes: Vec<(bool, f64)> = futures_util::stream::iter(0..8)
                        .map(|index| {
                            let url = stream_urls[index % stream_urls.len()].clone();
                            let client = stream_client.clone();
                            let token = stream_token.clone();
                            async move {
                                let started = Instant::now();
                                let response = client
                                    .get(url)
                                    .bearer_auth(token)
                                    .header("range", "bytes=0-1023")
                                    .send()
                                    .await;
                                let ok = match response {
                                    Ok(response) if response.status().is_success() => {
                                        let _ = response.bytes().await;
                                        true
                                    }
                                    _ => false,
                                };
                                (ok, started.elapsed().as_secs_f64() * 1000.0)
                            }
                        })
                        .buffer_unordered(8)
                        .collect()
                        .await;
                    for (ok, ms) in outcomes {
                        requests += 1;
                        if ok {
                            latencies.push(ms);
                        } else {
                            failures += 1;
                        }
                    }
                }
                let avg = if latencies.is_empty() {
                    0.0
                } else {
                    let count = u32::try_from(latencies.len()).unwrap_or(u32::MAX);
                    latencies.iter().sum::<f64>() / f64::from(count)
                };
                let max = latencies.iter().copied().fold(0.0_f64, f64::max);
                (requests, failures, avg, max)
            });
            let mut active = input.clone();
            active.operation = OperationId::generate();
            "Active Stream Album".clone_into(&mut active.title);
            for (index, track) in active.tracks.iter_mut().enumerate() {
                track.title = format!("Active Stream Song {}", index + 1);
            }
            let active_started = Instant::now();
            let active_report = pipeline::ingest_release(
                &pool,
                &volume,
                volume_id,
                volume.owner_epoch(),
                &active,
                &workspace,
                now(),
            )
            .await
            .expect("active ingest");
            let active_ms = active_started.elapsed().as_millis();
            stop.store(true, Ordering::Relaxed);
            let (requests, failures, avg, max) = stream_task.await.expect("stream task");
            Some(serde_json::json!({
                "mode": "active_ingest",
                "activeTracks": active_report.tracks.len(),
                "activeIngestMs": active_ms,
                "streamRequests": requests,
                "streamFailures": failures,
                "streamAvgMs": avg,
                "streamMaxMs": max,
            }))
        } else {
            let started = Instant::now();
            let results = futures_util::stream::iter(urls)
                .map(|url| {
                    let client = client.clone();
                    let token = token.clone();
                    async move {
                        let response = client
                            .get(url)
                            .bearer_auth(token)
                            .header("range", "bytes=0-1023")
                            .send()
                            .await;
                        match response {
                            Ok(response) if response.status().is_success() => {
                                let _ = response.bytes().await;
                                true
                            }
                            _ => false,
                        }
                    }
                })
                .buffer_unordered(16)
                .collect::<Vec<bool>>()
                .await;
            let elapsed = started.elapsed().as_secs_f64() * 1000.0;
            let failures = results.iter().filter(|ok| !**ok).count();
            Some(serde_json::json!({
                "requests": results.len(),
                "concurrency": 16,
                "totalMs": elapsed,
                "failures": failures,
            }))
        }
    } else {
        None
    };
    let (rss, peak) = rss_kb();

    let database_bytes: i64 = sqlx::query_scalar("SELECT pg_database_size(current_database())")
        .fetch_one(&pool)
        .await
        .expect("database size");

    let normalize_start = Instant::now();
    let mut normalized = 0_u64;
    for index in 0..tracks.min(20) {
        let source = source_dir.join(format!("n{:04}.wav", index + 1));
        generate_wav(&source, 400 + u32::try_from(index).unwrap_or(0));
        let output = source_dir.join(format!("n{:04}.mp3", index + 1));
        let facts = media::inspect(&source).expect("inspect wav");
        let normalized_facts = media::normalize(&source, &output).expect("normalize");
        assert!(normalized_facts.matches_target_profile());
        assert_eq!(media::plan(&facts), media::Preparation::Normalize);
        normalized += 1;
    }
    let normalize_ms = normalize_start.elapsed().as_millis();

    println!(
        "{}",
        serde_json::json!({
            "scope": "synthetic_disposable",
            "tracks": tracks,
            "generationMs": generation_ms,
            "ingestMs": ingest_ms,
            "msPerTrack": ingest_ms / u128::try_from(tracks).unwrap_or(1),
            "tracksPerMinute": u128::try_from(tracks).unwrap_or(1) * 60_000 / ingest_ms.max(1),
            "cpuMs": cpu_ms,
            "cpuPercent": if ingest_ms == 0 {
                0
            } else {
                u128::from(cpu_ms) * 100 / ingest_ms.max(1)
            },
            "publishedTracks": report.tracks.len(),
            "work": {
                "discoveryOperations": work.discovery_operations,
                "tagProbes": work.tag_probes,
                "mediaProbes": work.media_probes,
                "fullDecodes": work.full_decodes,
                "fingerprintOperations": work.fingerprint_operations,
                "hashOperations": work.hash_operations,
                "bytesHashed": work.bytes_hashed,
                "existingObjectChecks": work.existing_object_checks,
                "publications": work.publications,
                "exactReuseDecisions": work.exact_reuse_decisions,
                "conflictReviews": work.conflict_reviews,
                "decodeSkips": work.decode_skips,
            },
            "reviews": report.reviews.len(),
            "databaseBytes": database_bytes,
            "bytesPerTrack": database_bytes / i64::try_from(tracks).unwrap_or(1),
            "rssKb": rss,
            "peakRssKb": peak,
            "normalizedFiles": normalized,
            "normalizeMs": normalize_ms,
            "interactiveReports": interactive.0,
            "interactiveAvgUs": interactive.1,
            "interactiveMaxUs": interactive.2,
            "stream": stream,
            "database": database_name,
        })
    );

    drop(workspace);
    let _ = std::fs::remove_dir_all(&root);
    pool.close().await;
    let _ = sqlx::query(AssertSqlSafe(format!("DROP DATABASE \"{database_name}\"")))
        .execute(&admin)
        .await;
    admin.close().await;
}
