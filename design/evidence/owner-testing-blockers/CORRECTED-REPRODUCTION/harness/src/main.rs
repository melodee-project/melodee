//! Independent DATA-02 regression: a third, semantically equivalent import must
//! still converge after two reviewed distinct Tracks share the same bytes.
use melodee_api::ingest::pipeline::{self, CreditLine, MainArtistInput, ReleaseInput, TrackInput};
use melodee_api::media::WorkDir;
use melodee_api::storage::Volume;
use melodee_api::store::catalog;
use melodee_api::store::review as review_store;
use melodee_api::store::storage as storage_store;
use melodee_api::store::storage::NewVolume;
use melodee_api::store::{Database, reporting::RecordOutcome};
use melodee_domain::artist::ArtistKind;
use melodee_domain::credit::CreditRole;
use melodee_domain::membership::{DiscNumber, TrackNumber};
use melodee_domain::public_id::PublicId;
use melodee_domain::release::{ReleaseClassification, ReleaseKind, ReleaseYear};
use melodee_domain::reporting::{OperationId, SourceGeneration, Timestamp};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};
use std::path::{Path, PathBuf};
use std::process::Command;

struct TestDb { name: String, admin: PgPool, pool: PgPool }
impl TestDb {
    async fn create() -> Self {
        let base = std::env::var("MELODEE_TEST_DATABASE_URL").expect("disposable database URL");
        let options: PgConnectOptions = base.parse().expect("database URL");
        let base_name = options.get_database().unwrap_or_default().to_owned();
        assert!(base_name.starts_with("melodee_test"), "non-disposable database");
        let unique = format!("{}_independent_shared_{}", base_name, std::process::id());
        let admin = PgPoolOptions::new().max_connections(2)
            .connect_with(options.clone().database("postgres")).await.expect("admin DB");
        sqlx::query(AssertSqlSafe(format!("CREATE DATABASE \"{unique}\"")))
            .execute(&admin).await.expect("create DB");
        let pool = PgPoolOptions::new().max_connections(8)
            .connect_with(options.database(&unique)).await.expect("test DB");
        Database::from_pool(pool.clone()).apply_migrations().await.expect("migrations");
        Self { name: unique, admin, pool }
    }
    async fn cleanup(self) {
        self.pool.close().await;
        sqlx::query(AssertSqlSafe(format!("DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)", self.name)))
            .execute(&self.admin).await.expect("drop DB");
        self.admin.close().await;
    }
}
struct Space { root: PathBuf, volume: Volume, volume_id: i64 }
impl Space {
    async fn create(db: &TestDb) -> Self {
        let root = std::env::temp_dir().join(format!("melodee-independent-shared-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("fixture root");
        let volume = Volume::initialise(&root, PublicId::generate()).expect("volume");
        let volume_id = match storage_store::register_volume(&db.pool, &NewVolume {
            public_id: volume.public_id(), name: "independent", kind: "local",
            mount_path: "/disposable", identity_marker: ".melodee-volume", filesystem_device: None,
        }).await.expect("register") {
            RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
        };
        Self { root, volume, volume_id }
    }
    fn tagged_mp3(&self, name: &str) -> PathBuf {
        let path = self.root.join(name);
        let status = Command::new("ffmpeg").args([
            "-v", "error", "-y", "-f", "lavfi", "-i",
            "sine=frequency=440:duration=1:sample_rate=44100", "-ac", "2",
            "-c:a", "libmp3lame", "-b:a", "192k",
        ]).arg(&path).status().expect("ffmpeg");
        assert!(status.success());
        path
    }
}
impl Drop for Space { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.root); } }
fn track(source: &Path, artist: &str) -> TrackInput {
    TrackInput {
        source: source.to_path_buf(), source_identity: None, title: "Shared Recording".into(),
        disc: DiscNumber::single(), position: TrackNumber::new(1).expect("position"),
        credits: vec![CreditLine { billing: artist.into(), role: CreditRole::PrimaryArtist, kind: ArtistKind::Group }],
        is_addition: false, display_title: None, source_edition: None,
    }
}
fn release(source: &Path, title: &str, artist: &str, operation: OperationId) -> ReleaseInput {
    ReleaseInput {
        operation, generation: SourceGeneration::first(), source_namespace: "independent".into(),
        title: title.into(), kind: ReleaseKind::Real, classification: ReleaseClassification::Studio,
        main_artist: MainArtistInput::Billing { name: artist.into(), kind: ArtistKind::Group },
        year: ReleaseYear::year_only(2024, 2026).expect("year"), source_root: source.parent().unwrap().to_path_buf(),
        tracks: vec![track(source, artist)],
    }
}

#[tokio::main]
async fn main() {
    let db = TestDb::create().await;
    let space = Space::create(&db).await;
    let workspace = WorkDir::create("independent-shared").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let tone = space.tagged_mp3("shared.mp3");
    let first_input = release(&tone, "First Album", "Artist One", OperationId::generate());
    let first = pipeline::ingest_release(&db.pool, &space.volume, space.volume_id,
        space.volume.owner_epoch(), &first_input, &workspace, now).await.expect("first ingest");
    let second_op = OperationId::generate();
    let second_input = release(&tone, "Second Album", "Artist Two", second_op);
    let conflict = pipeline::ingest_release(&db.pool, &space.volume, space.volume_id,
        space.volume.owner_epoch(), &second_input, &workspace, now).await.expect("conflict ingest");
    let open = review_store::open_reviews(&db.pool, second_op).await.expect("open reviews");
    review_store::resolve_review(&db.pool, open[0].id, "resolved", "independent distinct Track approval")
        .await.expect("resolve");
    let approved = pipeline::ingest_release(&db.pool, &space.volume, space.volume_id,
        space.volume.owner_epoch(), &second_input, &workspace, now).await.expect("approved distinct");
    let third_op = OperationId::generate();
    let third_input = release(&tone, "Third Album", "Artist One", third_op);
    let third = pipeline::ingest_release(&db.pool, &space.volume, space.volume_id,
        space.volume.owner_epoch(), &third_input, &workspace, now).await.expect("third ingest");
    let digest = first.tracks[0].digest.as_deref().expect("digest");
    let owners = catalog::digest_owners(&db.pool, "sha256", digest).await.expect("owners");
    let result = serde_json::json!({
        "firstCreated": first.effects.tracks_created,
        "conflictReasons": conflict.reviews.iter().map(|r| &r.reason).collect::<Vec<_>>(),
        "approvedCreated": approved.effects.tracks_created,
        "digestOwners": owners.len(),
        "thirdReviewReasons": third.reviews.iter().map(|r| &r.reason).collect::<Vec<_>>(),
        "thirdTracksReused": third.effects.tracks_reused,
        "thirdMembershipsAdded": third.effects.memberships_added,
        "expected": "third equivalent import reuses Artist One Track with no review",
        "actualRequirementMet": third.reviews.is_empty() && third.effects.tracks_reused == 1,
    });
    println!("{}", serde_json::to_string_pretty(&result).unwrap());
    let passed = result["actualRequirementMet"].as_bool().unwrap();
    db.cleanup().await;
    if !passed { std::process::exit(1); }
}
