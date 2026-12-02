//! Disposable sustained ingest/normalize/report soak harness.
//!
//! Requires `MELODEE_ALLOW_SOAK=1`, `MELODEE_TEST_DATABASE_URL` and ffmpeg.
//! It samples process RSS, thread count and open FDs between cycles. This is a
//! practical disposable soak, not an endurance or production qualification.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use melodee_api::Database;
use melodee_api::ingest::pipeline::{self, CreditLine, MainArtistInput, ReleaseInput, TrackInput};
use melodee_api::media::{self, WorkDir};
use melodee_api::storage::Volume;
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
        tracks: vec![TrackInput {
            source,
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
        }],
    }
}

#[tokio::main]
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
    let (admin, pool, database) = create_database().await;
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
        samples.push(serde_json::json!({
            "cycle": cycle + 1,
            "rssKb": proc_value("VmRSS:"),
            "peakRssKb": proc_value("VmHWM:"),
            "threads": proc_value("Threads:"),
            "fds": fd_count(),
            "idleConnections": pool.size(),
        }));
    }
    let elapsed = started.elapsed().as_millis();
    println!(
        "{}",
        serde_json::json!({
            "scope": "disposable_sustained_soak",
            "cycles": cycles,
            "elapsedMs": elapsed,
            "startRssKb": start_rss,
            "finalRssKb": proc_value("VmRSS:"),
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
