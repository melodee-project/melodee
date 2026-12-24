//! Artwork discovery and replacement integration coverage (ADR-0100).
//!
//! These tests use a disposable PostgreSQL database, real ffmpeg decode and
//! derivative generation, and a controlled local HTTP provider. They exercise
//! the production manager, conditional publication, ART-09 recovery and the
//! real ingest job handler.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use melodee_api::artwork::{
    self, ArtworkPurpose, ArtworkRole, OwnerKind, PublicationExpectation, PublicationOutcome,
};
use melodee_api::artwork_providers::{ArtworkRemoteSettings, ProviderMode};
use melodee_api::storage::Volume;
use melodee_api::store::Database;
use melodee_api::store::artwork_search::{self, NewTarget, SearchIntent};
use melodee_api::store::catalog::{self, NewRelease};
use melodee_api::store::reporting::RecordOutcome;
use melodee_api::store::storage::{self as storage_store, NewVolume};
use melodee_domain::artist::ArtistKind;
use melodee_domain::jobs::{JobId, JobKind};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::release::{ReleaseClassification, ReleaseKind, ReleaseYear};
use melodee_domain::reporting::Timestamp;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TestDb {
    name: String,
    admin: PgPool,
    pool: PgPool,
}

impl TestDb {
    async fn create() -> Self {
        let base = std::env::var("MELODEE_TEST_DATABASE_URL")
            .expect("MELODEE_TEST_DATABASE_URL must point at a disposable PostgreSQL database");
        let options: PgConnectOptions = base.parse().expect("valid postgres URL");
        let base_name = options.get_database().unwrap_or_default().to_owned();
        assert!(base_name.starts_with("melodee_test"));
        let unique = format!(
            "{}_{}_{}",
            base_name,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let admin = PgPoolOptions::new()
            .max_connections(2)
            .connect_with(options.clone().database("postgres"))
            .await
            .expect("connect maintenance db");
        sqlx::query(AssertSqlSafe(format!("CREATE DATABASE \"{unique}\"")))
            .execute(&admin)
            .await
            .expect("create test db");
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect_with(options.database(&unique))
            .await
            .expect("connect test db");
        Database::from_pool(pool.clone())
            .apply_migrations()
            .await
            .expect("migrate");
        Self {
            name: unique,
            admin,
            pool,
        }
    }

    async fn cleanup(self) {
        self.pool.close().await;
        let _ = sqlx::query(AssertSqlSafe(format!(
            "DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)",
            self.name
        )))
        .execute(&self.admin)
        .await;
        self.admin.close().await;
    }
}

struct Space {
    root: PathBuf,
    volume: Volume,
    volume_id: i64,
}

impl Space {
    async fn create(db: &TestDb, tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "melodee-artwork-{tag}-{}-{}",
            std::process::id(),
            PublicId::<kind::StorageVolume>::generate()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("library")).expect("fixture root");
        let volume =
            Volume::initialise(root.join("library"), PublicId::generate()).expect("volume");
        let volume_id = match storage_store::register_volume(
            &db.pool,
            &NewVolume {
                public_id: volume.public_id(),
                name: "artwork-test",
                kind: "local",
                mount_path: "/srv/melodee",
                identity_marker: ".melodee-volume",
                filesystem_device: Some("8:1"),
            },
        )
        .await
        .expect("register volume")
        {
            RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
        };
        Self {
            root,
            volume,
            volume_id,
        }
    }

    fn mount_path(&self) -> String {
        self.root.join("library").to_string_lossy().to_string()
    }
}

impl Drop for TestDb {
    fn drop(&mut self) {
        let root = std::env::temp_dir();
        let _ = root;
    }
}

fn image_file(path: &Path, color: &str, size: u32) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("image parent");
    }
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            &format!(
                "color=c={color}:s={size}x{size}:d=1,drawbox=x=0:y=0:w={size}/2:h={size}/2:color=gray:t=fill"
            ),
            "-frames:v",
            "1",
            path.to_string_lossy().as_ref(),
        ])
        .status()
        .expect("ffmpeg available");
    assert!(status.success(), "generate image {path:?}");
}

fn prepared_image(color: &str, size: u32) -> artwork::PreparedImage {
    let directory = std::env::temp_dir().join(format!(
        "melodee-artwork-prep-{}-{}",
        std::process::id(),
        PublicId::<kind::Artwork>::generate()
    ));
    let path = directory.join("image.png");
    image_file(&path, color, size);
    let bytes = std::fs::read(&path).expect("read image");
    let _ = std::fs::remove_dir_all(&directory);
    artwork::prepare(&bytes, "image/png").expect("prepare image")
}

fn year(value: u16) -> ReleaseYear {
    ReleaseYear::year_only(value, value.saturating_add(1)).expect("year")
}

async fn create_artist_and_release(
    pool: &PgPool,
    artist_name: &str,
    release_title: &str,
) -> (PublicId<kind::Artist>, PublicId<kind::Release>) {
    let artist = catalog::resolve_or_create_artist(pool, ArtistKind::Group, artist_name, None)
        .await
        .expect("artist")
        .artist()
        .expect("resolved artist")
        .clone();
    let release = catalog::create_release(
        pool,
        &NewRelease {
            title: release_title,
            kind: ReleaseKind::Real,
            classification: ReleaseClassification::Studio,
            main_artist_id: artist.id(),
            year: year(2024),
        },
    )
    .await
    .expect("release");
    (artist.public_id(), release.public_id())
}

async fn add_release_tracks(pool: &PgPool, release: PublicId<kind::Release>, titles: &[&str]) {
    let (release_id,): (i64,) = sqlx::query_as("SELECT id FROM release WHERE public_id = $1")
        .bind(release.as_uuid())
        .fetch_one(pool)
        .await
        .expect("release id");
    for (index, title) in titles.iter().enumerate() {
        let track_public = PublicId::<kind::Track>::generate();
        let membership_public = PublicId::<kind::Membership>::generate();
        let (track_id,): (i64,) = sqlx::query_as(
            "INSERT INTO track (public_id, title, title_key) VALUES ($1, $2, $3) RETURNING id",
        )
        .bind(track_public.as_uuid())
        .bind(*title)
        .bind(title.to_ascii_lowercase())
        .fetch_one(pool)
        .await
        .expect("track");
        sqlx::query(
            "INSERT INTO release_membership              (public_id, release_id, track_id, disc_number, position, is_addition)              VALUES ($1, $2, $3, 1, $4, FALSE)",
        )
        .bind(membership_public.as_uuid())
        .bind(release_id)
        .bind(track_id)
        .bind(i16::try_from(index + 1).expect("position"))
        .execute(pool)
        .await
        .expect("membership");
    }
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn conditional_publication_box_and_gallery_replacements_are_surgical() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "conditional").await;
    let (artist, release) = create_artist_and_release(&db.pool, "Winger", "Pull").await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let first = prepared_image("blue", 500);
    let second = prepared_image("green", 500);
    let third = prepared_image("red", 500);

    let fill = artwork::import_classified(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Release,
        release.as_uuid(),
        &first,
        "provider",
        ArtworkRole::Primary,
        ArtworkPurpose::Front,
        PublicationExpectation::Missing,
        None,
        None,
        now,
    )
    .await
    .expect("conditional fill");
    let PublicationOutcome::Published(fill_record) = fill else {
        panic!("expected a published fill: {fill:?}");
    };
    let again = artwork::import_classified(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Release,
        release.as_uuid(),
        &second,
        "provider",
        ArtworkRole::Primary,
        ArtworkPurpose::Front,
        PublicationExpectation::Missing,
        None,
        None,
        now,
    )
    .await
    .expect("second fill");
    assert!(matches!(again, PublicationOutcome::AlreadySatisfied));

    // A manual upload deliberately replaces the primary. A pending automatic
    // replacement captured against the old revision must not overwrite it.
    let upload = artwork::import(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Release,
        release.as_uuid(),
        &second,
        "upload",
        ArtworkRole::Primary,
        now,
    )
    .await
    .expect("manual upload");
    let stale = artwork::import_classified(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Release,
        release.as_uuid(),
        &third,
        "provider",
        ArtworkRole::Primary,
        ArtworkPurpose::Front,
        PublicationExpectation::ReplacePrimary {
            public_id: fill_record.public_id,
            revision: fill_record.revision,
        },
        None,
        None,
        now,
    )
    .await
    .expect("stale replacement");
    assert!(matches!(stale, PublicationOutcome::Stale { .. }));
    let current: (Uuid, i32, String) = sqlx::query_as(
        "SELECT public_id, revision, source_kind FROM artwork \
         WHERE owner_kind = 'release' AND owner_public_id = $1 AND role = 'primary' \
           AND retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("current primary");
    assert_eq!(current.0, upload.public_id.as_uuid());
    assert_eq!(current.2, "upload");

    // Two additional images: replacing one retires only that row.
    let additional_one = artwork::import_classified(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Release,
        release.as_uuid(),
        &prepared_image("yellow", 500),
        "auto_ingest",
        ArtworkRole::Additional,
        ArtworkPurpose::Back,
        PublicationExpectation::Unconditional,
        None,
        None,
        now,
    )
    .await
    .expect("additional one");
    let additional_two = artwork::import_classified(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Release,
        release.as_uuid(),
        &prepared_image("purple", 500),
        "auto_ingest",
        ArtworkRole::Additional,
        ArtworkPurpose::Booklet,
        PublicationExpectation::Unconditional,
        None,
        None,
        now,
    )
    .await
    .expect("additional two");
    let PublicationOutcome::Published(additional_one_record) = additional_one else {
        panic!("first additional must publish");
    };
    let PublicationOutcome::Published(additional_two_record) = additional_two else {
        panic!("second additional must publish");
    };
    let replaced = artwork::import_classified(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Release,
        release.as_uuid(),
        &third,
        "provider",
        ArtworkRole::Additional,
        ArtworkPurpose::Back,
        PublicationExpectation::ReplaceAdditional {
            public_id: additional_one_record.public_id,
            revision: additional_one_record.revision,
        },
        None,
        None,
        now,
    )
    .await
    .expect("replace additional");
    assert!(matches!(replaced, PublicationOutcome::Published(_)));
    let (active_primary, active_additional, retired_additional): (i64, i64, i64) = sqlx::query_as(
        "SELECT \
              (SELECT count(*) FROM artwork WHERE owner_kind = 'release' \
                 AND owner_public_id = $1 AND role = 'primary' AND retired_at IS NULL), \
              (SELECT count(*) FROM artwork WHERE owner_kind = 'release' \
                 AND owner_public_id = $1 AND role = 'additional' AND retired_at IS NULL), \
              (SELECT count(*) FROM artwork WHERE public_id = $2 AND retired_at IS NOT NULL)",
    )
    .bind(release.as_uuid())
    .bind(additional_one_record.public_id.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("gallery counts");
    assert_eq!(active_primary, 1);
    assert_eq!(
        active_additional, 2,
        "the replaced image and the untouched distinct image remain active"
    );
    assert_eq!(retired_additional, 1);
    assert_eq!(
        additional_two_record.public_id.as_uuid(),
        sqlx::query_scalar::<_, Uuid>(
            "SELECT public_id FROM artwork WHERE public_id = $1 AND retired_at IS NULL",
        )
        .bind(additional_two_record.public_id.as_uuid())
        .fetch_one(&db.pool)
        .await
        .expect("untouched additional"),
        "the untouched additional row is preserved"
    );
    let duplicate = artwork::import_classified(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Release,
        release.as_uuid(),
        &third,
        "provider",
        ArtworkRole::Additional,
        ArtworkPurpose::Booklet,
        PublicationExpectation::ReplaceAdditional {
            public_id: additional_two_record.public_id,
            revision: additional_two_record.revision,
        },
        None,
        None,
        now,
    )
    .await
    .expect("duplicate gallery replacement");
    assert!(
        matches!(duplicate, PublicationOutcome::AlreadySatisfied),
        "one candidate must not replace two active gallery rows: {duplicate:?}"
    );
    let duplicate_unconditional = artwork::import_classified(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Release,
        release.as_uuid(),
        &third,
        "provider",
        ArtworkRole::Additional,
        ArtworkPurpose::Booklet,
        PublicationExpectation::Unconditional,
        None,
        None,
        now,
    )
    .await
    .expect("duplicate unconditional gallery import");
    assert!(
        matches!(
            duplicate_unconditional,
            PublicationOutcome::AlreadySatisfied
        ),
        "exact additional bytes must not be stored again under another purpose: {duplicate_unconditional:?}"
    );

    // A target lock blocks automated fills; releasing it permits the fill.
    artwork_search::lock_artwork(
        &db.pool,
        OwnerKind::Artist,
        artist.as_uuid(),
        ArtworkPurpose::ArtistPortrait,
        "test",
        "operator review",
    )
    .await
    .expect("lock");
    let locked = artwork::import_classified(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Artist,
        artist.as_uuid(),
        &first,
        "provider",
        ArtworkRole::Primary,
        ArtworkPurpose::ArtistPortrait,
        PublicationExpectation::Missing,
        None,
        None,
        now,
    )
    .await
    .expect("locked fill");
    assert!(matches!(locked, PublicationOutcome::Stale { .. }));
    artwork_search::unlock_artwork(
        &db.pool,
        OwnerKind::Artist,
        artist.as_uuid(),
        ArtworkPurpose::ArtistPortrait,
        "test",
    )
    .await
    .expect("unlock");
    let unlocked = artwork::import_classified(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Artist,
        artist.as_uuid(),
        &first,
        "provider",
        ArtworkRole::Primary,
        ArtworkPurpose::ArtistPortrait,
        PublicationExpectation::Missing,
        None,
        None,
        now,
    )
    .await
    .expect("unlocked fill");
    assert!(matches!(unlocked, PublicationOutcome::Published(_)));

    // Cancelling a batch prevents publication from that batch atomically.
    let (_, release_two) =
        create_artist_and_release(&db.pool, "Cancelled Artist", "Cancelled Release").await;
    let batch = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release_two.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    artwork_search::cancel_batch(&db.pool, batch.public_id, "test")
        .await
        .expect("cancel");
    let cancelled = artwork::import_classified(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Release,
        release_two.as_uuid(),
        &third,
        "provider",
        ArtworkRole::Primary,
        ArtworkPurpose::Front,
        PublicationExpectation::Missing,
        None,
        Some(batch.public_id),
        now,
    )
    .await
    .expect("cancelled publish");
    assert!(matches!(cancelled, PublicationOutcome::Stale { .. }));

    db.cleanup().await;
    let _ = std::fs::remove_dir_all(&space.root);
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn art09_recovers_artwork_through_the_real_handler_when_all_audio_is_corrupt() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "art09").await;
    let library = space.root.join("library");
    std::fs::create_dir_all(&library).expect("library");
    sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
        .bind(space.mount_path())
        .bind(space.volume_id)
        .execute(&db.pool)
        .await
        .expect("mount path");
    let (artist, release) =
        create_artist_and_release(&db.pool, "Recovery Artist", "Recovery Release").await;
    let source = space.root.join("inbound/Recovery Release");
    std::fs::create_dir_all(&source).expect("source");
    std::fs::write(source.join("01 - Corrupt.mp3"), b"not audio at all").expect("corrupt audio");
    std::fs::write(
        source.join("melodee-metadata.json"),
        r#"{"title":"Recovery Release","artist":"Recovery Artist","year":2024,"tracks":[{"file":"01 - Corrupt.mp3","number":1,"title":"Corrupt Track"}]}"#,
    )
    .expect("sidecar");
    image_file(&source.join("cover.jpg"), "blue", 600);
    image_file(&source.join("band.jpg"), "green", 600);
    image_file(&source.join("logo.png"), "white", 600);
    image_file(&source.join("booklet.jpg"), "red", 600);
    image_file(&source.join("Album.Spectrogram.png"), "black", 600);
    let payload = serde_json::json!({
        "action": "ingest",
        "volume": space.volume.public_id().to_hyphenated(),
        "sourcePath": "Recovery Release",
        "generation": 1,
        "currentYear": 2026,
        "mainArtistKind": "group",
        "creditKind": "group",
    })
    .to_string();
    let run = |job: JobId, pool: PgPool| {
        let payload = payload.clone();
        async move {
            melodee_api::store::jobs::enqueue_with_argument(
                &pool,
                job,
                JobKind::Ingest,
                0,
                &[],
                Timestamp::from_millis(0),
                &payload,
            )
            .await
            .expect("enqueue");
            melodee_api::jobs_runtime::run_once(
                &pool,
                "art09-worker",
                &melodee_api::job_handlers::IngestHandler::new(),
                Timestamp::from_millis(1_700_000_000_000),
                60_000,
            )
            .await
            .expect("run")
            .expect("claimed")
        }
    };
    let first = run(JobId::generate(), db.pool.clone()).await;
    assert!(
        matches!(first.state, "succeeded" | "failed"),
        "the handler runs and records the real audio outcome: {first:?}"
    );
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT owner_kind, role, purpose FROM artwork \
         WHERE owner_public_id IN ($1, $2) AND retired_at IS NULL \
         ORDER BY owner_kind, role, purpose",
    )
    .bind(release.as_uuid())
    .bind(artist.as_uuid())
    .fetch_all(&db.pool)
    .await
    .expect("artwork");
    let rendered: Vec<String> = rows
        .iter()
        .map(|(owner, role, purpose)| format!("{owner}:{role}:{purpose}"))
        .collect();
    assert!(
        rendered.contains(&"artist:primary:artist_portrait".to_owned()),
        "{rendered:?}"
    );
    assert!(
        rendered.contains(&"release:primary:front".to_owned()),
        "{rendered:?}"
    );
    assert!(
        rendered.contains(&"artist:additional:artist_logo".to_owned()),
        "{rendered:?}"
    );
    assert!(
        rendered.contains(&"release:additional:booklet".to_owned()),
        "{rendered:?}"
    );
    assert!(
        !rendered.iter().any(|row| row.contains("unknown")),
        "technical analysis must never become artwork: {rendered:?}"
    );
    let (artists, releases, tracks): (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM artist WHERE kind <> 'system'), \
                (SELECT count(*) FROM release), (SELECT count(*) FROM track)",
    )
    .fetch_one(&db.pool)
    .await
    .expect("catalog counts");
    assert_eq!(
        (artists, releases, tracks),
        (1, 1, 0),
        "no catalog entity was fabricated by corrupt audio"
    );
    assert!(
        !source.join(".melodee-processed.json").exists(),
        "artwork recovery must not manufacture an audio processing receipt"
    );

    let second = run(JobId::generate(), db.pool.clone()).await;
    assert!(
        matches!(second.state, "succeeded" | "failed"),
        "replay records its real audio outcome without turning artwork into audio success: {second:?}"
    );
    let again: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE owner_public_id IN ($1, $2) AND retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .bind(artist.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("replay artwork");
    assert_eq!(
        again,
        i64::try_from(rendered.len()).unwrap_or(0),
        "retry creates no duplicate artwork revisions"
    );
    let audit: Option<String> = sqlx::query_scalar(
        "SELECT detail FROM operations_audit WHERE action = 'ingest.artwork_recovery' \
         ORDER BY id DESC LIMIT 1",
    )
    .fetch_optional(&db.pool)
    .await
    .expect("recovery audit");
    assert!(
        audit.is_some(),
        "the independent artwork outcome is audited"
    );

    db.cleanup().await;
    let _ = std::fs::remove_dir_all(&space.root);
}

#[tokio::test]
async fn provider_download_rejects_mislabeled_non_jpeg_png_content_type() {
    use axum::http::{StatusCode, header};
    use axum::routing::get;
    use std::net::SocketAddr;

    let db = TestDb::create().await;
    let directory = std::env::temp_dir().join(format!(
        "melodee-artwork-mislabel-{}-{}",
        std::process::id(),
        PublicId::<kind::Artwork>::generate()
    ));
    let path = directory.join("image.png");
    image_file(&path, "red", 600);
    let image = Arc::new(std::fs::read(&path).expect("image"));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("addr");
    let app = axum::Router::new().route(
        "/image.png",
        get(move || {
            let image = image.clone();
            async move {
                (
                    StatusCode::OK,
                    [(header::CONTENT_TYPE, "image/webp")],
                    image.as_ref().clone(),
                )
            }
        }),
    );
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let settings = ArtworkRemoteSettings {
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        ..ArtworkRemoteSettings::default()
    };
    let candidate = melodee_api::artwork_providers::ProviderCandidate {
        provider: "fixture".to_owned(),
        url: format!("http://127.0.0.1:{}/image.png", addr.port()),
        provider_image_id: None,
        entity_kind: "release",
        external_id: "fixture".to_owned(),
        attribution: None,
        evidence: "fixture".to_owned(),
        confidence: "verified",
        expected_width: None,
        expected_height: None,
    };
    let result = melodee_api::artwork_providers::download_candidate(
        &db.pool, &settings, &candidate, 300, 300, 1.6,
    )
    .await;
    assert!(matches!(
        result,
        Err(error) if error.code == "provider.candidate_type"
    ));
    server.abort();
    let _ = std::fs::remove_dir_all(&directory);
    db.cleanup().await;
}

#[tokio::test]
async fn provider_request_and_spend_budget_caps_are_enforced() {
    let db = TestDb::create().await;
    assert!(
        artwork_search::consume_provider_budget(&db.pool, "brave", 1, 2_500, 0)
            .await
            .expect("first request")
    );
    assert!(
        !artwork_search::consume_provider_budget(&db.pool, "brave", 1, 2_500, 0)
            .await
            .expect("second request"),
        "the daily request cap must stop the second request"
    );
    let (requests, spend): (i32, i64) = sqlx::query_as(
        "SELECT requests, spend_micros FROM artwork_provider_budget WHERE provider = 'brave'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("budget row");
    assert_eq!((requests, spend), (1, 2_500));
    db.cleanup().await;
}

#[tokio::test]
async fn local_recovery_recovers_embedded_front_without_a_normal_audio_report() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "embedded-front").await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Embedded Artist", "Embedded Album").await;
    let source = space.root.join("inbound/Embedded Album");
    std::fs::create_dir_all(&source).expect("source");
    let cover_source = source.join("tmp-cover.jpg");
    image_file(&cover_source, "purple", 640);
    let audio = source.join("01 - corrupt.mp3");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("sine=frequency=440:duration=1")
        .arg("-i")
        .arg(&cover_source)
        .args([
            "-map",
            "0:a",
            "-map",
            "1:v:0",
            "-disposition:v:0",
            "attached_pic",
            "-c:a",
            "libmp3lame",
            "-c:v",
            "copy",
        ])
        .arg(&audio)
        .status()
        .expect("ffmpeg");
    assert!(status.success(), "embedded front fixture");
    std::fs::remove_file(&cover_source).expect("remove source cover");
    let report = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Embedded Artist"),
        Some("Embedded Album"),
        Some(2024),
        false,
        &[],
        &[audio],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(report.release_primary, 1, "{report:?}");
    let provider: (String,) = sqlx::query_as(
        "SELECT p.provider FROM artwork a JOIN artwork_provenance p ON p.artwork_id = a.id \
         WHERE a.owner_kind = 'release' AND a.owner_public_id = $1 AND a.retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("embedded artwork provenance");
    assert_eq!(provider.0, "local");
    db.cleanup().await;
}

#[tokio::test]
#[ignore = "manual 50k Artist / 100k Release artwork scale benchmark"]
#[allow(clippy::too_many_lines)] // explicit scale proof metrics across query, queue and resume phases
async fn artwork_benchmark_fifty_thousand_artists_and_one_hundred_thousand_releases() {
    let db = TestDb::create().await;
    sqlx::query(
        "INSERT INTO artist (public_id, kind, display_name, name_key) \
         SELECT gen_random_uuid(), 'group', 'Scale Artist ' || g, \
                'scale artist ' || lpad(g::text, 5, '0') \
         FROM generate_series(1, 50000) g",
    )
    .execute(&db.pool)
    .await
    .expect("50k artists");
    let anchor: i64 =
        sqlx::query_scalar("SELECT id FROM artist WHERE name_key = 'scale artist 00001'")
            .fetch_one(&db.pool)
            .await
            .expect("anchor artist");
    sqlx::query(
        "INSERT INTO release \
         (public_id, title, title_key, release_kind, classification, \
          main_artist_id, original_year) \
         SELECT gen_random_uuid(), 'Scale Release ' || g, \
                'scale release ' || lpad(g::text, 6, '0'), 'real', 'studio', $1, 2024 \
         FROM generate_series(1, 100000) g",
    )
    .bind(anchor)
    .execute(&db.pool)
    .await
    .expect("100k releases");
    let started = std::time::Instant::now();
    let preview = artwork_search::nightly_preview_counts(&db.pool)
        .await
        .expect("scale preview");
    let preview_elapsed = started.elapsed();
    let started = std::time::Instant::now();
    let (targets, next_artist, next_release, _) = artwork_search::nightly_targets(&db.pool, 100)
        .await
        .expect("scale nightly targets");
    let targets_elapsed = started.elapsed();
    let anchor_public: Uuid = sqlx::query_scalar("SELECT public_id FROM artist WHERE id = $1")
        .bind(anchor)
        .fetch_one(&db.pool)
        .await
        .expect("anchor public id");
    let started = std::time::Instant::now();
    let all_missing =
        artwork_search::artist_missing_targets(&db.pool, anchor_public, ArtworkPurpose::Front)
            .await
            .expect("scale all missing");
    let missing_elapsed = started.elapsed();
    let rss = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status.lines().find_map(|line| {
                line.strip_prefix("VmHWM:")
                    .and_then(|value| value.split_whitespace().next())
                    .and_then(|value| value.parse::<u64>().ok())
            })
        })
        .unwrap_or(0);
    let plan: Vec<(String,)> = sqlx::query_as(
        "EXPLAIN (ANALYZE, BUFFERS) \
         SELECT count(*) FROM artist a WHERE a.retired_at IS NULL AND a.kind <> 'system' \
           AND NOT EXISTS (SELECT 1 FROM artwork w WHERE w.owner_kind = 'artist' \
             AND w.owner_public_id = a.public_id AND w.role = 'primary' \
             AND w.purpose = 'artist_portrait' AND w.retired_at IS NULL)",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap_or_default();
    let queue_started = std::time::Instant::now();
    let (date, _, _) = artwork_search::local_date_and_minutes(&db.pool)
        .await
        .expect("local date");
    let batch = artwork_search::create_batch(
        &db.pool,
        "benchmark",
        "nightly",
        "nightly_missing",
        None,
        ArtworkPurpose::Front,
        None,
        &targets,
        Some(&date),
        false,
        1_700_000_000_000,
    )
    .await
    .expect("scale batch");
    let queue_depth: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork_search_target t JOIN artwork_search_batch b ON b.id = t.batch_id \
         WHERE b.public_id = $1 AND t.state = 'pending'",
    )
    .bind(batch.public_id)
    .fetch_one(&db.pool)
    .await
    .expect("queue depth");
    artwork_search::save_nightly_cursors(&db.pool, next_artist, next_release)
        .await
        .expect("save scale cursors");
    let resume_started = std::time::Instant::now();
    let (_resumed, _, _, resumed_total) = artwork_search::nightly_targets(&db.pool, 100)
        .await
        .expect("resume targets");
    let resume_elapsed = resume_started.elapsed();
    let ingest_pool = db.pool.clone();
    let _concurrent = tokio::spawn(async move {
        sqlx::query(
            "INSERT INTO release \
             (public_id, title, title_key, release_kind, classification, \
              main_artist_id, original_year) \
             SELECT gen_random_uuid(), 'Concurrent Release ' || g, \
                    'concurrent release ' || lpad(g::text, 6, '0'), 'real', 'studio', $1, 2024 \
             FROM generate_series(1, 500) g",
        )
        .bind(anchor)
        .execute(&ingest_pool)
        .await
        .expect("concurrent ingest");
    })
    .await;
    let baseline: Vec<(String,)> = sqlx::query_as(
        "EXPLAIN (ANALYZE, BUFFERS) \
         SELECT count(*) FROM release r WHERE r.retired_at IS NULL \
           AND NOT EXISTS (SELECT 1 FROM artwork w WHERE w.owner_kind = 'release' \
             AND w.owner_public_id = r.public_id AND w.role = 'primary' \
             AND w.purpose = 'front' AND w.retired_at IS NULL)",
    )
    .fetch_all(&db.pool)
    .await
    .unwrap_or_default();
    eprintln!(
        "scale benchmark: preview={preview_elapsed:?} targets={targets_elapsed:?} all_missing={missing_elapsed:?} peak_rss_kb={rss} queue_depth={queue_depth} queue_setup={:?} resume_targets={resumed_total} resume={resume_elapsed:?} provider_requests=0 baseline_plan={} preview_plan={} batch={}",
        queue_started.elapsed(),
        !baseline.is_empty(),
        !plan.is_empty(),
        batch.public_id.hyphenated()
    );
    assert_eq!(queue_depth, 100);
    assert_eq!(
        (preview.artists, preview.releases, preview.eligible),
        (50_000, 100_000, 150_000)
    );
    assert_eq!(targets.len(), 100);
    assert_eq!(all_missing.len(), 100_000);
    db.cleanup().await;
}

#[tokio::test]
async fn artist_all_missing_selection_includes_sixty_one_releases() {
    let db = TestDb::create().await;
    let (artist, _) = create_artist_and_release(&db.pool, "Scale Artist", "Scale Album 01").await;
    for index in 2..=61 {
        sqlx::query(
            "INSERT INTO release \
             (public_id, title, title_key, release_kind, classification, \
              main_artist_id, original_year) \
             VALUES (gen_random_uuid(), $1, $2, 'real', 'studio', \
              (SELECT id FROM artist WHERE public_id = $3), 2024)",
        )
        .bind(format!("Scale Album {index:02}"))
        .bind(format!("scale album {index:02}"))
        .bind(artist.as_uuid())
        .execute(&db.pool)
        .await
        .expect("scale release");
    }
    let targets =
        artwork_search::artist_missing_targets(&db.pool, artist.as_uuid(), ArtworkPurpose::Front)
            .await
            .expect("all missing targets");
    assert_eq!(targets.len(), 61);
    assert!(
        targets
            .iter()
            .all(|target| target.owner_kind == OwnerKind::Release
                && target.purpose == ArtworkPurpose::Front)
    );
    db.cleanup().await;
}

#[tokio::test]
async fn stale_worker_attempt_cannot_publish_artwork() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "stale-fence").await;
    let (_, release) = create_artist_and_release(&db.pool, "Fence Artist", "Fence Album").await;
    let prepared = prepared_image("blue", 600);
    let fence = melodee_api::store::jobs::AttemptFence::new(9_999_999, -1);
    let outcome = melodee_api::artwork::import_classified_with_fence(
        &db.pool,
        &space.volume,
        space.volume_id,
        melodee_api::artwork::OwnerKind::Release,
        release.as_uuid(),
        &prepared,
        "provider",
        melodee_api::artwork::ArtworkRole::Primary,
        melodee_api::artwork::ArtworkPurpose::Front,
        melodee_api::artwork::PublicationExpectation::Missing,
        None,
        None,
        Timestamp::from_millis(1_700_000_000_000),
        Some(&fence),
        None,
    )
    .await
    .expect("publication outcome");
    assert!(
        matches!(
            outcome,
            melodee_api::artwork::PublicationOutcome::Stale {
                reason: "artwork.attempt.lost"
            }
        ),
        "{outcome:?}"
    );
    let current: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE owner_kind = 'release' AND owner_public_id = $1",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("artwork count");
    assert_eq!(
        current, 0,
        "a stale attempt must not leave published artwork"
    );
    let identity_stale = melodee_api::artwork::import_classified_with_fence(
        &db.pool,
        &space.volume,
        space.volume_id,
        melodee_api::artwork::OwnerKind::Release,
        release.as_uuid(),
        &prepared,
        "provider",
        melodee_api::artwork::ArtworkRole::Primary,
        melodee_api::artwork::ArtworkPurpose::Front,
        melodee_api::artwork::PublicationExpectation::Missing,
        None,
        None,
        Timestamp::from_millis(1_700_000_000_000),
        None,
        Some("expected-identity-evidence"),
    )
    .await
    .expect("identity publication outcome");
    assert!(
        matches!(
            identity_stale,
            melodee_api::artwork::PublicationOutcome::Stale {
                reason: "artwork.identity.changed"
            }
        ),
        "{identity_stale:?}"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn embedded_front_outranks_local_thumbnail_fallback() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "embedded-precedence").await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Embedded Artist", "Embedded Album").await;
    let source = space.root.join("inbound/Embedded Album");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("Cover_min.jpg"), "red", 400);
    image_file(&source.join("Band.jpg"), "green", 600);
    let cover_source = source.join("tmp-embedded-cover.jpg");
    image_file(&cover_source, "blue", 1000);
    let audio = source.join("01 - track.mp3");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("sine=frequency=440:duration=1")
        .arg("-i")
        .arg(&cover_source)
        .args([
            "-map",
            "0:a",
            "-map",
            "1:v:0",
            "-disposition:v:0",
            "attached_pic",
            "-c:a",
            "libmp3lame",
            "-c:v",
            "copy",
        ])
        .arg(&audio)
        .status()
        .expect("ffmpeg");
    assert!(status.success(), "embedded front fixture");
    std::fs::remove_file(&cover_source).expect("remove source cover");
    let report = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Embedded Artist"),
        Some("Embedded Album"),
        Some(2024),
        false,
        &[],
        &[audio],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(report.release_primary, 1, "{report:?}");
    let reference: (Option<String>,) = sqlx::query_as(
        "SELECT p.source_reference FROM artwork a \
         JOIN artwork_provenance p ON p.artwork_id = a.id \
         WHERE a.owner_kind = 'release' AND a.owner_public_id = $1 AND a.retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("embedded provenance");
    assert_eq!(reference.0.as_deref(), Some("embedded"));
    db.cleanup().await;
}

#[tokio::test]
async fn local_recovery_prefers_conventional_cover_name_over_album() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "candidate-order").await;
    let (_, release) = create_artist_and_release(&db.pool, "Order Artist", "Order Album").await;
    let source = space.root.join("inbound/Order Album");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("album.png"), "red", 600);
    image_file(&source.join("front.png"), "green", 600);
    image_file(&source.join("cover.png"), "blue", 600);
    let report = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Order Artist"),
        Some("Order Album"),
        Some(2024),
        false,
        &[],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(report.release_primary, 1, "{report:?}");
    let digest: (String,) = sqlx::query_as(
        "SELECT content_digest FROM artwork WHERE owner_kind = 'release' \
         AND owner_public_id = $1 AND role = 'primary' AND retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("primary digest");
    assert_eq!(
        digest.0,
        prepared_image("blue", 600).digest,
        "cover.png must outrank front.png and album.png"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn approved_cover_root_contributes_artwork_to_release_recovery() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "cover-root").await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Cover Root Artist", "Cover Root Album").await;
    let source = space.root.join("inbound/Cover Root Album");
    std::fs::create_dir_all(&source).expect("source");
    let cover_root = space.root.join("approved-cover-root");
    std::fs::create_dir_all(&cover_root).expect("cover root");
    image_file(&cover_root.join("cover.jpg"), "teal", 600);
    let report = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Cover Root Artist"),
        Some("Cover Root Album"),
        Some(2024),
        false,
        &[cover_root],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(report.release_primary, 1, "{report:?}");
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE owner_kind = 'release' \
         AND owner_public_id = $1 AND role = 'primary' AND retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("cover root artwork");
    assert_eq!(count, 1);
    db.cleanup().await;
}

#[tokio::test]
async fn ingest_dispatch_queues_missing_release_and_artist_then_coalesces() {
    let db = TestDb::create().await;
    let (artist, release) =
        create_artist_and_release(&db.pool, "Queue Artist", "Queue Album").await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let batch = melodee_api::ingest::artwork_recovery::queue_missing_artwork_for_source(
        &db.pool,
        Some("Queue Artist"),
        Some("Queue Album"),
        Some(2024),
        false,
        now,
    )
    .await
    .expect("dispatch")
    .expect("missing owners create a batch");
    let scheduled = artwork_search::get_batch(&db.pool, batch)
        .await
        .expect("batch read")
        .expect("batch");
    assert_eq!(scheduled.trigger, "ingest");
    assert_eq!(scheduled.total_targets, 2);
    let targets = artwork_search::list_targets(&db.pool, batch, None, 10)
        .await
        .expect("targets");
    assert_eq!(targets.len(), 2);
    assert!(targets.iter().any(|target| {
        target.owner_kind == "release" && target.owner_public_id == release.as_uuid()
    }));
    assert!(targets.iter().any(|target| {
        target.owner_kind == "artist" && target.owner_public_id == artist.as_uuid()
    }));
    let jobs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM job j JOIN job_argument a ON a.job_id = j.id \
         WHERE j.kind = 'artwork_search' AND a.payload_json LIKE $1",
    )
    .bind(format!("%{}%", batch.hyphenated()))
    .fetch_one(&db.pool)
    .await
    .expect("artwork search job");
    assert_eq!(jobs, 1);
    let again = melodee_api::ingest::artwork_recovery::queue_missing_artwork_for_source(
        &db.pool,
        Some("Queue Artist"),
        Some("Queue Album"),
        Some(2024),
        false,
        now,
    )
    .await
    .expect("coalesced dispatch");
    assert!(
        again.is_none(),
        "an active fill target coalesces a repeated ingest"
    );
    db.cleanup().await;
}

// R09: a confirmed compilation recovers its Release cover but no guessed Artist image.
#[tokio::test]
async fn system_artist_release_recovers_cover_but_not_artist_imagery() {
    use melodee_domain::ids::ArtistId;

    let db = TestDb::create().await;
    let space = Space::create(&db, "system-artist").await;
    let (system_id, system_public, system_name): (i64, Uuid, String) = sqlx::query_as(
        "SELECT id, public_id, display_name FROM artist WHERE kind = 'system' LIMIT 1",
    )
    .fetch_one(&db.pool)
    .await
    .expect("system artist");
    let release = catalog::create_release(
        &db.pool,
        &NewRelease {
            title: "Recovered Compilation",
            kind: ReleaseKind::Real,
            classification: ReleaseClassification::Compilation,
            main_artist_id: ArtistId::new(system_id).expect("artist id"),
            year: year(2024),
        },
    )
    .await
    .expect("compilation release");
    let source = space.root.join("inbound/Recovered Compilation");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("folder.jpg"), "blue", 600);
    image_file(&source.join("band.jpg"), "green", 600);
    image_file(&source.join("logo.png"), "white", 600);
    image_file(&source.join("Other Release/cover.jpg"), "orange", 600);
    let report = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some(&system_name),
        Some("Recovered Compilation"),
        Some(2024),
        true,
        &[],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(report.release_primary, 1, "{report:?}");
    assert_eq!(report.artist_primary, 0, "{report:?}");
    assert_eq!(
        report.additional, 0,
        "a nested Release directory is outside this Release's artwork boundary"
    );
    let release_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE owner_kind = 'release'          AND owner_public_id = $1 AND role = 'primary' AND retired_at IS NULL",
    )
    .bind(release.public_id().as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("release artwork count");
    assert_eq!(release_count, 1);
    let artist_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE owner_kind = 'artist'          AND owner_public_id = $1 AND retired_at IS NULL",
    )
    .bind(system_public)
    .fetch_one(&db.pool)
    .await
    .expect("artist artwork count");
    assert_eq!(artist_count, 0, "system artist imagery must not be guessed");
    db.cleanup().await;
}

#[tokio::test]
async fn failed_targets_retry_then_become_terminal_after_three_attempts() {
    let db = TestDb::create().await;
    let (_, release) = create_artist_and_release(&db.pool, "Retry Artist", "Retry Album").await;
    let batch = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    for attempt in 1..=3 {
        let claimed = artwork_search::claim_next_target(&db.pool, batch.public_id)
            .await
            .expect("claim")
            .expect("target");
        assert_eq!(claimed.trigger, "manual");
        artwork_search::complete_target(
            &db.pool,
            claimed.public_id,
            artwork_search::TargetResult::Failed,
            "provider.deferred",
            None,
            None,
            None,
            Some(0),
        )
        .await
        .expect("complete");
        let pending_retry = artwork_search::next_pending_attempt_ms(&db.pool, batch.public_id)
            .await
            .expect("pending retry query");
        assert_eq!(
            pending_retry.is_some(),
            attempt < 3,
            "pending retry state must agree with the retry limit"
        );
        let (state, attempts): (String, i32) = sqlx::query_as(
            "SELECT state, attempts FROM artwork_search_target WHERE public_id = $1",
        )
        .bind(claimed.public_id)
        .fetch_one(&db.pool)
        .await
        .expect("target state");
        assert_eq!(attempts, attempt);
        if attempt < 3 {
            assert_eq!(
                state, "pending",
                "retryable failures requeue before the limit"
            );
            let (failed,): (i32,) =
                sqlx::query_as("SELECT failed FROM artwork_search_batch WHERE public_id = $1")
                    .bind(batch.public_id)
                    .fetch_one(&db.pool)
                    .await
                    .expect("batch failed");
            assert_eq!(failed, 0, "intermediate retries are not terminal failures");
        } else {
            assert_eq!(state, "failed");
            let has_next: bool = sqlx::query_scalar(
                "SELECT next_attempt_at IS NOT NULL FROM artwork_search_target WHERE public_id = $1",
            )
            .bind(claimed.public_id)
            .fetch_one(&db.pool)
            .await
            .expect("terminal next attempt");
            assert!(
                !has_next,
                "terminal failures must not advertise a retry delay"
            );
        }
    }
    let (failed,): (i32,) =
        sqlx::query_as("SELECT failed FROM artwork_search_batch WHERE public_id = $1")
            .bind(batch.public_id)
            .fetch_one(&db.pool)
            .await
            .expect("terminal batch failed");
    assert_eq!(failed, 1);
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn brave_review_fixture_returns_unpublished_candidates() {
    use axum::Json;
    use axum::extract::Query;
    use axum::http::{StatusCode, header};
    use axum::routing::get;
    use std::collections::HashMap;
    use std::net::SocketAddr;

    let db = TestDb::create().await;
    let space = Space::create(&db, "brave-review").await;
    let (artist, _) = create_artist_and_release(&db.pool, "Review Artist", "Review Release").await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("addr");
    let image_path = space.root.join("brave.png");
    image_file(&image_path, "orange", 900);
    let image = Arc::new(std::fs::read(&image_path).expect("image"));
    let port = addr.port();
    let app = axum::Router::new()
        .route(
            "/images/search",
            get(
                move |Query(query): Query<HashMap<String, String>>| async move {
                    assert_eq!(query.get("count").map(String::as_str), Some("3"));
                    let body = serde_json::json!({
                        "results": [{
                            "title": "Review Artist portrait",
                            "url": "https://example.invalid/page",
                            "source": "example.org",
                            "properties": {
                                "url": format!("http://127.0.0.1:{port}/image.png"),
                                "width": 900,
                                "height": 900
                            }
                        }]
                    });
                    Json(body)
                },
            ),
        )
        .route(
            "/image.png",
            get(move || {
                let image = image.clone();
                async move {
                    (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, "image/png")],
                        image.as_ref().clone(),
                    )
                }
            }),
        );
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let mut settings = ArtworkRemoteSettings {
        providers: vec![("brave".to_owned(), ProviderMode::ReviewRequired)],
        brave_key: Some(melodee_api::artwork_providers::ProviderSecret::new(
            "test-key",
        )),
        brave_daily_requests: 10,
        brave_cost_micros: 2500,
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        max_candidates: 3,
        ..ArtworkRemoteSettings::default()
    };
    settings.base_urls.insert(
        "brave".to_owned(),
        format!("http://127.0.0.1:{port}/images/search"),
    );
    let outcome = melodee_api::artwork_providers::search_one(
        &db.pool,
        &settings,
        OwnerKind::Artist,
        artist.as_uuid(),
        ArtworkPurpose::ArtistPortrait,
        "brave",
    )
    .await;
    let melodee_api::artwork_providers::ProviderOutcome::Found(candidates) = outcome else {
        panic!("expected review candidates: {outcome:?}");
    };
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].provider, "brave");
    assert_eq!(candidates[0].confidence, "review");
    assert!(
        candidates[0]
            .attribution
            .as_deref()
            .is_some_and(|value| value.contains("Brave"))
    );
    assert!(candidates[0].evidence.contains("brave-review"));
    let prepared = melodee_api::artwork_providers::download_candidate(
        &db.pool,
        &settings,
        &candidates[0],
        600,
        600,
        1.6,
    )
    .await
    .expect("candidate decodes and meets the review floor");
    assert_eq!((prepared.2.width, prepared.2.height), (900, 900));
    let artwork_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM artwork WHERE owner_public_id = $1")
            .bind(artist.as_uuid())
            .fetch_one(&db.pool)
            .await
            .expect("artwork count");
    assert_eq!(
        artwork_count, 0,
        "a review candidate is never published automatically"
    );
    server.abort();
    db.cleanup().await;
    let _ = std::fs::remove_dir_all(&space.root);
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn musicbrainz_release_resolution_publishes_caa_without_writing_accepted_ids() {
    use axum::Json;
    use axum::extract::{Path as AxumPath, Query};
    use axum::http::{StatusCode, header};
    use axum::routing::get;
    use std::collections::HashMap;
    use std::net::SocketAddr;

    let db = TestDb::create().await;
    let space = Space::create(&db, "identity").await;
    let (artist, release) =
        create_artist_and_release(&db.pool, "Identity Artist", "Identity Album").await;
    sqlx::query(
        "INSERT INTO artist_external_identifier \
             (artist_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', $2, 'accepted', 'fixture' \
         FROM artist WHERE public_id = $1",
    )
    .bind(artist.as_uuid())
    .bind("33333333-3333-3333-3333-333333333333")
    .execute(&db.pool)
    .await
    .expect("accepted artist id");
    add_release_tracks(&db.pool, release, &["Alpha", "Beta"]).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("addr");
    let port = addr.port();
    let image_path = space.root.join("identity.png");
    image_file(&image_path, "blue", 900);
    let image = Arc::new(std::fs::read(&image_path).expect("image"));
    let app = axum::Router::new()
        .route(
            "/ws/2/release",
            get(|Query(query): Query<HashMap<String, String>>| async move {
                assert!(
                    query
                        .get("query")
                        .is_some_and(|value| value.contains("Identity Album"))
                );
                Json(serde_json::json!({
                    "releases": [{
                        "id": "22222222-2222-2222-2222-222222222222",
                        "title": "Identity Album",
                        "date": "2024-05-01",
                        "track-count": 2,
                        "artist-credit": [{
                            "name": "Identity Artist",
                            "artist": {"id": "33333333-3333-3333-3333-333333333333"}
                        }],
                        "release-group": {
                            "id": "44444444-4444-4444-4444-444444444444",
                            "primary-type": "Album",
                            "secondary-types": []
                        }
                    }]
                }))
            }),
        )
        .route(
            "/ws/2/release/{mbid}",
            get(|AxumPath(mbid): AxumPath<String>| async move {
                assert_eq!(mbid, "22222222-2222-2222-2222-222222222222");
                Json(serde_json::json!({
                    "id": mbid,
                    "media": [{
                        "tracks": [{"title": "Alpha"}, {"title": "Beta"}]
                    }]
                }))
            }),
        )
        .route(
            "/release/{mbid}",
            get(move |AxumPath(mbid): AxumPath<String>| async move {
                assert_eq!(mbid, "22222222-2222-2222-2222-222222222222");
                Json(serde_json::json!({
                    "images": [{
                        "id": "front-identity",
                        "front": true,
                        "types": ["Front"],
                        "image": format!("http://127.0.0.1:{port}/image.png")
                    }]
                }))
            }),
        )
        .route(
            "/image.png",
            get(move || {
                let image = image.clone();
                async move {
                    (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, "image/png")],
                        image.as_ref().clone(),
                    )
                }
            }),
        );
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let mut settings = ArtworkRemoteSettings {
        providers: vec![
            ("cover_art_archive".to_owned(), ProviderMode::Automatic),
            ("musicbrainz".to_owned(), ProviderMode::Automatic),
        ],
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        max_candidates: 3,
        ..ArtworkRemoteSettings::default()
    };
    settings.base_urls.insert(
        "cover_art_archive".to_owned(),
        format!("http://127.0.0.1:{port}"),
    );
    settings.base_urls.insert(
        "musicbrainz".to_owned(),
        format!("http://127.0.0.1:{port}/ws/2"),
    );
    let batch = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let claimed = artwork_search::claim_next_target(&db.pool, batch.public_id)
        .await
        .expect("claim")
        .expect("target");
    let outcome = melodee_api::artwork_manager::run_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &settings,
        &claimed,
        Timestamp::from_millis(1_700_000_000_000),
        None,
    )
    .await
    .expect("manager");
    assert!(
        matches!(
            outcome,
            melodee_api::artwork_manager::ManagerOutcome::Filled { .. }
        ),
        "resolved MusicBrainz identity must permit CAA publication: {outcome:?}"
    );
    let accepted_release: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM release_external_identifier e          JOIN release r ON r.id = e.release_id WHERE r.public_id = $1",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("accepted release identifiers");
    assert_eq!(
        accepted_release, 0,
        "resolution must not write accepted IDs"
    );
    let accepted_artist: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artist_external_identifier e          JOIN artist a ON a.id = e.artist_id WHERE a.public_id = $1",
    )
    .bind(artist.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("accepted artist identifiers");
    assert_eq!(
        accepted_artist, 1,
        "resolution must not write additional accepted IDs beyond the fixture"
    );
    let proposed: (String, Option<String>, String) = sqlx::query_as(
        "SELECT status, release_mbid, evidence FROM artwork_identity_resolution          WHERE owner_kind = 'release' AND owner_public_id = $1",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("proposed identity evidence");
    assert_eq!(proposed.0, "proposed");
    assert_eq!(
        proposed.1.as_deref(),
        Some("22222222-2222-2222-2222-222222222222")
    );
    assert!(proposed.2.contains("corroborated"));
    let provenance: (String, String, String) = sqlx::query_as(
        "SELECT p.provider, p.decision_evidence, p.external_id FROM artwork_provenance p          JOIN artwork a ON a.id = p.artwork_id          WHERE a.owner_kind = 'release' AND a.owner_public_id = $1 AND a.retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("provenance");
    assert_eq!(provenance.0, "cover_art_archive");
    assert!(provenance.1.contains("musicbrainz-release:corroborated"));
    assert_eq!(provenance.2, "22222222-2222-2222-2222-222222222222");
    server.abort();
    db.cleanup().await;
    let _ = std::fs::remove_dir_all(&space.root);
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn musicbrainz_artist_resolution_requires_two_corroborating_releases() {
    use axum::Json;
    use axum::extract::{Path as AxumPath, Query};
    use axum::routing::get;
    use std::collections::HashMap;
    use std::net::SocketAddr;

    let db = TestDb::create().await;
    let (artist, first) =
        create_artist_and_release(&db.pool, "Coro Artist", "First Evidence").await;
    let (_, second) = create_artist_and_release(&db.pool, "Coro Artist", "Second Evidence").await;
    add_release_tracks(&db.pool, first, &["One", "Two"]).await;
    add_release_tracks(&db.pool, second, &["Three", "Four"]).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("addr");
    let app = axum::Router::new()
        .route(
            "/ws/2/release",
            get(|Query(query): Query<HashMap<String, String>>| async move {
                let phrase = query.get("query").cloned().unwrap_or_default();
                let (mbid, title, group, tracks) = if phrase.contains("First Evidence") {
                    (
                        "aaaaaaa1-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
                        "First Evidence",
                        "bbbbbbb1-bbbb-bbbb-bbbb-bbbbbbbbbbbb",
                        vec!["One", "Two"],
                    )
                } else {
                    (
                        "aaaaaaa2-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
                        "Second Evidence",
                        "bbbbbbb2-bbbb-bbbb-bbbb-bbbbbbbbbbbb",
                        vec!["Three", "Four"],
                    )
                };
                let tracks_json: Vec<serde_json::Value> = tracks
                    .into_iter()
                    .map(|title| serde_json::json!({"title": title}))
                    .collect();
                Json(serde_json::json!({
                    "releases": [{
                        "id": mbid,
                        "title": title,
                        "date": "2024-01-01",
                        "track-count": 2,
                        "artist-credit": [{
                            "name": "Coro Artist",
                            "artist": {"id": "ccccccc1-cccc-cccc-cccc-cccccccccccc"}
                        }],
                        "release-group": {
                            "id": group,
                            "primary-type": "Album",
                            "secondary-types": []
                        }
                    }],
                    "_tracks": tracks_json
                }))
            }),
        )
        .route(
            "/ws/2/release/{mbid}",
            get(|AxumPath(mbid): AxumPath<String>| async move {
                let titles = if mbid == "aaaaaaa1-aaaa-aaaa-aaaa-aaaaaaaaaaaa" {
                    vec!["One", "Two"]
                } else {
                    vec!["Three", "Four"]
                };
                let tracks: Vec<serde_json::Value> = titles
                    .into_iter()
                    .map(|title| serde_json::json!({"title": title}))
                    .collect();
                Json(serde_json::json!({
                    "id": mbid,
                    "media": [{"tracks": tracks}]
                }))
            }),
        )
        .route(
            "/ws/2/artist/{mbid}",
            get(|AxumPath(mbid): AxumPath<String>| async move {
                assert_eq!(mbid, "ccccccc1-cccc-cccc-cccc-cccccccccccc");
                Json(serde_json::json!({
                    "relations": [{
                        "type": "wikidata",
                        "url": {"resource": "https://www.wikidata.org/wiki/Q424242"}
                    }]
                }))
            }),
        );
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let mut settings = ArtworkRemoteSettings {
        providers: vec![
            ("musicbrainz".to_owned(), ProviderMode::Automatic),
            ("wikimedia".to_owned(), ProviderMode::Automatic),
        ],
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        ..ArtworkRemoteSettings::default()
    };
    settings.base_urls.insert(
        "musicbrainz".to_owned(),
        format!("http://127.0.0.1:{}/ws/2", addr.port()),
    );
    let resolved = melodee_api::artwork_providers::resolve_identities(
        &db.pool,
        &settings,
        OwnerKind::Artist,
        artist.as_uuid(),
        false,
    )
    .await
    .expect("two corroborating releases resolve the artist");
    assert_eq!(
        resolved.artist_mbid.as_deref(),
        Some("ccccccc1-cccc-cccc-cccc-cccccccccccc")
    );
    assert_eq!(resolved.wikidata_qid.as_deref(), Some("Q424242"));
    assert!(
        resolved
            .evidence
            .as_deref()
            .is_some_and(|value| value.contains("corroborated"))
    );
    let accepted: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artist_external_identifier e          JOIN artist a ON a.id = e.artist_id WHERE a.public_id = $1",
    )
    .bind(artist.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("accepted artist identifiers");
    assert_eq!(accepted, 0, "resolution must not write accepted IDs");
    let row: (String, String) = sqlx::query_as(
        "SELECT status, evidence FROM artwork_identity_resolution          WHERE owner_kind = 'artist' AND owner_public_id = $1",
    )
    .bind(artist.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("proposed evidence");
    assert_eq!(row.0, "proposed");
    assert!(row.1.contains("releases=2"));
    server.abort();
    db.cleanup().await;
}

#[tokio::test]
async fn musicbrainz_artist_resolution_refuses_a_single_release_name_guess() {
    let db = TestDb::create().await;
    let (artist, release) =
        create_artist_and_release(&db.pool, "Solo Evidence", "Solo Album").await;
    add_release_tracks(&db.pool, release, &["Only One", "Only Two"]).await;
    let mut settings = ArtworkRemoteSettings {
        providers: vec![("musicbrainz".to_owned(), ProviderMode::Automatic)],
        ..ArtworkRemoteSettings::default()
    };
    settings.base_urls.insert(
        "musicbrainz".to_owned(),
        "http://127.0.0.1:9/ws/2".to_owned(),
    );
    let resolved = melodee_api::artwork_providers::resolve_identities(
        &db.pool,
        &settings,
        OwnerKind::Artist,
        artist.as_uuid(),
        false,
    )
    .await;
    assert!(
        resolved.is_none(),
        "one local release is not independent artist identity evidence"
    );
    let rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork_identity_resolution          WHERE owner_kind = 'artist' AND owner_public_id = $1",
    )
    .bind(artist.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("resolution rows");
    assert_eq!(rows, 0);
    db.cleanup().await;
}

#[tokio::test]
async fn nightly_preview_reports_locked_pending_and_deferred_owners() {
    let db = TestDb::create().await;
    let (artist, release) =
        create_artist_and_release(&db.pool, "Preview Artist", "Preview Release").await;
    let preview = artwork_search::nightly_preview_counts(&db.pool)
        .await
        .expect("preview");
    assert_eq!(
        (
            preview.artists,
            preview.releases,
            preview.eligible,
            preview.locked,
            preview.already_pending,
            preview.deferred
        ),
        (1, 1, 2, 0, 0, 0)
    );
    artwork_search::lock_artwork(
        &db.pool,
        OwnerKind::Artist,
        artist.as_uuid(),
        ArtworkPurpose::ArtistPortrait,
        "test",
        "operator review",
    )
    .await
    .expect("lock");
    artwork_search::cache_lookup(
        &db.pool,
        OwnerKind::Release,
        release.as_uuid(),
        ArtworkPurpose::Front,
        "cover_art_archive",
        "preview-key",
        "deferred",
        "provider.rate_limited",
        7,
    )
    .await
    .expect("deferred cache");
    let _ = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("pending batch");
    let preview = artwork_search::nightly_preview_counts(&db.pool)
        .await
        .expect("classified preview");
    assert_eq!(preview.eligible, 0);
    assert_eq!(preview.locked, 1);
    assert_eq!(preview.already_pending, 1);
    assert_eq!(preview.deferred, 1);
    assert_eq!(preview.cached, 0);
    let (targets, _, _, _) = artwork_search::nightly_targets(&db.pool, 10)
        .await
        .expect("nightly targets");
    assert!(
        targets.is_empty(),
        "locked, pending and deferred owners must not be selected again"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn nightly_slot_runs_once_per_local_date_and_resolves_both_owner_kinds() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "nightly").await;
    let library = space.root.join("library");
    std::fs::create_dir_all(&library).expect("library");
    sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
        .bind(space.mount_path())
        .bind(space.volume_id)
        .execute(&db.pool)
        .await
        .expect("mount path");
    let (artist, release) =
        create_artist_and_release(&db.pool, "Nightly Artist", "Nightly Release").await;
    let preview = artwork_search::nightly_preview_counts(&db.pool)
        .await
        .expect("preview");
    assert_eq!((preview.artists, preview.releases), (1, 1));

    let payload = serde_json::json!({"mode":"nightly_slot"}).to_string();
    let run = |pool: PgPool| {
        let payload = payload.clone();
        async move {
            let job = JobId::generate();
            melodee_api::store::jobs::enqueue_with_argument(
                &pool,
                job,
                JobKind::ArtworkSearch,
                0,
                &[],
                Timestamp::from_millis(0),
                &payload,
            )
            .await
            .expect("enqueue");
            melodee_api::jobs_runtime::run_once_kind(
                &pool,
                "nightly-worker",
                &melodee_api::job_handlers::ArtworkSearchHandler::new().force_nightly(),
                Timestamp::from_millis(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .expect("clock")
                        .as_millis()
                        .try_into()
                        .unwrap_or(u64::MAX),
                ),
                60_000,
                JobKind::ArtworkSearch,
            )
            .await
            .expect("run")
            .expect("claimed")
        }
    };
    let first = run(db.pool.clone()).await;
    assert_eq!(first.state, "succeeded");
    let batches: Vec<(String, i32, i32, i32)> = sqlx::query_as(
        "SELECT status, total_targets, processed, needs_review FROM artwork_search_batch \
         WHERE trigger = 'nightly'",
    )
    .fetch_all(&db.pool)
    .await
    .expect("batches");
    assert_eq!(batches.len(), 1, "one logical nightly batch");
    assert_eq!(batches[0].0, "completed");
    assert_eq!(batches[0].1, 2, "both owner kinds admitted");
    assert_eq!(batches[0].2, 2, "both targets processed");
    assert_eq!(batches[0].3, 2, "local-only configuration stops for review");
    let targets: Vec<(String, String)> =
        sqlx::query_as("SELECT owner_kind, purpose FROM artwork_search_target ORDER BY owner_kind")
            .fetch_all(&db.pool)
            .await
            .expect("targets");
    assert_eq!(
        targets,
        vec![
            ("artist".to_owned(), "artist_portrait".to_owned()),
            ("release".to_owned(), "front".to_owned())
        ]
    );
    let no_artwork: i64 =
        sqlx::query_scalar("SELECT count(*) FROM artwork WHERE owner_public_id IN ($1, $2)")
            .bind(artist.as_uuid())
            .bind(release.as_uuid())
            .fetch_one(&db.pool)
            .await
            .expect("no artwork");
    assert_eq!(
        no_artwork, 0,
        "a disabled/local-only provider makes no external call or change"
    );

    let second = run(db.pool.clone()).await;
    assert_eq!(second.state, "succeeded");
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM artwork_search_batch WHERE trigger = 'nightly'")
            .fetch_one(&db.pool)
            .await
            .expect("batch count");
    assert_eq!(count, 1, "the same local date never creates a second sweep");

    db.cleanup().await;
    let _ = std::fs::remove_dir_all(&space.root);
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn cover_art_archive_fixture_publishes_a_qualified_front_and_records_provenance() {
    use axum::Json;
    use axum::extract::Path as AxumPath;
    use axum::http::{StatusCode, header};
    use axum::routing::get;
    use std::net::SocketAddr;

    let db = TestDb::create().await;
    let space = Space::create(&db, "provider").await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Fixture Artist", "Fixture Release").await;
    sqlx::query(
        "INSERT INTO release_external_identifier (release_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', '11111111-1111-1111-1111-111111111111', 'accepted', 'fixture' \
         FROM release WHERE public_id = $1",
    )
    .bind(release.as_uuid())
    .execute(&db.pool)
    .await
    .expect("external identifier");

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind fixture");
    let addr: SocketAddr = listener.local_addr().expect("fixture addr");
    let image_path = space.root.join("fixture.png");
    image_file(&image_path, "orange", 900);
    let image = Arc::new(std::fs::read(&image_path).expect("fixture image"));
    let image_for_route = image.clone();
    let port = addr.port();
    let app = axum::Router::new()
        .route(
            "/release/{mbid}",
            get(move |AxumPath(mbid): AxumPath<String>| async move {
                let body = serde_json::json!({
                    "images": [{
                        "id": "front-1",
                        "front": true,
                        "types": ["Front"],
                        "image": format!("http://127.0.0.1:{port}/image.png"),
                        "mbid": mbid,
                    }]
                });
                Json(body)
            }),
        )
        .route(
            "/image.png",
            get(move || {
                let image = image_for_route.clone();
                async move {
                    (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, "image/png")],
                        image.as_ref().clone(),
                    )
                }
            }),
        );
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let mut settings = ArtworkRemoteSettings {
        providers: vec![
            ("musicbrainz".to_owned(), ProviderMode::Automatic),
            ("cover_art_archive".to_owned(), ProviderMode::Automatic),
        ],
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        max_candidates: 3,
        ..ArtworkRemoteSettings::default()
    };
    settings.base_urls.insert(
        "musicbrainz".to_owned(),
        format!("http://127.0.0.1:{}/ws/2", addr.port()),
    );
    settings.base_urls.insert(
        "cover_art_archive".to_owned(),
        format!("http://127.0.0.1:{port}"),
    );
    artwork_search::cache_lookup(
        &db.pool,
        OwnerKind::Release,
        release.as_uuid(),
        ArtworkPurpose::Front,
        "cover_art_archive",
        "v1:front:none:cover_art_archive:automatic:identity=none",
        "no_match",
        "artwork.no_match",
        7,
    )
    .await
    .expect("negative cache fixture");
    let target = artwork_search::create_batch(
        &db.pool,
        "test",
        "replacement",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let claimed = artwork_search::claim_next_target(&db.pool, target.public_id)
        .await
        .expect("claim")
        .expect("pending target");
    let outcome = melodee_api::artwork_manager::run_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &settings,
        &claimed,
        Timestamp::from_millis(1_700_000_000_000),
        None,
    )
    .await
    .expect("manager target");
    assert!(
        matches!(
            outcome,
            melodee_api::artwork_manager::ManagerOutcome::Filled { .. }
        ),
        "qualified CAA front must publish: {outcome:?}"
    );
    let attempts: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT provider, outcome, code FROM artwork_provider_attempt \
         WHERE target_id = (SELECT id FROM artwork_search_target WHERE public_id = $1) \
         ORDER BY id",
    )
    .bind(claimed.public_id)
    .fetch_all(&db.pool)
    .await
    .expect("provider attempts");
    assert!(
        attempts.iter().any(|(provider, outcome, _)| {
            provider == "cover_art_archive" && outcome == "found"
        }),
        "the winning provider outcome must be durable: {attempts:?}"
    );
    let row: (String, String, String, String, Option<String>) = sqlx::query_as(
        "SELECT a.purpose, a.source_kind, a.role, p.provider, p.attribution \
         FROM artwork a JOIN artwork_provenance p ON p.artwork_id = a.id \
         WHERE a.owner_kind = 'release' AND a.owner_public_id = $1 AND a.retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("published artwork provenance");
    assert_eq!(row.0, "front");
    assert_eq!(row.1, "provider");
    assert_eq!(row.2, "primary");
    assert_eq!(row.3, "cover_art_archive");
    assert!(
        row.4
            .as_deref()
            .is_some_and(|value| value.contains("Cover Art Archive"))
    );
    let stored: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork_variant v JOIN artwork a ON a.id = v.artwork_id \
         WHERE a.owner_public_id = $1 AND a.retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("derivatives");
    assert_eq!(stored, 3, "all delivery derivatives were generated");
    let (requests,): (i32,) = sqlx::query_as(
        "SELECT requests FROM artwork_provider_budget WHERE provider = 'cover_art_archive'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("provider budget");
    assert_eq!(
        requests, 2,
        "the search and the candidate download both count against the provider budget"
    );
    server.abort();
    db.cleanup().await;
    let _ = std::fs::remove_dir_all(&space.root);
}

use sqlx::types::Uuid;

fn inbound_purpose_matches(expected: &str, actual: melodee_api::artwork::ArtworkPurpose) -> bool {
    use melodee_api::artwork::ArtworkPurpose as P;
    match expected {
        "front" => actual == P::Front,
        "back" => actual == P::Back,
        "booklet" => actual == P::Booklet,
        "packaging" => actual == P::Packaging,
        "disc" => actual == P::Disc,
        "label" => actual == P::Label,
        "matrix" => actual == P::Matrix,
        "photo" => actual == P::ArtistPortrait,
        "logo" => actual == P::ArtistLogo,
        "scan" | "inlay" | "insert" => matches!(actual, P::Booklet | P::Unknown),
        "media_side" | "header" => matches!(actual, P::Unknown | P::Other),
        "unknown" => matches!(actual, P::Unknown | P::Other),
        _ => false,
    }
}

#[test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
fn inbound_artwork_dataset_cases_match_classification_and_context_rules() {
    use melodee_api::artwork_classification::classify;
    let dataset: serde_json::Value = serde_json::from_str(include_str!(
        "../../design/artwork-manager/Melodee-Inbound-Artwork-Cases.json"
    ))
    .expect("inbound artwork dataset");
    let minimum = dataset["local_minimum"]
        .as_array()
        .expect("minimum")
        .iter()
        .map(|value| value.as_u64().expect("minimum value"))
        .collect::<Vec<_>>();
    let (min_width, min_height) = (minimum[0], minimum[1]);
    let cases = dataset["cases"].as_array().expect("cases");
    let mut checked = 0_u32;
    for case in cases {
        let id = case["id"].as_str().expect("case id");
        let context = &case["context"];
        let expected = &case["expected"];
        let decision = expected["decision"].as_str().expect("decision");
        let read = context["read"].as_str().expect("read");
        let artist_owner = context["artist_owner"].as_str().expect("artist owner");
        let width = context["width"].as_u64().expect("width");
        let height = context["height"].as_u64().expect("height");
        let primary_present = context["primary_present"]
            .as_bool()
            .expect("primary present");
        if read != "stable" {
            let expected_decision = match read {
                "changed" | "vanished" => "retry",
                "corrupt" | "symlink" | "outside_scope" | "over_byte_limit"
                | "over_pixel_limit" => "reject",
                other => panic!("{id}: unhandled read context {other}"),
            };
            assert_eq!(decision, expected_decision, "{id}: read={read}");
            checked += 1;
            continue;
        }
        if decision == "reject" {
            assert!(
                width < min_width || height < min_height,
                "{id}: stable reject must be below the local floor"
            );
            checked += 1;
            continue;
        }
        let relative = std::path::Path::new(case["path"].as_str().expect("path"));
        let artist = context["artist"].as_str();
        let release = context["release"].as_str();
        let classification = classify(relative, artist, release);
        let expected_owner = expected["owner"].as_str();
        let expected_purpose = expected["purpose"].as_str().expect("purpose");
        let system_or_ambiguous = artist_owner != "unique";
        match decision {
            "unresolved" => {
                if !(expected_owner.is_none() && system_or_ambiguous) {
                    assert!(
                        !classification.primary_candidate,
                        "{id}: unresolved case became a primary candidate: {classification:?}"
                    );
                }
            }
            "exclude" => {
                assert!(
                    classification.excluded,
                    "{id}: expected exclusion: {classification:?}"
                );
            }
            "fallback" => {
                assert!(
                    classification.thumbnail && !classification.primary_candidate,
                    "{id}: expected last-resort thumbnail: {classification:?}"
                );
                if let Some(owner) = expected_owner {
                    assert_eq!(classification.owner.as_str(), owner, "{id}");
                }
                if expected_purpose != "thumbnail" {
                    assert!(
                        inbound_purpose_matches(expected_purpose, classification.purpose),
                        "{id}: expected purpose {expected_purpose}, got {:?}",
                        classification.purpose
                    );
                }
            }
            "candidate" => {
                assert!(
                    classification.primary_candidate && !classification.thumbnail,
                    "{id}: expected primary candidate: {classification:?}"
                );
                if let Some(owner) = expected_owner {
                    assert_eq!(classification.owner.as_str(), owner, "{id}");
                }
                assert!(
                    inbound_purpose_matches(expected_purpose, classification.purpose),
                    "{id}: expected purpose {expected_purpose}, got {:?}",
                    classification.purpose
                );
            }
            "additional" => {
                if !primary_present {
                    assert!(
                        !classification.primary_candidate,
                        "{id}: additional case was a primary candidate: {classification:?}"
                    );
                }
                if let Some(owner) = expected_owner {
                    assert_eq!(classification.owner.as_str(), owner, "{id}");
                }
                assert!(
                    inbound_purpose_matches(expected_purpose, classification.purpose),
                    "{id}: expected purpose {expected_purpose}, got {:?}",
                    classification.purpose
                );
            }
            other => panic!("{id}: unhandled expected decision {other}"),
        }
        checked += 1;
    }
    assert_eq!(
        checked, 140,
        "every supplied inbound case must be exercised"
    );
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn inbound_directory_scenarios_execute_against_recovery() {
    use melodee_domain::ids::ArtistId;
    use std::collections::{BTreeSet, HashMap};
    let dataset: serde_json::Value = serde_json::from_str(include_str!(
        "../../design/artwork-manager/Melodee-Inbound-Artwork-Cases.json"
    ))
    .expect("inbound artwork dataset");
    let scenarios = dataset["scenarios"].as_array().expect("scenarios");
    let colors = [
        "red", "green", "blue", "purple", "orange", "cyan", "magenta", "yellow", "white", "black",
        "pink", "olive",
    ];
    let mut executed = 0_u32;
    let original: Vec<&serde_json::Value> = scenarios.iter().collect();
    let mut reversed = original.clone();
    reversed.reverse();
    let mut randomized = original.clone();
    randomized.sort_by_key(|scenario| {
        scenario["id"]
            .as_str()
            .unwrap_or("")
            .bytes()
            .rev()
            .collect::<Vec<_>>()
    });
    for order in [original, reversed, randomized] {
        for scenario in order {
            let id = scenario["id"].as_str().expect("scenario id");
            if id == "S13" {
                // Requires a file to change between directory listing and read. The
                // dedicated unit test changing_file_between_scan_and_read_is_rejected
                // covers the replacement boundary; static fixtures cannot interleave.
                continue;
            }
            let db = TestDb::create().await;
            let space = Space::create(&db, &format!("scenario-{id}")).await;
            let source = space.root.join("inbound");
            std::fs::create_dir_all(&source).expect("scenario root");
            let artist_name = scenario["artist"].as_str().unwrap_or("Example Artist");
            let release_name = scenario["release"].as_str().unwrap_or("Example Release");
            let system_artist = scenario["artist_owner"].as_str() == Some("system");
            let mut resolution_artist = artist_name.to_owned();
            let (artist_public, release_public) = if system_artist {
                let (system_id, system_public, system_name): (i64, Uuid, String) = sqlx::query_as(
                    "SELECT id, public_id, display_name FROM artist WHERE kind = 'system' LIMIT 1",
                )
                .fetch_one(&db.pool)
                .await
                .expect("system artist");
                let release = catalog::create_release(
                    &db.pool,
                    &NewRelease {
                        title: release_name,
                        kind: ReleaseKind::Real,
                        classification: ReleaseClassification::Compilation,
                        main_artist_id: ArtistId::new(system_id).expect("artist id"),
                        year: year(2024),
                    },
                )
                .await
                .expect("system release");
                resolution_artist = system_name;
                (system_public, release.public_id().as_uuid())
            } else {
                let (artist, release) =
                    create_artist_and_release(&db.pool, artist_name, release_name).await;
                (artist.as_uuid(), release.as_uuid())
            };
            let mut existing_release_digest = None;
            let mut existing_artist_digest = None;
            if scenario["existing"].is_array() {
                let existing_release = prepared_image("navy", 800);
                existing_release_digest = Some(existing_release.digest.clone());
                melodee_api::artwork::import_classified(
                    &db.pool,
                    &space.volume,
                    space.volume_id,
                    OwnerKind::Release,
                    release_public,
                    &existing_release,
                    "upload",
                    ArtworkRole::Primary,
                    ArtworkPurpose::Front,
                    PublicationExpectation::Missing,
                    None,
                    None,
                    Timestamp::from_millis(1_700_000_000_000),
                )
                .await
                .expect("existing release primary");
                let existing_artist = prepared_image("olive", 800);
                existing_artist_digest = Some(existing_artist.digest.clone());
                melodee_api::artwork::import_classified(
                    &db.pool,
                    &space.volume,
                    space.volume_id,
                    OwnerKind::Artist,
                    artist_public,
                    &existing_artist,
                    "upload",
                    ArtworkRole::Primary,
                    ArtworkPurpose::ArtistPortrait,
                    PublicationExpectation::Missing,
                    None,
                    None,
                    Timestamp::from_millis(1_700_000_000_000),
                )
                .await
                .expect("existing artist primary");
            }
            let files = scenario["files"].as_array().expect("files");
            let mut audio_files = Vec::new();
            for (index, file) in files.iter().enumerate() {
                let relative = file.as_str().expect("file path");
                let path = source.join(relative);
                let corrupt = scenario["read"]
                    .get(relative)
                    .and_then(|value| value.as_str())
                    == Some("corrupt");
                if corrupt {
                    if let Some(parent) = path.parent() {
                        std::fs::create_dir_all(parent).expect("corrupt parent");
                    }
                    std::fs::write(&path, b"not a decodable image").expect("corrupt image");
                    continue;
                }
                let size = scenario["dimensions"]
                    .get(relative)
                    .and_then(|value| value.as_array())
                    .and_then(|array| array.first())
                    .and_then(serde_json::Value::as_u64)
                    .map_or(600, |size| u32::try_from(size).unwrap_or(600));
                image_file(&path, colors[index % colors.len()], size);
            }
            if let Some(same) = scenario["same_bytes"].as_array() {
                for pair in same {
                    let pair = pair.as_array().expect("same-bytes pair");
                    let first = source.join(pair[0].as_str().expect("first path"));
                    let second = source.join(pair[1].as_str().expect("second path"));
                    let bytes = std::fs::read(&first).expect("same-bytes source");
                    std::fs::write(&second, bytes).expect("same-bytes destination");
                }
            }
            if let Some(embedded) = scenario["embedded_front"].as_array() {
                let size = embedded[0]
                    .as_u64()
                    .map_or(1000, |value| u32::try_from(value).unwrap_or(1000));
                let cover = source.join("tmp-scenario-cover.jpg");
                image_file(&cover, "yellow", size);
                let audio = source.join("01 - scenario.mp3");
                let status = Command::new("ffmpeg")
                    .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
                    .arg("sine=frequency=440:duration=1")
                    .arg("-i")
                    .arg(&cover)
                    .args([
                        "-map",
                        "0:a",
                        "-map",
                        "1:v:0",
                        "-disposition:v:0",
                        "attached_pic",
                        "-c:a",
                        "libmp3lame",
                        "-c:v",
                        "copy",
                    ])
                    .arg(&audio)
                    .status()
                    .expect("ffmpeg");
                assert!(status.success(), "{id}: embedded fixture");
                std::fs::remove_file(&cover).expect("remove embedded source");
                audio_files.push(audio);
            }
            let mut digests = HashMap::new();
            for file in files {
                let relative = file.as_str().expect("file path");
                let path = source.join(relative);
                let Ok(bytes) = std::fs::read(&path) else {
                    continue;
                };
                let media_type = if std::path::Path::new(relative)
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
                {
                    "image/png"
                } else {
                    "image/jpeg"
                };
                if let Ok(prepared) = artwork::prepare(&bytes, media_type) {
                    digests.insert(relative.to_owned(), prepared.digest);
                }
            }
            let report = melodee_api::ingest::artwork_recovery::recover_local_artwork(
                &db.pool,
                &space.volume,
                space.volume_id,
                &source,
                Some(resolution_artist.as_str()),
                Some(release_name),
                Some(2024),
                system_artist,
                &[],
                &audio_files,
                300,
                300,
                Timestamp::from_millis(1_700_000_000_000),
                &melodee_api::cancel::CancellationToken::new(),
            )
            .await;
            let rows: Vec<(String, String, String, Option<String>)> = sqlx::query_as(
                "SELECT a.owner_kind, a.role, a.content_digest, p.source_reference \
             FROM artwork a LEFT JOIN artwork_provenance p ON p.artwork_id = a.id \
             WHERE a.retired_at IS NULL AND ( \
               (a.owner_kind = 'release' AND a.owner_public_id = $1) OR \
               (a.owner_kind = 'artist' AND a.owner_public_id = $2))",
            )
            .bind(release_public)
            .bind(artist_public)
            .fetch_all(&db.pool)
            .await
            .expect("scenario artwork");
            let release_primary = rows
                .iter()
                .find(|row| row.0 == "release" && row.1 == "primary");
            let artist_primary = rows
                .iter()
                .find(|row| row.0 == "artist" && row.1 == "primary");
            let expected = &scenario["expected"];
            let expected_release = expected["release_primary"].as_str();
            let expected_artist = expected["artist_primary"].as_str();
            match expected_release {
                Some("@embedded_front") => {
                    let primary =
                        release_primary.unwrap_or_else(|| panic!("{id}: embedded primary"));
                    assert_eq!(primary.3.as_deref(), Some("embedded"), "{id}");
                }
                Some("@existing") => {
                    let primary =
                        release_primary.unwrap_or_else(|| panic!("{id}: existing primary"));
                    assert_eq!(
                        Some(primary.2.as_str()),
                        existing_release_digest.as_deref(),
                        "{id}"
                    );
                }
                Some(name) => {
                    let primary =
                        release_primary.unwrap_or_else(|| panic!("{id}: release primary"));
                    assert_eq!(
                        Some(primary.2.as_str()),
                        digests.get(name).map(String::as_str),
                        "{id}: release primary {name}"
                    );
                }
                None => assert!(
                    release_primary.is_none(),
                    "{id}: unexpected release primary"
                ),
            }
            match expected_artist {
                Some("@existing") => {
                    let primary = artist_primary.unwrap_or_else(|| panic!("{id}: existing artist"));
                    assert_eq!(
                        Some(primary.2.as_str()),
                        existing_artist_digest.as_deref(),
                        "{id}"
                    );
                }
                Some(name) => {
                    let primary = artist_primary.unwrap_or_else(|| panic!("{id}: artist primary"));
                    assert_eq!(
                        Some(primary.2.as_str()),
                        digests.get(name).map(String::as_str),
                        "{id}: artist primary {name}"
                    );
                }
                None => assert!(artist_primary.is_none(), "{id}: unexpected artist primary"),
            }
            if let Some(additional) = scenario["expect_additional"].as_array() {
                let expected: BTreeSet<String> = additional
                    .iter()
                    .filter_map(|name| digests.get(name.as_str()?).cloned())
                    .collect();
                let actual: BTreeSet<String> = rows
                    .iter()
                    .filter(|row| row.1 == "additional")
                    .map(|row| row.2.clone())
                    .collect();
                assert_eq!(actual, expected, "{id}: additional artwork");
            }
            if let Some(expected_originals) = scenario["expect_stored_originals"].as_u64() {
                assert_eq!(
                    rows.len(),
                    usize::try_from(expected_originals).unwrap_or(usize::MAX),
                    "{id}: stored originals; {report:?}"
                );
            }
            executed += 1;
            db.cleanup().await;
        }
    }
    assert_eq!(
        executed, 42,
        "S01-S12 and S14-S15 must execute in original, reversed and randomized order"
    );
}

#[tokio::test]
async fn recovery_fills_release_cover_while_artist_lock_blocks_portrait() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "locked-artist").await;
    let (artist, release) =
        create_artist_and_release(&db.pool, "Locked Artist", "Locked Album").await;
    artwork_search::lock_artwork(
        &db.pool,
        OwnerKind::Artist,
        artist.as_uuid(),
        ArtworkPurpose::ArtistPortrait,
        "test",
        "operator lock",
    )
    .await
    .expect("artist lock");
    let source = space.root.join("inbound/Locked Album");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("Cover.jpg"), "blue", 600);
    image_file(&source.join("Band.jpg"), "green", 600);
    let report = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Locked Artist"),
        Some("Locked Album"),
        Some(2024),
        false,
        &[],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(report.release_primary, 1, "{report:?}");
    assert_eq!(report.artist_primary, 0, "{report:?}");
    let release_primary: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE owner_kind = 'release' \
         AND owner_public_id = $1 AND role = 'primary' AND retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("release primary");
    let artist_primary: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE owner_kind = 'artist' \
         AND owner_public_id = $1 AND role = 'primary' AND retired_at IS NULL",
    )
    .bind(artist.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("artist primary");
    assert_eq!((release_primary, artist_primary), (1, 0));
    db.cleanup().await;
}

#[tokio::test]
async fn recovery_invalid_front_does_not_block_artist_portrait() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "invalid-front").await;
    let (artist, release) =
        create_artist_and_release(&db.pool, "Invalid Artist", "Invalid Album").await;
    let source = space.root.join("inbound/Invalid Album");
    std::fs::create_dir_all(&source).expect("source");
    std::fs::write(source.join("Cover.jpg"), b"not a decodable image").expect("corrupt cover");
    image_file(&source.join("Band.jpg"), "green", 600);
    let report = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Invalid Artist"),
        Some("Invalid Album"),
        Some(2024),
        false,
        &[],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(report.release_primary, 0, "{report:?}");
    assert_eq!(report.artist_primary, 1, "{report:?}");
    let release_primary: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE owner_kind = 'release' \
         AND owner_public_id = $1 AND role = 'primary' AND retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("release primary");
    let artist_primary: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE owner_kind = 'artist' \
         AND owner_public_id = $1 AND role = 'primary' AND retired_at IS NULL",
    )
    .bind(artist.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("artist primary");
    assert_eq!((release_primary, artist_primary), (0, 1));
    db.cleanup().await;
}

#[tokio::test]
async fn recovery_preserves_manual_cover_during_rejected_ingest() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "manual-cover").await;
    let (artist, release) =
        create_artist_and_release(&db.pool, "Manual Artist", "Manual Album").await;
    let existing = prepared_image("navy", 800);
    melodee_api::artwork::import_classified(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Release,
        release.as_uuid(),
        &existing,
        "upload",
        ArtworkRole::Primary,
        ArtworkPurpose::Front,
        PublicationExpectation::Missing,
        None,
        None,
        Timestamp::from_millis(1_700_000_000_000),
    )
    .await
    .expect("manual cover");
    let source = space.root.join("inbound/Manual Album");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("Cover.jpg"), "blue", 600);
    image_file(&source.join("Band.jpg"), "green", 600);
    let report = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Manual Artist"),
        Some("Manual Album"),
        Some(2024),
        false,
        &[],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(report.release_primary, 0, "{report:?}");
    assert_eq!(report.artist_primary, 1, "{report:?}");
    let release_digest: (String,) = sqlx::query_as(
        "SELECT content_digest FROM artwork WHERE owner_kind = 'release' \
         AND owner_public_id = $1 AND role = 'primary' AND retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("release primary");
    assert_eq!(release_digest.0, existing.digest);
    let artist_primary: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE owner_kind = 'artist' \
         AND owner_public_id = $1 AND role = 'primary' AND retired_at IS NULL",
    )
    .bind(artist.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("artist primary");
    assert_eq!(artist_primary, 1);
    db.cleanup().await;
}

#[tokio::test]
async fn recovery_unknown_release_fills_confirmed_artist_only() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "unknown-release").await;
    let (artist, _) =
        create_artist_and_release(&db.pool, "Confirmed Artist", "Some Other Release").await;
    let source = space.root.join("inbound/Unknown Release");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("Cover.jpg"), "blue", 600);
    image_file(&source.join("Band.jpg"), "green", 600);
    let report = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Confirmed Artist"),
        Some("Unknown Release"),
        Some(2024),
        false,
        &[],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(report.artist_primary, 1, "{report:?}");
    assert_eq!(report.release_primary, 0, "{report:?}");
    let artist_primary: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE owner_kind = 'artist' \
         AND owner_public_id = $1 AND role = 'primary' AND retired_at IS NULL",
    )
    .bind(artist.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("artist primary");
    assert_eq!(artist_primary, 1);
    db.cleanup().await;
}

#[tokio::test]
async fn recovery_ambiguous_release_fills_confirmed_artist_only() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "ambiguous-release").await;
    let (artist, _) =
        create_artist_and_release(&db.pool, "Ambiguous Artist", "Ambiguous Release").await;
    sqlx::query(
        "INSERT INTO release \
         (public_id, title, title_key, release_kind, classification, \
          main_artist_id, original_year) \
         VALUES (gen_random_uuid(), 'Ambiguous Release', 'ambiguous release', \
          'real', 'studio', (SELECT id FROM artist WHERE public_id = $1), 2024)",
    )
    .bind(artist.as_uuid())
    .execute(&db.pool)
    .await
    .expect("duplicate release title");
    let source = space.root.join("inbound/Ambiguous Release");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("Cover.jpg"), "blue", 600);
    image_file(&source.join("Band.jpg"), "green", 600);
    let report = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Ambiguous Artist"),
        Some("Ambiguous Release"),
        Some(2024),
        false,
        &[],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(report.artist_primary, 1, "{report:?}");
    assert_eq!(report.release_primary, 0, "{report:?}");
    let release_primary: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE owner_kind = 'release' AND role = 'primary' \
         AND retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("release primary");
    assert_eq!(release_primary, 0);
    db.cleanup().await;
}

#[tokio::test]
async fn recovery_ambiguous_owner_names_publish_nothing() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "ambiguous-owners").await;
    for _ in 0..2 {
        sqlx::query(
            "INSERT INTO artist (public_id, kind, display_name, name_key) \
             VALUES (gen_random_uuid(), 'group', 'Duplicate Artist', 'duplicate artist')",
        )
        .execute(&db.pool)
        .await
        .expect("duplicate artist");
    }
    let source = space.root.join("inbound/Duplicate Release");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("Cover.jpg"), "blue", 600);
    image_file(&source.join("Band.jpg"), "green", 600);
    let report = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Duplicate Artist"),
        Some("Duplicate Release"),
        Some(2024),
        false,
        &[],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(report.artist_primary, 0, "{report:?}");
    assert_eq!(report.release_primary, 0, "{report:?}");
    let primary_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE role = 'primary' AND retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("primary count");
    assert_eq!(primary_count, 0);
    db.cleanup().await;
}

#[tokio::test]
async fn recovery_preserves_manual_portrait_during_rejected_ingest() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "manual-portrait").await;
    let (artist, release) =
        create_artist_and_release(&db.pool, "Portrait Artist", "Portrait Album").await;
    let existing = prepared_image("olive", 800);
    melodee_api::artwork::import_classified(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Artist,
        artist.as_uuid(),
        &existing,
        "upload",
        ArtworkRole::Primary,
        ArtworkPurpose::ArtistPortrait,
        PublicationExpectation::Missing,
        None,
        None,
        Timestamp::from_millis(1_700_000_000_000),
    )
    .await
    .expect("manual portrait");
    let source = space.root.join("inbound/Portrait Album");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("Cover.jpg"), "blue", 600);
    image_file(&source.join("Band.jpg"), "green", 600);
    let report = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Portrait Artist"),
        Some("Portrait Album"),
        Some(2024),
        false,
        &[],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(report.artist_primary, 0, "{report:?}");
    assert_eq!(report.release_primary, 1, "{report:?}");
    let portrait: (String,) = sqlx::query_as(
        "SELECT content_digest FROM artwork WHERE owner_kind = 'artist' \
         AND owner_public_id = $1 AND role = 'primary' AND retired_at IS NULL",
    )
    .bind(artist.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("artist primary");
    assert_eq!(portrait.0, existing.digest);
    let release_primary: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE owner_kind = 'release' \
         AND owner_public_id = $1 AND role = 'primary' AND retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("release primary");
    assert_eq!(release_primary, 1);
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn post_commit_named_cover_fills_new_release_primary() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "post-commit-named").await;
    let library = space.root.join("library");
    std::fs::create_dir_all(&library).expect("library");
    sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
        .bind(space.mount_path())
        .bind(space.volume_id)
        .execute(&db.pool)
        .await
        .expect("mount path");
    let artist =
        catalog::resolve_or_create_artist(&db.pool, ArtistKind::Group, "Named Artist", None)
            .await
            .expect("artist")
            .artist()
            .expect("resolved artist")
            .clone();
    let source = space.root.join("inbound/Named Album");
    std::fs::create_dir_all(&source).expect("source");
    let audio = source.join("01 - track.flac");
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=2:sample_rate=44100",
            "-ac",
            "2",
        ])
        .arg(&audio)
        .status()
        .expect("ffmpeg");
    assert!(status.success(), "valid audio fixture");
    std::fs::write(
        source.join("melodee-metadata.json"),
        r#"{"title":"Named Album","artist":"Named Artist","year":2024,"tracks":[{"file":"01 - track.flac","number":1,"title":"Track One"}]}"#,
    )
    .expect("metadata sidecar");
    let named_cover = source.join("Named Artist - Named Album.jpg");
    image_file(&named_cover, "blue", 600);
    let cover_bytes = std::fs::read(&named_cover).expect("named cover bytes");
    let cover_prepared =
        artwork::prepare(&cover_bytes, "image/jpeg").expect("named cover prepared");
    let payload = serde_json::json!({
        "action": "ingest",
        "volume": space.volume.public_id().to_hyphenated(),
        "sourcePath": "Named Album",
        "generation": 1,
        "currentYear": 2026,
        "mainArtistKind": "group",
        "creditKind": "group",
    })
    .to_string();
    let job = JobId::generate();
    melodee_api::store::jobs::enqueue_with_argument(
        &db.pool,
        job,
        JobKind::Ingest,
        0,
        &[],
        Timestamp::from_millis(0),
        &payload,
    )
    .await
    .expect("enqueue");
    let result = melodee_api::jobs_runtime::run_once(
        &db.pool,
        "named-cover-worker",
        &melodee_api::job_handlers::IngestHandler::new(),
        Timestamp::from_millis(1_700_000_000_000),
        60_000,
    )
    .await
    .expect("run")
    .expect("claimed");
    assert!(
        matches!(result.state, "succeeded"),
        "valid ingest must commit: {result:?}"
    );
    let release_id: Uuid = sqlx::query_scalar(
        "SELECT r.public_id FROM release r JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.title_key = 'named album' AND a.public_id = $1 AND r.retired_at IS NULL",
    )
    .bind(artist.public_id().as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("new release");
    let primary: (String, String, String) = sqlx::query_as(
        "SELECT role, purpose, content_digest FROM artwork \
         WHERE owner_kind = 'release' AND owner_public_id = $1 AND retired_at IS NULL \
           AND role = 'primary'",
    )
    .bind(release_id)
    .fetch_one(&db.pool)
    .await
    .expect("release primary");
    assert_eq!(primary.0, "primary");
    assert_eq!(primary.1, "front");
    assert_eq!(primary.2, cover_prepared.digest);
    db.cleanup().await;
}

#[tokio::test]
async fn repeated_no_match_cache_escalates_to_thirty_days() {
    let db = TestDb::create().await;
    let (_, release) = create_artist_and_release(&db.pool, "Cache Artist", "Cache Album").await;
    artwork_search::cache_lookup(
        &db.pool,
        OwnerKind::Release,
        release.as_uuid(),
        ArtworkPurpose::Front,
        "cover_art_archive",
        "escalation-key",
        "no_match",
        "artwork.no_match",
        7,
    )
    .await
    .expect("first miss");
    let first: (f64,) = sqlx::query_as(
        "SELECT (EXTRACT(EPOCH FROM expires_at - now()) / 86400.0)::float8 FROM artwork_lookup_cache WHERE evidence_key = 'escalation-key'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("first expiry");
    artwork_search::cache_lookup(
        &db.pool,
        OwnerKind::Release,
        release.as_uuid(),
        ArtworkPurpose::Front,
        "cover_art_archive",
        "escalation-key",
        "no_match",
        "artwork.no_match",
        7,
    )
    .await
    .expect("second miss");
    let second: (f64,) = sqlx::query_as(
        "SELECT (EXTRACT(EPOCH FROM expires_at - now()) / 86400.0)::float8 FROM artwork_lookup_cache WHERE evidence_key = 'escalation-key'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("second expiry");
    assert!(
        (6.0..=8.0).contains(&first.0),
        "first expiry was {}",
        first.0
    );
    assert!(
        (29.0..=31.0).contains(&second.0),
        "second expiry was {}",
        second.0
    );
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn provider_failure_is_cached_as_review_instead_of_no_match() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "provider-failure").await;
    let (_, release) = create_artist_and_release(&db.pool, "Failure Artist", "Failure Album").await;
    sqlx::query(
        "INSERT INTO release_external_identifier (release_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', '22222222-2222-2222-2222-222222222222', 'accepted', 'fixture' \
         FROM release WHERE public_id = $1",
    )
    .bind(release.as_uuid())
    .execute(&db.pool)
    .await
    .expect("external identifier");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener");
    let port = listener.local_addr().expect("address").port();
    let app = axum::Router::new()
        .fallback(|| async { (axum::http::StatusCode::UNAUTHORIZED, "credentials rejected") });
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let mut settings = ArtworkRemoteSettings {
        providers: vec![("cover_art_archive".to_owned(), ProviderMode::Automatic)],
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        max_candidates: 3,
        ..ArtworkRemoteSettings::default()
    };
    settings.base_urls.insert(
        "cover_art_archive".to_owned(),
        format!("http://127.0.0.1:{port}"),
    );
    let batch = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let claimed = artwork_search::claim_next_target(&db.pool, batch.public_id)
        .await
        .expect("claim")
        .expect("target");
    let outcome = melodee_api::artwork_manager::run_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &settings,
        &claimed,
        Timestamp::from_millis(1_700_000_000_000),
        None,
    )
    .await
    .expect("manager target");
    assert!(
        matches!(
            &outcome,
            melodee_api::artwork_manager::ManagerOutcome::NeedsReview {
                code: "provider.credentials_rejected"
            }
        ),
        "provider credentials failure must need review, not complete no-match: {outcome:?}"
    );
    let cached: (String,) = sqlx::query_as(
        "SELECT outcome FROM artwork_lookup_cache \
         WHERE owner_kind = 'release' AND owner_public_id = $1 \
           AND provider = 'cover_art_archive'",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("review cache row");
    assert_eq!(cached.0, "needs_review");
    server.abort();
    db.cleanup().await;
}

#[tokio::test]
async fn artist_logo_lock_blocks_automatic_additional_import() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "logo-lock").await;
    let (artist, _) = create_artist_and_release(&db.pool, "Logo Artist", "Logo Album").await;
    artwork_search::lock_artwork(
        &db.pool,
        OwnerKind::Artist,
        artist.as_uuid(),
        ArtworkPurpose::ArtistLogo,
        "test",
        "operator lock",
    )
    .await
    .expect("logo lock");
    let source = space.root.join("inbound/Logo Album");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("Logo.png"), "white", 600);
    let report = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Logo Artist"),
        Some("Logo Album"),
        Some(2024),
        false,
        &[],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(report.additional, 0, "{report:?}");
    let logo_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE owner_kind = 'artist' \
         AND owner_public_id = $1 AND purpose = 'artist_logo' AND retired_at IS NULL",
    )
    .bind(artist.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("logo count");
    assert_eq!(
        logo_count, 0,
        "a purpose lock must block automatic logo import"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn nightly_selection_reconsiders_cached_no_match_owner() {
    let db = TestDb::create().await;
    let (artist, release) =
        create_artist_and_release(&db.pool, "Cache Nightly Artist", "Cache Nightly Album").await;
    artwork_search::cache_lookup(
        &db.pool,
        OwnerKind::Release,
        release.as_uuid(),
        ArtworkPurpose::Front,
        "cover_art_archive",
        "nightly-evidence-key",
        "no_match",
        "artwork.no_match",
        7,
    )
    .await
    .expect("cached no match");
    let preview = artwork_search::nightly_preview_counts(&db.pool)
        .await
        .expect("preview");
    assert_eq!(preview.eligible, 2, "{preview:?}");
    assert_eq!(preview.cached, 0, "{preview:?}");
    let (targets, _, _, total) = artwork_search::nightly_targets(&db.pool, 10)
        .await
        .expect("nightly targets");
    assert_eq!(total, 2, "cached owners must be reconsidered");
    assert!(
        targets
            .iter()
            .any(|target| target.owner_kind == OwnerKind::Release
                && target.owner_public_id == release.as_uuid())
    );
    assert!(
        targets
            .iter()
            .any(|target| target.owner_kind == OwnerKind::Artist
                && target.owner_public_id == artist.as_uuid())
    );
    db.cleanup().await;
}

#[tokio::test]
async fn cross_batch_active_artwork_lookups_are_preserved() {
    let db = TestDb::create().await;
    let (_, release) = create_artist_and_release(&db.pool, "Active Artist", "Active Album").await;
    let target = NewTarget {
        owner_kind: OwnerKind::Release,
        owner_public_id: release.as_uuid(),
        purpose: ArtworkPurpose::Front,
        intent: SearchIntent::Fill,
        expected_primary: None,
        expected_additional: None,
        reason: None,
    };
    let first = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        std::slice::from_ref(&target),
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("first batch");
    assert_eq!(first.total_targets, 1);
    let second = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[target],
        None,
        false,
        1_700_000_000_001,
    )
    .await
    .expect("second batch");
    assert_eq!(second.total_targets, 1);
    assert_eq!(second.status, "pending");
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork_search_target \
         WHERE owner_kind = 'release' AND owner_public_id = $1 AND state IN ('pending', 'running')",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("active target count");
    assert_eq!(
        active, 2,
        "an explicit batch must not discard its target just because another batch is active"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn deferred_pending_targets_are_not_claimed_until_their_attempt_time() {
    let db = TestDb::create().await;
    let (_, release) = create_artist_and_release(&db.pool, "Defer Artist", "Defer Album").await;
    let target = NewTarget {
        owner_kind: OwnerKind::Release,
        owner_public_id: release.as_uuid(),
        purpose: ArtworkPurpose::Front,
        intent: SearchIntent::Fill,
        expected_primary: None,
        expected_additional: None,
        reason: None,
    };
    let batch = artwork_search::create_batch(
        &db.pool,
        "test",
        "nightly",
        "nightly_missing",
        None,
        ArtworkPurpose::Front,
        None,
        &[target],
        Some("2026-12-20"),
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let future_ms = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_millis()),
    )
    .unwrap_or(i64::MAX)
    .saturating_add(3_600_000);
    let deferred = artwork_search::defer_pending_targets(&db.pool, batch.public_id, future_ms)
        .await
        .expect("defer");
    assert_eq!(deferred, 1);
    assert!(
        artwork_search::claim_next_target(&db.pool, batch.public_id)
            .await
            .expect("claim")
            .is_none(),
        "a deferred target must not be claimed early"
    );
    let next = artwork_search::next_pending_attempt_ms(&db.pool, batch.public_id)
        .await
        .expect("next attempt")
        .expect("pending attempt");
    assert_eq!(next, future_ms);
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn art09_recovers_artwork_when_source_description_rejects_malformed_sidecar() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "art09-malformed").await;
    let library = space.root.join("library");
    std::fs::create_dir_all(&library).expect("library");
    sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
        .bind(space.mount_path())
        .bind(space.volume_id)
        .execute(&db.pool)
        .await
        .expect("mount path");
    let (artist, release) =
        create_artist_and_release(&db.pool, "Fallback Artist", "Fallback Release").await;
    let source_name = "Fallback Artist - Fallback Release (2024)";
    let source = space.root.join("inbound").join(source_name);
    std::fs::create_dir_all(&source).expect("source");
    std::fs::write(source.join("01 - Corrupt.mp3"), b"not audio at all").expect("corrupt audio");
    std::fs::write(
        source.join("album.cue"),
        "PERFORMER \"Fallback Artist\"\nTITLE \"Fallback Release\"\n\
         FILE \"01 - Corrupt.mp3\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"One\"\n\
         \x20 TRACK 02 AUDIO\n    TITLE \"Two\"\n",
    )
    .expect("malformed cue");
    image_file(&source.join("cover.jpg"), "blue", 600);
    image_file(&source.join("band.jpg"), "green", 600);
    image_file(&source.join("logo.png"), "white", 600);
    image_file(&source.join("booklet.jpg"), "red", 600);
    let payload = serde_json::json!({
        "action": "ingest",
        "volume": space.volume.public_id().to_hyphenated(),
        "sourcePath": source_name,
        "generation": 1,
        "currentYear": 2026,
        "mainArtistKind": "group",
        "creditKind": "group",
    })
    .to_string();
    let job = JobId::generate();
    melodee_api::store::jobs::enqueue_with_argument(
        &db.pool,
        job,
        JobKind::Ingest,
        0,
        &[],
        Timestamp::from_millis(0),
        &payload,
    )
    .await
    .expect("enqueue");
    let report = melodee_api::jobs_runtime::run_once(
        &db.pool,
        "art09-malformed-worker",
        &melodee_api::job_handlers::IngestHandler::new(),
        Timestamp::from_millis(1_700_000_000_000),
        60_000,
    )
    .await
    .expect("run")
    .expect("claimed");
    assert_eq!(
        report.state, "failed",
        "the source rejection stays a failure: {report:?}"
    );
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT owner_kind, role, purpose FROM artwork \
         WHERE owner_public_id IN ($1, $2) AND retired_at IS NULL \
         ORDER BY owner_kind, role, purpose",
    )
    .bind(release.as_uuid())
    .bind(artist.as_uuid())
    .fetch_all(&db.pool)
    .await
    .expect("artwork");
    let rendered: Vec<String> = rows
        .iter()
        .map(|(owner, role, purpose)| format!("{owner}:{role}:{purpose}"))
        .collect();
    assert!(
        rendered.contains(&"release:primary:front".to_owned()),
        "{rendered:?}"
    );
    assert!(
        rendered.contains(&"artist:primary:artist_portrait".to_owned()),
        "{rendered:?}"
    );
    assert!(
        rendered.contains(&"artist:additional:artist_logo".to_owned()),
        "{rendered:?}"
    );
    assert!(
        rendered.contains(&"release:additional:booklet".to_owned()),
        "{rendered:?}"
    );
    let tracks: i64 = sqlx::query_scalar("SELECT count(*) FROM track")
        .fetch_one(&db.pool)
        .await
        .expect("tracks");
    assert_eq!(tracks, 0, "a rejected source must not create Tracks");
    assert!(
        !source.join(".melodee-processed.json").exists(),
        "fallback artwork recovery must not manufacture an audio processing receipt"
    );
    db.cleanup().await;
}

fn valid_audio_fixture(path: &Path, frequency: u32, bitrate: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("audio parent");
    }
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!("sine=frequency={frequency}:duration=1"))
        .args(["-c:a", "libmp3lame", "-b:a", bitrate])
        .arg(path)
        .status()
        .expect("ffmpeg available");
    assert!(status.success(), "generate audio {path:?}");
}

async fn run_ingest_job(pool: &PgPool, payload: &str, worker: &str) -> String {
    melodee_api::store::jobs::enqueue_with_argument(
        pool,
        JobId::generate(),
        JobKind::Ingest,
        0,
        &[],
        Timestamp::from_millis(0),
        payload,
    )
    .await
    .expect("enqueue ingest");
    melodee_api::jobs_runtime::run_once(
        pool,
        worker,
        &melodee_api::job_handlers::IngestHandler::new(),
        Timestamp::from_millis(1_700_000_000_000),
        60_000,
    )
    .await
    .expect("run ingest")
    .expect("claimed ingest")
    .state
    .to_owned()
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn ingested_source_musicbrainz_id_is_proposed_and_drives_cover_art_archive() {
    use axum::Json;
    use axum::extract::Path as AxumPath;
    use axum::http::{StatusCode, header};
    use axum::routing::get;
    use std::net::SocketAddr;

    let db = TestDb::create().await;
    let space = Space::create(&db, "source-mbid").await;
    let library = space.root.join("library");
    std::fs::create_dir_all(&library).expect("library");
    sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
        .bind(space.mount_path())
        .bind(space.volume_id)
        .execute(&db.pool)
        .await
        .expect("mount path");
    let source_name = "Source MBID Artist - Source MBID Album";
    let source = space.root.join("inbound").join(source_name);
    std::fs::create_dir_all(&source).expect("source");
    let audio = source.join("01 - Track One.mp3");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("sine=frequency=440:duration=1")
        .args(["-c:a", "libmp3lame"])
        .arg(&audio)
        .status()
        .expect("ffmpeg");
    assert!(status.success(), "valid audio fixture");
    let release_mbid = "44444444-4444-4444-4444-444444444444";
    std::fs::write(
        source.join("melodee-metadata.json"),
        format!(
            r#"{{"title":"Source MBID Album","artist":"Source MBID Artist","year":2024,"musicbrainzReleaseId":"{release_mbid}","tracks":[{{"file":"01 - Track One.mp3","number":1,"title":"Track One"}}]}}"#
        ),
    )
    .expect("sidecar");
    let payload = serde_json::json!({
        "action": "ingest",
        "volume": space.volume.public_id().to_hyphenated(),
        "sourcePath": source_name,
        "generation": 1,
        "currentYear": 2026,
        "mainArtistKind": "group",
        "creditKind": "group",
    })
    .to_string();
    melodee_api::store::jobs::enqueue_with_argument(
        &db.pool,
        JobId::generate(),
        JobKind::Ingest,
        0,
        &[],
        Timestamp::from_millis(0),
        &payload,
    )
    .await
    .expect("enqueue");
    let report = melodee_api::jobs_runtime::run_once(
        &db.pool,
        "source-mbid-worker",
        &melodee_api::job_handlers::IngestHandler::new(),
        Timestamp::from_millis(1_700_000_000_000),
        60_000,
    )
    .await
    .expect("run")
    .expect("claimed");
    assert_eq!(report.state, "succeeded", "{report:?}");
    let release_public: sqlx::types::Uuid =
        sqlx::query_scalar("SELECT public_id FROM release WHERE title = 'Source MBID Album'")
            .fetch_one(&db.pool)
            .await
            .expect("release id");
    sqlx::query(
        "INSERT INTO artist_external_identifier \
             (artist_id, namespace, value, status, evidence_ref) \
         SELECT a.id, 'musicbrainz', '66666666-6666-6666-6666-666666666666', 'accepted', 'fixture' \
         FROM release r JOIN artist a ON a.id = r.main_artist_id WHERE r.public_id = $1",
    )
    .bind(release_public)
    .execute(&db.pool)
    .await
    .expect("accepted artist id");
    let proposed: (String, Option<String>) = sqlx::query_as(
        "SELECT status, release_mbid FROM artwork_identity_resolution \
         WHERE owner_kind = 'release' AND owner_public_id = $1",
    )
    .bind(release_public)
    .fetch_one(&db.pool)
    .await
    .expect("proposed source identity");
    assert_eq!(proposed.0, "proposed");
    assert_eq!(proposed.1.as_deref(), Some(release_mbid));
    let accepted: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM release_external_identifier e \
         JOIN release r ON r.id = e.release_id \
         WHERE r.public_id = $1 AND e.status = 'accepted'",
    )
    .bind(release_public)
    .fetch_one(&db.pool)
    .await
    .expect("accepted identifiers");
    assert_eq!(
        accepted, 0,
        "source evidence must never be accepted silently"
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind fixture");
    let addr: SocketAddr = listener.local_addr().expect("fixture addr");
    let image_path = space.root.join("fixture.png");
    image_file(&image_path, "orange", 900);
    let image = Arc::new(std::fs::read(&image_path).expect("fixture image"));
    let image_for_route = image.clone();
    let port = addr.port();
    let expected = release_mbid.to_owned();
    let app = axum::Router::new()
        .route(
            "/ws/2/release",
            get(|| async {
                Json(serde_json::json!({
                    "releases": [{
                        "id": "44444444-4444-4444-4444-444444444444",
                        "title": "Source MBID Album",
                        "date": "2024-01-01",
                        "track-count": 1,
                        "artist-credit": [{
                            "name": "Source MBID Artist",
                            "artist": {"id": "66666666-6666-6666-6666-666666666666"}
                        }],
                        "release-group": {
                            "id": "77777777-7777-7777-7777-777777777777",
                            "primary-type": "Album",
                            "secondary-types": []
                        }
                    }]
                }))
            }),
        )
        .route(
            "/ws/2/release/{mbid}",
            get(|AxumPath(mbid): AxumPath<String>| async move {
                assert_eq!(mbid, "44444444-4444-4444-4444-444444444444");
                Json(serde_json::json!({
                    "id": mbid,
                    "media": [{"tracks": [{"title": "Track One"}]}]
                }))
            }),
        )
        .route(
            "/release/{mbid}",
            get(move |AxumPath(mbid): AxumPath<String>| {
                let expected = expected.clone();
                async move {
                    if mbid != expected {
                        return Err(StatusCode::NOT_FOUND);
                    }
                    Ok(Json(serde_json::json!({
                        "images": [{
                            "id": "front-1",
                            "front": true,
                            "types": ["Front"],
                            "image": format!("http://127.0.0.1:{port}/image.png"),
                            "mbid": mbid,
                        }]
                    })))
                }
            }),
        )
        .route(
            "/image.png",
            get(move || {
                let image = image_for_route.clone();
                async move {
                    (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, "image/png")],
                        image.as_ref().clone(),
                    )
                }
            }),
        );
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let mut settings = ArtworkRemoteSettings {
        providers: vec![
            ("musicbrainz".to_owned(), ProviderMode::Automatic),
            ("cover_art_archive".to_owned(), ProviderMode::Automatic),
        ],
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        max_candidates: 3,
        ..ArtworkRemoteSettings::default()
    };
    settings.base_urls.insert(
        "musicbrainz".to_owned(),
        format!("http://127.0.0.1:{}/ws/2", addr.port()),
    );
    settings.base_urls.insert(
        "cover_art_archive".to_owned(),
        format!("http://127.0.0.1:{port}"),
    );
    let target = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release_public,
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let claimed = artwork_search::claim_next_target(&db.pool, target.public_id)
        .await
        .expect("claim")
        .expect("pending target");
    let outcome = melodee_api::artwork_manager::run_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &settings,
        &claimed,
        Timestamp::from_millis(1_700_000_000_000),
        None,
    )
    .await
    .expect("manager target");
    assert!(
        matches!(
            outcome,
            melodee_api::artwork_manager::ManagerOutcome::Filled { .. }
        ),
        "a corroborated source-proposed MBID must drive CAA: {outcome:?}"
    );
    let artwork: (String, String, String) = sqlx::query_as(
        "SELECT a.purpose, a.role, p.provider \
         FROM artwork a JOIN artwork_provenance p ON p.artwork_id = a.id \
         WHERE a.owner_kind = 'release' AND a.owner_public_id = $1 AND a.retired_at IS NULL",
    )
    .bind(release_public)
    .fetch_one(&db.pool)
    .await
    .expect("published artwork");
    assert_eq!(
        artwork,
        (
            "front".to_owned(),
            "primary".to_owned(),
            "cover_art_archive".to_owned()
        )
    );
    server.abort();
    db.cleanup().await;
}

// R03/R04: unchanged and inferior duplicate audio keep the incumbent audio while
// missing artwork still recovers before the audio comparison.
#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn duplicate_and_inferior_audio_outcomes_do_not_block_artwork_recovery() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "duplicate-audio").await;
    let library = space.root.join("library");
    std::fs::create_dir_all(&library).expect("library");
    sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
        .bind(space.mount_path())
        .bind(space.volume_id)
        .execute(&db.pool)
        .await
        .expect("mount path");
    for (artist_name, release_name, frequency, second_bitrate, copy_first) in [
        ("Duplicate Artist", "Duplicate Album", 440, "192k", true),
        ("Inferior Artist", "Inferior Album", 550, "32k", false),
    ] {
        let first_source = space.root.join("inbound").join(format!("{release_name} A"));
        std::fs::create_dir_all(&first_source).expect("first source");
        let first_audio = first_source.join("01 - Track One.mp3");
        valid_audio_fixture(&first_audio, frequency, "192k");
        let sidecar = format!(
            r#"{{"title":"{release_name}","artist":"{artist_name}","year":2024,"tracks":[{{"file":"01 - Track One.mp3","number":1,"title":"Track One"}}]}}"#
        );
        std::fs::write(first_source.join("melodee-metadata.json"), &sidecar)
            .expect("first sidecar");
        let first_payload = serde_json::json!({
            "action": "ingest",
            "volume": space.volume.public_id().to_hyphenated(),
            "sourcePath": format!("{release_name} A"),
            "generation": 1,
            "currentYear": 2026,
            "mainArtistKind": "group",
            "creditKind": "group",
        })
        .to_string();
        let first_state = run_ingest_job(&db.pool, &first_payload, "duplicate-audio-worker").await;
        assert_eq!(first_state, "succeeded", "first ingest creates the owner");
        let release_public: sqlx::types::Uuid =
            sqlx::query_scalar("SELECT public_id FROM release WHERE title = $1")
                .bind(release_name)
                .fetch_one(&db.pool)
                .await
                .expect("release id");
        let artist_public: sqlx::types::Uuid =
            sqlx::query_scalar("SELECT public_id FROM artist WHERE display_name = $1")
                .bind(artist_name)
                .fetch_one(&db.pool)
                .await
                .expect("artist id");
        let digest_before: String = sqlx::query_scalar(
            "SELECT a.content_digest FROM track t JOIN media_asset a ON t.preferred_asset_id = a.id \
             JOIN release_membership m ON m.track_id = t.id \
             WHERE t.title = 'Track One' AND m.release_id = \
               (SELECT id FROM release WHERE public_id = $1) ORDER BY t.id LIMIT 1",
        )
        .bind(release_public)
        .fetch_one(&db.pool)
        .await
        .expect("existing audio digest");

        let second_source = space.root.join("inbound").join(format!("{release_name} B"));
        std::fs::create_dir_all(&second_source).expect("second source");
        if copy_first {
            std::fs::copy(&first_audio, second_source.join("01 - Track One.mp3"))
                .expect("copy duplicate audio");
        } else {
            valid_audio_fixture(
                &second_source.join("01 - Track One.mp3"),
                frequency,
                second_bitrate,
            );
        }
        std::fs::write(second_source.join("melodee-metadata.json"), &sidecar)
            .expect("second sidecar");
        image_file(&second_source.join("Cover.jpg"), "blue", 600);
        image_file(&second_source.join("Band.jpg"), "green", 600);
        let second_payload = serde_json::json!({
            "action": "ingest",
            "volume": space.volume.public_id().to_hyphenated(),
            "sourcePath": format!("{release_name} B"),
            "generation": 2,
            "currentYear": 2026,
            "mainArtistKind": "group",
            "creditKind": "group",
        })
        .to_string();
        let second_state =
            run_ingest_job(&db.pool, &second_payload, "duplicate-audio-worker").await;
        assert!(
            matches!(second_state.as_str(), "succeeded" | "failed"),
            "the duplicate audio outcome is recorded: {second_state}"
        );
        let digest_after: String = sqlx::query_scalar(
            "SELECT a.content_digest FROM track t JOIN media_asset a ON t.preferred_asset_id = a.id \
             JOIN release_membership m ON m.track_id = t.id \
             WHERE t.title = 'Track One' AND m.release_id = \
               (SELECT id FROM release WHERE public_id = $1) ORDER BY t.id LIMIT 1",
        )
        .bind(release_public)
        .fetch_one(&db.pool)
        .await
        .expect("resulting audio digest");
        assert_eq!(
            digest_after, digest_before,
            "existing audio must remain preferred for {release_name}"
        );
        let release_front: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM artwork WHERE owner_kind = 'release' AND owner_public_id = $1 \
             AND role = 'primary' AND purpose = 'front' AND retired_at IS NULL",
        )
        .bind(release_public)
        .fetch_one(&db.pool)
        .await
        .expect("release front");
        assert_eq!(
            release_front, 1,
            "missing cover recovery ran before audio handling"
        );
        let artist_portrait: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM artwork WHERE owner_kind = 'artist' AND owner_public_id = $1 \
             AND role = 'primary' AND purpose = 'artist_portrait' AND retired_at IS NULL",
        )
        .bind(artist_public)
        .fetch_one(&db.pool)
        .await
        .expect("artist portrait");
        assert_eq!(
            artist_portrait, 1,
            "missing portrait recovery ran before audio handling"
        );
    }
    db.cleanup().await;
}

// R06: artwork recovery attaches missing imagery without closing an open audio review.
#[tokio::test]
async fn artwork_recovery_preserves_an_open_audio_review() {
    use melodee_api::store::reporting::{NewOperation, create_operation};
    use melodee_api::store::review as review_store;
    use melodee_domain::reporting::{OperationId, SourceGeneration};

    let db = TestDb::create().await;
    let space = Space::create(&db, "review-preserved").await;
    let (artist, release) =
        create_artist_and_release(&db.pool, "Review Artist", "Review Release").await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let operation = OperationId::generate();
    create_operation(
        &db.pool,
        &NewOperation {
            operation,
            kind: "ingest",
            source_namespace: "test",
            generation: SourceGeneration::first(),
            discovered_at: now,
        },
    )
    .await
    .expect("operation");
    review_store::record_review(
        &db.pool,
        &review_store::NewReview {
            operation,
            generation: SourceGeneration::first(),
            subject: "track 1: Review Track",
            source_path: Some("review-source"),
            reason_code: "audio_quality",
            missing_fields: &[],
        },
    )
    .await
    .expect("review");
    let source = space.root.join("inbound/review-source");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("Cover.jpg"), "blue", 600);
    image_file(&source.join("Band.jpg"), "green", 600);
    let report = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Review Artist"),
        Some("Review Release"),
        Some(2024),
        false,
        &[],
        &[],
        300,
        300,
        now,
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(report.release_primary, 1, "{report:?}");
    assert_eq!(report.artist_primary, 1, "{report:?}");
    let open = review_store::open_reviews(&db.pool, operation)
        .await
        .expect("open reviews");
    assert_eq!(
        open.len(),
        1,
        "artwork recovery must not close an open audio review"
    );
    assert_eq!(open[0].reason_code, "audio_quality");
    let artwork: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT owner_kind, role, purpose FROM artwork \
         WHERE owner_public_id IN ($1, $2) AND retired_at IS NULL ORDER BY owner_kind",
    )
    .bind(release.as_uuid())
    .bind(artist.as_uuid())
    .fetch_all(&db.pool)
    .await
    .expect("artwork");
    assert_eq!(artwork.len(), 2, "{artwork:?}");
    db.cleanup().await;
}

#[tokio::test]
async fn running_owner_purpose_lookup_blocks_a_second_claim() {
    let db = TestDb::create().await;
    let (_, release) = create_artist_and_release(&db.pool, "Lease Artist", "Lease Album").await;
    let target = NewTarget {
        owner_kind: OwnerKind::Release,
        owner_public_id: release.as_uuid(),
        purpose: ArtworkPurpose::Front,
        intent: SearchIntent::Fill,
        expected_primary: None,
        expected_additional: None,
        reason: None,
    };
    let first = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        std::slice::from_ref(&target),
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("first batch");
    let second = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[target],
        None,
        false,
        1_700_000_000_001,
    )
    .await
    .expect("second batch");
    let claimed = artwork_search::claim_next_target(&db.pool, first.public_id)
        .await
        .expect("first claim")
        .expect("first target");
    assert_eq!(claimed.state, "running");
    assert!(
        artwork_search::claim_next_target(&db.pool, second.public_id)
            .await
            .expect("second claim")
            .is_none(),
        "a second running target for the same owner/purpose must wait"
    );
    let second_state: String = sqlx::query_scalar(
        "SELECT state FROM artwork_search_target \
         WHERE batch_id = (SELECT id FROM artwork_search_batch WHERE public_id = $1)",
    )
    .bind(second.public_id)
    .fetch_one(&db.pool)
    .await
    .expect("second target state");
    assert_eq!(second_state, "pending");
    db.cleanup().await;
}

#[tokio::test]
async fn shared_provider_slots_are_spaced_across_workers() {
    let db = TestDb::create().await;
    let first = artwork_search::reserve_provider_slot(&db.pool, "musicbrainz")
        .await
        .expect("first slot");
    let second = artwork_search::reserve_provider_slot(&db.pool, "musicbrainz")
        .await
        .expect("second slot");
    let third = artwork_search::reserve_provider_slot(&db.pool, "musicbrainz")
        .await
        .expect("third slot");
    assert!(second - first >= 1_000, "{first} {second}");
    assert!(third - second >= 1_000, "{second} {third}");
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn art09_uses_accepted_release_id_and_artist_alias_for_owner_lookup() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "art09-alias-mbid").await;
    let library = space.root.join("library");
    std::fs::create_dir_all(&library).expect("library");
    sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
        .bind(space.mount_path())
        .bind(space.volume_id)
        .execute(&db.pool)
        .await
        .expect("mount path");
    let (artist, release) =
        create_artist_and_release(&db.pool, "Canonical Artist", "Canonical Album").await;
    let alias_key = melodee_domain::text::search_key("Alias Artist").expect("alias key");
    sqlx::query(
        "INSERT INTO artist_alias (artist_id, name, name_key, scope) \
         SELECT id, 'Alias Artist', $2, 'test' FROM artist WHERE public_id = $1",
    )
    .bind(artist.as_uuid())
    .bind(alias_key.as_str())
    .execute(&db.pool)
    .await
    .expect("artist alias");
    let release_mbid = "55555555-5555-5555-5555-555555555555";
    sqlx::query(
        "INSERT INTO release_external_identifier \
             (release_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', $2, 'accepted', 'test-fixture' \
         FROM release WHERE public_id = $1",
    )
    .bind(release.as_uuid())
    .bind(release_mbid)
    .execute(&db.pool)
    .await
    .expect("accepted release id");
    let source = space.root.join("inbound/alias album");
    std::fs::create_dir_all(&source).expect("source");
    std::fs::write(source.join("01 - Corrupt.mp3"), b"not audio at all").expect("corrupt audio");
    std::fs::write(
        source.join("melodee-metadata.json"),
        format!(
            r#"{{"title":"Other Album","artist":"Alias Artist","year":2024,"musicbrainzReleaseId":"{release_mbid}","tracks":[{{"file":"01 - Corrupt.mp3","number":1,"title":"Track One"}}]}}"#
        ),
    )
    .expect("sidecar");
    image_file(&source.join("Cover.jpg"), "blue", 600);
    image_file(&source.join("Band.jpg"), "green", 600);
    let payload = serde_json::json!({
        "action": "ingest",
        "volume": space.volume.public_id().to_hyphenated(),
        "sourcePath": "alias album",
        "generation": 1,
        "currentYear": 2026,
        "mainArtistKind": "group",
        "creditKind": "group",
    })
    .to_string();
    let state = run_ingest_job(&db.pool, &payload, "art09-alias-worker").await;
    assert!(
        matches!(state.as_str(), "succeeded" | "failed"),
        "the corrupt-audio outcome is recorded: {state}"
    );
    let artwork: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT owner_kind, role, purpose FROM artwork \
         WHERE owner_public_id IN ($1, $2) AND retired_at IS NULL ORDER BY owner_kind",
    )
    .bind(release.as_uuid())
    .bind(artist.as_uuid())
    .fetch_all(&db.pool)
    .await
    .expect("artwork");
    assert!(
        artwork
            .iter()
            .any(|(owner, role, purpose)| owner == "release"
                && role == "primary"
                && purpose == "front"),
        "{artwork:?}"
    );
    assert!(
        artwork
            .iter()
            .any(|(owner, role, purpose)| owner == "artist"
                && role == "primary"
                && purpose == "artist_portrait"),
        "{artwork:?}"
    );
    let release_count: i64 = sqlx::query_scalar("SELECT count(*) FROM release")
        .fetch_one(&db.pool)
        .await
        .expect("release count");
    assert_eq!(
        release_count, 1,
        "recovery must not create a Release from the unmatched sidecar"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn global_credential_block_skips_provider_for_another_owner() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "credential-block").await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Credential Artist", "Credential Album").await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    artwork_search::record_provider_credential_failure(
        &db.pool,
        "cover_art_archive",
        i64::try_from(now.as_millis()).unwrap_or(i64::MAX) + 3_600_000,
    )
    .await
    .expect("credential block");
    let target = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let claimed = artwork_search::claim_next_target(&db.pool, target.public_id)
        .await
        .expect("claim")
        .expect("target");
    let settings = ArtworkRemoteSettings {
        providers: vec![("cover_art_archive".to_owned(), ProviderMode::Automatic)],
        ..ArtworkRemoteSettings::default()
    };
    let outcome = melodee_api::artwork_manager::run_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &settings,
        &claimed,
        now,
        None,
    )
    .await
    .expect("manager target");
    assert!(
        matches!(outcome, melodee_api::artwork_manager::ManagerOutcome::NeedsReview { code } if code == "provider.credentials_rejected"),
        "a shared credential block must stop other owners: {outcome:?}"
    );
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn open_provider_circuit_suppresses_the_http_request() {
    use axum::http::StatusCode;
    use axum::routing::get;
    use std::net::SocketAddr;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let db = TestDb::create().await;
    let space = Space::create(&db, "provider-circuit").await;
    let (_, release) = create_artist_and_release(&db.pool, "Circuit Artist", "Circuit Album").await;
    sqlx::query(
        "INSERT INTO release_external_identifier (release_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', '66666666-6666-6666-6666-666666666666', 'accepted', 'fixture' \
         FROM release WHERE public_id = $1",
    )
    .bind(release.as_uuid())
    .execute(&db.pool)
    .await
    .expect("external identifier");
    let requests = Arc::new(AtomicUsize::new(0));
    let request_counter = requests.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind fixture");
    let addr: SocketAddr = listener.local_addr().expect("fixture addr");
    let app = axum::Router::new().route(
        "/{*path}",
        get(move || {
            let request_counter = request_counter.clone();
            async move {
                request_counter.fetch_add(1, Ordering::Relaxed);
                StatusCode::INTERNAL_SERVER_ERROR
            }
        }),
    );
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| {
                u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
            }),
    );
    let host = "127.0.0.1";
    for _ in 0..5 {
        melodee_api::store::provider_circuit::record_failure(&db.pool, host, now)
            .await
            .expect("circuit failure");
    }
    let mut settings = ArtworkRemoteSettings {
        providers: vec![("cover_art_archive".to_owned(), ProviderMode::Automatic)],
        allowed_hosts: vec![host.to_owned()],
        ..ArtworkRemoteSettings::default()
    };
    settings.base_urls.insert(
        "cover_art_archive".to_owned(),
        format!("http://127.0.0.1:{}", addr.port()),
    );
    let target = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let claimed = artwork_search::claim_next_target(&db.pool, target.public_id)
        .await
        .expect("claim")
        .expect("target");
    let outcome = melodee_api::artwork_manager::run_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &settings,
        &claimed,
        now,
        None,
    )
    .await
    .expect("manager target");
    assert!(
        matches!(outcome, melodee_api::artwork_manager::ManagerOutcome::Failed { code, .. } if code == "provider.circuit_open"),
        "an open host circuit must defer before the HTTP request: {outcome:?}"
    );
    assert_eq!(requests.load(Ordering::Relaxed), 0);
    server.abort();
    db.cleanup().await;
}

#[tokio::test]
async fn art09_conflicting_accepted_ids_do_not_publish_by_name() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "art09-conflict").await;
    let library = space.root.join("library");
    std::fs::create_dir_all(&library).expect("library");
    sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
        .bind(space.mount_path())
        .bind(space.volume_id)
        .execute(&db.pool)
        .await
        .expect("mount path");
    let (artist, release) =
        create_artist_and_release(&db.pool, "Conflict Artist", "Conflict Album").await;
    sqlx::query(
        "INSERT INTO artist_external_identifier \
             (artist_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', '77777777-7777-7777-7777-777777777777', 'accepted', 'fixture' \
         FROM artist WHERE public_id = $1",
    )
    .bind(artist.as_uuid())
    .execute(&db.pool)
    .await
    .expect("accepted artist id");
    sqlx::query(
        "INSERT INTO release_external_identifier \
             (release_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', '88888888-8888-8888-8888-888888888888', 'accepted', 'fixture' \
         FROM release WHERE public_id = $1",
    )
    .bind(release.as_uuid())
    .execute(&db.pool)
    .await
    .expect("accepted release id");
    let source = space.root.join("inbound/conflict album");
    std::fs::create_dir_all(&source).expect("source");
    std::fs::write(source.join("01 - Corrupt.mp3"), b"not audio at all").expect("corrupt audio");
    std::fs::write(
        source.join("melodee-metadata.json"),
        r#"{"title":"Conflict Album","artist":"Conflict Artist","year":2024,"musicbrainzReleaseId":"99999999-9999-9999-9999-999999999999","musicbrainzArtistId":"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa","tracks":[{"file":"01 - Corrupt.mp3","number":1,"title":"Track One"}]}"#,
    )
    .expect("sidecar");
    image_file(&source.join("Cover.jpg"), "blue", 600);
    image_file(&source.join("Band.jpg"), "green", 600);
    let payload = serde_json::json!({
        "action": "ingest",
        "volume": space.volume.public_id().to_hyphenated(),
        "sourcePath": "conflict album",
        "generation": 1,
        "currentYear": 2026,
        "mainArtistKind": "group",
        "creditKind": "group",
    })
    .to_string();
    let state = run_ingest_job(&db.pool, &payload, "art09-conflict-worker").await;
    assert!(matches!(state.as_str(), "succeeded" | "failed"));
    let artwork: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE owner_public_id IN ($1, $2) AND retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .bind(artist.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("artwork count");
    assert_eq!(
        artwork, 0,
        "a source id conflicting with an accepted owner id must withhold publication"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn nightly_admission_skips_matching_conclusive_cache_but_reconsiders_other_evidence() {
    let db = TestDb::create().await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Nightly Cache Artist", "Nightly Cache Album").await;
    let settings = ArtworkRemoteSettings {
        providers: vec![("cover_art_archive".to_owned(), ProviderMode::Automatic)],
        ..ArtworkRemoteSettings::default()
    };
    let release_key = settings.nightly_evidence_key(ArtworkPurpose::Front);
    let artist_key = settings.nightly_evidence_key(ArtworkPurpose::ArtistPortrait);
    artwork_search::cache_lookup(
        &db.pool,
        OwnerKind::Release,
        release.as_uuid(),
        ArtworkPurpose::Front,
        "cover_art_archive",
        &release_key,
        "no_match",
        "artwork.no_match",
        7,
    )
    .await
    .expect("cache");
    let (targets, _, _, total) = artwork_search::nightly_targets_with_cache(
        &db.pool,
        10,
        Some(&artist_key),
        Some(&release_key),
        None,
        None,
    )
    .await
    .expect("filtered targets");
    assert_eq!(total, 1, "matching conclusive miss must not be re-admitted");
    assert!(
        !targets
            .iter()
            .any(|target| target.owner_public_id == release.as_uuid())
    );
    let (targets, _, _, total) = artwork_search::nightly_targets_with_cache(
        &db.pool,
        10,
        Some(&artist_key),
        Some("different-evidence-key"),
        None,
        None,
    )
    .await
    .expect("changed evidence");
    assert_eq!(
        total, 2,
        "changed evidence must reconsider the cached owner"
    );
    assert!(
        targets
            .iter()
            .any(|target| target.owner_public_id == release.as_uuid())
    );
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn rejected_match_decision_blocks_a_provider_lookup() {
    use axum::routing::get;
    use std::net::SocketAddr;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let db = TestDb::create().await;
    let space = Space::create(&db, "rejected-decision").await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Decision Artist", "Decision Album").await;
    let mbid = "aaaaaaaa-1111-1111-1111-111111111111";
    sqlx::query(
        "INSERT INTO release_external_identifier (release_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', $2, 'accepted', 'fixture' \
         FROM release WHERE public_id = $1",
    )
    .bind(release.as_uuid())
    .bind(mbid)
    .execute(&db.pool)
    .await
    .expect("accepted id");
    melodee_api::store::correction::record_match_decision(
        &db.pool,
        &melodee_api::store::correction::NewMatchDecision {
            scope_namespace: "musicbrainz",
            scope_value: mbid,
            subject_kind: "release",
            subject_public_id: release.as_uuid(),
            decision: "reject",
            evidence_ref: Some("fixture"),
            actor: "test",
            reason: "fixture rejection",
        },
    )
    .await
    .expect("reject decision");
    let requests = Arc::new(AtomicUsize::new(0));
    let request_counter = requests.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind fixture");
    let addr: SocketAddr = listener.local_addr().expect("fixture addr");
    let app = axum::Router::new().route(
        "/{*path}",
        get(move || {
            let request_counter = request_counter.clone();
            async move {
                request_counter.fetch_add(1, Ordering::Relaxed);
                axum::http::StatusCode::NOT_FOUND
            }
        }),
    );
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let mut settings = ArtworkRemoteSettings {
        providers: vec![("cover_art_archive".to_owned(), ProviderMode::Automatic)],
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        ..ArtworkRemoteSettings::default()
    };
    settings.base_urls.insert(
        "cover_art_archive".to_owned(),
        format!("http://127.0.0.1:{}", addr.port()),
    );
    let target = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let claimed = artwork_search::claim_next_target(&db.pool, target.public_id)
        .await
        .expect("claim")
        .expect("target");
    let _ = melodee_api::artwork_manager::run_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &settings,
        &claimed,
        Timestamp::from_millis(1_700_000_000_000),
        None,
    )
    .await
    .expect("manager target");
    assert_eq!(requests.load(Ordering::Relaxed), 0);
    server.abort();
    db.cleanup().await;
}

#[tokio::test]
async fn legacy_artwork_fingerprint_is_backfilled_before_exclusion() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "legacy-fingerprint").await;
    let (_, release) = create_artist_and_release(&db.pool, "Legacy Artist", "Legacy Album").await;
    let source = space.root.join("inbound/Legacy Album");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("Cover.jpg"), "blue", 600);
    let recovery = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Legacy Artist"),
        Some("Legacy Album"),
        Some(2024),
        false,
        &[],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(recovery.release_primary, 1, "{recovery:?}");
    let (artwork_id, revision): (sqlx::types::Uuid, i32) = sqlx::query_as(
        "SELECT public_id, revision FROM artwork WHERE owner_kind = 'release' \
         AND owner_public_id = $1 AND role = 'primary' AND retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("current artwork");
    sqlx::query("UPDATE artwork SET visual_fingerprint = NULL WHERE public_id = $1")
        .bind(artwork_id)
        .execute(&db.pool)
        .await
        .expect("legacy fingerprint");
    let batch = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Replace,
            expected_primary: Some((artwork_id, revision)),
            expected_additional: None,
            reason: Some("incorrect".to_owned()),
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let claimed = artwork_search::claim_next_target(&db.pool, batch.public_id)
        .await
        .expect("claim")
        .expect("target");
    let outcome = melodee_api::artwork_manager::run_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &ArtworkRemoteSettings::default(),
        &claimed,
        Timestamp::from_millis(1_700_000_000_000),
        None,
    )
    .await
    .expect("manager target");
    assert!(
        matches!(
            outcome,
            melodee_api::artwork_manager::ManagerOutcome::NeedsReview { .. }
                | melodee_api::artwork_manager::ManagerOutcome::Failed { .. }
        ),
        "{outcome:?}"
    );
    let fingerprint: Option<String> =
        sqlx::query_scalar("SELECT visual_fingerprint FROM artwork WHERE public_id = $1")
            .bind(artwork_id)
            .fetch_one(&db.pool)
            .await
            .expect("backfilled fingerprint");
    assert!(
        fingerprint.is_some(),
        "loading a legacy current image must backfill its visual fingerprint"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn provider_spending_cap_stops_requests() {
    let db = TestDb::create().await;
    assert!(
        artwork_search::consume_provider_budget(&db.pool, "spend-cap", 10, 600, 1_000)
            .await
            .expect("first request")
    );
    assert!(
        !artwork_search::consume_provider_budget(&db.pool, "spend-cap", 10, 600, 1_000)
            .await
            .expect("second request"),
        "the daily spending cap must stop the second request"
    );
    let spend: i64 = sqlx::query_scalar(
        "SELECT spend_micros FROM artwork_provider_budget WHERE provider = 'spend-cap'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("spend");
    assert_eq!(spend, 600);
    db.cleanup().await;
}

#[tokio::test]
async fn stale_bulk_target_is_retained_as_a_skipped_receipt() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "stale-bulk").await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Stale Bulk Artist", "Stale Bulk Album").await;
    let source = space.root.join("inbound/Stale Bulk Album");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("Cover.jpg"), "green", 600);
    let recovery = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Stale Bulk Artist"),
        Some("Stale Bulk Album"),
        Some(2024),
        false,
        &[],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(recovery.release_primary, 1, "{recovery:?}");
    let (artwork_id, revision): (sqlx::types::Uuid, i32) = sqlx::query_as(
        "SELECT public_id, revision FROM artwork WHERE owner_kind = 'release' \
         AND owner_public_id = $1 AND role = 'primary' AND retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("current artwork");
    let batch = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Replace,
            expected_primary: Some((artwork_id, revision + 1)),
            expected_additional: None,
            reason: Some("incorrect".to_owned()),
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("stale targets must not abort the batch");
    assert_eq!(batch.total_targets, 1);
    assert_eq!(batch.processed, 1);
    assert_eq!(batch.skipped, 1);
    let (state, outcome): (String, Option<String>) = sqlx::query_as(
        "SELECT state, outcome_code FROM artwork_search_target \
         WHERE batch_id = (SELECT id FROM artwork_search_batch WHERE public_id = $1)",
    )
    .bind(batch.public_id)
    .fetch_one(&db.pool)
    .await
    .expect("stale target receipt");
    assert_eq!(state, "skipped");
    assert_eq!(outcome.as_deref(), Some("artwork.target.changed"));
    db.cleanup().await;
}

#[tokio::test]
async fn release_root_precedes_an_approved_cover_root() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "root-precedence").await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Root Priority Artist", "Root Priority Album").await;
    let source = space.root.join("inbound/Root Priority Album");
    std::fs::create_dir_all(&source).expect("source");
    let cover_root = space.root.join("approved-cover-root");
    std::fs::create_dir_all(&cover_root).expect("cover root");
    image_file(&source.join("front.jpg"), "green", 600);
    image_file(&cover_root.join("cover.jpg"), "teal", 600);
    let report = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Root Priority Artist"),
        Some("Root Priority Album"),
        Some(2024),
        false,
        &[cover_root],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(report.release_primary, 1, "{report:?}");
    let digest: String = sqlx::query_scalar(
        "SELECT content_digest FROM artwork WHERE owner_kind = 'release' \
         AND owner_public_id = $1 AND role = 'primary' AND retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("primary digest");
    let root_bytes = std::fs::read(source.join("front.jpg")).expect("root front");
    let expected = artwork::prepare(&root_bytes, "image/jpeg").expect("prepare root front");
    assert_eq!(digest, expected.digest);
    db.cleanup().await;
}

#[tokio::test]
async fn uncorroborated_source_mbid_is_not_used_for_provider_identity() {
    let db = TestDb::create().await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Uncorroborated Artist", "Uncorroborated Album").await;
    add_release_tracks(&db.pool, release, &["Only Track"]).await;
    let source = melodee_api::artwork_providers::IdentityOverrides {
        release_mbid: Some("99999999-9999-9999-9999-999999999999".to_owned()),
        evidence: Some(
            "source-musicbrainz:artist=none release=99999999-9999-9999-9999-999999999999 release-group=none"
                .to_owned(),
        ),
        ..melodee_api::artwork_providers::IdentityOverrides::default()
    };
    melodee_api::artwork_providers::save_source_release_identity(
        &db.pool,
        release.as_uuid(),
        &source,
    )
    .await
    .expect("save source identity");
    let settings = ArtworkRemoteSettings {
        providers: vec![("cover_art_archive".to_owned(), ProviderMode::Automatic)],
        ..ArtworkRemoteSettings::default()
    };
    let resolved = melodee_api::artwork_providers::resolve_identities(
        &db.pool,
        &settings,
        OwnerKind::Release,
        release.as_uuid(),
        false,
    )
    .await;
    assert!(
        resolved.is_none(),
        "uncorroborated source MBID must not become provider identity: {resolved:?}"
    );
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn accepted_release_resolves_missing_release_group_for_fallback() {
    use axum::Json;
    use axum::extract::Path as AxumPath;
    use axum::http::{StatusCode, header};
    use axum::routing::get;
    use std::net::SocketAddr;

    let db = TestDb::create().await;
    let space = Space::create(&db, "release-group-fallback").await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Group Fallback Artist", "Group Fallback Album").await;
    let release_mbid = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let group_mbid = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    sqlx::query(
        "INSERT INTO release_external_identifier (release_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', $2, 'accepted', 'fixture' FROM release WHERE public_id = $1",
    )
    .bind(release.as_uuid())
    .bind(release_mbid)
    .execute(&db.pool)
    .await
    .expect("accepted release id");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind fixture");
    let addr: SocketAddr = listener.local_addr().expect("addr");
    let port = addr.port();
    let image_path = space.root.join("fallback.png");
    image_file(&image_path, "purple", 900);
    let image = Arc::new(std::fs::read(&image_path).expect("fixture image"));
    let image_for_route = image.clone();
    let app = axum::Router::new()
        .route(
            "/ws/2/release/{mbid}",
            get(move |AxumPath(mbid): AxumPath<String>| async move {
                assert_eq!(mbid, release_mbid);
                Json(serde_json::json!({
                    "id": mbid,
                    "release-group": {"id": group_mbid}
                }))
            }),
        )
        .route(
            "/release/{mbid}",
            get(move |AxumPath(mbid): AxumPath<String>| async move {
                assert_eq!(mbid, release_mbid);
                Json(serde_json::json!({"images": []}))
            }),
        )
        .route(
            "/release-group/{mbid}",
            get(move |AxumPath(mbid): AxumPath<String>| async move {
                assert_eq!(mbid, group_mbid);
                Json(serde_json::json!({
                    "images": [{
                        "id": "group-front",
                        "front": true,
                        "types": ["Front"],
                        "image": format!("http://127.0.0.1:{port}/image.png")
                    }]
                }))
            }),
        )
        .route(
            "/image.png",
            get(move || {
                let image = image_for_route.clone();
                async move {
                    (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, "image/png")],
                        image.as_ref().clone(),
                    )
                }
            }),
        );
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let mut settings = ArtworkRemoteSettings {
        providers: vec![
            ("musicbrainz".to_owned(), ProviderMode::Automatic),
            ("cover_art_archive".to_owned(), ProviderMode::Automatic),
            (
                "cover_art_archive_group".to_owned(),
                ProviderMode::Automatic,
            ),
        ],
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        ..ArtworkRemoteSettings::default()
    };
    settings.base_urls.insert(
        "musicbrainz".to_owned(),
        format!("http://127.0.0.1:{}/ws/2", addr.port()),
    );
    settings.base_urls.insert(
        "cover_art_archive".to_owned(),
        format!("http://127.0.0.1:{port}"),
    );
    settings.base_urls.insert(
        "cover_art_archive_group".to_owned(),
        format!("http://127.0.0.1:{port}"),
    );
    let target = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let claimed = artwork_search::claim_next_target(&db.pool, target.public_id)
        .await
        .expect("claim")
        .expect("target");
    let outcome = melodee_api::artwork_manager::run_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &settings,
        &claimed,
        Timestamp::from_millis(1_700_000_000_000),
        None,
    )
    .await
    .expect("manager target");
    assert!(
        matches!(
            outcome,
            melodee_api::artwork_manager::ManagerOutcome::Filled { .. }
        ),
        "missing release group must fall back through CAA group: {outcome:?}"
    );
    let provider: String = sqlx::query_scalar(
        "SELECT p.provider FROM artwork a JOIN artwork_provenance p ON p.artwork_id = a.id \
         WHERE a.owner_kind = 'release' AND a.owner_public_id = $1 AND a.retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("cover provider");
    assert_eq!(provider, "cover_art_archive_group");
    server.abort();
    db.cleanup().await;
}

#[tokio::test]
async fn nightly_admission_skips_cached_miss_until_identity_resolution_changes() {
    let db = TestDb::create().await;
    let (artist, release) = create_artist_and_release(
        &db.pool,
        "Nightly Resolver Artist",
        "Nightly Resolver Album",
    )
    .await;
    let settings = ArtworkRemoteSettings {
        providers: vec![("cover_art_archive".to_owned(), ProviderMode::Automatic)],
        ..ArtworkRemoteSettings::default()
    };
    let release_prefix = settings.nightly_evidence_prefix(ArtworkPurpose::Front);
    let evidence = "musicbrainz-release:unresolved title=\"Nightly Resolver Album\"";
    sqlx::query(
        "INSERT INTO artwork_identity_resolution \
         (owner_kind, owner_public_id, metadata_fingerprint, provider, status, evidence, expires_at, updated_at) \
         VALUES ('release', $1, 'fingerprint', 'musicbrainz', 'no_match', $2, \
                 now() + interval '1 day', now() - interval '1 minute')",
    )
    .bind(release.as_uuid())
    .bind(evidence)
    .execute(&db.pool)
    .await
    .expect("resolution evidence");
    let cache_key = format!("{release_prefix}{evidence}");
    artwork_search::cache_lookup(
        &db.pool,
        OwnerKind::Release,
        release.as_uuid(),
        ArtworkPurpose::Front,
        "cover_art_archive",
        &cache_key,
        "no_match",
        "artwork.no_match",
        7,
    )
    .await
    .expect("cache");
    let (targets, _, _, total) = artwork_search::nightly_targets_with_cache(
        &db.pool,
        10,
        None,
        None,
        None,
        Some(&release_prefix),
    )
    .await
    .expect("prefix-filtered targets");
    assert_eq!(total, 1, "cached miss must not consume nightly capacity");
    assert!(
        !targets
            .iter()
            .any(|target| target.owner_public_id == release.as_uuid())
    );
    let _ = artist;
    sqlx::query(
        "UPDATE artwork_identity_resolution SET updated_at = now() + interval '1 minute' \
         WHERE owner_kind = 'release' AND owner_public_id = $1",
    )
    .bind(release.as_uuid())
    .execute(&db.pool)
    .await
    .expect("changed resolution");
    let (targets, _, _, total) = artwork_search::nightly_targets_with_cache(
        &db.pool,
        10,
        None,
        None,
        None,
        Some(&release_prefix),
    )
    .await
    .expect("changed-evidence targets");
    assert_eq!(
        total, 2,
        "newer identity evidence must reconsider the owner"
    );
    assert!(
        targets
            .iter()
            .any(|target| target.owner_public_id == release.as_uuid())
    );
    db.cleanup().await;
}

#[tokio::test]
async fn queued_artist_portrait_work_can_coalesce_behind_a_delay() {
    let db = TestDb::create().await;
    let (artist, release) =
        create_artist_and_release(&db.pool, "Coalesce Artist", "Coalesce Album").await;
    let batch = melodee_api::ingest::artwork_recovery::queue_missing_artwork_for_owners(
        &db.pool,
        Some(release.as_uuid()),
        Some(artist.as_uuid()),
        Timestamp::from_millis(1_700_000_000_000),
        30,
    )
    .await
    .expect("queue")
    .expect("batch");
    let artist_deferred: bool = sqlx::query_scalar(
        "SELECT next_attempt_at IS NOT NULL FROM artwork_search_target \
         WHERE batch_id = (SELECT id FROM artwork_search_batch WHERE public_id = $1) \
           AND owner_kind = 'artist' AND purpose = 'artist_portrait'",
    )
    .bind(batch)
    .fetch_one(&db.pool)
    .await
    .expect("artist target");
    let release_deferred: bool = sqlx::query_scalar(
        "SELECT next_attempt_at IS NOT NULL FROM artwork_search_target \
         WHERE batch_id = (SELECT id FROM artwork_search_batch WHERE public_id = $1) \
           AND owner_kind = 'release' AND purpose = 'front'",
    )
    .bind(batch)
    .fetch_one(&db.pool)
    .await
    .expect("release target");
    assert!(
        artist_deferred,
        "Artist work must wait for the coalescing delay"
    );
    assert!(!release_deferred, "Release work should remain immediate");
    db.cleanup().await;
}

#[tokio::test]
async fn a_quick_worker_restart_recovers_the_running_target() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "quick-restart").await;
    let (_, release) = create_artist_and_release(&db.pool, "Restart Artist", "Restart Album").await;
    let source = space.root.join("inbound/Restart Album");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("Cover.jpg"), "blue", 600);
    let _ = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Restart Artist"),
        Some("Restart Album"),
        Some(2024),
        false,
        &[],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    let batch = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let first = artwork_search::claim_next_target(&db.pool, batch.public_id)
        .await
        .expect("claim")
        .expect("target");
    let state: String =
        sqlx::query_scalar("SELECT state FROM artwork_search_target WHERE public_id = $1")
            .bind(first.public_id)
            .fetch_one(&db.pool)
            .await
            .expect("running state");
    assert_eq!(state, "running");
    let recovered = artwork_search::recover_stale_targets(&db.pool, batch.public_id, 0)
        .await
        .expect("recover");
    assert_eq!(recovered, 1);
    let second = artwork_search::claim_next_target(&db.pool, batch.public_id)
        .await
        .expect("second claim")
        .expect("recovered target");
    assert_eq!(second.public_id, first.public_id);
    db.cleanup().await;
}

#[tokio::test]
async fn unreadable_current_primary_reports_storage_integrity_before_replacement() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "current-storage").await;
    let (_, release) = create_artist_and_release(&db.pool, "Storage Artist", "Storage Album").await;
    let source = space.root.join("inbound/Storage Album");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("Cover.jpg"), "orange", 600);
    let recovery = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Storage Artist"),
        Some("Storage Album"),
        Some(2024),
        false,
        &[],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(recovery.release_primary, 1, "{recovery:?}");
    let (artwork_id, revision): (sqlx::types::Uuid, i32) = sqlx::query_as(
        "SELECT public_id, revision FROM artwork WHERE owner_kind = 'release' \
         AND owner_public_id = $1 AND role = 'primary' AND retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("current artwork");
    sqlx::query("UPDATE artwork SET relative_path = 'missing/original.jpg' WHERE public_id = $1")
        .bind(artwork_id)
        .execute(&db.pool)
        .await
        .expect("break current storage");
    let batch = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Replace,
            expected_primary: Some((artwork_id, revision)),
            expected_additional: None,
            reason: Some("incorrect".to_owned()),
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let claimed = artwork_search::claim_next_target(&db.pool, batch.public_id)
        .await
        .expect("claim")
        .expect("target");
    let outcome = melodee_api::artwork_manager::run_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &ArtworkRemoteSettings::default(),
        &claimed,
        Timestamp::from_millis(1_700_000_000_000),
        None,
    )
    .await
    .expect("manager target");
    assert!(
        matches!(
            outcome,
            melodee_api::artwork_manager::ManagerOutcome::Failed {
                code: "artwork.storage.current_unavailable",
                ..
            }
        ),
        "unreadable current primary must be reported before replacement: {outcome:?}"
    );
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn conflicting_accepted_release_id_withholds_name_fallback() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "conflicting-release-id").await;
    let (_, first_release) =
        create_artist_and_release(&db.pool, "Other Accepted Artist", "Other Accepted Album").await;
    let (_, second_release) =
        create_artist_and_release(&db.pool, "Conflict Artist B", "Conflict Album B").await;
    let accepted_mbid = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    sqlx::query(
        "INSERT INTO release_external_identifier \
             (release_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', $2, 'accepted', 'test-fixture' \
         FROM release WHERE public_id = $1",
    )
    .bind(first_release.as_uuid())
    .bind(accepted_mbid)
    .execute(&db.pool)
    .await
    .expect("accepted release id");
    let source_name = "conflict album b";
    let source = space.root.join("inbound").join(source_name);
    std::fs::create_dir_all(&source).expect("source");
    std::fs::write(source.join("01 - Corrupt.mp3"), b"not audio at all").expect("corrupt audio");
    std::fs::write(
        source.join("melodee-metadata.json"),
        format!(
            r#"{{"title":"Conflict Album B","artist":"Conflict Artist B","year":2024,"musicbrainzReleaseId":"{accepted_mbid}","tracks":[{{"file":"01 - Corrupt.mp3","number":1,"title":"Track One"}}]}}"#
        ),
    )
    .expect("sidecar");
    image_file(&source.join("Cover.jpg"), "blue", 600);
    let payload = serde_json::json!({
        "action": "ingest",
        "volume": space.volume.public_id().to_hyphenated(),
        "sourcePath": source_name,
        "generation": 1,
        "currentYear": 2026,
        "mainArtistKind": "group",
        "creditKind": "group",
    })
    .to_string();
    let state = run_ingest_job(&db.pool, &payload, "conflicting-release-worker").await;
    assert!(
        matches!(state.as_str(), "succeeded" | "failed" | "retry_scheduled"),
        "ingest outcome recorded: {state}"
    );
    let artwork: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE owner_public_id IN ($1, $2) AND retired_at IS NULL",
    )
    .bind(first_release.as_uuid())
    .bind(second_release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("artwork count");
    assert_eq!(
        artwork, 0,
        "a source MBID accepted on another Owner must withhold name fallback"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn nightly_preview_excludes_conclusive_cache_from_eligible() {
    let db = TestDb::create().await;
    let (artist, release) =
        create_artist_and_release(&db.pool, "Preview Cache Artist", "Preview Cache Album").await;
    let settings = ArtworkRemoteSettings {
        providers: vec![("cover_art_archive".to_owned(), ProviderMode::Automatic)],
        ..ArtworkRemoteSettings::default()
    };
    let key = settings.nightly_evidence_key(ArtworkPurpose::Front);
    artwork_search::cache_lookup(
        &db.pool,
        OwnerKind::Release,
        release.as_uuid(),
        ArtworkPurpose::Front,
        "cover_art_archive",
        &key,
        "no_match",
        "artwork.no_match",
        7,
    )
    .await
    .expect("cache");
    let prefix = settings.nightly_evidence_prefix(ArtworkPurpose::Front);
    let preview = artwork_search::nightly_preview_counts_with_cache(
        &db.pool,
        None,
        Some(&key),
        None,
        Some(&prefix),
    )
    .await
    .expect("preview");
    assert_eq!(preview.artists, 1);
    assert_eq!(preview.releases, 1);
    assert_eq!(preview.cached, 1);
    assert_eq!(
        preview.eligible, 1,
        "a matching conclusive miss must not be reported as eligible for admission"
    );
    let _ = artist;
    db.cleanup().await;
}

#[tokio::test]
async fn transient_musicbrainz_resolver_outage_defers_the_target() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "resolver-outage").await;
    let (artist, release) =
        create_artist_and_release(&db.pool, "Outage Artist", "Outage Album").await;
    sqlx::query(
        "INSERT INTO artist_external_identifier \
             (artist_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', $2, 'accepted', 'fixture' \
         FROM artist WHERE public_id = $1",
    )
    .bind(artist.as_uuid())
    .bind("33333333-3333-3333-3333-333333333333")
    .execute(&db.pool)
    .await
    .expect("accepted artist id");
    add_release_tracks(&db.pool, release, &["Alpha", "Beta"]).await;
    let closed = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind closed port");
    let port = closed.local_addr().expect("closed addr").port();
    drop(closed);
    let mut settings = ArtworkRemoteSettings {
        providers: vec![
            ("musicbrainz".to_owned(), ProviderMode::Automatic),
            ("cover_art_archive".to_owned(), ProviderMode::Automatic),
        ],
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        ..ArtworkRemoteSettings::default()
    };
    settings.base_urls.insert(
        "musicbrainz".to_owned(),
        format!("http://127.0.0.1:{port}/ws/2"),
    );
    let batch = artwork_search::create_batch(
        &db.pool,
        "test",
        "replacement",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let claimed = artwork_search::claim_next_target(&db.pool, batch.public_id)
        .await
        .expect("claim")
        .expect("pending target");
    let outcome = melodee_api::artwork_manager::run_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &settings,
        &claimed,
        Timestamp::from_millis(1_700_000_000_000),
        None,
    )
    .await
    .expect("manager target");
    assert!(
        matches!(
            outcome,
            melodee_api::artwork_manager::ManagerOutcome::Failed {
                code: "provider.musicbrainz.deferred",
                retry_after_ms: Some(60_000),
            }
        ),
        "a transient resolver outage must defer: {outcome:?}"
    );
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn accepted_release_id_provider_still_runs_when_resolver_defers() {
    use axum::Json;
    use axum::extract::Path as AxumPath;
    use axum::http::{StatusCode, header};
    use axum::routing::get;
    use std::net::SocketAddr;

    let db = TestDb::create().await;
    let space = Space::create(&db, "resolver-accepted").await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Accepted Outage Artist", "Accepted Outage Album")
            .await;
    let accepted_mbid = "77777777-7777-4777-8777-777777777777";
    sqlx::query(
        "INSERT INTO release_external_identifier (release_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', $2, 'accepted', 'fixture' \
         FROM release WHERE public_id = $1",
    )
    .bind(release.as_uuid())
    .bind(accepted_mbid)
    .execute(&db.pool)
    .await
    .expect("accepted release id");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind CAA");
    let addr: SocketAddr = listener.local_addr().expect("CAA addr");
    let image_path = space.root.join("accepted.png");
    image_file(&image_path, "orange", 900);
    let image = Arc::new(std::fs::read(&image_path).expect("image"));
    let image_for_route = image.clone();
    let port = addr.port();
    let app = axum::Router::new()
        .route(
            "/release/{mbid}",
            get(move |AxumPath(mbid): AxumPath<String>| async move {
                assert_eq!(mbid, "77777777-7777-4777-8777-777777777777");
                Json(serde_json::json!({
                    "images": [{
                        "id": "front-accepted",
                        "front": true,
                        "types": ["Front"],
                        "image": format!("http://127.0.0.1:{port}/image.png"),
                        "mbid": mbid,
                    }]
                }))
            }),
        )
        .route(
            "/image.png",
            get(move || {
                let image = image_for_route.clone();
                async move {
                    (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, "image/png")],
                        image.as_ref().clone(),
                    )
                }
            }),
        );
    let _server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let closed = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind closed MusicBrainz port");
    let closed_port = closed.local_addr().expect("closed addr").port();
    drop(closed);
    let mut settings = ArtworkRemoteSettings {
        providers: vec![
            ("musicbrainz".to_owned(), ProviderMode::Automatic),
            ("cover_art_archive".to_owned(), ProviderMode::Automatic),
        ],
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        max_candidates: 3,
        ..ArtworkRemoteSettings::default()
    };
    settings.base_urls.insert(
        "musicbrainz".to_owned(),
        format!("http://127.0.0.1:{closed_port}/ws/2"),
    );
    settings.base_urls.insert(
        "cover_art_archive".to_owned(),
        format!("http://127.0.0.1:{port}"),
    );
    let batch = artwork_search::create_batch(
        &db.pool,
        "test",
        "replacement",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let claimed = artwork_search::claim_next_target(&db.pool, batch.public_id)
        .await
        .expect("claim")
        .expect("pending target");
    let outcome = melodee_api::artwork_manager::run_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &settings,
        &claimed,
        Timestamp::from_millis(1_700_000_000_000),
        None,
    )
    .await
    .expect("manager target");
    assert!(
        matches!(
            outcome,
            melodee_api::artwork_manager::ManagerOutcome::Filled { .. }
        ),
        "an accepted release id must still reach Cover Art Archive: {outcome:?}"
    );
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn poor_quality_upscaled_copy_requires_review() {
    use axum::Json;
    use axum::extract::Path as AxumPath;
    use axum::http::{StatusCode, header};
    use axum::routing::get;
    use std::net::SocketAddr;

    let db = TestDb::create().await;
    let space = Space::create(&db, "detail-review").await;
    let (_, release) = create_artist_and_release(&db.pool, "Detail Artist", "Detail Album").await;
    let current_path = space.root.join("current.png");
    image_file(&current_path, "navy", 300);
    let current_bytes = std::fs::read(&current_path).expect("current image");
    let current = artwork::prepare(&current_bytes, "image/png").expect("prepare current");
    let record = match artwork::import_classified(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Release,
        release.as_uuid(),
        &current,
        "upload",
        ArtworkRole::Primary,
        ArtworkPurpose::Front,
        PublicationExpectation::Missing,
        None,
        None,
        Timestamp::from_millis(1_700_000_000_000),
    )
    .await
    .expect("current publication")
    {
        PublicationOutcome::Published(record) => record,
        other => panic!("current publication did not publish: {other:?}"),
    };
    let candidate_path = space.root.join("candidate.png");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-i"])
        .arg(&current_path)
        .args(["-vf", "scale=600:600", "-frames:v", "1"])
        .arg(&candidate_path)
        .status()
        .expect("ffmpeg available");
    assert!(status.success(), "upscaled candidate");
    let candidate_bytes = Arc::new(std::fs::read(&candidate_path).expect("candidate image"));
    let accepted_mbid = "99999999-9999-4999-8999-999999999999";
    sqlx::query(
        "INSERT INTO release_external_identifier (release_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', $2, 'accepted', 'fixture' \
         FROM release WHERE public_id = $1",
    )
    .bind(release.as_uuid())
    .bind(accepted_mbid)
    .execute(&db.pool)
    .await
    .expect("accepted release id");
    sqlx::query(
        "INSERT INTO release_external_identifier (release_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz_release_group', $2, 'accepted', 'fixture' \
         FROM release WHERE public_id = $1",
    )
    .bind(release.as_uuid())
    .bind("88888888-8888-4888-8888-888888888888")
    .execute(&db.pool)
    .await
    .expect("accepted group id");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind CAA");
    let addr: SocketAddr = listener.local_addr().expect("CAA addr");
    let port = addr.port();
    let image_for_route = candidate_bytes.clone();
    let app = axum::Router::new()
        .route(
            "/release/{mbid}",
            get(move |AxumPath(mbid): AxumPath<String>| async move {
                assert_eq!(mbid, accepted_mbid);
                Json(serde_json::json!({
                    "images": [{
                        "id": "front-upscaled",
                        "front": true,
                        "types": ["Front"],
                        "image": format!("http://127.0.0.1:{port}/image.png"),
                        "mbid": mbid,
                    }]
                }))
            }),
        )
        .route(
            "/image.png",
            get(move || {
                let image = image_for_route.clone();
                async move {
                    (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, "image/png")],
                        image.as_ref().clone(),
                    )
                }
            }),
        );
    let _server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let mut settings = ArtworkRemoteSettings {
        providers: vec![("cover_art_archive".to_owned(), ProviderMode::Automatic)],
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        max_candidates: 3,
        ..ArtworkRemoteSettings::default()
    };
    settings.base_urls.insert(
        "cover_art_archive".to_owned(),
        format!("http://127.0.0.1:{port}"),
    );
    let batch = artwork_search::create_batch(
        &db.pool,
        "test",
        "replacement",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Replace,
            expected_primary: Some((record.public_id.as_uuid(), record.revision)),
            expected_additional: None,
            reason: Some("poor_quality".to_owned()),
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let claimed = artwork_search::claim_next_target(&db.pool, batch.public_id)
        .await
        .expect("claim")
        .expect("pending target");
    let outcome = melodee_api::artwork_manager::run_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &settings,
        &claimed,
        Timestamp::from_millis(1_700_000_000_000),
        None,
    )
    .await
    .expect("manager target");
    assert!(
        matches!(
            outcome,
            melodee_api::artwork_manager::ManagerOutcome::NeedsReview {
                code: "artwork.quality.review"
            }
        ),
        "an enlarged low-detail copy must require review: {outcome:?}"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn not_ready_provider_records_a_durable_attempt() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "not-ready-attempt").await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Not Ready Artist", "Not Ready Album").await;
    let settings = ArtworkRemoteSettings {
        providers: vec![("fanart".to_owned(), ProviderMode::Automatic)],
        ..ArtworkRemoteSettings::default()
    };
    let batch = artwork_search::create_batch(
        &db.pool,
        "test",
        "replacement",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let claimed = artwork_search::claim_next_target(&db.pool, batch.public_id)
        .await
        .expect("claim")
        .expect("pending target");
    let outcome = melodee_api::artwork_manager::run_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &settings,
        &claimed,
        Timestamp::from_millis(1_700_000_000_000),
        None,
    )
    .await
    .expect("manager target");
    assert!(
        matches!(
            outcome,
            melodee_api::artwork_manager::ManagerOutcome::NeedsReview {
                code: "artwork.provider.not_ready"
            }
        ),
        "a missing credential must report not ready: {outcome:?}"
    );
    let attempts: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT provider, outcome, code FROM artwork_provider_attempt \
         WHERE target_id = (SELECT id FROM artwork_search_target WHERE public_id = $1)",
    )
    .bind(claimed.public_id)
    .fetch_all(&db.pool)
    .await
    .expect("attempts");
    assert!(
        attempts.iter().any(|(provider, outcome, code)| {
            provider == "fanart"
                && outcome == "not_ready"
                && code.as_deref() == Some("provider.missing_credential")
        }),
        "the missing-credential reason must be durable: {attempts:?}"
    );
    let report = melodee_api::store::operations::prune_operational_history(
        &db.pool,
        Timestamp::from_millis(2_000_000_000_000),
    )
    .await
    .expect("operational retention");
    assert!(
        report.artwork_provider_attempts >= 1,
        "attempt history must have a retention lifecycle: {report:?}"
    );
    let remaining: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork_provider_attempt          WHERE target_id = (SELECT id FROM artwork_search_target WHERE public_id = $1)",
    )
    .bind(claimed.public_id)
    .fetch_one(&db.pool)
    .await
    .expect("attempt retention");
    assert_eq!(remaining, 0);
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn rejected_candidates_record_a_negative_cache() {
    use axum::Json;
    use axum::extract::Path as AxumPath;
    use axum::http::{StatusCode, header};
    use axum::routing::get;
    use std::net::SocketAddr;

    let db = TestDb::create().await;
    let space = Space::create(&db, "rejected-attempt").await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Rejected Artist", "Rejected Album").await;
    let accepted_mbid = "abababab-abab-4bab-8bab-abababababab";
    for (namespace, value) in [
        ("musicbrainz", accepted_mbid),
        (
            "musicbrainz_release_group",
            "cdcdcdcd-cdcd-4dcd-8dcd-cdcdcdcdcdcd",
        ),
    ] {
        sqlx::query(
            "INSERT INTO release_external_identifier (release_id, namespace, value, status, evidence_ref) \
             SELECT id, $2, $3, 'accepted', 'fixture' FROM release WHERE public_id = $1",
        )
        .bind(release.as_uuid())
        .bind(namespace)
        .bind(value)
        .execute(&db.pool)
        .await
        .expect("accepted identifier");
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind CAA");
    let addr: SocketAddr = listener.local_addr().expect("CAA addr");
    let image_path = space.root.join("small.png");
    image_file(&image_path, "green", 100);
    let image = Arc::new(std::fs::read(&image_path).expect("small image"));
    let image_for_route = image.clone();
    let port = addr.port();
    let app = axum::Router::new()
        .route(
            "/release/{mbid}",
            get(move |AxumPath(mbid): AxumPath<String>| async move {
                assert_eq!(mbid, accepted_mbid);
                Json(serde_json::json!({
                    "images": [{
                        "id": "front-small",
                        "front": true,
                        "types": ["Front"],
                        "image": format!("http://127.0.0.1:{port}/image.png"),
                        "mbid": mbid,
                    }]
                }))
            }),
        )
        .route(
            "/image.png",
            get(move || {
                let image = image_for_route.clone();
                async move {
                    (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, "image/png")],
                        image.as_ref().clone(),
                    )
                }
            }),
        );
    let _server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let mut settings = ArtworkRemoteSettings {
        providers: vec![("cover_art_archive".to_owned(), ProviderMode::Automatic)],
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        max_candidates: 3,
        ..ArtworkRemoteSettings::default()
    };
    settings.base_urls.insert(
        "cover_art_archive".to_owned(),
        format!("http://127.0.0.1:{port}"),
    );
    let batch = artwork_search::create_batch(
        &db.pool,
        "test",
        "replacement",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let claimed = artwork_search::claim_next_target(&db.pool, batch.public_id)
        .await
        .expect("claim")
        .expect("pending target");
    let outcome = melodee_api::artwork_manager::run_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &settings,
        &claimed,
        Timestamp::from_millis(1_700_000_000_000),
        None,
    )
    .await
    .expect("manager target");
    assert!(
        matches!(
            outcome,
            melodee_api::artwork_manager::ManagerOutcome::Unchanged { .. }
        ),
        "a below-minimum candidate leaves the target unchanged: {outcome:?}"
    );
    let attempts: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT provider, outcome, code FROM artwork_provider_attempt \
         WHERE target_id = (SELECT id FROM artwork_search_target WHERE public_id = $1) ORDER BY id",
    )
    .bind(claimed.public_id)
    .fetch_all(&db.pool)
    .await
    .expect("attempts");
    assert!(
        attempts.iter().any(|(provider, outcome, code)| {
            provider == "cover_art_archive"
                && outcome == "rejected"
                && code.as_deref() == Some("provider.candidate_below_minimum")
        }),
        "the candidate rejection reason must be durable: {attempts:?}"
    );
    let cached: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork_lookup_cache WHERE owner_kind = 'release' \
         AND owner_public_id = $1 AND purpose = 'front' \
         AND provider = 'cover_art_archive' AND outcome = 'no_match'",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("negative cache");
    assert_eq!(
        cached, 1,
        "all-rejected candidates must leave a durable negative cache"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn mixed_primary_and_additional_target_scope_is_rejected() {
    let db = TestDb::create().await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Mixed Scope Artist", "Mixed Scope Album").await;
    let primary = PublicId::<kind::Artwork>::generate().as_uuid();
    let additional = PublicId::<kind::Artwork>::generate().as_uuid();
    let result = artwork_search::create_batch(
        &db.pool,
        "test",
        "replacement",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Replace,
            expected_primary: Some((primary, 1)),
            expected_additional: Some((additional, 1)),
            reason: Some("incorrect".to_owned()),
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await;
    assert!(
        matches!(result, Err(melodee_api::store::StoreError::InvalidInput(_))),
        "a target must not mix primary and additional scopes: {result:?}"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn text_release_match_requires_track_sequence_corroboration() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "track-corroboration").await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Sequence Artist", "Sequence Album").await;
    add_release_tracks(&db.pool, release, &["Local Track One", "Local Track Two"]).await;
    let source = space.root.join("inbound/sequence");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("Cover.jpg"), "blue", 600);
    let audio = source.join("01 - different.mp3");
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=1",
            "-metadata",
            "artist=Sequence Artist",
            "-metadata",
            "album=Sequence Album",
            "-metadata",
            "title=Different Track One",
            "-metadata",
            "date=2024",
            "-c:a",
            "libmp3lame",
        ])
        .arg(&audio)
        .status()
        .expect("ffmpeg available");
    assert!(status.success(), "tagged source audio");
    let recovery = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Sequence Artist"),
        Some("Sequence Album"),
        Some(2024),
        false,
        &[],
        &[audio],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(
        recovery.release_primary, 0,
        "a differing track sequence must not authorize the text-only release match: {recovery:?}"
    );
    let artwork: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE owner_public_id = $1 AND retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("release artwork");
    assert_eq!(artwork, 0);
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn preferred_size_ranks_provider_candidates() {
    use axum::Json;
    use axum::extract::Path as AxumPath;
    use axum::http::{StatusCode, header};
    use axum::routing::get;
    use std::net::SocketAddr;

    let db = TestDb::create().await;
    let space = Space::create(&db, "preferred-size").await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Preferred Artist", "Preferred Album").await;
    let accepted_mbid = "edededed-eded-4ded-8ded-edededededed";
    for (namespace, value) in [
        ("musicbrainz", accepted_mbid),
        (
            "musicbrainz_release_group",
            "fefefefe-fefe-4efe-8efe-fefefefefefe",
        ),
    ] {
        sqlx::query(
            "INSERT INTO release_external_identifier (release_id, namespace, value, status, evidence_ref) \
             SELECT id, $2, $3, 'accepted', 'fixture' FROM release WHERE public_id = $1",
        )
        .bind(release.as_uuid())
        .bind(namespace)
        .bind(value)
        .execute(&db.pool)
        .await
        .expect("accepted identifier");
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind CAA");
    let addr: SocketAddr = listener.local_addr().expect("CAA addr");
    let small_path = space.root.join("small.png");
    let large_path = space.root.join("large.png");
    image_file(&small_path, "green", 600);
    image_file(&large_path, "orange", 1200);
    let small = Arc::new(std::fs::read(&small_path).expect("small"));
    let large = Arc::new(std::fs::read(&large_path).expect("large"));
    let small_route = small.clone();
    let large_route = large.clone();
    let port = addr.port();
    let app = axum::Router::new()
        .route(
            "/release/{mbid}",
            get(move |AxumPath(mbid): AxumPath<String>| async move {
                assert_eq!(mbid, accepted_mbid);
                Json(serde_json::json!({
                    "images": [
                        {
                            "id": "front-small",
                            "front": true,
                            "types": ["Front"],
                            "image": format!("http://127.0.0.1:{port}/small.png"),
                            "thumbnails": {"500": format!("http://127.0.0.1:{port}/small.png")},
                        },
                        {
                            "id": "front-large",
                            "front": true,
                            "types": ["Front"],
                            "image": format!("http://127.0.0.1:{port}/large.png"),
                            "thumbnails": {"1200": format!("http://127.0.0.1:{port}/large.png")},
                        }
                    ]
                }))
            }),
        )
        .route(
            "/small.png",
            get(move || {
                let image = small_route.clone();
                async move {
                    (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, "image/png")],
                        image.as_ref().clone(),
                    )
                }
            }),
        )
        .route(
            "/large.png",
            get(move || {
                let image = large_route.clone();
                async move {
                    (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, "image/png")],
                        image.as_ref().clone(),
                    )
                }
            }),
        );
    let _server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let mut settings = ArtworkRemoteSettings {
        providers: vec![("cover_art_archive".to_owned(), ProviderMode::Automatic)],
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        max_candidates: 3,
        ..ArtworkRemoteSettings::default()
    };
    settings.base_urls.insert(
        "cover_art_archive".to_owned(),
        format!("http://127.0.0.1:{port}"),
    );
    let batch = artwork_search::create_batch(
        &db.pool,
        "test",
        "replacement",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let claimed = artwork_search::claim_next_target(&db.pool, batch.public_id)
        .await
        .expect("claim")
        .expect("pending target");
    let outcome = melodee_api::artwork_manager::run_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &settings,
        &claimed,
        Timestamp::from_millis(1_700_000_000_000),
        None,
    )
    .await
    .expect("manager target");
    assert!(
        matches!(
            outcome,
            melodee_api::artwork_manager::ManagerOutcome::Filled { .. }
        ),
        "preferred candidate should publish: {outcome:?}"
    );
    let provider_image_id: Option<String> = sqlx::query_scalar(
        "SELECT p.provider_image_id FROM artwork a \
         JOIN artwork_provenance p ON p.artwork_id = a.id \
         WHERE a.owner_kind = 'release' AND a.owner_public_id = $1 \
           AND a.role = 'primary' AND a.retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("provider image id");
    assert_eq!(
        provider_image_id.as_deref(),
        Some("front-large"),
        "the candidate nearest the preferred size must be tried first"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn preview_rejects_mixed_and_unexpected_targets() {
    let db = TestDb::create().await;
    let (_, release) = create_artist_and_release(
        &db.pool,
        "Preview Validation Artist",
        "Preview Validation Album",
    )
    .await;
    let artwork = PublicId::<kind::Artwork>::generate().as_uuid();
    let mixed = NewTarget {
        owner_kind: OwnerKind::Release,
        owner_public_id: release.as_uuid(),
        purpose: ArtworkPurpose::Front,
        intent: SearchIntent::Replace,
        expected_primary: Some((artwork, 1)),
        expected_additional: Some((artwork, 1)),
        reason: Some("incorrect".to_owned()),
    };
    let result = artwork_search::preview_targets(&db.pool, &[mixed], None).await;
    assert!(
        matches!(result, Err(melodee_api::store::StoreError::InvalidInput(_))),
        "preview must reject mixed primary/additional scopes: {result:?}"
    );
    let unexpected = NewTarget {
        owner_kind: OwnerKind::Release,
        owner_public_id: release.as_uuid(),
        purpose: ArtworkPurpose::Front,
        intent: SearchIntent::Fill,
        expected_primary: Some((artwork, 1)),
        expected_additional: None,
        reason: None,
    };
    let result = artwork_search::preview_targets(&db.pool, &[unexpected], None).await;
    assert!(
        matches!(result, Err(melodee_api::store::StoreError::InvalidInput(_))),
        "preview must reject a fill carrying an expected image: {result:?}"
    );
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn release_group_provider_skips_when_release_is_edition_distinguished() {
    use axum::Json;
    use axum::extract::Path as AxumPath;
    use axum::routing::get;
    use std::net::SocketAddr;
    use std::sync::atomic::AtomicU64;

    let db = TestDb::create().await;
    let space = Space::create(&db, "group-editions").await;
    let (_, release) = create_artist_and_release(&db.pool, "Edition Artist", "Edition One").await;
    sqlx::query("UPDATE release SET classification = 'live' WHERE public_id = $1")
        .bind(release.as_uuid())
        .execute(&db.pool)
        .await
        .expect("live edition");
    let group_mbid = "90909090-9090-4909-8909-909090909090";
    sqlx::query(
        "INSERT INTO release_external_identifier (release_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz_release_group', $2, 'accepted', 'fixture' \
         FROM release WHERE public_id = $1",
    )
    .bind(release.as_uuid())
    .bind(group_mbid)
    .execute(&db.pool)
    .await
    .expect("accepted group id");
    let requests = Arc::new(AtomicU64::new(0));
    let counter = requests.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind group server");
    let addr: SocketAddr = listener.local_addr().expect("group addr");
    let app = axum::Router::new().route(
        "/release-group/{mbid}",
        get(move |AxumPath(mbid): AxumPath<String>| {
            let counter = counter.clone();
            async move {
                counter.fetch_add(1, Ordering::Relaxed);
                assert_eq!(mbid, "90909090-9090-4909-8909-909090909090");
                Json(serde_json::json!({
                    "images": [{
                        "id": "front",
                        "front": true,
                        "types": ["Front"],
                        "image": "https://example.invalid/front.png"
                    }]
                }))
            }
        }),
    );
    let _server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let mut settings = ArtworkRemoteSettings {
        providers: vec![(
            "cover_art_archive_group".to_owned(),
            ProviderMode::Automatic,
        )],
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        ..ArtworkRemoteSettings::default()
    };
    settings.base_urls.insert(
        "cover_art_archive_group".to_owned(),
        format!("http://127.0.0.1:{}", addr.port()),
    );
    let batch = artwork_search::create_batch(
        &db.pool,
        "test",
        "replacement",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let claimed = artwork_search::claim_next_target(&db.pool, batch.public_id)
        .await
        .expect("claim")
        .expect("pending target");
    let outcome = melodee_api::artwork_manager::run_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &settings,
        &claimed,
        Timestamp::from_millis(1_700_000_000_000),
        None,
    )
    .await
    .expect("manager target");
    assert!(
        matches!(
            outcome,
            melodee_api::artwork_manager::ManagerOutcome::NeedsReview {
                code: "artwork.identity.required"
            }
        ),
        "an edition-distinguished Release must not use group representative art: {outcome:?}"
    );
    assert_eq!(
        requests.load(Ordering::Relaxed),
        0,
        "the group request must be skipped for an edition-distinguished Release"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn text_release_match_rejects_reordered_track_sequence() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "reordered-tracks").await;
    let (_, release) = create_artist_and_release(&db.pool, "Order Artist", "Order Album").await;
    add_release_tracks(&db.pool, release, &["First Track", "Second Track"]).await;
    let source = space.root.join("inbound/order");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("Cover.jpg"), "blue", 600);
    let second = source.join("02 - second.mp3");
    let first = source.join("01 - first.mp3");
    for (path, title) in [(&second, "Second Track"), (&first, "First Track")] {
        let status = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=1",
                "-metadata",
                "artist=Order Artist",
                "-metadata",
                "album=Order Album",
                "-metadata",
                &format!("title={title}"),
                "-metadata",
                "date=2024",
                "-c:a",
                "libmp3lame",
            ])
            .arg(path)
            .status()
            .expect("ffmpeg available");
        assert!(status.success(), "tagged source audio");
    }
    let recovery = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Order Artist"),
        Some("Order Album"),
        Some(2024),
        false,
        &[],
        &[second, first],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(
        recovery.release_primary, 0,
        "a reordered source track sequence must not resolve the Release: {recovery:?}"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn reissue_year_does_not_block_track_corroborated_original() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "reissue-year").await;
    let (_, release) = create_artist_and_release(&db.pool, "Reissue Artist", "Reissue Album").await;
    add_release_tracks(&db.pool, release, &["Reissue One", "Reissue Two"]).await;
    sqlx::query("UPDATE release SET original_year = 1990 WHERE public_id = $1")
        .bind(release.as_uuid())
        .execute(&db.pool)
        .await
        .expect("original year");
    let source = space.root.join("inbound/reissue");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("Cover.jpg"), "blue", 600);
    let mut audio = Vec::new();
    for (index, title) in ["Reissue One", "Reissue Two"].iter().enumerate() {
        let path = source.join(format!("{:02} - track.mp3", index + 1));
        let status = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=1",
                "-metadata",
                "artist=Reissue Artist",
                "-metadata",
                "album=Reissue Album",
                "-metadata",
                &format!("title={title}"),
                "-metadata",
                "date=2020",
                "-c:a",
                "libmp3lame",
            ])
            .arg(&path)
            .status()
            .expect("ffmpeg available");
        assert!(status.success(), "tagged source audio");
        audio.push(path);
    }
    let recovery = melodee_api::ingest::artwork_recovery::recover_local_artwork(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Reissue Artist"),
        Some("Reissue Album"),
        Some(2020),
        false,
        &[],
        &audio,
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
    )
    .await;
    assert_eq!(
        recovery.release_primary, 1,
        "a reissue year must not block a track-corroborated original: {recovery:?}"
    );
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn local_additional_artwork_replaces_before_remote_providers() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "local-alternative").await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Local Art Artist", "Local Art Album").await;
    let current_prepared = prepared_image("navy", 600);
    let current = match artwork::import_classified(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Release,
        release.as_uuid(),
        &current_prepared,
        "upload",
        ArtworkRole::Primary,
        ArtworkPurpose::Front,
        PublicationExpectation::Missing,
        None,
        None,
        Timestamp::from_millis(1_700_000_000_000),
    )
    .await
    .expect("current primary")
    {
        PublicationOutcome::Published(record) => record,
        other => panic!("current did not publish: {other:?}"),
    };
    let alternative_prepared = prepared_image("orange", 900);
    let alternative_digest = alternative_prepared.digest.clone();
    match artwork::import_classified(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Release,
        release.as_uuid(),
        &alternative_prepared,
        "auto_ingest",
        ArtworkRole::Additional,
        ArtworkPurpose::Front,
        PublicationExpectation::Unconditional,
        None,
        None,
        Timestamp::from_millis(1_700_000_000_000),
    )
    .await
    .expect("additional local artwork")
    {
        PublicationOutcome::Published(_) => {}
        other => panic!("additional did not publish: {other:?}"),
    }
    let batch = artwork_search::create_batch(
        &db.pool,
        "test",
        "replacement",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Replace,
            expected_primary: Some((current.public_id.as_uuid(), current.revision)),
            expected_additional: None,
            reason: Some("incorrect".to_owned()),
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("batch");
    let claimed = artwork_search::claim_next_target(&db.pool, batch.public_id)
        .await
        .expect("claim")
        .expect("pending target");
    let outcome = melodee_api::artwork_manager::run_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &ArtworkRemoteSettings::default(),
        &claimed,
        Timestamp::from_millis(1_700_000_000_000),
        None,
    )
    .await
    .expect("manager target");
    assert!(
        matches!(
            outcome,
            melodee_api::artwork_manager::ManagerOutcome::Replaced { ref provider, .. }
                if provider.as_str() == "local"
        ),
        "the local additional must replace before any remote provider: {outcome:?}"
    );
    let (digest, provider): (String, Option<String>) = sqlx::query_as(
        "SELECT a.content_digest, p.provider FROM artwork a \
         LEFT JOIN artwork_provenance p ON p.artwork_id = a.id \
         WHERE a.owner_kind = 'release' AND a.owner_public_id = $1 \
           AND a.role = 'primary' AND a.retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("new primary");
    assert_eq!(digest, alternative_digest);
    assert_eq!(provider.as_deref(), Some("local"));
    db.cleanup().await;
}

#[test]
fn prepare_rejects_placeholders_and_blank_images() {
    use melodee_api::artwork::{default_artwork, prepare};

    let placeholder = prepare(default_artwork(OwnerKind::Release), "image/jpeg")
        .expect_err("built-in placeholder must not publish");
    assert!(
        placeholder.to_string().contains("placeholder"),
        "unexpected error: {placeholder}"
    );
    let directory = std::env::temp_dir().join(format!("melodee-blank-test-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("temp directory");
    let path = directory.join("blank.jpg");
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=64x64:d=1",
            "-frames:v",
            "1",
            path.to_string_lossy().as_ref(),
        ])
        .status()
        .expect("ffmpeg available");
    assert!(status.success(), "generate blank image");
    let bytes = std::fs::read(&path).expect("blank bytes");
    let error = prepare(&bytes, "image/jpeg").expect_err("blank image must not publish");
    assert!(
        error.to_string().contains("blank"),
        "unexpected error: {error}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn fallback_source_prefers_tags_over_directory_clues() {
    let root = std::env::temp_dir()
        .join(format!(
            "melodee-fallback-tags-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ))
        .join("Folder Artist - Folder Album (1999)");
    std::fs::create_dir_all(&root).expect("root");
    let audio = root.join("01 - track.mp3");
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=1",
            "-metadata",
            "artist=Tag Artist",
            "-metadata",
            "album=Tag Album",
            "-metadata",
            "date=2024",
            "-c:a",
            "libmp3lame",
        ])
        .arg(&audio)
        .status()
        .expect("ffmpeg available");
    assert!(status.success(), "generate tagged audio");
    let fallback = melodee_api::ingest::artwork_recovery::FallbackSource::resolve(&root);
    assert_eq!(fallback.artist.as_deref(), Some("Tag Artist"));
    assert_eq!(fallback.title.as_deref(), Some("Tag Album"));
    assert_eq!(fallback.year, Some(2024));
    let _ = std::fs::remove_dir_all(root.parent().expect("temp parent"));
}

#[test]
fn fallback_source_prefers_trusted_sidecar_names() {
    let root = std::env::temp_dir()
        .join(format!(
            "melodee-fallback-sidecar-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ))
        .join("Folder Artist - Folder Album (1999)");
    std::fs::create_dir_all(&root).expect("root");
    let audio = root.join("01 - track.mp3");
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=1",
            "-metadata",
            "artist=Tag Artist",
            "-metadata",
            "album=Tag Album",
            "-metadata",
            "date=2024",
            "-c:a",
            "libmp3lame",
        ])
        .arg(&audio)
        .status()
        .expect("ffmpeg available");
    assert!(status.success(), "generate tagged audio");
    std::fs::write(
        root.join("melodee-metadata.json"),
        r#"{"title":"Sidecar Album","artist":"Sidecar Artist","year":2020,"tracks":[{"file":"01 - track.mp3","number":1,"title":"Track"}]}"#,
    )
    .expect("sidecar");
    let fallback = melodee_api::ingest::artwork_recovery::FallbackSource::resolve(&root);
    assert_eq!(fallback.artist.as_deref(), Some("Sidecar Artist"));
    assert_eq!(fallback.title.as_deref(), Some("Sidecar Album"));
    assert_eq!(fallback.year, Some(2020));
    let _ = std::fs::remove_dir_all(root.parent().expect("temp parent"));
}

#[tokio::test]
async fn nightly_combined_limit_backfills_unused_capacity() {
    let db = TestDb::create().await;
    let artist =
        catalog::resolve_or_create_artist(&db.pool, ArtistKind::Group, "Limit Artist", None)
            .await
            .expect("artist")
            .artist()
            .expect("resolved artist")
            .clone();
    for index in 0..5 {
        let title = format!("Limit Album {index}");
        catalog::create_release(
            &db.pool,
            &NewRelease {
                title: &title,
                kind: ReleaseKind::Real,
                classification: ReleaseClassification::Studio,
                main_artist_id: artist.id(),
                year: year(2024),
            },
        )
        .await
        .expect("release");
    }
    let (targets, _, _, total) = artwork_search::nightly_targets(&db.pool, 4)
        .await
        .expect("nightly targets");
    assert_eq!(total, 4, "the combined limit must be fully used");
    assert_eq!(
        targets
            .iter()
            .filter(|target| target.owner_kind == OwnerKind::Artist)
            .count(),
        1
    );
    assert_eq!(
        targets
            .iter()
            .filter(|target| target.owner_kind == OwnerKind::Release)
            .count(),
        3,
        "unused Artist capacity must backfill Releases"
    );
    db.cleanup().await;
}

#[test]
fn prepare_applies_exif_orientation_to_dimensions() {
    let bytes = include_bytes!("fixtures/artwork/rotated-exif6.jpg");
    let prepared = artwork::prepare_catalog_upload(bytes, "image/jpeg").expect("rotated image");
    assert_eq!(
        (prepared.width, prepared.height),
        (600, 1_200),
        "dimensions must be validated after decode and EXIF orientation"
    );
}

#[tokio::test]
async fn art09_rejected_release_decision_blocks_accepted_id_resolution() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "art09-rejected").await;
    sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
        .bind(space.mount_path())
        .bind(space.volume_id)
        .execute(&db.pool)
        .await
        .expect("mount path");
    let (artist, release) =
        create_artist_and_release(&db.pool, "Reject Artist", "Reject Album").await;
    let artist_mbid = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";
    let release_mbid = "cccccccc-cccc-cccc-cccc-cccccccccccc";
    sqlx::query(
        "INSERT INTO artist_external_identifier \
             (artist_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', $2, 'accepted', 'fixture' \
         FROM artist WHERE public_id = $1",
    )
    .bind(artist.as_uuid())
    .bind(artist_mbid)
    .execute(&db.pool)
    .await
    .expect("accepted artist id");
    sqlx::query(
        "INSERT INTO release_external_identifier \
             (release_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', $2, 'accepted', 'fixture' \
         FROM release WHERE public_id = $1",
    )
    .bind(release.as_uuid())
    .bind(release_mbid)
    .execute(&db.pool)
    .await
    .expect("accepted release id");
    melodee_api::store::correction::record_match_decision(
        &db.pool,
        &melodee_api::store::correction::NewMatchDecision {
            scope_namespace: "musicbrainz",
            scope_value: release_mbid,
            subject_kind: "release",
            subject_public_id: release.as_uuid(),
            decision: "reject",
            evidence_ref: Some("fixture"),
            actor: "test",
            reason: "fixture rejection",
        },
    )
    .await
    .expect("reject decision");
    let source = space.root.join("inbound/source album");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("Cover.jpg"), "blue", 600);
    let report = melodee_api::ingest::artwork_recovery::recover_local_artwork_with_identity(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Source Artist"),
        Some("Source Album"),
        Some(2024),
        false,
        &[],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
        Some(artist_mbid),
        Some(release_mbid),
    )
    .await;
    assert_eq!(report.release_primary, 0, "{report:?}");
    assert!(
        report.unresolved,
        "a rejected accepted-id lookup must not fall back to a title that does not match: {report:?}"
    );
    let attached: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork WHERE owner_kind = 'release' AND owner_public_id = $1 \
           AND retired_at IS NULL",
    )
    .bind(release.as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("artwork count");
    assert_eq!(attached, 0);
    db.cleanup().await;
}

#[tokio::test]
async fn explicit_replacement_claims_before_automatic_fill() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "refresh-priority").await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Priority Artist", "Priority Album").await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let PublicationOutcome::Published(primary) = artwork::import_classified(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Release,
        release.as_uuid(),
        &prepared_image("blue", 600),
        "auto_ingest",
        ArtworkRole::Primary,
        ArtworkPurpose::Front,
        PublicationExpectation::Unconditional,
        None,
        None,
        now,
    )
    .await
    .expect("primary artwork") else {
        panic!("primary image must publish");
    };
    let fill = artwork_search::create_batch(
        &db.pool,
        "test",
        "ingest",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("fill batch");
    let replacement = artwork_search::create_batch(
        &db.pool,
        "test",
        "replacement",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Replace,
            expected_primary: Some((primary.public_id.as_uuid(), primary.revision)),
            expected_additional: None,
            reason: Some("incorrect".to_owned()),
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("replacement batch");
    assert!(
        artwork_search::claim_next_target(&db.pool, fill.public_id)
            .await
            .expect("claim fill")
            .is_none(),
        "an automatic fill must yield to a pending explicit refresh for the same owner/purpose"
    );
    assert!(
        artwork_search::claim_next_target(&db.pool, replacement.public_id)
            .await
            .expect("claim replacement")
            .is_some(),
        "the explicit refresh remains claimable"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn running_fill_yields_when_refresh_arrives() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "running-fill-preempt").await;
    let (_, release) = create_artist_and_release(&db.pool, "Preempt Artist", "Preempt Album").await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let PublicationOutcome::Published(primary) = artwork::import_classified(
        &db.pool,
        &space.volume,
        space.volume_id,
        OwnerKind::Release,
        release.as_uuid(),
        &prepared_image("blue", 600),
        "auto_ingest",
        ArtworkRole::Primary,
        ArtworkPurpose::Front,
        PublicationExpectation::Unconditional,
        None,
        None,
        now,
    )
    .await
    .expect("primary artwork") else {
        panic!("primary image must publish");
    };
    let fill = artwork_search::create_batch(
        &db.pool,
        "test",
        "ingest",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("fill batch");
    let fill_target = artwork_search::claim_next_target(&db.pool, fill.public_id)
        .await
        .expect("claim fill")
        .expect("fill target must be claimable before the refresh");
    let _replacement = artwork_search::create_batch(
        &db.pool,
        "test",
        "replacement",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Replace,
            expected_primary: Some((primary.public_id.as_uuid(), primary.revision)),
            expected_additional: None,
            reason: Some("incorrect".to_owned()),
        }],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("replacement batch");
    let outcome = melodee_api::artwork_manager::process_target(
        &db.pool,
        &space.volume,
        space.volume_id,
        &ArtworkRemoteSettings::default(),
        &fill_target,
        now,
        None,
    )
    .await;
    assert!(
        matches!(
            outcome,
            melodee_api::artwork_manager::ManagerOutcome::Skipped { code, .. }
                if code == "artwork.target.refresh_pending"
        ),
        "a running automatic fill must yield to an explicit refresh: {outcome:?}"
    );
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn resolver_vetoes_candidate_conflicting_with_source_mbid() {
    use axum::Json;
    use axum::extract::{Path as AxumPath, Query};
    use axum::routing::get;
    use std::collections::HashMap;

    let db = TestDb::create().await;
    let (artist, release) =
        create_artist_and_release(&db.pool, "Source Conflict Artist", "Source Conflict Album")
            .await;
    sqlx::query(
        "INSERT INTO artist_external_identifier \
             (artist_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', $2, 'accepted', 'fixture' \
         FROM artist WHERE public_id = $1",
    )
    .bind(artist.as_uuid())
    .bind("33333333-3333-3333-3333-333333333333")
    .execute(&db.pool)
    .await
    .expect("accepted artist id");
    add_release_tracks(&db.pool, release, &["Alpha", "Beta"]).await;
    let source = melodee_api::artwork_providers::IdentityOverrides {
        artist_mbid: Some("33333333-3333-3333-3333-333333333333".to_owned()),
        release_mbid: Some("99999999-9999-9999-9999-999999999999".to_owned()),
        evidence: Some(
            "source-musicbrainz:artist=33333333-3333-3333-3333-333333333333 release=99999999-9999-9999-9999-999999999999 release-group=none"
                .to_owned(),
        ),
        ..melodee_api::artwork_providers::IdentityOverrides::default()
    };
    melodee_api::artwork_providers::save_source_release_identity(
        &db.pool,
        release.as_uuid(),
        &source,
    )
    .await
    .expect("save source identity");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind fixture");
    let addr = listener.local_addr().expect("fixture addr");
    let app = axum::Router::new()
        .route(
            "/ws/2/release",
            get(|Query(query): Query<HashMap<String, String>>| async move {
                assert!(
                    query
                        .get("query")
                        .is_some_and(|value| value.contains("Source Conflict Album"))
                );
                Json(serde_json::json!({
                    "releases": [{
                        "id": "22222222-2222-2222-2222-222222222222",
                        "title": "Source Conflict Album",
                        "date": "2024-05-01",
                        "track-count": 2,
                        "artist-credit": [{
                            "name": "Source Conflict Artist",
                            "artist": {"id": "33333333-3333-3333-3333-333333333333"}
                        }],
                        "release-group": {
                            "id": "44444444-4444-4444-4444-444444444444",
                            "primary-type": "Album",
                            "secondary-types": []
                        }
                    }]
                }))
            }),
        )
        .route(
            "/ws/2/release/{mbid}",
            get(|AxumPath(mbid): AxumPath<String>| async move {
                Json(serde_json::json!({
                    "id": mbid,
                    "media": [{"tracks": [{"title": "Alpha"}, {"title": "Beta"}]}]
                }))
            }),
        );
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let settings = ArtworkRemoteSettings {
        providers: vec![("musicbrainz".to_owned(), ProviderMode::Automatic)],
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        base_urls: [(
            "musicbrainz".to_owned(),
            format!("http://127.0.0.1:{}/ws/2", addr.port()),
        )]
        .into(),
        ..ArtworkRemoteSettings::default()
    };
    let resolved = melodee_api::artwork_providers::resolve_identities(
        &db.pool,
        &settings,
        OwnerKind::Release,
        release.as_uuid(),
        false,
    )
    .await;
    assert!(
        resolved
            .as_ref()
            .and_then(|identity| identity.release_mbid.as_deref())
            .is_none(),
        "a resolver candidate differing from the source MBID must be vetoed: {resolved:?}"
    );
    assert!(
        resolved
            .as_ref()
            .and_then(|identity| identity.evidence.as_deref())
            .is_some_and(|evidence| evidence.contains("musicbrainz-release:conflict")),
        "the hard conflict must be recorded: {resolved:?}"
    );
    server.abort();
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn approved_release_and_artist_aliases_drive_musicbrainz_text_resolution() {
    use axum::Json;
    use axum::extract::{Path as AxumPath, Query};
    use axum::routing::get;
    use std::collections::HashMap;

    let db = TestDb::create().await;
    let (artist, release) =
        create_artist_and_release(&db.pool, "Canonical Artist", "Canonical Album").await;
    sqlx::query(
        "INSERT INTO artist_external_identifier \
             (artist_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', $2, 'accepted', 'fixture' \
         FROM artist WHERE public_id = $1",
    )
    .bind(artist.as_uuid())
    .bind("33333333-3333-3333-3333-333333333333")
    .execute(&db.pool)
    .await
    .expect("accepted artist id");
    add_release_tracks(&db.pool, release, &["Alpha", "Beta"]).await;
    let artist_alias = "Approved Artist Alias";
    let release_alias = "Approved Album Alias";
    let artist_key = melodee_domain::text::search_key(artist_alias).expect("artist alias key");
    sqlx::query(
        "INSERT INTO artist_alias (artist_id, name, name_key, scope) \
         SELECT id, $2, $3, 'test' FROM artist WHERE public_id = $1",
    )
    .bind(artist.as_uuid())
    .bind(artist_alias)
    .bind(artist_key.as_str())
    .execute(&db.pool)
    .await
    .expect("artist alias");
    let release_key = melodee_domain::text::search_key(release_alias).expect("release alias key");
    let alias_public = PublicId::<kind::Release>::generate().as_uuid();
    sqlx::query(
        "INSERT INTO release_alias (public_id, release_id, name, name_key, scope) \
         SELECT $2, id, $3, $4, 'test' FROM release WHERE public_id = $1",
    )
    .bind(release.as_uuid())
    .bind(alias_public)
    .bind(release_alias)
    .bind(release_key.as_str())
    .execute(&db.pool)
    .await
    .expect("release alias");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind fixture");
    let addr = listener.local_addr().expect("fixture addr");
    let app = axum::Router::new()
        .route(
            "/ws/2/release",
            get(|Query(query): Query<HashMap<String, String>>| async move {
                let query = query.get("query").cloned().unwrap_or_default();
                assert!(
                    query.contains("Approved Album Alias")
                        && query.contains("Approved Artist Alias"),
                    "the MusicBrainz text query must include approved aliases: {query}"
                );
                Json(serde_json::json!({
                    "releases": [{
                        "id": "22222222-2222-2222-2222-222222222222",
                        "title": "Approved Album Alias",
                        "date": "2024-05-01",
                        "track-count": 2,
                        "artist-credit": [{
                            "name": "Approved Artist Alias",
                            "artist": {"id": "33333333-3333-3333-3333-333333333333"}
                        }],
                        "release-group": {
                            "id": "44444444-4444-4444-4444-444444444444",
                            "primary-type": "Album",
                            "secondary-types": []
                        }
                    }]
                }))
            }),
        )
        .route(
            "/ws/2/release/{mbid}",
            get(|AxumPath(mbid): AxumPath<String>| async move {
                Json(serde_json::json!({
                    "id": mbid,
                    "media": [{"tracks": [{"title": "Alpha"}, {"title": "Beta"}]}]
                }))
            }),
        );
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let settings = ArtworkRemoteSettings {
        providers: vec![("musicbrainz".to_owned(), ProviderMode::Automatic)],
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        base_urls: [(
            "musicbrainz".to_owned(),
            format!("http://127.0.0.1:{}/ws/2", addr.port()),
        )]
        .into(),
        ..ArtworkRemoteSettings::default()
    };
    let resolved = melodee_api::artwork_providers::resolve_identities(
        &db.pool,
        &settings,
        OwnerKind::Release,
        release.as_uuid(),
        false,
    )
    .await;
    assert_eq!(
        resolved
            .as_ref()
            .and_then(|identity| identity.release_mbid.as_deref()),
        Some("22222222-2222-2222-2222-222222222222"),
        "aliases must let the resolver corroborate the MusicBrainz release: {resolved:?}"
    );
    server.abort();
    db.cleanup().await;
}

#[tokio::test]
async fn art09_text_resolution_requires_compatible_classification() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "art09-classification").await;
    sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
        .bind(space.mount_path())
        .bind(space.volume_id)
        .execute(&db.pool)
        .await
        .expect("mount path");
    let (_, release) =
        create_artist_and_release(&db.pool, "Classified Artist", "Classified Album").await;
    add_release_tracks(&db.pool, release, &["Only Track"]).await;
    let source = space.root.join("inbound/classified album");
    std::fs::create_dir_all(&source).expect("source");
    image_file(&source.join("Cover.jpg"), "blue", 600);
    let called = melodee_api::ingest::artwork_recovery::recover_local_artwork_with_identity_and_classification(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Classified Artist"),
        Some("Classified Album"),
        Some(2024),
        false,
        &[],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
        None,
        None,
        Some(melodee_domain::release::ReleaseClassification::Live),
    )
    .await;
    assert_eq!(called.release_primary, 0, "{called:?}");
    assert!(called.unresolved);
    let compatible = melodee_api::ingest::artwork_recovery::recover_local_artwork_with_identity_and_classification(
        &db.pool,
        &space.volume,
        space.volume_id,
        &source,
        Some("Classified Artist"),
        Some("Classified Album"),
        Some(2024),
        false,
        &[],
        &[],
        300,
        300,
        Timestamp::from_millis(1_700_000_000_000),
        &melodee_api::cancel::CancellationToken::new(),
        None,
        None,
        Some(melodee_domain::release::ReleaseClassification::Studio),
    )
    .await;
    assert_eq!(compatible.release_primary, 1, "{compatible:?}");
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn artist_resolution_vetoes_conflict_with_source_artist_mbid() {
    use axum::Json;
    use axum::extract::{Path as AxumPath, Query};
    use axum::routing::get;
    use std::collections::HashMap;

    let db = TestDb::create().await;
    let (artist, first) =
        create_artist_and_release(&db.pool, "Source Artist Conflict", "Source Album One").await;
    let (_, second) =
        create_artist_and_release(&db.pool, "Source Artist Conflict", "Source Album Two").await;
    add_release_tracks(&db.pool, first, &["One", "Two"]).await;
    add_release_tracks(&db.pool, second, &["Three", "Four"]).await;
    let source = melodee_api::artwork_providers::IdentityOverrides {
        artist_mbid: Some("dddddddd-dddd-dddd-dddd-dddddddddddd".to_owned()),
        release_mbid: Some("eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee".to_owned()),
        evidence: Some(
            "source-musicbrainz:artist=dddddddd-dddd-dddd-dddd-dddddddddddd release=eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee release-group=none"
                .to_owned(),
        ),
        ..melodee_api::artwork_providers::IdentityOverrides::default()
    };
    melodee_api::artwork_providers::save_source_release_identity(
        &db.pool,
        first.as_uuid(),
        &source,
    )
    .await
    .expect("save source identity");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind fixture");
    let addr = listener.local_addr().expect("fixture addr");
    let app = axum::Router::new()
        .route(
            "/ws/2/release",
            get(|Query(query): Query<HashMap<String, String>>| async move {
                let phrase = query.get("query").cloned().unwrap_or_default();
                let (mbid, title, group, tracks) = if phrase.contains("Source Album One") {
                    (
                        "aaaaaaaa-1111-1111-1111-111111111111",
                        "Source Album One",
                        "bbbbbbbb-1111-1111-1111-111111111111",
                        vec!["One", "Two"],
                    )
                } else {
                    (
                        "aaaaaaaa-2222-2222-2222-222222222222",
                        "Source Album Two",
                        "bbbbbbbb-2222-2222-2222-222222222222",
                        vec!["Three", "Four"],
                    )
                };
                let tracks: Vec<serde_json::Value> = tracks
                    .into_iter()
                    .map(|title| serde_json::json!({"title": title}))
                    .collect();
                let _ = tracks;
                Json(serde_json::json!({
                    "releases": [{
                        "id": mbid,
                        "title": title,
                        "date": "2024-01-01",
                        "track-count": 2,
                        "artist-credit": [{
                            "name": "Source Artist Conflict",
                            "artist": {"id": "cccccccc-cccc-cccc-cccc-cccccccccccc"}
                        }],
                        "release-group": {
                            "id": group,
                            "primary-type": "Album",
                            "secondary-types": []
                        }
                    }]
                }))
            }),
        )
        .route(
            "/ws/2/release/{mbid}",
            get(|AxumPath(mbid): AxumPath<String>| async move {
                let titles = if mbid == "aaaaaaaa-1111-1111-1111-111111111111" {
                    vec!["One", "Two"]
                } else {
                    vec!["Three", "Four"]
                };
                let tracks: Vec<serde_json::Value> = titles
                    .into_iter()
                    .map(|title| serde_json::json!({"title": title}))
                    .collect();
                Json(serde_json::json!({
                    "id": mbid,
                    "media": [{"tracks": tracks}]
                }))
            }),
        );
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let settings = ArtworkRemoteSettings {
        providers: vec![("musicbrainz".to_owned(), ProviderMode::Automatic)],
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        base_urls: [(
            "musicbrainz".to_owned(),
            format!("http://127.0.0.1:{}/ws/2", addr.port()),
        )]
        .into(),
        ..ArtworkRemoteSettings::default()
    };
    let resolved = melodee_api::artwork_providers::resolve_identities(
        &db.pool,
        &settings,
        OwnerKind::Artist,
        artist.as_uuid(),
        false,
    )
    .await;
    assert!(
        resolved
            .as_ref()
            .and_then(|identity| identity.artist_mbid.as_deref())
            .is_none(),
        "a resolved artist differing from the source artist MBID must be vetoed: {resolved:?}"
    );
    assert!(
        resolved
            .as_ref()
            .and_then(|identity| identity.evidence.as_deref())
            .is_some_and(|evidence| evidence.contains("musicbrainz-artist:conflict")),
        "the artist conflict must be recorded: {resolved:?}"
    );
    server.abort();
    db.cleanup().await;
}

#[tokio::test]
async fn nightly_runtime_cap_stops_admission_mid_run() {
    let db = TestDb::create().await;
    let _space = Space::create(&db, "nightly-cap").await;
    let (_, release) = create_artist_and_release(&db.pool, "Cap Artist", "Cap Album").await;
    let (date, _, _) = artwork_search::local_date_and_minutes(&db.pool)
        .await
        .expect("local date");
    let batch = artwork_search::create_batch(
        &db.pool,
        "test",
        "nightly",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[NewTarget {
            owner_kind: OwnerKind::Release,
            owner_public_id: release.as_uuid(),
            purpose: ArtworkPurpose::Front,
            intent: SearchIntent::Fill,
            expected_primary: None,
            expected_additional: None,
            reason: None,
        }],
        Some(&date),
        false,
        1_700_000_000_000,
    )
    .await
    .expect("nightly batch");
    sqlx::query(
        "UPDATE artwork_search_batch SET started_at = now() - interval '3 hours' \
         WHERE public_id = $1",
    )
    .bind(batch.public_id)
    .execute(&db.pool)
    .await
    .expect("age batch");
    let payload = serde_json::json!({
        "batchId": batch.public_id.hyphenated().to_string()
    })
    .to_string();
    let job = JobId::generate();
    melodee_api::store::jobs::enqueue_with_argument(
        &db.pool,
        job,
        JobKind::ArtworkSearch,
        0,
        &[],
        Timestamp::from_millis(0),
        &payload,
    )
    .await
    .expect("enqueue");
    let run = melodee_api::jobs_runtime::run_once_kind(
        &db.pool,
        "nightly-cap-worker",
        &melodee_api::job_handlers::ArtworkSearchHandler::new(),
        Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_millis()
                .try_into()
                .unwrap_or(u64::MAX),
        ),
        60_000,
        JobKind::ArtworkSearch,
    )
    .await
    .expect("run")
    .expect("claimed");
    assert_eq!(run.state, "succeeded");
    let (state, attempts, next_attempt): (String, i32, Option<i64>) = sqlx::query_as(
        "SELECT t.state, t.attempts, \
                (EXTRACT(EPOCH FROM t.next_attempt_at) * 1000)::bigint \
         FROM artwork_search_target t JOIN artwork_search_batch b ON b.id = t.batch_id \
         WHERE b.public_id = $1",
    )
    .bind(batch.public_id)
    .fetch_one(&db.pool)
    .await
    .expect("target");
    assert_eq!(state, "pending");
    assert_eq!(
        attempts, 0,
        "no target may be admitted past the runtime cap"
    );
    assert!(
        next_attempt.unwrap_or_default() > 1_700_000_000_000,
        "pending targets must be deferred for the next night"
    );
    db.cleanup().await;
}

#[tokio::test]
async fn automatic_fill_does_not_yield_to_a_manual_fill_batch() {
    let db = TestDb::create().await;
    let _space = Space::create(&db, "manual-fill-priority").await;
    let (_, release) = create_artist_and_release(&db.pool, "Fill Artist", "Fill Album").await;
    let target = NewTarget {
        owner_kind: OwnerKind::Release,
        owner_public_id: release.as_uuid(),
        purpose: ArtworkPurpose::Front,
        intent: SearchIntent::Fill,
        expected_primary: None,
        expected_additional: None,
        reason: None,
    };
    let manual = artwork_search::create_batch(
        &db.pool,
        "test",
        "manual",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        std::slice::from_ref(&target),
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("manual fill batch");
    let automatic = artwork_search::create_batch(
        &db.pool,
        "test",
        "ingest",
        "targets",
        None,
        ArtworkPurpose::Front,
        None,
        &[target],
        None,
        false,
        1_700_000_000_000,
    )
    .await
    .expect("automatic fill batch");
    assert!(
        artwork_search::claim_next_target(&db.pool, automatic.public_id)
            .await
            .expect("claim automatic")
            .is_some(),
        "a manual fill is not an explicit refresh and must not discard automatic work"
    );
    let manual_state: String = sqlx::query_scalar(
        "SELECT t.state FROM artwork_search_target t \
         JOIN artwork_search_batch b ON b.id = t.batch_id WHERE b.public_id = $1",
    )
    .bind(manual.public_id)
    .fetch_one(&db.pool)
    .await
    .expect("manual target state");
    assert_eq!(
        manual_state, "pending",
        "manual fill work remains queued for a later claim rather than being discarded"
    );
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn resolver_does_not_propose_a_rejected_musicbrainz_candidate() {
    use axum::Json;
    use axum::extract::{Path as AxumPath, Query};
    use axum::routing::get;
    use std::collections::HashMap;

    let db = TestDb::create().await;
    let (artist, release) = create_artist_and_release(
        &db.pool,
        "Rejected Resolver Artist",
        "Rejected Resolver Album",
    )
    .await;
    sqlx::query(
        "INSERT INTO artist_external_identifier \
             (artist_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', $2, 'accepted', 'fixture' \
         FROM artist WHERE public_id = $1",
    )
    .bind(artist.as_uuid())
    .bind("33333333-3333-3333-3333-333333333333")
    .execute(&db.pool)
    .await
    .expect("accepted artist id");
    add_release_tracks(&db.pool, release, &["Alpha", "Beta"]).await;
    let candidate_mbid = "22222222-2222-2222-2222-222222222222";
    melodee_api::store::correction::record_match_decision(
        &db.pool,
        &melodee_api::store::correction::NewMatchDecision {
            scope_namespace: "musicbrainz",
            scope_value: candidate_mbid,
            subject_kind: "release",
            subject_public_id: release.as_uuid(),
            decision: "reject",
            evidence_ref: Some("fixture"),
            actor: "test",
            reason: "fixture rejection",
        },
    )
    .await
    .expect("reject decision");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind fixture");
    let addr = listener.local_addr().expect("fixture addr");
    let app = axum::Router::new()
        .route(
            "/ws/2/release",
            get(|Query(query): Query<HashMap<String, String>>| async move {
                assert!(
                    query
                        .get("query")
                        .is_some_and(|value| value.contains("Rejected Resolver Album"))
                );
                Json(serde_json::json!({
                    "releases": [{
                        "id": "22222222-2222-2222-2222-222222222222",
                        "title": "Rejected Resolver Album",
                        "date": "2024-05-01",
                        "track-count": 2,
                        "artist-credit": [{
                            "name": "Rejected Resolver Artist",
                            "artist": {"id": "33333333-3333-3333-3333-333333333333"}
                        }],
                        "release-group": {
                            "id": "44444444-4444-4444-4444-444444444444",
                            "primary-type": "Album",
                            "secondary-types": []
                        }
                    }]
                }))
            }),
        )
        .route(
            "/ws/2/release/{mbid}",
            get(|AxumPath(mbid): AxumPath<String>| async move {
                Json(serde_json::json!({
                    "id": mbid,
                    "media": [{"tracks": [{"title": "Alpha"}, {"title": "Beta"}]}]
                }))
            }),
        );
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let settings = ArtworkRemoteSettings {
        providers: vec![("musicbrainz".to_owned(), ProviderMode::Automatic)],
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        base_urls: [(
            "musicbrainz".to_owned(),
            format!("http://127.0.0.1:{}/ws/2", addr.port()),
        )]
        .into(),
        ..ArtworkRemoteSettings::default()
    };
    let resolved = melodee_api::artwork_providers::resolve_identities(
        &db.pool,
        &settings,
        OwnerKind::Release,
        release.as_uuid(),
        false,
    )
    .await;
    assert!(
        resolved
            .as_ref()
            .and_then(|identity| identity.release_mbid.as_deref())
            .is_none(),
        "a rejected MusicBrainz candidate must not become proposed identity: {resolved:?}"
    );
    assert!(
        resolved
            .as_ref()
            .and_then(|identity| identity.evidence.as_deref())
            .is_some_and(|evidence| evidence.contains("musicbrainz-release:rejected")),
        "the rejected candidate must be recorded: {resolved:?}"
    );
    server.abort();
    db.cleanup().await;
}

#[tokio::test]
async fn release_text_resolution_requires_a_verified_artist() {
    let db = TestDb::create().await;
    let (_, release) =
        create_artist_and_release(&db.pool, "Unverified Artist", "Unverified Album").await;
    add_release_tracks(&db.pool, release, &["Alpha", "Beta"]).await;
    let closed = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind closed port");
    let port = closed.local_addr().expect("closed addr").port();
    drop(closed);
    let settings = ArtworkRemoteSettings {
        providers: vec![("musicbrainz".to_owned(), ProviderMode::Automatic)],
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        base_urls: [(
            "musicbrainz".to_owned(),
            format!("http://127.0.0.1:{port}/ws/2"),
        )]
        .into(),
        ..ArtworkRemoteSettings::default()
    };
    let resolved = melodee_api::artwork_providers::resolve_identities(
        &db.pool,
        &settings,
        OwnerKind::Release,
        release.as_uuid(),
        false,
    )
    .await;
    assert!(
        resolved
            .as_ref()
            .and_then(|identity| identity.release_mbid.as_deref())
            .is_none(),
        "an Artist name/alias alone must not resolve the Release: {resolved:?}"
    );
    assert!(
        resolved
            .as_ref()
            .and_then(|identity| identity.evidence.as_deref())
            .is_some_and(|evidence| evidence.contains("musicbrainz-release:unresolved")),
        "the resolver must record that the Artist is unverified: {resolved:?}"
    );
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn inbound_read_failure_scenarios_are_rejected_by_recovery() {
    let dataset: serde_json::Value = serde_json::from_str(include_str!(
        "../../design/artwork-manager/Melodee-Inbound-Artwork-Cases.json"
    ))
    .expect("inbound artwork dataset");
    let cases = dataset["cases"].as_array().expect("cases");
    let mut executed = 0_u32;
    for case in cases {
        let id = case["id"].as_str().expect("case id");
        if !matches!(
            id,
            "L133" | "L134" | "L135" | "L136" | "L137" | "L138" | "L139" | "L140"
        ) {
            continue;
        }
        let db = TestDb::create().await;
        let space = Space::create(&db, &format!("read-{id}")).await;
        sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
            .bind(space.mount_path())
            .bind(space.volume_id)
            .execute(&db.pool)
            .await
            .expect("mount path");
        let (_, release) =
            create_artist_and_release(&db.pool, "Example Artist", "Example Release").await;
        add_release_tracks(&db.pool, release, &["Only Track"]).await;
        let source = space.root.join("inbound");
        std::fs::create_dir_all(&source).expect("source");
        let relative = case["path"].as_str().expect("path");
        let target = source.join(relative);
        let read = case["context"]["read"].as_str().unwrap_or_default();
        match read {
            "corrupt" => {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).expect("parent");
                }
                std::fs::write(&target, b"not a valid image payload").expect("corrupt image");
            }
            "symlink" => {
                let outside = space.root.join("outside-symlink-target.jpg");
                image_file(&outside, "blue", 600);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).expect("parent");
                }
                #[cfg(unix)]
                std::os::unix::fs::symlink(&outside, &target).expect("symlink");
            }
            "outside_scope" => {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).expect("parent");
                }
                image_file(&target, "blue", 600);
            }
            "over_byte_limit" => {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).expect("parent");
                }
                std::fs::write(&target, vec![b'x'; 21 * 1024 * 1024])
                    .expect("oversized image bytes");
            }
            "over_pixel_limit" => {
                image_file(&target, "blue", 12_000);
            }
            other => panic!("{id}: unexpected read scenario {other}"),
        }
        let report = melodee_api::ingest::artwork_recovery::recover_local_artwork(
            &db.pool,
            &space.volume,
            space.volume_id,
            &source,
            Some("Example Artist"),
            Some("Example Release"),
            Some(2024),
            false,
            &[],
            &[],
            300,
            300,
            Timestamp::from_millis(1_700_000_000_000),
            &melodee_api::cancel::CancellationToken::new(),
        )
        .await;
        assert_eq!(report.release_primary, 0, "{id}: {report:?}");
        let attached: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM artwork WHERE owner_kind = 'release' AND owner_public_id = $1 \
               AND retired_at IS NULL",
        )
        .bind(release.as_uuid())
        .fetch_one(&db.pool)
        .await
        .expect("artwork count");
        assert_eq!(attached, 0, "{id}: read-failure image must not publish");
        if matches!(read, "corrupt" | "over_byte_limit" | "over_pixel_limit") {
            assert!(
                report.invalid > 0,
                "{id}: expected invalid candidate: {report:?}"
            );
        }
        executed += 1;
        db.cleanup().await;
    }
    assert_eq!(executed, 8, "L133-L140 must execute against recovery");
}

#[tokio::test]
async fn nightly_cursors_advance_past_admitted_starved_rows_and_reset_on_exhaustion() {
    let db = TestDb::create().await;
    let (_, _) = create_artist_and_release(&db.pool, "Cursor Artist A", "Cursor Album A1").await;
    let (_, _) = create_artist_and_release(&db.pool, "Cursor Artist A", "Cursor Album A2").await;
    let (_, _) = create_artist_and_release(&db.pool, "Cursor Artist B", "Cursor Album B1").await;
    let (_, _) = create_artist_and_release(&db.pool, "Cursor Artist C", "Cursor Album C1").await;
    let (targets, next_artist, next_release, total) = artwork_search::nightly_targets(&db.pool, 4)
        .await
        .expect("nightly targets");
    assert_eq!(total, 4);
    assert_eq!(targets.len(), 4);
    assert!(
        next_artist.is_some(),
        "an unadmitted Artist beyond the half-share must remain reachable"
    );
    assert!(
        next_release.is_some(),
        "an unadmitted Release beyond the half-share must remain reachable"
    );
    artwork_search::save_nightly_cursors(&db.pool, next_artist, next_release)
        .await
        .expect("save cursors");
    let (second, next_artist, next_release, total) = artwork_search::nightly_targets(&db.pool, 4)
        .await
        .expect("second nightly targets");
    assert_eq!(
        total, 3,
        "the remaining 1 Artist and 2 Releases must be reachable"
    );
    assert_eq!(second.len(), 3);
    assert!(
        next_artist.is_none() && next_release.is_none(),
        "exhausted cursors must reset rather than remain stale"
    );
    db.cleanup().await;
}
