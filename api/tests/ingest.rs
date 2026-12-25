//! S1-04 ingestion suite: end-to-end CMA/MQS canonical slice.
//!
//! Requires a disposable PostgreSQL database (`MELODEE_TEST_DATABASE_URL`) and
//! real `ffmpeg`/`ffprobe`/`fpcalc` tooling. Fixtures are generated sine tones, so
//! no music or private data is committed.

use melodee_api::curations::import::parse_portable_json;
use melodee_api::ingest::pipeline::{
    self, CreditLine, MainArtistInput, ReleaseInput, TrackAction, TrackInput,
};
use melodee_api::ingest::source;
use melodee_api::media::WorkDir;
use melodee_api::storage::Volume;
use melodee_api::store::Database;
use melodee_api::store::catalog;
use melodee_api::store::curation_collection::{merge_references, set_preference};
use melodee_api::store::curations::{NewImport, create_import, publish_import};
use melodee_api::store::deletion;

use melodee_api::store::fingerprint as fingerprint_store;
use melodee_api::store::ingest::{
    AssetFacts, AttemptFence, CommitTrackInput, LocationInput, MembershipInput, TrackTarget,
};
use melodee_api::store::reporting::RecordOutcome;
use melodee_api::store::reports as reports_store;
use melodee_api::store::review as review_store;
use melodee_api::store::storage as storage_store;
use melodee_api::store::storage::NewVolume;
use melodee_domain::artist::ArtistKind;
use melodee_domain::credit::CreditRole;
use melodee_domain::ids::ReleaseId;
use melodee_domain::jobs::{JobId, JobKind};
use melodee_domain::membership::{DiscNumber, TrackNumber};
use melodee_domain::public_id::PublicId;
use melodee_domain::release::{ReleaseClassification, ReleaseKind, ReleaseYear};
use melodee_domain::reporting::{OperationId, SourceGeneration, Timestamp};
use melodee_domain::text::{DisplayText, search_key};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::types::Uuid;
use sqlx::{AssertSqlSafe, PgPool, Row};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TestDb {
    name: String,
    admin: PgPool,
    pool: PgPool,
}

impl TestDb {
    async fn create() -> Self {
        let base = std::env::var("MELODEE_TEST_DATABASE_URL").expect(
            "MELODEE_TEST_DATABASE_URL must point at a disposable PostgreSQL database \
             (run `make test-database` or `scripts/dev-db.sh run --test ingest`)",
        );
        let options: PgConnectOptions = base
            .parse()
            .expect("MELODEE_TEST_DATABASE_URL must be a PostgreSQL connection string");
        let base_name = options.get_database().unwrap_or_default().to_owned();
        assert!(
            base_name.starts_with("melodee_test"),
            "refusing to use database {base_name:?}: the disposable test fence requires a name \
             starting with `melodee_test`"
        );
        let unique = format!(
            "{}_{}_{}",
            base_name,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let admin_options = options.clone().database("postgres");
        let admin = PgPoolOptions::new()
            .max_connections(2)
            .connect_with(admin_options)
            .await
            .expect("connect to the harness database");
        sqlx::query(AssertSqlSafe(format!("CREATE DATABASE \"{unique}\"")))
            .execute(&admin)
            .await
            .expect("create isolated test database");
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect_with(options.database(&unique))
            .await
            .expect("connect to isolated test database");
        Database::from_pool(pool.clone())
            .apply_migrations()
            .await
            .expect("apply migrations");
        Self {
            name: unique,
            admin,
            pool,
        }
    }

    async fn cleanup(self) {
        self.pool.close().await;
        let drop = format!("DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)", self.name);
        let mut last_error = None;
        for attempt in 0..3 {
            match sqlx::query(AssertSqlSafe(drop.clone()))
                .execute(&self.admin)
                .await
            {
                Ok(_) => {
                    last_error = None;
                    break;
                }
                Err(error) => {
                    last_error = Some(error);
                    if attempt < 2 {
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    }
                }
            }
        }
        if let Some(error) = last_error {
            panic!("drop isolated test database: {error}");
        }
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
            "melodee-ingest-{tag}-{}-{}",
            std::process::id(),
            PublicId::<melodee_domain::kind::StorageVolume>::generate()
        ));
        let _ = std::fs::remove_dir_all(&root);
        // The inbound root is the sibling of the volume root (ADR-0047): the
        // volume lives in <root>/library and the drop tree in <root>/inbound.
        std::fs::create_dir_all(root.join("library")).expect("fixture root");
        let volume =
            Volume::initialise(root.join("library"), PublicId::generate()).expect("volume");
        let volume_id = match storage_store::register_volume(
            &db.pool,
            &NewVolume {
                public_id: volume.public_id(),
                name: "ingest-test",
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

    fn tone(&self, name: &str, frequency: u32, seconds: u32) -> PathBuf {
        let path = self.root.join(name);
        let target = path.to_string_lossy().to_string();
        let source = format!("sine=frequency={frequency}:duration={seconds}:sample_rate=44100");
        let status = Command::new("ffmpeg")
            .args([
                "-v", "error", "-y", "-f", "lavfi", "-i", &source, "-ac", "2", &target,
            ])
            .status()
            .expect("ffmpeg must be installed for the ingest suite");
        assert!(status.success(), "ffmpeg failed generating {name}");
        path
    }

    /// Write a minimal valid DSF (DSD64, stereo, block-aligned) fixture.
    ///
    /// The installed `FFmpeg` is not guaranteed to contain a DSD encoder or the
    /// DSF muxer, so the fixture is assembled from the documented DSF header and
    /// 4096-byte-per-channel block layout instead of generated by transcoding.
    fn dsf(&self, name: &str, blocks: usize) -> PathBuf {
        const SAMPLING_RATE_HZ: u32 = 2_822_400;
        const CHANNELS: u32 = 2;
        const BLOCK_BYTES: u32 = 4_096;
        let block_bytes = BLOCK_BYTES as usize;
        let mut data = Vec::with_capacity(blocks * block_bytes * CHANNELS as usize);
        for _ in 0..blocks {
            data.extend(std::iter::repeat_n(0xAA_u8, block_bytes));
            data.extend(std::iter::repeat_n(0x00_u8, block_bytes));
        }
        let data_chunk_size = 12 + u64::try_from(data.len()).expect("data size");
        let total_size = 28 + 52 + data_chunk_size;
        let sample_count = u64::try_from(blocks * block_bytes * 8).expect("sample count");

        let mut bytes = Vec::with_capacity(usize::try_from(total_size).expect("total size"));
        bytes.extend_from_slice(b"DSD ");
        bytes.extend_from_slice(&28_u64.to_le_bytes());
        bytes.extend_from_slice(&total_size.to_le_bytes());
        bytes.extend_from_slice(&0_u64.to_le_bytes());
        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&52_u64.to_le_bytes());
        bytes.extend_from_slice(&1_u32.to_le_bytes()); // format version
        bytes.extend_from_slice(&0_u32.to_le_bytes()); // raw DSD
        bytes.extend_from_slice(&2_u32.to_le_bytes()); // stereo channel type
        bytes.extend_from_slice(&CHANNELS.to_le_bytes());
        bytes.extend_from_slice(&SAMPLING_RATE_HZ.to_le_bytes());
        bytes.extend_from_slice(&1_u32.to_le_bytes()); // one bit per sample
        bytes.extend_from_slice(&sample_count.to_le_bytes());
        bytes.extend_from_slice(&BLOCK_BYTES.to_le_bytes());
        bytes.extend_from_slice(&0_u32.to_le_bytes()); // reserved
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_chunk_size.to_le_bytes());
        bytes.extend_from_slice(&data);

        let path = self.root.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("dsf parent");
        }
        std::fs::write(&path, bytes).expect("write dsf fixture");
        path
    }

    /// Generate an MP3 carrying embedded ID3 tags (tag evidence for MQS-06).
    fn tagged_mp3(directory: &Path, name: &str, frequency: u32, tags: &[(&str, &str)]) -> PathBuf {
        std::fs::create_dir_all(directory).expect("tag directory");
        let path = directory.join(name);
        let target = path.to_string_lossy().to_string();
        let source = format!("sine=frequency={frequency}:duration=1:sample_rate=44100");
        let mut command = Command::new("ffmpeg");
        command.args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            &source,
            "-ac",
            "2",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "192k",
        ]);
        for (key, value) in tags {
            command.args(["-metadata", &format!("{key}={value}")]);
        }
        let status = command
            .arg(&target)
            .status()
            .expect("ffmpeg must be installed for the ingest suite");
        assert!(status.success(), "ffmpeg failed generating tagged {name}");
        path
    }
}

impl Drop for Space {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn current_timestamp() -> Timestamp {
    Timestamp::from_millis(
        u64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_millis(),
        )
        .expect("millis"),
    )
}

fn year(value: u16) -> ReleaseYear {
    ReleaseYear::year_only(value, 2026).expect("valid year")
}

fn position(value: u16) -> TrackNumber {
    TrackNumber::new(value).expect("valid position")
}

fn credit(name: &str) -> CreditLine {
    CreditLine {
        billing: name.to_owned(),
        role: CreditRole::PrimaryArtist,
        kind: ArtistKind::Group,
    }
}

fn track(
    source: &Path,
    title: &str,
    number: u16,
    artists: &[&str],
    is_addition: bool,
) -> TrackInput {
    TrackInput {
        source: source.to_path_buf(),
        source_identity: None,
        title: title.to_owned(),
        disc: DiscNumber::single(),
        position: position(number),
        credits: artists.iter().map(|name| credit(name)).collect(),
        is_addition,
        display_title: None,
        source_edition: None,
        segment: None,
    }
}

fn release(
    operation: OperationId,
    title: &str,
    kind: ReleaseKind,
    classification: ReleaseClassification,
    main_artist: MainArtistInput,
    release_year: u16,
    tracks: Vec<TrackInput>,
) -> ReleaseInput {
    ReleaseInput {
        operation,
        generation: SourceGeneration::first(),
        source_namespace: "suite".to_owned(),
        title: title.to_owned(),
        kind,
        classification,
        main_artist,
        year: year(release_year),
        source_root: tracks
            .first()
            .expect("track")
            .source
            .parent()
            .expect("source parent")
            .to_path_buf(),
        tracks,
    }
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end conflict/review scenario
async fn exact_bytes_with_conflicting_semantics_review_then_share_bytes_as_distinct_tracks() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "exact-conflict").await;
    let workspace = WorkDir::create("exact-conflict").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let tone = Space::tagged_mp3(&space.root, "shared.mp3", 440, &[]);

    let first_operation = OperationId::generate();
    let first = release(
        first_operation,
        "First Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&tone, "Shared Recording", 1, &["Artist One"], false)],
    );
    let first_report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &first,
        &workspace,
        now,
    )
    .await
    .expect("first ingest");
    assert_eq!(first_report.effects.tracks_created, 1);

    // Same verified bytes, different primary Artist: the digest must not silently
    // attach this observation to the first Track.
    let second_operation = OperationId::generate();
    let second = release(
        second_operation,
        "Second Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist Two".to_owned(),
            kind: ArtistKind::Group,
        },
        2002,
        vec![track(&tone, "Shared Recording", 1, &["Artist Two"], false)],
    );
    let conflict = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &second,
        &workspace,
        now,
    )
    .await
    .expect("conflicting ingest");
    assert_eq!(conflict.reviews.len(), 1, "conflict enters review");
    assert_eq!(
        conflict.reviews[0].reason, "ingest.identity_conflict",
        "conflict is explicit, not an unrelated review"
    );
    assert_eq!(conflict.effects.memberships_added, 0);
    assert_eq!(conflict.effects.tracks_created, 0);

    // An operator resolves the review, explicitly accepting a distinct Track that
    // references the same verified bytes.
    let open = review_store::open_reviews(&db.pool, second_operation)
        .await
        .expect("open reviews");
    assert_eq!(open.len(), 1);
    review_store::resolve_review(
        &db.pool,
        open[0].id,
        "resolved",
        "distinct recording; share the verified object",
    )
    .await
    .expect("resolve review");

    let approved = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &second,
        &workspace,
        now,
    )
    .await
    .expect("reviewed distinct ingest");
    assert_eq!(approved.effects.tracks_created, 1);
    assert_eq!(approved.effects.assets_created, 1);
    assert_eq!(approved.effects.memberships_added, 1);
    assert_eq!(approved.reviews.len(), 0);

    // Both canonical Tracks now reference the same physical digest with their own
    // asset association and membership.
    let digest = first_report
        .tracks
        .first()
        .and_then(|track| track.digest.as_deref())
        .expect("published digest")
        .to_owned();
    let owners = catalog::digest_owners(&db.pool, "sha256", &digest)
        .await
        .expect("digest owners");
    assert_eq!(owners.len(), 2, "distinct Tracks share verified bytes");
    let first_track = first_report.tracks[0].track.as_ref().expect("track one");
    let second_track = approved.tracks[0].track.as_ref().expect("track two");
    assert_ne!(first_track.id, second_track.id);
    assert!(owners.iter().any(|owner| owner.track == first_track.id));
    assert!(owners.iter().any(|owner| owner.track == second_track.id));

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn occupied_membership_slot_with_a_different_title_variant_auto_resolves_as_addition() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "slot-variant").await;
    let workspace = WorkDir::create("slot-variant").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let incumbent_file = Space::tagged_mp3(&space.root, "incumbent.mp3", 440, &[]);
    let variant_file = Space::tagged_mp3(&space.root, "variant.mp3", 880, &[]);

    let first_operation = OperationId::generate();
    let first = release(
        first_operation,
        "Shared Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(
            &incumbent_file,
            "Alpha Song",
            1,
            &["Artist One"],
            false,
        )],
    );
    let first_report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &first,
        &workspace,
        now,
    )
    .await
    .expect("first ingest");
    assert_eq!(first_report.effects.memberships_added, 1);

    // ADR-0056: the truncated title is a different canonical identity. At the
    // occupied slot it is a genuinely new song, so it appends at the end of the
    // release and publishes instead of entering the ADR-0052 review queue.
    let second_operation = OperationId::generate();
    let second = release(
        second_operation,
        "Shared Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&variant_file, "Alpha", 1, &["Artist One"], false)],
    );
    let conflict = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &second,
        &workspace,
        now,
    )
    .await
    .expect("auto-resolved ingest");
    assert!(
        conflict.reviews.is_empty(),
        "ADR-0056 auto-resolves an unambiguous variant conflict: {:?}",
        conflict.reviews
    );
    assert_eq!(conflict.effects.tracks_created, 1);
    assert_eq!(conflict.effects.memberships_added, 1);
    assert_eq!(conflict.tracks.len(), 1);
    assert_eq!(conflict.tracks[0].action, TrackAction::Published);
    assert_eq!(conflict.tracks[0].title, "Alpha");

    let release_key = first_report.release.as_ref().expect("release").id.raw();
    let memberships: Vec<(i16, i16, String, bool)> = sqlx::query_as(
        "SELECT mbr.disc_number, mbr.position, t.title, mbr.is_addition \
         FROM release_membership mbr JOIN track t ON t.id = mbr.track_id \
         WHERE mbr.release_id = $1 ORDER BY mbr.disc_number, mbr.position",
    )
    .bind(release_key)
    .fetch_all(&db.pool)
    .await
    .expect("memberships");
    assert_eq!(
        memberships,
        vec![
            (1, 1, "Alpha Song".to_owned(), false),
            (1, 2, "Alpha".to_owned(), true),
        ],
        "the incumbent stays at its slot and the variant appends as an addition"
    );

    let open = review_store::open_reviews(&db.pool, second_operation)
        .await
        .expect("open reviews");
    assert!(
        open.is_empty(),
        "an auto-resolved conflict leaves no review"
    );

    // Re-ingesting the same source is idempotent: no duplicate track or
    // membership is created.
    let repeated = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &second,
        &workspace,
        now,
    )
    .await
    .expect("repeated ingest");
    assert_eq!(repeated.reviews.len(), 0);
    assert_eq!(repeated.effects.tracks_created, 0);
    assert_eq!(repeated.effects.memberships_added, 0);

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn original_reissue_delta_and_virtual_release_are_canonical_and_idempotent() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "canonical").await;
    let workspace = WorkDir::create("canonical").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);

    let tone_a = space.tone("a.wav", 440, 2);
    let tone_b = space.tone("b.wav", 550, 2);
    let tone_c = space.tone("c.wav", 660, 2);

    let original = release(
        OperationId::generate(),
        "Canonical Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Album Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![
            track(&tone_a, "First Song", 1, &["Album Artist"], false),
            track(&tone_b, "Second Song", 2, &["Album Artist"], false),
            track(&tone_c, "Third Song", 3, &["Album Artist"], false),
        ],
    );
    let first = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &original,
        &workspace,
        now,
    )
    .await
    .expect("original ingest");
    let canonical = first.release.clone().expect("canonical release");
    assert_eq!(first.tracks.len(), 3);
    assert!(
        first
            .tracks
            .iter()
            .all(|track| track.action == TrackAction::Published)
    );
    assert_eq!(first.effects.tracks_created, 3);
    assert_eq!(first.effects.assets_created, 3);
    assert_eq!(first.effects.memberships_added, 3);
    assert_eq!(first.effects.releases_created, 1);
    assert_eq!(first.effects.artists_created, 1);
    assert_eq!(first.reviews.len(), 0, "no review cases for admitted input");

    // Reimport: exact bytes are reused; no new identity, asset or membership.
    let reimport = release(
        OperationId::generate(),
        "Canonical Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Album Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![
            track(&tone_a, "First Song", 1, &["Album Artist"], false),
            track(&tone_b, "Second Song", 2, &["Album Artist"], false),
            track(&tone_c, "Third Song", 3, &["Album Artist"], false),
        ],
    );
    let second = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &reimport,
        &workspace,
        now,
    )
    .await
    .expect("reimport");
    assert_eq!(second.effects.tracks_created, 0);
    assert_eq!(second.effects.assets_created, 0);
    assert_eq!(second.effects.memberships_added, 0);
    assert_eq!(second.effects.tracks_reused, 3);
    assert_eq!(second.effects.assets_reused, 3);
    assert_eq!(
        second.outcome.terminal,
        melodee_domain::reporting::TerminalOutcome::EquivalentReused
    );
    assert_eq!(
        second.release.expect("reused release").id,
        canonical.id,
        "reimport resolves the same canonical Release"
    );

    // Reissue: equivalent originals plus two studio additions. The canonical
    // original year is preserved and the existing Tracks/memberships are reused.
    let tone_d = space.tone("d.wav", 770, 2);
    let tone_e = space.tone("e.wav", 880, 2);
    let reissue = release(
        OperationId::generate(),
        "Canonical Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Album Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        2010,
        vec![
            track(&tone_a, "First Song", 1, &["Album Artist"], false),
            track(&tone_b, "Second Song", 2, &["Album Artist"], false),
            track(&tone_c, "Third Song", 3, &["Album Artist"], false),
            track(&tone_d, "Delta One", 4, &["Album Artist"], true),
            track(&tone_e, "Delta Two", 5, &["Album Artist"], true),
        ],
    );
    let third = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &reissue,
        &workspace,
        now,
    )
    .await
    .expect("reissue");
    let reissued = third.release.clone().expect("reissue release");
    assert_eq!(
        reissued.id, canonical.id,
        "reissue is the same canonical Release"
    );
    assert_eq!(
        reissued.original_year, 2001,
        "reissue year never replaces the original"
    );
    assert_eq!(third.effects.releases_created, 0);
    assert_eq!(third.effects.tracks_created, 2);
    assert_eq!(third.effects.tracks_reused, 3);
    assert_eq!(third.effects.assets_created, 2);
    assert_eq!(third.effects.assets_reused, 3);
    assert_eq!(third.effects.memberships_added, 2);
    assert_eq!(
        third.outcome.terminal,
        melodee_domain::reporting::TerminalOutcome::NewPublication
    );

    // Virtual Release: five owned Tracks plus two exclusives, with the reserved
    // Various Artists identity. No audio is copied per membership.
    let exclusive_one = space.tone("virt1.wav", 330, 2);
    let exclusive_two = space.tone("virt2.wav", 392, 2);
    let virtual_release = release(
        OperationId::generate(),
        "Canonical Anthology",
        ReleaseKind::Virtual,
        ReleaseClassification::Compilation,
        MainArtistInput::VariousArtists,
        2005,
        vec![
            track(&tone_a, "First Song", 1, &["Album Artist"], false),
            track(&tone_b, "Second Song", 2, &["Album Artist"], false),
            track(&tone_c, "Third Song", 3, &["Album Artist"], false),
            track(&tone_d, "Delta One", 4, &["Album Artist"], false),
            track(&tone_e, "Delta Two", 5, &["Album Artist"], false),
            track(&exclusive_one, "Exclusive One", 6, &["Other Artist"], false),
            track(&exclusive_two, "Exclusive Two", 7, &["Other Artist"], false),
        ],
    );
    let virtual_report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &virtual_release,
        &workspace,
        now,
    )
    .await
    .expect("virtual release");
    let virtual_ref = virtual_report.release.clone().expect("virtual release");
    assert_eq!(virtual_report.effects.memberships_added, 7);
    assert_eq!(virtual_report.effects.tracks_reused, 5);
    assert_eq!(virtual_report.effects.tracks_created, 2);
    assert_eq!(virtual_report.effects.assets_reused, 5);
    assert_eq!(virtual_report.effects.assets_created, 2);
    assert_eq!(
        virtual_report.tracks.len(),
        7,
        "every membership has its own committed occurrence"
    );

    let membership_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM release_membership WHERE release_id = $1")
            .bind(virtual_ref.id.raw())
            .fetch_one(&db.pool)
            .await
            .expect("memberships");
    assert_eq!(membership_count, 7);
    let distinct_tracks: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT track_id) FROM release_membership WHERE release_id = $1",
    )
    .bind(virtual_ref.id.raw())
    .fetch_one(&db.pool)
    .await
    .expect("distinct tracks");
    assert_eq!(distinct_tracks, 7);

    // The canonical original Release still has exactly its original Tracks plus
    // the accepted delta, and the Virtual Release did not duplicate audio.
    let asset_count: i64 = sqlx::query_scalar("SELECT count(*) FROM media_asset")
        .fetch_one(&db.pool)
        .await
        .expect("assets");
    assert_eq!(
        asset_count, 7,
        "five original/delta assets plus two exclusives"
    );
    let canonical_memberships: i64 =
        sqlx::query_scalar("SELECT count(*) FROM release_membership WHERE release_id = $1")
            .bind(canonical.id.raw())
            .fetch_one(&db.pool)
            .await
            .expect("canonical memberships");
    assert_eq!(canonical_memberships, 5);

    let main_artist: String = sqlx::query_scalar(
        "SELECT a.display_name FROM release r JOIN artist a ON a.id = r.main_artist_id \
         WHERE r.id = $1",
    )
    .bind(virtual_ref.id.raw())
    .fetch_one(&db.pool)
    .await
    .expect("main artist");
    assert_eq!(main_artist, "Various Artists");

    db.cleanup().await;
}

#[tokio::test]
async fn required_field_failure_is_retained_for_review_without_fabrication() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "review").await;
    let workspace = WorkDir::create("review").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let tone = space.tone("review.wav", 440, 2);

    let input = release(
        OperationId::generate(),
        "Review Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Review Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&tone, "", 1, &["Review Artist"], false)],
    );
    let operation = input.operation;
    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        now,
    )
    .await
    .expect("review ingest");
    assert_eq!(
        report.outcome.terminal,
        melodee_domain::reporting::TerminalOutcome::ReviewRequired
    );
    assert_eq!(report.tracks[0].action, TrackAction::Review);
    assert!(report.release.is_none(), "no empty Release is fabricated");
    assert!(report.effects.is_empty());

    let open = review_store::open_reviews(&db.pool, operation)
        .await
        .expect("open reviews");
    assert_eq!(open.len(), 1);
    assert!(
        open[0].missing_fields.contains(&"track_title".to_owned()),
        "{:?}",
        open[0].missing_fields
    );

    let tracks: i64 = sqlx::query_scalar("SELECT count(*) FROM track")
        .fetch_one(&db.pool)
        .await
        .expect("tracks");
    assert_eq!(tracks, 0);
    let releases: i64 = sqlx::query_scalar("SELECT count(*) FROM release")
        .fetch_one(&db.pool)
        .await
        .expect("releases");
    assert_eq!(releases, 0);
    let assets: i64 = sqlx::query_scalar("SELECT count(*) FROM media_asset")
        .fetch_one(&db.pool)
        .await
        .expect("assets");
    assert_eq!(assets, 0);

    // A retry of the same operation generation replays the review instead of
    // opening a duplicate case.
    let replay = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        now,
    )
    .await
    .expect("review replay");
    assert_eq!(replay.reviews.len(), 1);
    let open_again = review_store::open_reviews(&db.pool, operation)
        .await
        .expect("open reviews");
    assert_eq!(open_again.len(), 1, "review cases are idempotent");

    db.cleanup().await;
}

#[tokio::test]
async fn same_title_with_a_different_performance_artist_is_a_new_track() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "homonym").await;
    let workspace = WorkDir::create("homonym").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let one = space.tone("one.wav", 440, 2);
    let two = space.tone("two.wav", 550, 2);

    for (artist, source) in [("Artist One", &one), ("Artist Two", &two)] {
        let input = release(
            OperationId::generate(),
            "Split Album",
            ReleaseKind::Real,
            ReleaseClassification::Studio,
            MainArtistInput::Billing {
                name: artist.to_owned(),
                kind: ArtistKind::Group,
            },
            2001,
            vec![track(source, "Shared Title", 1, &[artist], false)],
        );
        pipeline::ingest_release(
            &db.pool,
            &space.volume,
            space.volume_id,
            space.volume.owner_epoch(),
            &input,
            &workspace,
            now,
        )
        .await
        .expect("ingest");
    }
    let tracks: i64 = sqlx::query_scalar("SELECT count(*) FROM track")
        .fetch_one(&db.pool)
        .await
        .expect("tracks");
    assert_eq!(
        tracks, 2,
        "title equality alone never merges different Artists"
    );

    db.cleanup().await;
}

#[tokio::test]
async fn concurrent_imports_converge_on_one_identity() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "concurrent").await;
    // Production ingest jobs each own a private scratch workspace (see
    // job_handlers.rs); sharing one across concurrent ingests would let the
    // two normalization passes clobber the same scratch file.
    let left_workspace = WorkDir::create("concurrent-left").expect("left workspace");
    let right_workspace = WorkDir::create("concurrent-right").expect("right workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let tone = space.tone("same.wav", 440, 2);

    let make = || {
        release(
            OperationId::generate(),
            "Concurrent Album",
            ReleaseKind::Real,
            ReleaseClassification::Studio,
            MainArtistInput::Billing {
                name: "Concurrent Artist".to_owned(),
                kind: ArtistKind::Group,
            },
            2001,
            vec![track(
                &tone,
                "Concurrent Song",
                1,
                &["Concurrent Artist"],
                false,
            )],
        )
    };
    let first = make();
    let second = make();
    let (left, right) = tokio::join!(
        pipeline::ingest_release(
            &db.pool,
            &space.volume,
            space.volume_id,
            space.volume.owner_epoch(),
            &first,
            &left_workspace,
            now,
        ),
        pipeline::ingest_release(
            &db.pool,
            &space.volume,
            space.volume_id,
            space.volume.owner_epoch(),
            &second,
            &right_workspace,
            now,
        )
    );
    left.expect("left ingest");
    right.expect("right ingest");

    for (table, query) in [
        ("track", "SELECT count(*) FROM track"),
        ("release", "SELECT count(*) FROM release"),
        ("media_asset", "SELECT count(*) FROM media_asset"),
        (
            "release_membership",
            "SELECT count(*) FROM release_membership",
        ),
    ] {
        let count: i64 = sqlx::query_scalar(query)
            .fetch_one(&db.pool)
            .await
            .expect("count");
        assert_eq!(count, 1, "{table} must converge to one row");
    }

    db.cleanup().await;
}

#[tokio::test]
async fn published_audio_records_fingerprint_evidence_outside_the_database() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "fingerprint").await;
    let workspace = WorkDir::create("fingerprint").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let tone = space.tone("long.wav", 440, 10);

    let input = release(
        OperationId::generate(),
        "Fingerprint Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Fingerprint Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&tone, "Long Song", 1, &["Fingerprint Artist"], false)],
    );
    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        now,
    )
    .await
    .expect("fingerprint ingest");
    let asset = report.tracks[0].asset_id.expect("published asset");

    let evidence = fingerprint_store::fingerprint_for_asset(&db.pool, asset)
        .await
        .expect("read evidence")
        .expect("fingerprint evidence recorded");
    assert_eq!(evidence.algorithm, "chromaprint");
    assert_ne!(evidence.algorithm_version, "");
    assert!(evidence.payload_byte_size > 0);
    assert!(
        evidence
            .payload_relative_path
            .starts_with("objects/aux/fingerprint/")
    );
    let path = space
        .volume
        .object_path(&evidence.payload_relative_path)
        .expect("payload path");
    let payload = std::fs::read_to_string(&path).expect("read payload");
    assert_eq!(
        payload.len(),
        usize::try_from(evidence.payload_byte_size).expect("size")
    );

    // The evidence row is scalar/reference data only; the payload lives on disk.
    let columns: Vec<(String, String)> = sqlx::query_as(
        "SELECT column_name, data_type FROM information_schema.columns \
         WHERE table_name = 'media_fingerprint' ORDER BY ordinal_position",
    )
    .fetch_all(&db.pool)
    .await
    .expect("columns");
    assert!(
        columns.iter().all(|(_, data_type)| data_type != "bytea"),
        "{columns:?}"
    );

    db.cleanup().await;
}

#[tokio::test]
async fn pipeline_outcome_commits_one_capture_effect() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "capture").await;
    let workspace = WorkDir::create("capture").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let tone = space.tone("capture.wav", 440, 2);

    let input = release(
        OperationId::generate(),
        "Capture Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Capture Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&tone, "Captured Song", 1, &["Capture Artist"], false)],
    );
    melodee_api::store::jobs::enqueue(
        &db.pool,
        melodee_domain::jobs::JobId::generate(),
        melodee_domain::jobs::JobKind::Probe,
        5,
        &[melodee_domain::jobs::ResourceClass::Subprocess],
        Timestamp::from_millis(0),
    )
    .await
    .expect("enqueue");
    let capture = melodee_api::ingest::CaptureContext {
        operation: input.operation,
        generation: input.generation,
        policy_revision: 1,
        registry_version: 1,
    };
    let started = melodee_api::ingest::begin(&db.pool, "worker", capture, now, 30_000)
        .await
        .expect("begin")
        .expect("claimed");
    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        now,
    )
    .await
    .expect("ingest");
    assert!(matches!(
        melodee_api::ingest::complete_success(&db.pool, &started, &report.outcome, now)
            .await
            .expect("commit capture"),
        RecordOutcome::Recorded(_)
    ));
    assert!(matches!(
        melodee_api::ingest::complete_success(&db.pool, &started, &report.outcome, now)
            .await
            .expect("replay"),
        RecordOutcome::AlreadyRecorded(_)
    ));
    let effects: i64 = sqlx::query_scalar("SELECT count(*) FROM ingestion_effect")
        .fetch_one(&db.pool)
        .await
        .expect("effects");
    assert_eq!(effects, 1);
    let state: String = sqlx::query_scalar("SELECT state FROM job WHERE id = $1")
        .bind(started.job_id)
        .fetch_one(&db.pool)
        .await
        .expect("state");
    assert_eq!(state, "succeeded");

    db.cleanup().await;
}

#[tokio::test]
async fn tagged_directory_discovery_feeds_the_ingestion_pipeline() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "tagged").await;
    let workspace = WorkDir::create("tagged").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let directory = space.root.join("Tagged Release");
    let first = Space::tagged_mp3(
        &directory,
        "01 First Tagged.mp3",
        440,
        &[
            ("title", "First Tagged"),
            ("artist", "Tag Artist"),
            ("album", "Tagged Album"),
            ("album_artist", "Tag Album Artist"),
            ("track", "1/2"),
            ("date", "2011"),
        ],
    );
    Space::tagged_mp3(
        &directory,
        "02 Second Tagged.mp3",
        550,
        &[
            ("title", "Second Tagged"),
            ("artist", "Tag Artist"),
            ("album", "Tagged Album"),
            ("album_artist", "Tag Album Artist"),
            ("track", "2/2"),
            ("date", "2011"),
        ],
    );

    let discovered = source::describe(&directory).expect("describe tagged directory");
    assert_eq!(discovered.title.as_deref(), Some("Tagged Album"));
    assert_eq!(discovered.main_artist.as_deref(), Some("Tag Album Artist"));
    assert_eq!(discovered.year, Some(2011));
    assert_eq!(discovered.tracks.len(), 2);
    assert_eq!(discovered.tracks[0].title.as_deref(), Some("First Tagged"));
    assert_eq!(discovered.tracks[0].position, Some(position(1)));
    assert_eq!(discovered.tracks[1].position, Some(position(2)));
    assert!(discovered.tracks[0].evidence.contains(&"tags"));
    assert!(discovered.tracks[0].evidence.contains(&"filename"));
    assert_eq!(discovered.conflicts.len(), 0, "{:?}", discovered.conflicts);

    let input = discovered
        .to_release_input(
            OperationId::generate(),
            SourceGeneration::first(),
            "tagged",
            2026,
            ArtistKind::Group,
            ArtistKind::Group,
        )
        .expect("complete source");
    assert_eq!(input.tracks.len(), 2);
    assert_eq!(input.tracks[0].source, first);

    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        now,
    )
    .await
    .expect("ingest tagged source");
    assert_eq!(report.tracks.len(), 2);
    assert!(
        report
            .tracks
            .iter()
            .all(|track| track.action == TrackAction::Published)
    );
    assert_eq!(report.effects.tracks_created, 2);
    assert_eq!(report.effects.releases_created, 1);
    assert_eq!(report.effects.memberships_added, 2);

    db.cleanup().await;
}

#[tokio::test]
async fn contradictory_sidecar_evidence_is_reviewed_not_guessed() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "contradiction").await;
    let directory = space.root.join("Contradiction Release");
    Space::tagged_mp3(
        &directory,
        "01 Tagged Song.mp3",
        440,
        &[
            ("title", "Tagged Song"),
            ("artist", "Tag Artist"),
            ("album", "Tagged Album"),
            ("album_artist", "Tag Album Artist"),
            ("track", "1/1"),
            ("date", "2011"),
        ],
    );
    std::fs::write(
        directory.join("album.cue"),
        "REM DATE 1999\nPERFORMER \"Cue Artist\"\nTITLE \"Cue Album\"\n\
         FILE \"01 Tagged Song.mp3\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"Cue Song\"\n",
    )
    .expect("cue");

    let discovered = source::describe(&directory).expect("describe contradiction");
    assert_eq!(discovered.title.as_deref(), Some("Cue Album"));
    assert_eq!(discovered.year, Some(1999));
    assert!(
        discovered.conflicts.contains(&"release_title"),
        "{:?}",
        discovered.conflicts
    );
    assert!(
        discovered.tracks[0].conflicts.contains(&"track_title"),
        "{:?}",
        discovered.tracks[0].conflicts
    );

    let error = discovered
        .to_release_input(
            OperationId::generate(),
            SourceGeneration::first(),
            "contradiction",
            2026,
            ArtistKind::Group,
            ArtistKind::Group,
        )
        .expect_err("contradictory required fields must not be guessed");
    match error {
        source::SourceError::Incomplete { missing } => {
            assert!(missing.contains(&"track_title"), "{missing:?}");
            assert!(missing.contains(&"release_year"), "{missing:?}");
        }
        other => panic!("expected incomplete source, got {other:?}"),
    }

    db.cleanup().await;
}

#[tokio::test]
async fn featured_billing_creates_distinct_artists_and_preserves_the_billing() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "billing").await;
    let workspace = WorkDir::create("billing").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let directory = space.root.join("Duets Release");
    Space::tagged_mp3(
        &directory,
        "01 The Duet.mp3",
        440,
        &[
            ("title", "The Duet"),
            ("artist", "Elton John ft. Dua Lipa"),
            ("album", "Duets"),
            ("album_artist", "Elton John"),
            ("track", "1/1"),
            ("date", "2020"),
        ],
    );
    let discovered = source::describe(&directory).expect("describe");
    let input = discovered
        .to_release_input(
            OperationId::generate(),
            SourceGeneration::first(),
            "billing",
            2026,
            ArtistKind::Person,
            ArtistKind::Person,
        )
        .expect("complete source");
    pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        now,
    )
    .await
    .expect("billing ingest");

    let rows: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT a.display_name, c.role, c.billing_text \
         FROM track_artist_credit c JOIN artist a ON a.id = c.artist_id \
         ORDER BY c.role, c.position",
    )
    .fetch_all(&db.pool)
    .await
    .expect("credits");
    assert_eq!(rows.len(), 2, "primary and featured are separate credits");
    assert!(
        rows.iter()
            .any(|(name, role, _)| name == "Elton John" && role == "primary_artist")
    );
    assert!(
        rows.iter()
            .any(|(name, role, _)| name == "Dua Lipa" && role == "featured_artist")
    );
    assert!(
        rows.iter()
            .all(|(_, _, billing)| billing.as_deref() == Some("Elton John ft. Dua Lipa")),
        "the source billing is preserved on both relationships"
    );
    let composite: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artist WHERE display_name = 'Elton John ft. Dua Lipa'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("composite count");
    assert_eq!(composite, 0, "no composite Artist is fabricated");

    db.cleanup().await;
}

#[tokio::test]
async fn ingestion_observes_cancellation_at_a_safe_boundary() {
    use melodee_api::ingest::pipeline::IngestError;

    let db = TestDb::create().await;
    let space = Space::create(&db, "cancel").await;
    let workspace = WorkDir::create("cancel").expect("workspace");
    let tone = space.tone("cancel.wav", 440, 1);
    let input = release(
        OperationId::generate(),
        "Cancelled Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Cancel Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        2024,
        vec![track(&tone, "Cancelled Song", 1, &["Cancel Artist"], false)],
    );
    let cancel = melodee_api::cancel::CancellationToken::new();
    cancel.cancel();
    let error = pipeline::ingest_release_with_cancel(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        Timestamp::from_millis(1_700_000_000_000),
        cancel,
    )
    .await
    .expect_err("must cancel");
    assert!(matches!(error, IngestError::Cancelled));
    let releases: i64 = sqlx::query_scalar("SELECT count(*) FROM release")
        .fetch_one(&db.pool)
        .await
        .expect("releases");
    assert_eq!(releases, 0, "cancellation must not publish a Release");

    db.cleanup().await;
}

#[tokio::test]
async fn completeness_report_lists_releases_short_of_observed_source() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "completeness").await;
    let workspace = WorkDir::create("completeness").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let file = Space::tagged_mp3(&space.root, "one.mp3", 440, &[]);

    let operation = OperationId::generate();
    let input = release(
        operation,
        "Short Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&file, "Only Track", 1, &["Artist One"], false)],
    );
    pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        now,
    )
    .await
    .expect("ingest");

    // ADR-0053: the run persisted its observed count, linked to the release.
    let observation: (i32, bool) = sqlx::query_as(
        "SELECT observed_track_count, release_id IS NOT NULL FROM source_observation",
    )
    .fetch_one(&db.pool)
    .await
    .expect("observation row");
    assert_eq!(observation.0, 1);
    assert!(observation.1);

    // A release whose committed memberships match the observation is not listed.
    let listed = reports_store::completeness_page(&db.pool, None, 100)
        .await
        .expect("page");
    assert!(listed.is_empty(), "a complete release is not incomplete");

    // A source that intended more tracks than were committed is listed.
    sqlx::query("UPDATE source_observation SET observed_track_count = 3")
        .execute(&db.pool)
        .await
        .expect("widen observation");
    let listed = reports_store::completeness_page(&db.pool, None, 100)
        .await
        .expect("page");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].committed, 1);
    assert_eq!(listed[0].missing, 2);

    db.cleanup().await;
}

#[tokio::test]
async fn corrupt_and_empty_sources_are_deleted_as_junk_without_partial_release() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "resilience").await;
    let workspace = WorkDir::create("resilience").expect("workspace");
    let empty = space.volume.root().join("empty.mp3");
    std::fs::write(&empty, b"").expect("empty file");
    let missing = space.volume.root().join("missing.mp3");
    let corrupt = space.volume.root().join("corrupt.mp3");
    std::fs::write(&corrupt, b"not audio at all").expect("corrupt file");
    let input = release(
        OperationId::generate(),
        "Resilience Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Resilience Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        2024,
        vec![
            track(&empty, "Empty", 1, &["Resilience Artist"], false),
            track(&missing, "Missing", 2, &["Resilience Artist"], false),
            track(&corrupt, "Corrupt", 3, &["Resilience Artist"], false),
        ],
    );
    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        Timestamp::from_millis(1_700_000_000_000),
    )
    .await
    .expect("pipeline survives invalid sources");
    assert!(
        report.release.is_none(),
        "no partial Release may be published"
    );
    assert!(
        report
            .tracks
            .iter()
            .all(|track| track.action != TrackAction::Published),
        "invalid sources must never publish"
    );
    let releases: i64 = sqlx::query_scalar("SELECT count(*) FROM release")
        .fetch_one(&db.pool)
        .await
        .expect("releases");
    assert_eq!(releases, 0);
    let assets: i64 = sqlx::query_scalar("SELECT count(*) FROM media_asset")
        .fetch_one(&db.pool)
        .await
        .expect("assets");
    assert_eq!(assets, 0);

    // ADR-0078: undecodable and empty sources are junk. They are removed from the
    // drop and never become review cases nobody can resolve.
    assert!(!empty.exists(), "an empty source is junk and is removed");
    assert!(
        !corrupt.exists(),
        "an undecodable source is junk and is removed"
    );
    assert!(
        !missing.exists(),
        "a missing source cannot be deleted and must not be recreated"
    );
    let junk_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM operations_audit WHERE action = 'ingest.junk_source_removed'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("audits");
    assert_eq!(junk_audits, 2, "one audit row per removed junk source");
    let junk_reviews: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ingestion_review WHERE reason_code IN \
         ('audio_invalid', 'media.unsupported', 'media.tool_failed')",
    )
    .fetch_one(&db.pool)
    .await
    .expect("reviews");
    assert_eq!(junk_reviews, 0, "junk never opens a review case");

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one scenario covering default keep and opt-in delete
async fn spoken_word_releases_are_kept_by_default_and_deleted_when_opted_in() {
    // ADR-0079: audiobooks and radio plays never enter the music catalog. The
    // audio is decodable, so this exercises the content-class exclusion rather
    // than the decode failure path.
    let db = TestDb::create().await;
    let space = Space::create(&db, "spoken-word").await;
    let workspace = WorkDir::create("spoken-word").expect("workspace");
    let chapter = space.volume.root().join("chapter-01.mp3");
    // A real decodable MP3: exclusion must happen on content class, after probe.
    let chapter_target = chapter.to_string_lossy().to_string();
    let encoded = Command::new("ffmpeg")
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
            &chapter_target,
        ])
        .status()
        .expect("ffmpeg must be installed for the ingest suite");
    assert!(
        encoded.success(),
        "ffmpeg failed generating the spoken-word fixture"
    );
    let input = release(
        OperationId::generate(),
        "Atomic Habits (Unabridged)",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "James Clear".to_owned(),
            kind: ArtistKind::Person,
        },
        2018,
        vec![track(&chapter, "Chapter One", 1, &["James Clear"], false)],
    );
    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        Timestamp::from_millis(1_700_000_000_000),
    )
    .await
    .expect("pipeline survives an excluded release");
    assert!(report.release.is_none(), "no Release for excluded content");
    assert!(
        report
            .tracks
            .iter()
            .all(|track| track.action != TrackAction::Published),
        "spoken word is never published"
    );
    let assets: i64 = sqlx::query_scalar("SELECT count(*) FROM media_asset")
        .fetch_one(&db.pool)
        .await
        .expect("assets");
    assert_eq!(assets, 0, "no asset is published for spoken word");
    let reviews: i64 = sqlx::query_scalar("SELECT count(*) FROM ingestion_review")
        .fetch_one(&db.pool)
        .await
        .expect("reviews");
    assert_eq!(reviews, 0, "exclusion is not a review case");
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM operations_audit WHERE action = 'ingest.spoken_word_skipped'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("audits");
    assert_eq!(audits, 1, "the skip is audited");
    assert!(
        chapter.exists(),
        "ADR-0084: deletion is an installation option; by default excluded content stays in the drop"
    );
    // With the option on, the same input deletes the file (ADR-0084, opt-in).
    std::fs::remove_file(&chapter).ok();
    let chapter_target = chapter.to_string_lossy().to_string();
    let encoded = Command::new("ffmpeg")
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
            &chapter_target,
        ])
        .status()
        .expect("ffmpeg");
    assert!(encoded.success());
    let input = release(
        OperationId::generate(),
        "Atomic Habits (Unabridged)",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "James Clear".to_owned(),
            kind: ArtistKind::Person,
        },
        2018,
        vec![track(&chapter, "Chapter One", 1, &["James Clear"], false)],
    );
    let report = pipeline::ingest_release_fenced(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        Timestamp::from_millis(1_700_000_000_000),
        melodee_api::cancel::CancellationToken::new(),
        None,
        pipeline::IngestOptions {
            delete_excluded_content: true,
        },
    )
    .await
    .expect("pipeline survives an excluded release with deletion enabled");
    assert!(report.release.is_none());
    let removed_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM operations_audit WHERE action = 'ingest.excluded_source_removed'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("audits");
    assert_eq!(removed_audits, 1, "the opt-in removal is audited");
    assert!(
        !chapter.exists(),
        "MELODEE_SPOKEN_WORD_DELETE=true deletes excluded content"
    );

    db.cleanup().await;
}

#[tokio::test]
async fn a_track_is_placed_in_a_release_at_most_once() {
    // ADR-0080: the duplicate workflow is keyed on an occupied slot, so a source
    // file resolving to a Track already placed in this Release used to add a
    // second membership at a free position. One membership per (release, Track)
    // now holds regardless of the declared position.
    let db = TestDb::create().await;
    let space = Space::create(&db, "one-placement").await;
    let workspace = WorkDir::create("one-placement").expect("workspace");
    let first = space.tone("01 - Same Song.mp3", 440, 2);
    let second = space.tone("02 - Same Song.mp3", 660, 2);
    let input = release(
        OperationId::generate(),
        "One Placement Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Placement Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        2024,
        vec![
            track(&first, "Same Song", 1, &["Placement Artist"], false),
            track(&second, "Same Song", 2, &["Placement Artist"], false),
        ],
    );
    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        Timestamp::from_millis(1_700_000_000_000),
    )
    .await
    .expect("pipeline completes");
    let release_ref = report.release.clone().expect("release created");
    let memberships: i64 =
        sqlx::query_scalar("SELECT count(*) FROM release_membership WHERE release_id = $1")
            .bind(release_ref.id.raw())
            .fetch_one(&db.pool)
            .await
            .expect("memberships");
    assert_eq!(memberships, 1, "one placement for one canonical Track");
    let tracks: i64 = sqlx::query_scalar("SELECT count(*) FROM track")
        .fetch_one(&db.pool)
        .await
        .expect("tracks");
    assert_eq!(tracks, 1, "both files resolve to the same canonical Track");
    assert_eq!(
        report.effects.memberships_added, 1,
        "the duplicate placement is not counted as added"
    );

    db.cleanup().await;
}

#[tokio::test]
async fn unicode_quoted_source_paths_publish_without_corruption() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "unicode").await;
    let workspace = WorkDir::create("unicode").expect("workspace");
    let source = space
        .volume
        .root()
        .join("Hoppípolla 'live' — 日本語 \\\\ quote.wav");
    let status = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=1:sample_rate=44100",
            "-ac",
            "2",
        ])
        .arg(&source)
        .status()
        .expect("ffmpeg");
    assert!(status.success());
    let input = release(
        OperationId::generate(),
        "Unicode Album — 日本語 'quoted'",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Sigur Rós".to_owned(),
            kind: ArtistKind::Group,
        },
        2024,
        vec![track(
            &source,
            "Hoppípolla 'live' — 日本語",
            1,
            &["Sigur Rós"],
            false,
        )],
    );
    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        Timestamp::from_millis(1_700_000_000_000),
    )
    .await
    .expect("unicode ingest");
    assert_eq!(report.tracks.len(), 1);
    assert_eq!(report.tracks[0].action, TrackAction::Published);
    let title: String = sqlx::query_scalar(
        "SELECT t.title FROM track t JOIN release_membership m ON m.track_id = t.id LIMIT 1",
    )
    .fetch_one(&db.pool)
    .await
    .expect("title");
    assert_eq!(title, "Hoppípolla 'live' — 日本語");
    db.cleanup().await;
}

#[tokio::test]
async fn live_material_is_labelled_and_kept_distinct_from_the_studio_track() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "live-label").await;
    let workspace = WorkDir::create("live-label").expect("workspace");
    let studio = space.tone("studio.wav", 440, 1);
    let live = space.tone("live.wav", 550, 1);
    let studio_input = release(
        OperationId::generate(),
        "Live Label Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Live Label Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        2024,
        vec![track(
            &studio,
            "Same Song",
            1,
            &["Live Label Artist"],
            false,
        )],
    );
    let first = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &studio_input,
        &workspace,
        Timestamp::from_millis(1_700_000_000_000),
    )
    .await
    .expect("studio");
    let studio_track = first.tracks[0].track.as_ref().expect("studio track");
    let live_input = release(
        OperationId::generate(),
        "Live Label Album — Live",
        ReleaseKind::Real,
        ReleaseClassification::Live,
        MainArtistInput::Billing {
            name: "Live Label Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        2024,
        vec![track(&live, "Same Song", 1, &["Live Label Artist"], false)],
    );
    let second = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &live_input,
        &workspace,
        Timestamp::from_millis(1_700_000_000_000),
    )
    .await
    .expect("live");
    let live_track = second.tracks[0].track.as_ref().expect("live track");
    assert_ne!(studio_track.id, live_track.id);
    assert_eq!(live_track.title, "Same Song (LIVE)");
    let titles: Vec<String> = sqlx::query_scalar("SELECT title FROM track ORDER BY id")
        .fetch_all(&db.pool)
        .await
        .expect("titles");
    assert_eq!(
        titles,
        vec!["Same Song".to_owned(), "Same Song (LIVE)".to_owned()]
    );
    db.cleanup().await;
}

#[tokio::test]
async fn reversed_original_reissue_order_preserves_the_earliest_original_year() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "reversed").await;
    let workspace = WorkDir::create("reversed").expect("workspace");
    let tone_a = space.tone("rev-a.wav", 440, 1);
    let tone_b = space.tone("rev-b.wav", 550, 1);
    let tone_c = space.tone("rev-c.wav", 660, 1);
    let reissue = release(
        OperationId::generate(),
        "Reversed Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Reversed Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        2010,
        vec![
            track(&tone_a, "One", 1, &["Reversed Artist"], false),
            track(&tone_b, "Two", 2, &["Reversed Artist"], false),
            track(&tone_c, "Bonus", 3, &["Reversed Artist"], true),
        ],
    );
    let first = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &reissue,
        &workspace,
        Timestamp::from_millis(1_700_000_000_000),
    )
    .await
    .expect("reissue first");
    let release_id = first.release.expect("release").id;
    let original = release(
        OperationId::generate(),
        "Reversed Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Reversed Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![
            track(&tone_a, "One", 1, &["Reversed Artist"], false),
            track(&tone_b, "Two", 2, &["Reversed Artist"], false),
        ],
    );
    let second = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &original,
        &workspace,
        Timestamp::from_millis(1_700_000_000_000),
    )
    .await
    .expect("original second");
    let resolved = second.release.expect("same release");
    assert_eq!(resolved.id, release_id);
    assert_eq!(resolved.original_year, 2001);
    let stored: i16 = sqlx::query_scalar("SELECT original_year FROM release WHERE id = $1")
        .bind(release_id.raw())
        .fetch_one(&db.pool)
        .await
        .expect("year");
    assert_eq!(stored, 2001);
    db.cleanup().await;
}

#[tokio::test]
async fn parallel_original_and_reissue_converge_on_one_canonical_release() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "parallel-editions").await;
    let workspace = WorkDir::create("parallel-editions").expect("workspace");
    let tone_a = space.tone("par-a.wav", 440, 1);
    let tone_b = space.tone("par-b.wav", 550, 1);
    let tone_c = space.tone("par-c.wav", 660, 1);
    let original = release(
        OperationId::generate(),
        "Parallel Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Parallel Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![
            track(&tone_a, "One", 1, &["Parallel Artist"], false),
            track(&tone_b, "Two", 2, &["Parallel Artist"], false),
        ],
    );
    let reissue = release(
        OperationId::generate(),
        "Parallel Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Parallel Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        2010,
        vec![
            track(&tone_a, "One", 1, &["Parallel Artist"], false),
            track(&tone_b, "Two", 2, &["Parallel Artist"], false),
            track(&tone_c, "Bonus", 3, &["Parallel Artist"], true),
        ],
    );
    let now = Timestamp::from_millis(1_700_000_000_000);
    let (left, right) = tokio::join!(
        pipeline::ingest_release(
            &db.pool,
            &space.volume,
            space.volume_id,
            space.volume.owner_epoch(),
            &original,
            &workspace,
            now,
        ),
        pipeline::ingest_release(
            &db.pool,
            &space.volume,
            space.volume_id,
            space.volume.owner_epoch(),
            &reissue,
            &workspace,
            now,
        )
    );
    let left = left.expect("original");
    let right = right.expect("reissue");
    let left_release = left.release.expect("release");
    let right_release = right.release.expect("release");
    assert_eq!(left_release.id, right_release.id);
    let (releases, tracks, memberships, year): (i64, i64, i64, i16) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM release), (SELECT count(*) FROM track), \
                (SELECT count(*) FROM release_membership), \
                (SELECT original_year FROM release LIMIT 1)",
    )
    .fetch_one(&db.pool)
    .await
    .expect("counts");
    assert_eq!((releases, tracks, memberships, year), (1, 3, 3, 2001));

    db.cleanup().await;
}

#[tokio::test]
async fn deterministic_track_permutations_converge_on_the_same_canonical_membership() {
    let mut outcomes = Vec::new();
    for seed in [7_u64, 19, 42] {
        let mut permutation = [0_usize, 1, 2];
        let mut state = seed;
        for index in (1..permutation.len()).rev() {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let choice =
                usize::try_from(state % u64::try_from(index + 1).expect("index")).expect("choice");
            permutation.swap(index, choice);
        }
        let db = TestDb::create().await;
        let space = Space::create(&db, "permuted").await;
        let workspace = WorkDir::create("permuted").expect("workspace");
        let tones = [
            space.tone("perm-a.wav", 440, 1),
            space.tone("perm-b.wav", 550, 1),
            space.tone("perm-c.wav", 660, 1),
        ];
        let titles = ["One", "Two", "Three"];
        let tracks = permutation
            .iter()
            .map(|index| {
                track(
                    &tones[*index],
                    titles[*index],
                    u16::try_from(*index + 1).expect("position"),
                    &["Permuted Artist"],
                    false,
                )
            })
            .collect();
        let release = release(
            OperationId::generate(),
            "Permuted Album",
            ReleaseKind::Real,
            ReleaseClassification::Studio,
            MainArtistInput::Billing {
                name: "Permuted Artist".to_owned(),
                kind: ArtistKind::Group,
            },
            2004,
            tracks,
        );
        let report = pipeline::ingest_release(
            &db.pool,
            &space.volume,
            space.volume_id,
            space.volume.owner_epoch(),
            &release,
            &workspace,
            Timestamp::from_millis(1_700_000_000_000),
        )
        .await
        .expect("permuted ingest");
        assert_eq!(report.tracks.len(), 3);
        let rows: Vec<(String, i16)> = sqlx::query_as(
            "SELECT t.title, m.position FROM release_membership m \
             JOIN track t ON t.id = m.track_id ORDER BY m.position",
        )
        .fetch_all(&db.pool)
        .await
        .expect("membership");
        outcomes.push(rows);
        db.cleanup().await;
    }
    assert_eq!(outcomes[0], outcomes[1]);
    assert_eq!(
        outcomes[0],
        vec![
            ("One".to_owned(), 1),
            ("Two".to_owned(), 2),
            ("Three".to_owned(), 3)
        ]
    );
}

// ------------------------------------------------------------------------- //
// Worker-runtime regressions (DATA-03/04/05/06/07/08)
// ------------------------------------------------------------------------- //

#[tokio::test]
async fn due_schedules_run_without_the_run_due_api_and_install_once() {
    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let seeded = melodee_api::store::operations::ensure_reference_schedules(&db.pool, now)
        .await
        .expect("seed reference schedules");
    assert_eq!(seeded, 1, "a fresh installation installs cleanup once");
    let seeded_again = melodee_api::store::operations::ensure_reference_schedules(&db.pool, now)
        .await
        .expect("seed again");
    assert_eq!(seeded_again, 0, "restart must not duplicate maintenance");
    let schedules: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM job_schedule WHERE kind = 'cleanup' AND retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("schedules");
    assert_eq!(schedules, 1);

    let enqueued = melodee_api::jobs_runtime::scheduler_tick(&db.pool, now, 16)
        .await
        .expect("scheduler tick");
    assert_eq!(enqueued, 1, "a due schedule fires without the run-due API");
    let state: String = sqlx::query_scalar("SELECT state FROM job WHERE kind = 'cleanup'")
        .fetch_one(&db.pool)
        .await
        .expect("cleanup job");
    assert_eq!(state, "queued");
    let again = melodee_api::jobs_runtime::scheduler_tick(&db.pool, now, 16)
        .await
        .expect("second scheduler tick");
    assert_eq!(again, 0, "the same occurrence is not enqueued twice");
    let occurrences: i64 = sqlx::query_scalar("SELECT count(*) FROM job_schedule_occurrence")
        .fetch_one(&db.pool)
        .await
        .expect("occurrences");
    assert_eq!(occurrences, 1);

    // Concurrent scheduler ticks coalesce one occurrence instead of duplicating it.
    melodee_api::store::operations::create_schedule(
        &db.pool,
        &melodee_api::store::operations::NewJobSchedule {
            kind: "report",
            interval_ms: 3_600_000,
            next_run_at: now,
            overlap_policy: "coalesce",
            payload: None,
            actor: "test",
        },
    )
    .await
    .expect("second schedule");
    let (left, right) = tokio::join!(
        melodee_api::jobs_runtime::scheduler_tick(&db.pool, now, 16),
        melodee_api::jobs_runtime::scheduler_tick(&db.pool, now, 16)
    );
    let concurrent = left.expect("tick one") + right.expect("tick two");
    assert_eq!(
        concurrent, 1,
        "concurrent ticks must not duplicate an occurrence"
    );
    let report_jobs: i64 = sqlx::query_scalar("SELECT count(*) FROM job WHERE kind = 'report'")
        .fetch_one(&db.pool)
        .await
        .expect("report jobs");
    assert_eq!(report_jobs, 1);

    db.cleanup().await;
}

#[tokio::test]
async fn supervisor_runs_a_seeded_maintenance_schedule_without_any_manual_tick() {
    struct NoopHandler;

    impl melodee_api::jobs_runtime::JobHandler for NoopHandler {
        async fn handle(
            &self,
            _context: &melodee_api::jobs_runtime::JobContext,
        ) -> melodee_api::jobs_runtime::HandlerOutcome {
            tokio::task::yield_now().await;
            melodee_api::jobs_runtime::HandlerOutcome::Succeeded
        }
    }

    let db = TestDb::create().await;
    let shutdown = melodee_api::cancel::CancellationToken::new();
    let worker = tokio::spawn(melodee_api::jobs_runtime::run_worker(
        db.pool.clone(),
        "scheduler-worker",
        std::sync::Arc::new(NoopHandler),
        shutdown.clone(),
        melodee_api::jobs_runtime::WorkerSettings {
            lease_ms: 5_000,
            idle_backoff: std::time::Duration::from_millis(20),
            scheduler_interval: std::time::Duration::from_secs(3_600),
            max_slots: 2,
            shutdown_grace: std::time::Duration::from_secs(5),
        },
    ));
    let ran = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let state: Option<String> =
                sqlx::query_scalar("SELECT state FROM job WHERE kind = 'cleanup'")
                    .fetch_optional(&db.pool)
                    .await
                    .expect("cleanup state");
            if state.as_deref() == Some("succeeded") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await;
    ran.expect("the seeded cleanup schedule must execute without the run-due API");
    shutdown.cancel();
    worker.await.expect("worker joins").expect("worker result");
    let schedule: (String, bool) = sqlx::query_as(
        "SELECT kind, last_run_at IS NOT NULL FROM job_schedule WHERE kind = 'cleanup'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("schedule row");
    assert_eq!(schedule.0, "cleanup");
    assert!(schedule.1, "last success is observable on the schedule");

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one live concurrency scenario
async fn worker_dispatches_two_jobs_concurrently_without_exceeding_the_global_limit() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    struct GateHandler {
        started: Arc<AtomicUsize>,
        in_flight: Arc<AtomicUsize>,
        maximum: Arc<AtomicUsize>,
        gate: Arc<AtomicBool>,
        wake: Arc<tokio::sync::Notify>,
    }

    impl melodee_api::jobs_runtime::JobHandler for GateHandler {
        async fn handle(
            &self,
            _context: &melodee_api::jobs_runtime::JobContext,
        ) -> melodee_api::jobs_runtime::HandlerOutcome {
            let current = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            self.maximum.fetch_max(current, Ordering::SeqCst);
            self.started.fetch_add(1, Ordering::SeqCst);
            while !self.gate.load(Ordering::SeqCst) {
                let _ = tokio::time::timeout(
                    std::time::Duration::from_millis(100),
                    self.wake.notified(),
                )
                .await;
            }
            self.in_flight.fetch_sub(1, Ordering::SeqCst);
            melodee_api::jobs_runtime::HandlerOutcome::Succeeded
        }
    }

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    melodee_api::store::operations::ensure_reference_schedules(&db.pool, now)
        .await
        .expect("seed schedules");
    sqlx::query("UPDATE job_schedule SET next_run_at = now() + interval '1 day'")
        .execute(&db.pool)
        .await
        .expect("push maintenance out of the window");
    sqlx::query("UPDATE job_limit_revision SET global_limit = 2")
        .execute(&db.pool)
        .await
        .expect("global limit two");
    sqlx::query("UPDATE job_type_control SET max_running = 4 WHERE kind = 'probe'")
        .execute(&db.pool)
        .await
        .expect("per-kind headroom");
    for _ in 0..4 {
        melodee_api::store::jobs::enqueue(
            &db.pool,
            melodee_domain::jobs::JobId::generate(),
            melodee_domain::jobs::JobKind::Probe,
            0,
            &[],
            Timestamp::from_millis(0),
        )
        .await
        .expect("enqueue");
    }

    let started = Arc::new(AtomicUsize::new(0));
    let in_flight = Arc::new(AtomicUsize::new(0));
    let maximum = Arc::new(AtomicUsize::new(0));
    let gate = Arc::new(AtomicBool::new(false));
    let wake = Arc::new(tokio::sync::Notify::new());
    let handler = Arc::new(GateHandler {
        started: Arc::clone(&started),
        in_flight: Arc::clone(&in_flight),
        maximum: Arc::clone(&maximum),
        gate: Arc::clone(&gate),
        wake: Arc::clone(&wake),
    });
    let shutdown = melodee_api::cancel::CancellationToken::new();
    let worker = tokio::spawn(melodee_api::jobs_runtime::run_worker(
        db.pool.clone(),
        "test-worker",
        handler,
        shutdown.clone(),
        melodee_api::jobs_runtime::WorkerSettings {
            lease_ms: 5_000,
            idle_backoff: std::time::Duration::from_millis(20),
            scheduler_interval: std::time::Duration::from_secs(3_600),
            max_slots: 4,
            shutdown_grace: std::time::Duration::from_secs(5),
        },
    ));
    let overlap = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            if started.load(Ordering::SeqCst) >= 2 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await;
    overlap.expect("two eligible probe jobs must overlap when the limit permits");
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    assert_eq!(
        maximum.load(Ordering::SeqCst),
        2,
        "the global limit of two bounds concurrent attempts"
    );
    gate.store(true, Ordering::SeqCst);
    wake.notify_waiters();
    let drained = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let running: i64 =
                sqlx::query_scalar("SELECT count(*) FROM job WHERE state = 'running'")
                    .fetch_one(&db.pool)
                    .await
                    .expect("running count");
            let queued: i64 = sqlx::query_scalar("SELECT count(*) FROM job WHERE state = 'queued'")
                .fetch_one(&db.pool)
                .await
                .expect("queued count");
            if running == 0 && queued == 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await;
    drained.expect("all four jobs complete after the gate opens");
    shutdown.cancel();
    worker.await.expect("worker joins").expect("worker result");
    assert_eq!(started.load(Ordering::SeqCst), 4);
    assert_eq!(maximum.load(Ordering::SeqCst), 2);

    db.cleanup().await;
}

#[tokio::test]
async fn timed_out_handler_observes_cancellation_and_records_an_actionable_reason() {
    struct WaitingHandler;

    impl melodee_api::jobs_runtime::JobHandler for WaitingHandler {
        async fn handle(
            &self,
            context: &melodee_api::jobs_runtime::JobContext,
        ) -> melodee_api::jobs_runtime::HandlerOutcome {
            // Genuinely blocking work on the blocking pool, exactly like media
            // inspection: it can only stop by observing the shared token.
            let token = context.cancel_token();
            let stopped = context
                .run_blocking(move || {
                    for _ in 0..1_000 {
                        if token.is_cancelled() {
                            return true;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    false
                })
                .await
                .unwrap_or(false);
            if stopped || context.is_cancelled() {
                melodee_api::jobs_runtime::HandlerOutcome::Cancelled
            } else {
                melodee_api::jobs_runtime::HandlerOutcome::Succeeded
            }
        }
    }

    let db = TestDb::create().await;
    sqlx::query("UPDATE job_type_control SET timeout_ms = 100 WHERE kind = 'cleanup'")
        .execute(&db.pool)
        .await
        .expect("short timeout");
    let job = melodee_domain::jobs::JobId::generate();
    melodee_api::store::jobs::enqueue(
        &db.pool,
        job,
        melodee_domain::jobs::JobKind::Cleanup,
        0,
        &[],
        Timestamp::from_millis(0),
    )
    .await
    .expect("enqueue");
    let started = std::time::Instant::now();
    let report = melodee_api::jobs_runtime::run_once(
        &db.pool,
        "timeout-worker",
        &WaitingHandler,
        Timestamp::from_millis(1_700_000_000_000),
        1_000,
    )
    .await
    .expect("run")
    .expect("claimed");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "the timeout must reach the cancellation token, not wait for the handler"
    );
    assert_eq!(report.state, "retry_scheduled");
    let (state, reason): (String, Option<String>) =
        sqlx::query_as("SELECT state, reason_code FROM job WHERE public_id = $1")
            .bind(job.public_id().as_uuid())
            .fetch_one(&db.pool)
            .await
            .expect("job row");
    assert_eq!(state, "queued");
    assert_eq!(reason.as_deref(), Some("job.timeout"));

    db.cleanup().await;
}

#[tokio::test]
async fn expired_lease_records_a_stable_reason_and_can_retry() {
    let db = TestDb::create().await;
    let job = melodee_domain::jobs::JobId::generate();
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| {
                u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
            }),
    );
    melodee_api::store::jobs::enqueue(
        &db.pool,
        job,
        melodee_domain::jobs::JobKind::Cleanup,
        0,
        &[],
        now,
    )
    .await
    .expect("enqueue");
    let claimed = melodee_api::store::jobs::claim_next(&db.pool, "expiry-worker", now, 1_000)
        .await
        .expect("claim")
        .expect("claimed");
    let expired = melodee_api::store::jobs::expire_leases(
        &db.pool,
        Timestamp::from_millis(now.as_millis() + 5_000),
    )
    .await
    .expect("expire");
    assert_eq!(expired, 1);
    let (state, reason, failure_class): (String, Option<String>, Option<String>) =
        sqlx::query_as("SELECT state, reason_code, failure_class FROM job WHERE id = $1")
            .bind(claimed.id)
            .fetch_one(&db.pool)
            .await
            .expect("job row");
    assert_eq!(state, "queued");
    assert_eq!(reason.as_deref(), Some("job.lease_expired"));
    assert_eq!(failure_class.as_deref(), Some("transient"));
    let reclaimed = melodee_api::store::jobs::claim_next(
        &db.pool,
        "expiry-worker-2",
        Timestamp::from_millis(now.as_millis() + 60_000),
        1_000,
    )
    .await
    .expect("reclaim")
    .expect("a failed attempt remains retryable");
    assert_eq!(reclaimed.id, claimed.id);
    assert!(reclaimed.owner_epoch > claimed.owner_epoch);

    db.cleanup().await;
}

#[tokio::test]
async fn stale_attempt_is_fenced_before_any_catalog_effect() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "fence").await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let job = melodee_domain::jobs::JobId::generate();
    melodee_api::store::jobs::enqueue(
        &db.pool,
        job,
        melodee_domain::jobs::JobKind::Probe,
        0,
        &[],
        Timestamp::from_millis(0),
    )
    .await
    .expect("enqueue");
    let claimed = melodee_api::store::jobs::claim_next(&db.pool, "stale-worker", now, 1_000)
        .await
        .expect("claim")
        .expect("claimed");
    let workspace = WorkDir::create("fence").expect("workspace");
    let input = release(
        OperationId::generate(),
        "Fenced Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Fenced Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(
            &space.root.join("missing.mp3"),
            "Fenced Song",
            1,
            &["Fenced Artist"],
            false,
        )],
    );
    // The presented epoch is one behind the claim: a stale execution.
    let stale =
        melodee_api::jobs_runtime::EffectFence::new(&db.pool, claimed.id, claimed.owner_epoch + 1);
    let error = pipeline::ingest_release_fenced(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        now,
        melodee_api::cancel::CancellationToken::new(),
        Some(&stale),
        pipeline::IngestOptions::default(),
    )
    .await
    .expect_err("stale attempt must be fenced");
    assert!(matches!(error, pipeline::IngestError::Fenced), "{error:?}");
    let tracks: i64 = sqlx::query_scalar("SELECT count(*) FROM track")
        .fetch_one(&db.pool)
        .await
        .expect("tracks");
    let operations: i64 = sqlx::query_scalar("SELECT count(*) FROM ingestion_operation")
        .fetch_one(&db.pool)
        .await
        .expect("operations");
    assert_eq!(tracks, 0, "no catalog effect from a stale attempt");
    assert_eq!(operations, 0, "no reporting effect from a stale attempt");

    db.cleanup().await;
}

#[tokio::test]
async fn membership_commit_is_fenced_inside_its_own_transaction() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "membership-fence").await;
    let workspace = WorkDir::create("membership-fence").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let tone = Space::tagged_mp3(&space.root, "membership.mp3", 440, &[]);
    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &release(
            OperationId::generate(),
            "Fence Album",
            ReleaseKind::Real,
            ReleaseClassification::Studio,
            MainArtistInput::Billing {
                name: "Fence Artist".to_owned(),
                kind: ArtistKind::Group,
            },
            2001,
            vec![track(&tone, "Fence Song", 1, &["Fence Artist"], false)],
        ),
        &workspace,
        now,
    )
    .await
    .expect("ingest");
    let release_id = report.release.as_ref().expect("release").id;
    let track_id = report.tracks[0].track.as_ref().expect("track").id;

    let job = melodee_domain::jobs::JobId::generate();
    melodee_api::store::jobs::enqueue(
        &db.pool,
        job,
        melodee_domain::jobs::JobKind::Probe,
        0,
        &[],
        Timestamp::from_millis(0),
    )
    .await
    .expect("enqueue");
    let claimed = melodee_api::store::jobs::claim_next(&db.pool, "membership-worker", now, 1_000)
        .await
        .expect("claim")
        .expect("claimed");
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM release_membership")
        .fetch_one(&db.pool)
        .await
        .expect("membership count");

    // The exact-byte reuse path previously wrote this membership outside any
    // fence. A stale attempt must now be refused by the transaction itself.
    let membership = MembershipInput {
        release_id,
        disc: DiscNumber::single(),
        position: position(2),
        is_addition: false,
        append_as_addition: false,
        display_title: None,
        source_edition: None,
    };
    let error = melodee_api::store::ingest::ensure_membership(
        &db.pool,
        &membership,
        track_id,
        Some(AttemptFence {
            job: claimed.id,
            owner_epoch: claimed.owner_epoch + 1,
        }),
    )
    .await
    .expect_err("stale membership must be fenced");
    assert!(
        matches!(error, melodee_api::store::StoreError::StaleAttempt),
        "{error:?}"
    );
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM release_membership")
        .fetch_one(&db.pool)
        .await
        .expect("membership count");
    assert_eq!(before, after, "no stale membership effect");

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // production handler and failure reason in one scenario
async fn production_ingest_handler_records_attempt_effect_and_reason() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "production").await;
    // The handler resolves the drop tree as the sibling of the volume mount
    // (ADR-0047): library under <root>/library, drop tree under <root>/inbound.
    let library = space.root.join("library");
    std::fs::create_dir_all(&library).expect("library root");
    let mount = library.to_string_lossy().to_string();
    sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
        .bind(&mount)
        .bind(space.volume_id)
        .execute(&db.pool)
        .await
        .expect("mount path");
    let album = space.root.join("inbound/Album/Disc 1");
    std::fs::create_dir_all(&album).expect("inbound album");
    Space::tagged_mp3(
        &album,
        "01 - Handler Song.mp3",
        440,
        &[
            ("title", "Handler Song"),
            ("artist", "Handler Artist"),
            ("album", "Handler Album"),
            ("album_artist", "Handler Artist"),
            ("track", "1/1"),
            ("date", "2015"),
        ],
    );
    let job = melodee_domain::jobs::JobId::generate();
    let payload = serde_json::json!({
        "action": "ingest",
        "volume": space.volume.public_id().to_hyphenated(),
        "sourcePath": "Album/Disc 1",
        "generation": 1,
        "currentYear": 2026,
        "mainArtistKind": "group",
        "creditKind": "group",
    })
    .to_string();
    melodee_api::store::jobs::enqueue_with_argument(
        &db.pool,
        job,
        melodee_domain::jobs::JobKind::Ingest,
        0,
        &[],
        Timestamp::from_millis(0),
        &payload,
    )
    .await
    .expect("enqueue");
    let report = melodee_api::jobs_runtime::run_once(
        &db.pool,
        "production-worker",
        &melodee_api::job_handlers::IngestHandler::new(),
        Timestamp::from_millis(1_700_000_000_000),
        60_000,
    )
    .await
    .expect("run")
    .expect("claimed");
    assert_eq!(report.state, "succeeded");
    let (operation_public, attempt_outcome, effects): (sqlx::types::Uuid, Option<String>, i64) =
        sqlx::query_as(
            "SELECT o.public_id, a.terminal_outcome, \
                    (SELECT count(*) FROM ingestion_effect e WHERE e.operation_id = o.id) \
             FROM ingestion_operation o JOIN ingestion_attempt a ON a.operation_id = o.id \
             WHERE o.public_id = $1",
        )
        .bind(job.public_id().as_uuid())
        .fetch_one(&db.pool)
        .await
        .expect("production operation uses the job identity");
    assert_eq!(operation_public, job.public_id().as_uuid());
    assert_eq!(
        attempt_outcome.as_deref(),
        Some("new_publication"),
        "the production worker records a completed attempt outcome"
    );
    assert_eq!(effects, 1, "one committed effect for the job operation");
    let counters: (i32, i32) = sqlx::query_as(
        "SELECT tracks_created, memberships_added FROM ingestion_effect WHERE operation_id = \
         (SELECT id FROM ingestion_operation WHERE public_id = $1)",
    )
    .bind(job.public_id().as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("effect counters");
    assert_eq!(counters, (1, 1));
    let job_attempts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM job_attempt a JOIN job j ON j.id = a.job_id \
         WHERE j.public_id = $1 AND a.finished_at IS NOT NULL AND a.outcome = 'succeeded'",
    )
    .bind(job.public_id().as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("job attempt");
    assert_eq!(job_attempts, 1);

    // Re-importing identical bytes is a distinct attempt whose effect records
    // reuse instead of another creation: no double count of successful effects.
    let duplicate = melodee_domain::jobs::JobId::generate();
    melodee_api::store::jobs::enqueue_with_argument(
        &db.pool,
        duplicate,
        melodee_domain::jobs::JobKind::Ingest,
        0,
        &[],
        Timestamp::from_millis(0),
        &payload,
    )
    .await
    .expect("enqueue duplicate");
    let reused = melodee_api::jobs_runtime::run_once(
        &db.pool,
        "production-worker",
        &melodee_api::job_handlers::IngestHandler::new(),
        Timestamp::from_millis(1_700_000_001_000),
        60_000,
    )
    .await
    .expect("run duplicate")
    .expect("claimed duplicate");
    assert_eq!(reused.state, "succeeded");
    let (created, reused_tracks, reused_assets): (i32, i32, i32) = sqlx::query_as(
        "SELECT tracks_created, tracks_reused, assets_reused FROM ingestion_effect WHERE operation_id = \
         (SELECT id FROM ingestion_operation WHERE public_id = $1)",
    )
    .bind(duplicate.public_id().as_uuid())
    .fetch_one(&db.pool)
    .await
    .expect("duplicate effect counters");
    assert_eq!((created, reused_tracks, reused_assets), (0, 1, 1));
    let track_count: i64 = sqlx::query_scalar("SELECT count(*) FROM track")
        .fetch_one(&db.pool)
        .await
        .expect("tracks");
    assert_eq!(track_count, 1, "duplicate bytes reuse one canonical Track");

    // A missing source produces a terminal, actionable reason rather than NULL.
    let missing = melodee_domain::jobs::JobId::generate();
    let missing_payload = serde_json::json!({
        "action": "ingest",
        "volume": space.volume.public_id().to_hyphenated(),
        "sourcePath": "Does Not Exist",
        "generation": 1,
        "currentYear": 2026,
        "mainArtistKind": "group",
        "creditKind": "group",
    })
    .to_string();
    melodee_api::store::jobs::enqueue_with_argument(
        &db.pool,
        missing,
        melodee_domain::jobs::JobKind::Ingest,
        0,
        &[],
        Timestamp::from_millis(0),
        &missing_payload,
    )
    .await
    .expect("enqueue missing");
    let failed = melodee_api::jobs_runtime::run_once(
        &db.pool,
        "production-worker",
        &melodee_api::job_handlers::IngestHandler::new(),
        Timestamp::from_millis(1_700_000_000_000),
        60_000,
    )
    .await
    .expect("run missing")
    .expect("claimed missing");
    assert_eq!(failed.state, "failed");
    let (state, reason): (String, Option<String>) =
        sqlx::query_as("SELECT state, reason_code FROM job WHERE public_id = $1")
            .bind(missing.public_id().as_uuid())
            .fetch_one(&db.pool)
            .await
            .expect("missing job row");
    assert_eq!(state, "failed");
    assert_eq!(reason.as_deref(), Some("job.source.missing"));

    db.cleanup().await;
}

#[tokio::test]
async fn cancellation_after_a_safe_completion_is_recorded_as_deferred_not_false_cancel() {
    struct DelayedSuccess;

    impl melodee_api::jobs_runtime::JobHandler for DelayedSuccess {
        async fn handle(
            &self,
            _context: &melodee_api::jobs_runtime::JobContext,
        ) -> melodee_api::jobs_runtime::HandlerOutcome {
            tokio::time::sleep(std::time::Duration::from_millis(1_200)).await;
            melodee_api::jobs_runtime::HandlerOutcome::Succeeded
        }
    }

    let db = TestDb::create().await;
    let job = melodee_domain::jobs::JobId::generate();
    melodee_api::store::jobs::enqueue(
        &db.pool,
        job,
        melodee_domain::jobs::JobKind::Cleanup,
        0,
        &[],
        Timestamp::from_millis(0),
    )
    .await
    .expect("enqueue");
    let internal: i64 = sqlx::query_scalar("SELECT id FROM job WHERE public_id = $1")
        .bind(job.public_id().as_uuid())
        .fetch_one(&db.pool)
        .await
        .expect("job id");
    let pool = db.pool.clone();
    let run = tokio::spawn(async move {
        melodee_api::jobs_runtime::run_once(
            &pool,
            "cancel-worker",
            &DelayedSuccess,
            Timestamp::from_millis(1_700_000_000_000),
            400,
        )
        .await
    });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    sqlx::query("UPDATE job SET cancel_requested_at = now() WHERE id = $1")
        .bind(internal)
        .execute(&db.pool)
        .await
        .expect("request cancellation");
    let report = run.await.expect("join").expect("run").expect("claimed");
    assert_eq!(report.state, "succeeded_deferred_cancellation");
    let (state, reason): (String, Option<String>) =
        sqlx::query_as("SELECT state, reason_code FROM job WHERE id = $1")
            .bind(internal)
            .fetch_one(&db.pool)
            .await
            .expect("job row");
    assert_eq!(state, "succeeded");
    assert_eq!(reason.as_deref(), Some("cancel_requested_deferred"));

    db.cleanup().await;
}
#[tokio::test]
async fn catalog_commit_rejects_a_retried_attempt_inside_its_transaction() {
    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let job = melodee_domain::jobs::JobId::generate();
    melodee_api::store::jobs::enqueue(
        &db.pool,
        job,
        melodee_domain::jobs::JobKind::Probe,
        0,
        &[],
        Timestamp::from_millis(0),
    )
    .await
    .expect("enqueue");
    let claimed = melodee_api::store::jobs::claim_next(&db.pool, "fence-worker", now, 1_000)
        .await
        .expect("claim")
        .expect("claimed");
    // Simulate a retry that reclaimed the same job while this execution was
    // between its last pre-commit fence check and the catalog transaction.
    sqlx::query("UPDATE job SET owner_epoch = owner_epoch + 1 WHERE id = $1")
        .bind(claimed.id)
        .execute(&db.pool)
        .await
        .expect("retry claim");

    let title = DisplayText::parse("Fenced Track").expect("title");
    let input = CommitTrackInput {
        target: TrackTarget::New {
            title: &title,
            credits: Vec::new(),
        },
        asset: AssetFacts {
            digest_algorithm: "sha256",
            content_digest: &"0".repeat(64),
            byte_size: 1,
            media_format: "mp3",
            sample_rate_hz: Some(44_100),
            channel_count: Some(2),
            duration_ms: Some(1_000),
            bitrate_kbps: Some(320),
            source_lineage: None,
        },
        location: LocationInput {
            volume_id: 1,
            relative_path: "objects/fenced.mp3",
            byte_size: 1,
            generation: 1,
            owner_epoch: 1,
        },
        membership: MembershipInput {
            release_id: ReleaseId::new(1).expect("release id"),
            disc: DiscNumber::single(),
            position: TrackNumber::new(1).expect("position"),
            is_addition: false,
            append_as_addition: false,
            display_title: None,
            source_edition: None,
        },
        source_digest: None,
        adopt_if_unset: true,
        attempt: Some(AttemptFence {
            job: claimed.id,
            owner_epoch: claimed.owner_epoch,
        }),
    };
    let error = melodee_api::store::ingest::commit_track(&db.pool, &input)
        .await
        .expect_err("a retried attempt must not commit catalog state");
    assert!(
        matches!(error, melodee_api::store::StoreError::StaleAttempt),
        "{error:?}"
    );
    let tracks: i64 = sqlx::query_scalar("SELECT count(*) FROM track")
        .fetch_one(&db.pool)
        .await
        .expect("tracks");
    assert_eq!(tracks, 0);
    db.cleanup().await;
}

// ------------------------------------------------------------------------- //
// DATA-02 / DATA-11: equivalent reimports after approved shared-byte identity
// ------------------------------------------------------------------------- //

fn artist_release(operation: OperationId, album: &str, artist: &str, tone: &Path) -> ReleaseInput {
    release(
        operation,
        album,
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: artist.to_owned(),
            kind: ArtistKind::Group,
        },
        2024,
        vec![track(tone, "Shared Recording", 1, &[artist], false)],
    )
}

async fn approve_distinct_review(db: &TestDb, operation: OperationId) {
    let open = review_store::open_reviews(&db.pool, operation)
        .await
        .expect("open reviews");
    assert_eq!(open.len(), 1, "one conflict review expected");
    review_store::resolve_review(
        &db.pool,
        open[0].id,
        "resolved",
        "equivalent-reimport regression: approved distinct recording",
    )
    .await
    .expect("resolve review");
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one full convergence/reimport scenario
async fn equivalent_reimports_reuse_each_unique_semantic_owner_after_shared_bytes() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "shared-reimport").await;
    let workspace = WorkDir::create("shared-reimport").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let tone = space.tone("shared-reimport.mp3", 440, 10);

    let first = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &artist_release(OperationId::generate(), "First Album", "Artist One", &tone),
        &workspace,
        now,
    )
    .await
    .expect("first ingest");
    assert_eq!(first.effects.tracks_created, 1);
    let first_track = first.tracks[0].track.clone().expect("first track");
    let digest = first.tracks[0].digest.clone().expect("digest");

    // Identical bytes with a different primary Artist enter conflict review.
    let second_operation = OperationId::generate();
    let conflict = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &artist_release(second_operation, "Second Album", "Artist Two", &tone),
        &workspace,
        now,
    )
    .await
    .expect("conflict ingest");
    assert_eq!(conflict.reviews.len(), 1);
    assert_eq!(conflict.reviews[0].reason, "ingest.identity_conflict");
    approve_distinct_review(&db, second_operation).await;
    let approved = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &artist_release(second_operation, "Second Album", "Artist Two", &tone),
        &workspace,
        now,
    )
    .await
    .expect("approved distinct ingest");
    assert_eq!(approved.effects.tracks_created, 1);
    let second_track = approved.tracks[0].track.clone().expect("second track");
    assert_ne!(first_track.id, second_track.id);
    assert_eq!(
        catalog::digest_owners(&db.pool, "sha256", &digest)
            .await
            .expect("owners")
            .len(),
        2
    );

    // Third import equivalent to Artist One must select its unique semantic match
    // instead of treating the unrelated Artist Two owner as ambiguity.
    let third = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &artist_release(OperationId::generate(), "Third Album", "Artist One", &tone),
        &workspace,
        now,
    )
    .await
    .expect("third ingest");
    assert_eq!(third.reviews.len(), 0, "no review: {:?}", third.reviews);
    assert_eq!(third.effects.tracks_reused, 1, "unique owner reused");
    assert_eq!(third.effects.tracks_created, 0);
    assert_eq!(third.effects.memberships_added, 1, "new release membership");
    assert_eq!(
        third.tracks[0].track.as_ref().expect("track").id,
        first_track.id
    );
    assert_eq!(
        third.tracks[0].action,
        TrackAction::Reused,
        "an exact-byte owner is reported as reused, not republished"
    );
    assert!(
        third.tracks[0].asset_id.is_some(),
        "the reused report names the existing asset"
    );
    let asset_count: i64 = sqlx::query_scalar("SELECT count(*) FROM media_asset")
        .fetch_one(&db.pool)
        .await
        .expect("asset count");
    assert_eq!(asset_count, 2, "exact-byte reuse publishes no new asset");
    let fingerprints: i64 = sqlx::query_scalar("SELECT count(*) FROM media_fingerprint")
        .fetch_one(&db.pool)
        .await
        .expect("fingerprint count");
    assert_eq!(
        fingerprints, 2,
        "exact-byte reuse must not re-run fpcalc for an existing asset"
    );

    // Repeated equivalent imports converge without duplicating the membership.
    for _ in 0..3 {
        let repeat = pipeline::ingest_release(
            &db.pool,
            &space.volume,
            space.volume_id,
            space.volume.owner_epoch(),
            &artist_release(OperationId::generate(), "First Album", "Artist One", &tone),
            &workspace,
            now,
        )
        .await
        .expect("repeated equivalent ingest");
        assert_eq!(repeat.reviews.len(), 0);
        assert_eq!(repeat.effects.tracks_reused, 1);
        assert_eq!(repeat.effects.memberships_added, 0, "membership idempotent");
        assert_eq!(
            repeat.tracks[0].track.as_ref().expect("track").id,
            first_track.id
        );
        assert_eq!(
            repeat.tracks[0].action,
            TrackAction::Reused,
            "the fast path must not republish identical bytes"
        );
    }

    // The approved distinct Track also converges on later equivalent imports.
    let fourth = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &artist_release(OperationId::generate(), "Second Album", "Artist Two", &tone),
        &workspace,
        now,
    )
    .await
    .expect("equivalent Artist Two ingest");
    assert_eq!(fourth.reviews.len(), 0);
    assert_eq!(fourth.effects.tracks_reused, 1);
    assert_eq!(fourth.effects.memberships_added, 0);
    assert_eq!(
        fourth.tracks[0].track.as_ref().expect("track").id,
        second_track.id
    );

    // Listener state remains per canonical Track and survives reimports.
    let account = PublicId::<melodee_domain::kind::Account>::generate();
    let account_key = match melodee_api::store::favorites::ensure_account(
        &db.pool,
        account,
        "shared-bytes-listener",
    )
    .await
    .expect("account")
    {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };
    melodee_api::store::favorites::set_favorite(&db.pool, account_key, first_track.id, "test")
        .await
        .expect("favorite first");
    assert!(
        melodee_api::store::favorites::is_favorite(&db.pool, account_key, first_track.id)
            .await
            .expect("favorite lookup")
    );
    assert!(
        !melodee_api::store::favorites::is_favorite(&db.pool, account_key, second_track.id)
            .await
            .expect("favorite lookup")
    );
    let repeat = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &artist_release(OperationId::generate(), "First Album", "Artist One", &tone),
        &workspace,
        now,
    )
    .await
    .expect("post-favorite reimport");
    assert_eq!(repeat.reviews.len(), 0);
    assert!(
        melodee_api::store::favorites::is_favorite(&db.pool, account_key, first_track.id)
            .await
            .expect("favorite preserved")
    );

    // Both assets keep their own preferred reference and shared physical location.
    let preferred: Vec<(i64, i64)> =
        sqlx::query_as("SELECT id, preferred_asset_id FROM track WHERE id = ANY($1) ORDER BY id")
            .bind(&[first_track.id.raw(), second_track.id.raw()][..])
            .fetch_all(&db.pool)
            .await
            .expect("preferred assets");
    assert_eq!(preferred.len(), 2);
    assert!(preferred.iter().all(|(_, preferred)| *preferred > 0));
    assert_ne!(preferred[0].1, preferred[1].1);

    // Reference-aware reclamation refuses to delete an object another Track owns.
    let first_asset = catalog::digest_owners(&db.pool, "sha256", &digest)
        .await
        .expect("owners")
        .into_iter()
        .find(|owner| owner.track == first_track.id)
        .expect("first owner")
        .asset;
    let reclaim = melodee_api::storage_lifecycle::reclaim_asset(
        &db.pool,
        &[(space.volume_id, space.volume.clone())],
        first_asset,
        "reclaim-test",
        now,
    )
    .await
    .expect("reclaim attempt");
    assert!(
        reclaim.is_none(),
        "shared bytes must not be reclaimed while another Track references them"
    );
    let lifecycle: String =
        sqlx::query_scalar("SELECT lifecycle_state FROM media_asset WHERE id = $1")
            .bind(first_asset.raw())
            .fetch_one(&db.pool)
            .await
            .expect("lifecycle");
    assert_eq!(lifecycle, "available");

    db.cleanup().await;
}

#[tokio::test]
async fn reversed_shared_byte_ingestion_order_reuses_each_unique_owner() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "shared-reversed").await;
    let workspace = WorkDir::create("shared-reversed").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let tone = Space::tagged_mp3(&space.root, "shared-reversed.mp3", 440, &[]);

    // Artist Two owns the bytes first; Artist One enters review and is approved as
    // a distinct Track. Reversed equivalent imports must each find their owner.
    let first = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &artist_release(OperationId::generate(), "Second Album", "Artist Two", &tone),
        &workspace,
        now,
    )
    .await
    .expect("first ingest");
    let artist_two_track = first.tracks[0].track.clone().expect("artist two");

    let one_operation = OperationId::generate();
    let conflict = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &artist_release(one_operation, "First Album", "Artist One", &tone),
        &workspace,
        now,
    )
    .await
    .expect("conflict ingest");
    assert_eq!(conflict.reviews[0].reason, "ingest.identity_conflict");
    approve_distinct_review(&db, one_operation).await;
    let approved = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &artist_release(one_operation, "First Album", "Artist One", &tone),
        &workspace,
        now,
    )
    .await
    .expect("approved distinct");
    let artist_one_track = approved.tracks[0].track.clone().expect("artist one");

    let again_two = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &artist_release(OperationId::generate(), "Second Album", "Artist Two", &tone),
        &workspace,
        now,
    )
    .await
    .expect("reversed Artist Two");
    assert_eq!(again_two.reviews.len(), 0);
    assert_eq!(again_two.effects.tracks_reused, 1);
    assert_eq!(again_two.tracks[0].action, TrackAction::Reused);
    assert_eq!(
        again_two.tracks[0].track.as_ref().expect("track").id,
        artist_two_track.id
    );

    let again_one = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &artist_release(OperationId::generate(), "First Album", "Artist One", &tone),
        &workspace,
        now,
    )
    .await
    .expect("reversed Artist One");
    assert_eq!(again_one.reviews.len(), 0);
    assert_eq!(again_one.effects.tracks_reused, 1);
    assert_eq!(again_one.tracks[0].action, TrackAction::Reused);
    assert_eq!(
        again_one.tracks[0].track.as_ref().expect("track").id,
        artist_one_track.id
    );

    db.cleanup().await;
}

#[tokio::test]
async fn concurrent_equivalent_imports_converge_on_one_canonical_track() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "shared-concurrent").await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let tone = Space::tagged_mp3(&space.root, "shared-concurrent.mp3", 440, &[]);
    let first_workspace = WorkDir::create("shared-concurrent-a").expect("workspace a");
    let second_workspace = WorkDir::create("shared-concurrent-b").expect("workspace b");

    let first = artist_release(
        OperationId::generate(),
        "Concurrent A",
        "Concurrent Artist",
        &tone,
    );
    let second = artist_release(
        OperationId::generate(),
        "Concurrent B",
        "Concurrent Artist",
        &tone,
    );
    let volume = space.volume.clone();
    let (left, right) = tokio::join!(
        pipeline::ingest_release(
            &db.pool,
            &volume,
            space.volume_id,
            volume.owner_epoch(),
            &first,
            &first_workspace,
            now,
        ),
        pipeline::ingest_release(
            &db.pool,
            &space.volume,
            space.volume_id,
            space.volume.owner_epoch(),
            &second,
            &second_workspace,
            now,
        ),
    );
    let left = left.expect("left ingest");
    let right = right.expect("right ingest");
    assert_eq!(left.reviews.len(), 0);
    assert_eq!(right.reviews.len(), 0);
    let created = left.effects.tracks_created + right.effects.tracks_created;
    let reused = left.effects.tracks_reused + right.effects.tracks_reused;
    assert_eq!(created, 1, "concurrent equivalent imports create one Track");
    assert_eq!(reused, 1, "the other observation reuses the same Track");
    let left_track = left.tracks[0].track.as_ref().expect("left track");
    let right_track = right.tracks[0].track.as_ref().expect("right track");
    assert_eq!(left_track.id, right_track.id);
    let digest = left.tracks[0].digest.clone().expect("digest");
    let owners = catalog::digest_owners(&db.pool, "sha256", &digest)
        .await
        .expect("owners");
    assert_eq!(owners.len(), 1);
    assert_eq!(owners[0].track, left_track.id);
    let memberships: i64 = sqlx::query_scalar("SELECT count(*) FROM release_membership")
        .fetch_one(&db.pool)
        .await
        .expect("memberships");
    assert_eq!(memberships, 2, "each Release keeps its own membership");

    db.cleanup().await;
}

// ------------------------------------------------------------------------- //
// DATA-08 / KF-02: stale-attempt fencing and runner lock avoidance
// ------------------------------------------------------------------------- //

#[tokio::test]
#[allow(clippy::too_many_lines)] // one full adverse lock/replacement scenario
async fn stale_move_handler_cannot_quarantine_or_audit() {
    use melodee_api::store::jobs as jobs_store;
    use melodee_domain::jobs::JobId;

    let db = TestDb::create().await;
    let track = catalog::create_track(&db.pool, "Stale worker fixture")
        .await
        .expect("track");
    let digest = "ab".repeat(32);
    let asset = catalog::create_media_asset(
        &db.pool,
        &catalog::NewMediaAsset {
            track_id: track.id(),
            digest_algorithm: "sha256",
            content_digest: &digest,
            byte_size: 1000,
            media_format: "mp3",
            sample_rate_hz: Some(44100),
            channel_count: Some(2),
            duration_ms: Some(1000),
        },
    )
    .await
    .expect("asset");
    let asset_public: sqlx::types::Uuid =
        sqlx::query_scalar("SELECT public_id FROM media_asset WHERE id = $1")
            .bind(asset.raw())
            .fetch_one(&db.pool)
            .await
            .expect("asset public id");
    let job = JobId::generate();
    let payload = serde_json::json!({
        "asset": asset_public.to_string(),
        "action": "quarantine",
    })
    .to_string();
    jobs_store::enqueue_with_argument(
        &db.pool,
        job,
        JobKind::Publish,
        0,
        &[],
        Timestamp::from_millis(0),
        &payload,
    )
    .await
    .expect("enqueue");

    // Hold the asset row so the real handler cannot commit its transition until
    // after a replacement attempt has won the owner epoch.
    let mut blocker = db.pool.begin().await.expect("blocker transaction");
    let _: (i64,) = sqlx::query_as("SELECT id FROM media_asset WHERE id = $1 FOR UPDATE")
        .bind(asset.raw())
        .fetch_one(&mut *blocker)
        .await
        .expect("lock asset");
    let run_pool = db.pool.clone();
    let run = tokio::spawn(async move {
        melodee_api::jobs_runtime::run_once(
            &run_pool,
            "independent-stale-worker",
            &melodee_api::job_handlers::MoveHandler::new(),
            Timestamp::from_millis(1_700_000_000_000),
            60_000,
        )
        .await
    });
    let job_internal: i64 = sqlx::query_scalar("SELECT id FROM job WHERE public_id = $1")
        .bind(job.public_id().as_uuid())
        .fetch_one(&db.pool)
        .await
        .expect("job id");
    for _ in 0..200 {
        let state: String = sqlx::query_scalar("SELECT state FROM job WHERE id = $1")
            .bind(job_internal)
            .fetch_one(&db.pool)
            .await
            .expect("job state");
        if state == "running" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    sqlx::query("UPDATE job SET owner_epoch = owner_epoch + 1 WHERE id = $1")
        .bind(job_internal)
        .execute(&db.pool)
        .await
        .expect("replace attempt");
    blocker.commit().await.expect("release asset lock");
    let _ = tokio::time::timeout(std::time::Duration::from_secs(10), run)
        .await
        .expect("stale handler must terminate")
        .expect("join");

    let lifecycle: String =
        sqlx::query_scalar("SELECT lifecycle_state FROM media_asset WHERE id = $1")
            .bind(asset.raw())
            .fetch_one(&db.pool)
            .await
            .expect("lifecycle");
    assert_eq!(lifecycle, "available", "stale attempt must not quarantine");
    let audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM operations_audit WHERE action IN \
         ('storage.asset.quarantine_job', 'storage.asset.quarantine.release_job')",
    )
    .fetch_one(&db.pool)
    .await
    .expect("audit");
    assert_eq!(audit, 0, "stale attempt must not write an audit record");

    db.cleanup().await;
}

#[tokio::test]
async fn stale_attempt_cannot_record_progress_audit_or_effect() {
    use melodee_api::store::jobs as jobs_store;

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let job = melodee_domain::jobs::JobId::generate();
    jobs_store::enqueue(
        &db.pool,
        job,
        JobKind::Probe,
        0,
        &[],
        Timestamp::from_millis(0),
    )
    .await
    .expect("enqueue");
    let capture = melodee_api::ingest::CaptureContext {
        operation: OperationId::generate(),
        generation: SourceGeneration::first(),
        policy_revision: 1,
        registry_version: 1,
    };
    let started = melodee_api::ingest::begin(&db.pool, "stale-evidence", capture, now, 60_000)
        .await
        .expect("begin")
        .expect("claimed");
    let fence = melodee_api::store::jobs::AttemptFence::new(started.job_id, started.owner_epoch);
    // Simulate lease expiry/retry: the epoch advances before the stale writes.
    sqlx::query("UPDATE job SET owner_epoch = owner_epoch + 1 WHERE id = $1")
        .bind(started.job_id)
        .execute(&db.pool)
        .await
        .expect("replace attempt");

    assert!(matches!(
        melodee_api::store::operations::update_progress_fenced(
            &db.pool,
            job,
            "stale",
            Some(50),
            None,
            "stale-worker",
            fence,
        )
        .await,
        Err(melodee_api::StoreError::StaleAttempt)
    ));
    assert!(matches!(
        melodee_api::store::operations::record_audit_fenced(
            &db.pool,
            "worker",
            "stale.audit",
            "fixture",
            "stale",
            fence,
        )
        .await,
        Err(melodee_api::StoreError::StaleAttempt)
    ));

    let outcome = melodee_domain::reporting::IngestionOutcome {
        terminal: melodee_domain::reporting::TerminalOutcome::NewPublication,
        audio: melodee_domain::reporting::AudioDisposition::NewAsset,
        membership: melodee_domain::reporting::MembershipAction::Added,
        metadata: melodee_domain::reporting::MetadataEffect::Unchanged,
        reason: None,
        effects: melodee_domain::reporting::CommittedEffects {
            tracks_created: 1,
            assets_created: 1,
            memberships_added: 1,
            ..melodee_domain::reporting::CommittedEffects::default()
        },
    };
    assert!(matches!(
        melodee_api::ingest::complete_success(&db.pool, &started, &outcome, now).await,
        Err(melodee_api::StoreError::StaleAttempt)
    ));
    let effects: i64 = sqlx::query_scalar("SELECT count(*) FROM ingestion_effect")
        .fetch_one(&db.pool)
        .await
        .expect("effects");
    assert_eq!(effects, 0, "stale attempt must not commit an effect");
    let progress: i64 = sqlx::query_scalar("SELECT count(*) FROM job_progress")
        .fetch_one(&db.pool)
        .await
        .expect("progress");
    assert_eq!(progress, 0, "stale attempt must not write progress");
    let audits: i64 = sqlx::query_scalar("SELECT count(*) FROM operations_audit")
        .fetch_one(&db.pool)
        .await
        .expect("audits");
    assert_eq!(audits, 0, "stale attempt must not write audit evidence");

    db.cleanup().await;
}

struct JobRowLockHandler;

impl melodee_api::jobs_runtime::JobHandler for JobRowLockHandler {
    async fn handle(
        &self,
        context: &melodee_api::jobs_runtime::JobContext,
    ) -> melodee_api::jobs_runtime::HandlerOutcome {
        use melodee_api::jobs_runtime::HandlerOutcome;
        // Reproduce the observed interleaving: the handler transaction locks its
        // own job row and then yields. The heartbeat must not be able to stop the
        // handler from being polled while it waits for that same row.
        let mut transaction = context.pool().begin().await.expect("handler transaction");
        sqlx::query("UPDATE job SET updated_at = now() WHERE id = $1")
            .bind(context.internal_id)
            .execute(&mut *transaction)
            .await
            .expect("hold job row");
        tokio::time::sleep(std::time::Duration::from_millis(1_500)).await;
        transaction.commit().await.expect("release job row");
        HandlerOutcome::Succeeded
    }
}

#[tokio::test]
async fn heartbeat_job_row_lock_interleaving_completes_without_deadlock() {
    use melodee_api::store::jobs as jobs_store;

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let job = melodee_domain::jobs::JobId::generate();
    jobs_store::enqueue(
        &db.pool,
        job,
        JobKind::Cleanup,
        0,
        &[],
        Timestamp::from_millis(0),
    )
    .await
    .expect("enqueue");
    // A one-second lease makes the heartbeat tick while the handler holds the row.
    let report = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        melodee_api::jobs_runtime::run_once(
            &db.pool,
            "lock-interleaving",
            &JobRowLockHandler,
            now,
            1_000,
        ),
    )
    .await
    .expect("handler and heartbeat must not self-deadlock")
    .expect("run")
    .expect("claimed");
    assert_eq!(report.state, "succeeded");
    let state: String = sqlx::query_scalar("SELECT state FROM job WHERE public_id = $1")
        .bind(job.public_id().as_uuid())
        .fetch_one(&db.pool)
        .await
        .expect("state");
    assert_eq!(state, "succeeded");

    db.cleanup().await;
}

struct SleepingHandler;

impl melodee_api::jobs_runtime::JobHandler for SleepingHandler {
    async fn handle(
        &self,
        _context: &melodee_api::jobs_runtime::JobContext,
    ) -> melodee_api::jobs_runtime::HandlerOutcome {
        tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        melodee_api::jobs_runtime::HandlerOutcome::Succeeded
    }
}

#[tokio::test]
async fn lease_loss_cancels_the_handler_without_recording_success() {
    use melodee_api::store::jobs as jobs_store;

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let job = melodee_domain::jobs::JobId::generate();
    jobs_store::enqueue(
        &db.pool,
        job,
        JobKind::Cleanup,
        0,
        &[],
        Timestamp::from_millis(0),
    )
    .await
    .expect("enqueue");
    let run_pool = db.pool.clone();
    let run = tokio::spawn(async move {
        melodee_api::jobs_runtime::run_once(&run_pool, "lease-loss", &SleepingHandler, now, 1_000)
            .await
    });
    let internal: i64 = sqlx::query_scalar("SELECT id FROM job WHERE public_id = $1")
        .bind(job.public_id().as_uuid())
        .fetch_one(&db.pool)
        .await
        .expect("job id");
    for _ in 0..200 {
        let state: String = sqlx::query_scalar("SELECT state FROM job WHERE id = $1")
            .bind(internal)
            .fetch_one(&db.pool)
            .await
            .expect("state");
        if state == "running" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    sqlx::query("UPDATE job SET owner_epoch = owner_epoch + 1, state = 'queued' WHERE id = $1")
        .bind(internal)
        .execute(&db.pool)
        .await
        .expect("replace attempt");
    let result = tokio::time::timeout(std::time::Duration::from_secs(10), run)
        .await
        .expect("lease loss must terminate the attempt")
        .expect("join");
    assert!(
        result.is_err(),
        "lost ownership must be reported, not success"
    );
    let (state, attempts_finished): (String, i64) = sqlx::query_as(
        "SELECT j.state, (SELECT count(*) FROM job_attempt a WHERE a.job_id = j.id \
          AND a.finished_at IS NOT NULL AND a.outcome = 'succeeded') \
         FROM job j WHERE j.id = $1",
    )
    .bind(internal)
    .fetch_one(&db.pool)
    .await
    .expect("state");
    assert_eq!(state, "queued");
    assert_eq!(
        attempts_finished, 0,
        "stale attempt must not report success"
    );

    db.cleanup().await;
}

struct SelfCompletingHandler;

impl melodee_api::jobs_runtime::JobHandler for SelfCompletingHandler {
    async fn handle(
        &self,
        context: &melodee_api::jobs_runtime::JobContext,
    ) -> melodee_api::jobs_runtime::HandlerOutcome {
        use melodee_api::jobs_runtime::HandlerOutcome;
        // Some production handlers (notably ingestion) record their terminal job
        // state before returning. A heartbeat tick after that point must treat the
        // same-claim terminal row as success, not as lost ownership.
        melodee_api::store::jobs::complete(
            context.pool(),
            context.internal_id,
            context.owner_epoch,
            "succeeded",
            None,
            None,
        )
        .await
        .expect("handler completion");
        tokio::time::sleep(std::time::Duration::from_millis(1_500)).await;
        HandlerOutcome::Succeeded
    }
}

#[tokio::test]
async fn handler_self_completion_is_not_reported_as_lease_loss() {
    use melodee_api::store::jobs as jobs_store;

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let job = melodee_domain::jobs::JobId::generate();
    jobs_store::enqueue(
        &db.pool,
        job,
        JobKind::Cleanup,
        0,
        &[],
        Timestamp::from_millis(0),
    )
    .await
    .expect("enqueue");
    // The one-second lease means a heartbeat tick lands after self-completion.
    let report = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        melodee_api::jobs_runtime::run_once(
            &db.pool,
            "self-completing",
            &SelfCompletingHandler,
            now,
            1_000,
        ),
    )
    .await
    .expect("self-completing handler must not be misread as lease loss")
    .expect("run")
    .expect("claimed");
    assert_eq!(report.state, "succeeded");
    let (state, attempts): (String, i64) = sqlx::query_as(
        "SELECT state, (SELECT count(*) FROM job_attempt a WHERE a.job_id = j.id \
         AND a.outcome = 'succeeded') FROM job j WHERE j.id = $1",
    )
    .bind(
        sqlx::query_scalar::<_, i64>("SELECT id FROM job WHERE public_id = $1")
            .bind(job.public_id().as_uuid())
            .fetch_one(&db.pool)
            .await
            .expect("job id"),
    )
    .fetch_one(&db.pool)
    .await
    .expect("state");
    assert_eq!(state, "succeeded");
    assert_eq!(attempts, 1);

    db.cleanup().await;
}

#[tokio::test]
async fn approved_conflict_review_allows_the_originating_ingest_job_to_be_re_run() {
    use melodee_api::store::jobs as jobs_store;

    let db = TestDb::create().await;
    let now = Timestamp::from_millis(1_700_000_000_000);
    let job = melodee_domain::jobs::JobId::generate();
    jobs_store::enqueue(
        &db.pool,
        job,
        JobKind::Ingest,
        0,
        &[],
        Timestamp::from_millis(0),
    )
    .await
    .expect("enqueue");
    let operation = OperationId::parse(&job.public_id().to_hyphenated()).expect("operation");
    melodee_api::store::reporting::create_operation(
        &db.pool,
        &melodee_api::store::reporting::NewOperation {
            operation,
            kind: "ingest",
            source_namespace: "test",
            generation: SourceGeneration::first(),
            discovered_at: now,
        },
    )
    .await
    .expect("operation");
    let claimed = jobs_store::claim_next(&db.pool, "review-retry", now, 60_000)
        .await
        .expect("claim")
        .expect("claimed");
    let outcome = melodee_api::store::review::record_review(
        &db.pool,
        &melodee_api::store::review::NewReview {
            operation,
            generation: SourceGeneration::first(),
            subject: "track 1: Shared Recording",
            source_path: Some("Album/01.mp3"),
            reason_code: "ingest.identity_conflict",
            missing_fields: &[],
        },
    )
    .await
    .expect("review");
    let review_key = match outcome {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };
    jobs_store::complete(
        &db.pool,
        claimed.id,
        claimed.owner_epoch,
        "succeeded",
        None,
        Some("review_required"),
    )
    .await
    .expect("complete");
    // A succeeded job with no resolved conflict decision is not re-runnable.
    assert!(matches!(
        melodee_api::store::operations::retry_job(&db.pool, job, "operator", "before approval")
            .await,
        Err(melodee_api::StoreError::InvalidState { .. })
    ));
    melodee_api::store::review::resolve_review(
        &db.pool,
        review_key,
        "resolved",
        "approved distinct recording",
    )
    .await
    .expect("resolve");
    melodee_api::store::operations::retry_job(
        &db.pool,
        job,
        "operator",
        "apply approved distinct identity",
    )
    .await
    .expect("retry after approval");
    let snapshot = melodee_api::store::operations::job_snapshot(&db.pool, job)
        .await
        .expect("snapshot")
        .expect("job");
    assert_eq!(snapshot.state, "queued");
    // Re-running the operation must create a new attempt row rather than collide
    // with the original attempt number.
    // retry_job schedules with the real wall clock.
    let reclaimed = jobs_store::claim_next(
        &db.pool,
        "review-retry",
        Timestamp::from_millis(1_800_000_000_000),
        60_000,
    )
    .await
    .expect("reclaim")
    .expect("reclaimed");
    assert_eq!(reclaimed.attempt_number, 2);

    db.cleanup().await;
}

fn activity_scenario_marker(name: &str) {
    if let Ok(path) = std::env::var("MELODEE_SCENARIO_FILE") {
        std::fs::write(path, name).expect("scenario marker");
    }
}

fn activity_work() -> serde_json::Value {
    let work = melodee_api::metrics::WORK.snapshot();
    serde_json::json!({
        "discoveryOperations": work.discovery_operations,
        "tagProbes": work.tag_probes,
        "mediaProbes": work.media_probes,
        "fullDecodes": work.full_decodes,
        "decodeSkips": work.decode_skips,
        "fingerprintOperations": work.fingerprint_operations,
        "hashOperations": work.hash_operations,
        "bytesHashed": work.bytes_hashed,
        "existingObjectChecks": work.existing_object_checks,
        "publications": work.publications,
        "exactReuseDecisions": work.exact_reuse_decisions,
        "conflictReviews": work.conflict_reviews,
    })
}

fn activity_action(action: pipeline::TrackAction) -> &'static str {
    match action {
        pipeline::TrackAction::Published => "published",
        pipeline::TrackAction::Reused => "reused",
        pipeline::TrackAction::Review => "review",
        pipeline::TrackAction::Rejected => "rejected",
    }
}

async fn run_activity_scenario(
    db: &TestDb,
    space: &Space,
    workspace: &WorkDir,
    name: &str,
    input: &pipeline::ReleaseInput,
    now: Timestamp,
    scenarios: &mut Vec<serde_json::Value>,
) -> pipeline::ReleaseReport {
    activity_scenario_marker(name);
    melodee_api::metrics::WORK.reset();
    let started = std::time::Instant::now();
    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        input,
        workspace,
        now,
    )
    .await
    .expect("activity scenario ingest");
    let elapsed_ms = started.elapsed().as_millis();
    let work = activity_work();
    scenarios.push(serde_json::json!({
        "scenario": name,
        "elapsedMs": elapsed_ms,
        "sourceByteSize": input.tracks.first().and_then(|track| std::fs::metadata(&track.source).ok()).map(|metadata| metadata.len()),
        "reviews": report.reviews.len(),
        "reviewReasons": report.reviews.iter().map(|review| review.reason.clone()).collect::<Vec<_>>(),
        "effects": {
            "tracksCreated": report.effects.tracks_created,
            "tracksReused": report.effects.tracks_reused,
            "assetsCreated": report.effects.assets_created,
            "assetsReused": report.effects.assets_reused,
            "membershipsAdded": report.effects.memberships_added,
        },
        "tracks": report.tracks.iter().map(|track| serde_json::json!({
            "action": activity_action(track.action),
            "track": track.track.as_ref().map(|track| track.public_id.to_hyphenated()),
            "asset": track.asset_id.map(melodee_domain::MediaAssetId::raw),
            "digest": track.digest,
        })).collect::<Vec<_>>(),
        "work": work,
    }));
    report
}

/// Emit one JSON record per DATA-11 scenario with the application's own work
/// counters. Run through `scripts/reimport_probe.py`, which also prepends a
/// logging `ffmpeg`/`ffprobe`/`fpcalc` PATH shim so the emitted counters can be
/// cross-checked against real child-process activity.
#[tokio::test]
#[ignore = "single-process counter sampling; run via scripts/reimport_probe.py"]
#[allow(clippy::too_many_lines)]
async fn exact_byte_reimport_activity_report() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "reimport-activity").await;
    let workspace = WorkDir::create("reimport-activity").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let tone = Space::tagged_mp3(
        &space.root,
        "activity.mp3",
        440,
        &[
            ("title", "Shared Recording"),
            ("artist", "Probe Artist One"),
            ("album", "Probe Activity Album"),
        ],
    );
    let mut scenarios: Vec<serde_json::Value> = Vec::new();

    // 1. Initial ingestion of preserved MP3 bytes.
    let initial = run_activity_scenario(
        &db,
        &space,
        &workspace,
        "initial_ingestion",
        &artist_release(
            OperationId::generate(),
            "Probe Activity Album",
            "Probe Artist One",
            &tone,
        ),
        now,
        &mut scenarios,
    )
    .await;
    assert_eq!(initial.effects.tracks_created, 1);
    assert_eq!(initial.effects.assets_created, 1);
    let first_track = initial.tracks[0].track.clone().expect("first track");

    // 2. Equivalent exact-byte reimport: the stored verified facts must let the
    // pipeline probe without a decode and reuse the published object.
    let reimport = run_activity_scenario(
        &db,
        &space,
        &workspace,
        "equivalent_exact_byte_reimport",
        &artist_release(
            OperationId::generate(),
            "Probe Activity Album",
            "Probe Artist One",
            &tone,
        ),
        now,
        &mut scenarios,
    )
    .await;
    assert_eq!(reimport.effects.tracks_reused, 1);
    assert_eq!(reimport.effects.assets_reused, 1);
    assert_eq!(reimport.effects.memberships_added, 0);
    assert_eq!(
        reimport.tracks[0].track.as_ref().expect("track").id,
        first_track.id
    );

    // 3. Shared bytes under a different canonical identity: conflict review,
    // never a silent second owner.
    let conflict_operation = OperationId::generate();
    let conflict = run_activity_scenario(
        &db,
        &space,
        &workspace,
        "shared_byte_conflict",
        &artist_release(
            conflict_operation,
            "Probe Conflict Album",
            "Probe Artist Two",
            &tone,
        ),
        now,
        &mut scenarios,
    )
    .await;
    assert_eq!(conflict.reviews.len(), 1);
    assert_eq!(conflict.reviews[0].reason, "ingest.identity_conflict");

    // 4. Approved conflict resolution creates a distinct Track that shares the
    // verified physical object.
    approve_distinct_review(&db, conflict_operation).await;
    let approved = run_activity_scenario(
        &db,
        &space,
        &workspace,
        "approved_conflict_resolution",
        &artist_release(
            conflict_operation,
            "Probe Conflict Album",
            "Probe Artist Two",
            &tone,
        ),
        now,
        &mut scenarios,
    )
    .await;
    assert_eq!(approved.effects.tracks_created, 1);
    // A distinct canonical Track gets its own asset row, but the physical object
    // is shared: the publish boundary reuses the verified bytes.
    assert_eq!(approved.effects.assets_created, 1);
    assert_eq!(approved.effects.assets_reused, 0);
    let second_track = approved.tracks[0].track.clone().expect("second track");
    assert_ne!(first_track.id, second_track.id);

    // 5. Subsequent equivalent reimport converges on the resolved Track.
    let subsequent = run_activity_scenario(
        &db,
        &space,
        &workspace,
        "subsequent_equivalent_reimport",
        &artist_release(
            OperationId::generate(),
            "Probe Conflict Album",
            "Probe Artist Two",
            &tone,
        ),
        now,
        &mut scenarios,
    )
    .await;
    assert_eq!(subsequent.effects.tracks_reused, 1);
    assert_eq!(subsequent.effects.memberships_added, 0);
    assert_eq!(
        subsequent.tracks[0].track.as_ref().expect("track").id,
        second_track.id
    );

    // 6. Retagged media is different bytes: it must be fully re-inspected and
    // published instead of being skipped on identity alone.
    activity_scenario_marker("retag_generation");
    let retagged = Space::tagged_mp3(
        &space.root,
        "activity.mp3",
        440,
        &[
            ("title", "Shared Recording"),
            ("artist", "Probe Artist One"),
            ("album", "Probe Activity Album"),
            ("comment", "retagged"),
        ],
    );
    let retag = run_activity_scenario(
        &db,
        &space,
        &workspace,
        "retagged_media",
        &artist_release(
            OperationId::generate(),
            "Probe Activity Album",
            "Probe Artist One",
            &retagged,
        ),
        now,
        &mut scenarios,
    )
    .await;
    assert_eq!(retag.effects.tracks_reused, 1);
    assert_eq!(retag.effects.assets_created, 1);

    // 7. Modified audio is different bytes and content: full verification again.
    activity_scenario_marker("modified_generation");
    let modified = Space::tagged_mp3(
        &space.root,
        "activity.mp3",
        660,
        &[
            ("title", "Shared Recording"),
            ("artist", "Probe Artist One"),
            ("album", "Probe Activity Album"),
        ],
    );
    let modify = run_activity_scenario(
        &db,
        &space,
        &workspace,
        "modified_media",
        &artist_release(
            OperationId::generate(),
            "Probe Activity Album",
            "Probe Artist One",
            &modified,
        ),
        now,
        &mut scenarios,
    )
    .await;
    assert_eq!(modify.effects.tracks_reused, 1);
    assert_eq!(modify.effects.assets_created, 1);

    // Physical verification: every referenced object exists, its bytes match the
    // recorded digest and size, and the shared-byte conflict has exactly one
    // physical object referenced by both canonical Tracks.
    let assets: Vec<(sqlx::types::Uuid, String, i64, String)> = sqlx::query_as(
        "SELECT a.public_id, a.content_digest, a.byte_size, l.relative_path \
         FROM media_asset a JOIN asset_location l ON l.asset_id = a.id \
         WHERE a.lifecycle_state <> 'reclaimed' ORDER BY a.id",
    )
    .fetch_all(&db.pool)
    .await
    .expect("assets");
    let mut verified = Vec::new();
    for (public_id, digest, byte_size, relative) in &assets {
        let path = space.root.join(relative);
        let actual_digest = melodee_api::media::digest_of(&path).expect("object digest");
        let actual_size = i64::try_from(std::fs::metadata(&path).expect("object metadata").len())
            .unwrap_or(i64::MAX);
        assert_eq!(
            &actual_digest, digest,
            "physical bytes must match the asset"
        );
        assert_eq!(
            actual_size, *byte_size,
            "physical size must match the asset"
        );
        verified.push(serde_json::json!({
            "publicId": public_id.hyphenated().to_string(),
            "digest": digest,
            "byteSize": byte_size,
            "relativePath": relative,
        }));
    }
    let first_asset = initial.tracks[0].asset_id.expect("first asset");
    let second_asset = approved.tracks[0].asset_id.expect("second asset");
    let first_relative: String =
        sqlx::query_scalar("SELECT relative_path FROM asset_location WHERE asset_id = $1")
            .bind(first_asset.raw())
            .fetch_one(&db.pool)
            .await
            .expect("first location");
    let second_relative: String =
        sqlx::query_scalar("SELECT relative_path FROM asset_location WHERE asset_id = $1")
            .bind(second_asset.raw())
            .fetch_one(&db.pool)
            .await
            .expect("second location");
    assert_eq!(
        first_relative, second_relative,
        "shared bytes must be one physical object"
    );
    let track_count: i64 = sqlx::query_scalar("SELECT count(*) FROM track")
        .fetch_one(&db.pool)
        .await
        .expect("tracks");

    let report = serde_json::json!({
        "schema": "melodee-data11-reimport-activity/1",
        "trackCount": track_count,
        "assetRows": assets.len(),
        "distinctPhysicalObjects": {
            "paths": assets.iter().map(|(_, _, _, relative)| relative.clone()).collect::<Vec<_>>(),
        },
        "sharedObject": {
            "relativePath": first_relative,
            "trackOwners": 2,
        },
        "verifiedObjects": verified,
        "scenarios": scenarios,
    });
    println!("MELODEE_WORK_REPORT_BEGIN");
    println!(
        "{}",
        serde_json::to_string_pretty(&report).expect("report json")
    );
    println!("MELODEE_WORK_REPORT_END");
    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // watcher scan, ingest, consume in one durable scenario
async fn watcher_consumes_a_fully_ingested_drop_directory() {
    use melodee_api::job_handlers::{AutoIngestHandler, IngestHandler};
    use melodee_api::jobs_runtime;
    use melodee_api::store::auto_ingest;
    use melodee_domain::jobs::{JobId, JobKind};

    let db = TestDb::create().await;
    let space = Space::create(&db, "watcher-consume").await;
    // The volume mount is <root>/library; the watcher's drop tree is the
    // sibling <root>/inbound (ADR-0047).
    let mount = space.root.join("library").to_string_lossy().to_string();
    sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
        .bind(&mount)
        .bind(space.volume_id)
        .execute(&db.pool)
        .await
        .expect("mount path");
    let at = Timestamp::from_millis(1_700_000_000_000);
    auto_ingest::ensure_volume_watchers(&db.pool, at)
        .await
        .expect("seed watcher");
    let album = space
        .root
        .join("inbound/incoming/Inbound Artist - Inbound Album");
    Space::tagged_mp3(
        &album,
        "01 - Inbound Song.mp3",
        440,
        &[
            ("title", "Inbound Song"),
            ("artist", "Inbound Artist"),
            ("album", "Inbound Album"),
            ("album_artist", "Inbound Artist"),
            ("track", "1/1"),
            ("date", "2024"),
        ],
    );

    // One watcher scan enqueues the ordinary ingest job.
    let scan_payload = serde_json::json!({
        "action": "autoIngest",
        "volume": space.volume.public_id().to_hyphenated(),
    })
    .to_string();
    let enqueue_scan = |payload: String, at: Timestamp| {
        let pool = db.pool.clone();
        async move {
            let job = JobId::generate();
            melodee_api::store::jobs::enqueue_with_argument(
                &pool,
                job,
                JobKind::AutoIngest,
                0,
                &[],
                at,
                &payload,
            )
            .await
            .expect("enqueue scan");
            let internal: i64 = sqlx::query_scalar("SELECT id FROM job WHERE public_id = $1")
                .bind(job.public_id().as_uuid())
                .fetch_one(&pool)
                .await
                .expect("scan job id");
            let schedule_id: i64 =
                sqlx::query_scalar("SELECT id FROM job_schedule WHERE kind = 'auto_ingest'")
                    .fetch_one(&pool)
                    .await
                    .expect("watcher schedule");
            sqlx::query(
                "INSERT INTO job_schedule_occurrence (schedule_id, occurrence_at, job_id) \
                 VALUES ($1, now(), $2)",
            )
            .bind(schedule_id)
            .bind(internal)
            .execute(&pool)
            .await
            .expect("occurrence");
            jobs_runtime::run_once_kind(
                &pool,
                "watcher-worker",
                &AutoIngestHandler::new(),
                at,
                60_000,
                JobKind::AutoIngest,
            )
            .await
            .expect("scan run")
            .expect("scan claimed")
        }
    };
    let first_scan = enqueue_scan(scan_payload.clone(), at).await;
    assert_eq!(first_scan.state, "succeeded", "{first_scan:?}");
    let enqueued: i64 =
        sqlx::query_scalar("SELECT count(*) FROM job WHERE kind = 'ingest' AND state = 'queued'")
            .fetch_one(&db.pool)
            .await
            .expect("queued ingest");
    // ADR-0051: a directory observed for the first time is not quiescent.
    assert_eq!(
        enqueued, 0,
        "a first sighting only records the seen signature"
    );

    // A directory that keeps changing defers again instead of enqueuing.
    Space::tagged_mp3(
        &album,
        "02 - Inbound Song Two.mp3",
        520,
        &[
            ("title", "Inbound Song Two"),
            ("artist", "Inbound Artist"),
            ("album", "Inbound Album"),
            ("album_artist", "Inbound Artist"),
            ("track", "2/2"),
            ("date", "2024"),
        ],
    );
    let changing_scan = enqueue_scan(
        scan_payload.clone(),
        Timestamp::from_millis(1_700_000_060_000),
    )
    .await;
    assert_eq!(changing_scan.state, "succeeded", "{changing_scan:?}");
    let after_change: i64 =
        sqlx::query_scalar("SELECT count(*) FROM job WHERE kind = 'ingest' AND state = 'queued'")
            .fetch_one(&db.pool)
            .await
            .expect("queued ingest");
    assert_eq!(
        after_change, 0,
        "a changed signature defers instead of enqueuing"
    );

    // Two consecutive scans with an unchanged signature make it quiescent.
    let stable_scan = enqueue_scan(
        scan_payload.clone(),
        Timestamp::from_millis(1_700_000_120_000),
    )
    .await;
    assert_eq!(stable_scan.state, "succeeded", "{stable_scan:?}");
    let enqueued_stable: i64 =
        sqlx::query_scalar("SELECT count(*) FROM job WHERE kind = 'ingest' AND state = 'queued'")
            .fetch_one(&db.pool)
            .await
            .expect("queued ingest");
    assert_eq!(enqueued_stable, 1, "a quiescent directory enqueues once");

    let ingest = jobs_runtime::run_once_kind(
        &db.pool,
        "ingest-worker",
        &IngestHandler::new(),
        Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_millis()
                .try_into()
                .unwrap_or(u64::MAX),
        ),
        120_000,
        JobKind::Ingest,
    )
    .await
    .expect("ingest run")
    .expect("ingest claimed");
    assert_eq!(ingest.state, "succeeded", "{ingest:?}");
    assert!(
        album.is_dir(),
        "the ingest handler never deletes its source"
    );

    // The next scan sees the completed job and consumes the whole directory.
    let second_scan = enqueue_scan(scan_payload, Timestamp::from_millis(1_700_000_180_000)).await;
    assert_eq!(second_scan.state, "succeeded", "{second_scan:?}");
    assert!(
        !album.exists(),
        "a fully ingested release leaves the incoming drop"
    );
    let states: i64 = sqlx::query_scalar("SELECT count(*) FROM auto_ingest_album_state")
        .fetch_one(&db.pool)
        .await
        .expect("scan states");
    assert_eq!(states, 0, "consumed state is forgotten for a later re-drop");
    let retained: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM track JOIN release_membership m ON m.track_id = track.id \
         JOIN release r ON r.id = m.release_id WHERE r.title = 'Inbound Album'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("tracks");
    assert_eq!(
        retained, 2,
        "consuming the drop keeps both published Tracks"
    );

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // watcher scan, two disc ingests, consume in one durable scenario
async fn watcher_consumes_a_multidisc_release_and_cleans_up_the_release_directory() {
    use melodee_api::job_handlers::{AutoIngestHandler, IngestHandler};
    use melodee_api::jobs_runtime;
    use melodee_api::store::auto_ingest;
    use melodee_domain::jobs::{JobId, JobKind};

    let db = TestDb::create().await;
    let space = Space::create(&db, "watcher-multidisc").await;
    // The volume mount is <root>/library; the watcher's drop tree is the
    // sibling <root>/inbound (ADR-0047).
    let mount = space.root.join("library").to_string_lossy().to_string();
    sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
        .bind(&mount)
        .bind(space.volume_id)
        .execute(&db.pool)
        .await
        .expect("mount path");
    let at = Timestamp::from_millis(1_700_000_000_000);
    auto_ingest::ensure_volume_watchers(&db.pool, at)
        .await
        .expect("seed watcher");
    // The production multi-disc layout ADR-0064 fixes: the disc directories
    // hold the audio, the release root holds artwork residue.
    let album = space
        .root
        .join("inbound/incoming/Inbound Artist - Inbound Album");
    Space::tagged_mp3(
        &album.join("Disc 1"),
        "01 - Inbound Song.mp3",
        440,
        &[
            ("title", "Inbound Song"),
            ("artist", "Inbound Artist"),
            ("album", "Inbound Album"),
            ("album_artist", "Inbound Artist"),
            ("track", "1/2"),
            ("date", "2024"),
        ],
    );
    Space::tagged_mp3(
        &album.join("Disc 2"),
        "02 - Inbound Song Two.mp3",
        520,
        &[
            ("title", "Inbound Song Two"),
            ("artist", "Inbound Artist"),
            ("album", "Inbound Album"),
            ("album_artist", "Inbound Artist"),
            ("track", "2/2"),
            ("date", "2024"),
        ],
    );
    // The production layout ADR-0065 fixes: a real cover image beside the
    // disc directories at the release root.
    let cover_status = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=500x500:d=1,drawbox=x=0:y=0:w=250:h=250:color=gray:t=fill",
            "-frames:v",
            "1",
            album.join("cover.jpg").to_string_lossy().as_ref(),
        ])
        .status()
        .expect("ffmpeg available for the ingest suite");
    assert!(cover_status.success(), "cover fixture generation failed");

    let scan_payload = serde_json::json!({
        "action": "autoIngest",
        "volume": space.volume.public_id().to_hyphenated(),
    })
    .to_string();
    let enqueue_scan = |payload: String, at: Timestamp| {
        let pool = db.pool.clone();
        async move {
            let job = JobId::generate();
            melodee_api::store::jobs::enqueue_with_argument(
                &pool,
                job,
                JobKind::AutoIngest,
                0,
                &[],
                at,
                &payload,
            )
            .await
            .expect("enqueue scan");
            let internal: i64 = sqlx::query_scalar("SELECT id FROM job WHERE public_id = $1")
                .bind(job.public_id().as_uuid())
                .fetch_one(&pool)
                .await
                .expect("scan job id");
            let schedule_id: i64 =
                sqlx::query_scalar("SELECT id FROM job_schedule WHERE kind = 'auto_ingest'")
                    .fetch_one(&pool)
                    .await
                    .expect("watcher schedule");
            sqlx::query(
                "INSERT INTO job_schedule_occurrence (schedule_id, occurrence_at, job_id) \
                 VALUES ($1, now(), $2)",
            )
            .bind(schedule_id)
            .bind(internal)
            .execute(&pool)
            .await
            .expect("occurrence");
            jobs_runtime::run_once_kind(
                &pool,
                "watcher-worker",
                &AutoIngestHandler::new(),
                at,
                60_000,
                JobKind::AutoIngest,
            )
            .await
            .expect("scan run")
            .expect("scan claimed")
        }
    };
    // First sighting defers (ADR-0051); the second stable scan enqueues one
    // ingest job per disc directory.
    let first_scan = enqueue_scan(scan_payload.clone(), at).await;
    assert_eq!(first_scan.state, "succeeded", "{first_scan:?}");
    let stable_scan = enqueue_scan(
        scan_payload.clone(),
        Timestamp::from_millis(1_700_000_060_000),
    )
    .await;
    assert_eq!(stable_scan.state, "succeeded", "{stable_scan:?}");
    let enqueued: i64 =
        sqlx::query_scalar("SELECT count(*) FROM job WHERE kind = 'ingest' AND state = 'queued'")
            .fetch_one(&db.pool)
            .await
            .expect("queued ingest");
    assert_eq!(enqueued, 2, "each disc directory enqueues one ingest job");

    // Both disc ingests commit their Tracks.
    for _ in 0..2 {
        let ingest = jobs_runtime::run_once_kind(
            &db.pool,
            "ingest-worker",
            &IngestHandler::new(),
            Timestamp::from_millis(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .expect("clock")
                    .as_millis()
                    .try_into()
                    .unwrap_or(u64::MAX),
            ),
            120_000,
            JobKind::Ingest,
        )
        .await
        .expect("ingest run")
        .expect("ingest claimed");
        assert_eq!(ingest.state, "succeeded", "{ingest:?}");
    }

    // The next scan consumes both disc directories and, with them, the
    // media-free release root that only the artwork residue occupied
    // (ADR-0064).
    let second_scan = enqueue_scan(scan_payload, Timestamp::from_millis(1_700_000_120_000)).await;
    assert_eq!(second_scan.state, "succeeded", "{second_scan:?}");
    assert!(
        !album.exists(),
        "the fully ingested release leaves the incoming drop, artwork included"
    );
    let consumed_dir = space.root.join("inbound/incoming/.consumed");
    let left: Vec<String> = std::fs::read_dir(&consumed_dir)
        .expect("consumed area")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert!(left.is_empty(), "consumed trees are purged: {left:?}");
    let states: i64 = sqlx::query_scalar("SELECT count(*) FROM auto_ingest_album_state")
        .fetch_one(&db.pool)
        .await
        .expect("scan states");
    assert_eq!(states, 0, "consumed state is forgotten for a later re-drop");
    let retained: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM track JOIN release_membership m ON m.track_id = track.id \
         JOIN release r ON r.id = m.release_id WHERE r.title = 'Inbound Album'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("tracks");
    assert_eq!(
        retained, 2,
        "consuming the drop keeps both published Tracks"
    );

    // The release-root cover was picked up during ingestion (ADR-0065): the
    // first disc job attached it, the second observed it already present.
    let releases: i64 =
        sqlx::query_scalar("SELECT count(*) FROM release WHERE title = 'Inbound Album'")
            .fetch_one(&db.pool)
            .await
            .expect("releases");
    assert_eq!(releases, 1, "both discs fold onto one canonical release");
    let attached: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork a \
         JOIN release r ON r.public_id = a.owner_public_id \
         WHERE a.owner_kind = 'release' AND a.source_kind = 'auto_ingest' \
           AND r.title = 'Inbound Album' AND a.retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("artwork");
    assert_eq!(
        attached, 1,
        "the release-root cover becomes the release artwork"
    );
    let cover_audits: Vec<String> = sqlx::query_scalar(
        "SELECT detail FROM operations_audit WHERE action = 'ingest.cover' ORDER BY id",
    )
    .fetch_all(&db.pool)
    .await
    .expect("cover audits");
    assert_eq!(
        cover_audits.len(),
        2,
        "each disc job audited its cover outcome: {cover_audits:?}"
    );
    assert!(
        cover_audits
            .iter()
            .any(|detail| detail.contains("attached") && detail.contains("origin=file:cover.jpg")),
        "the cover attached from the release root: {cover_audits:?}"
    );
    assert!(
        cover_audits
            .iter()
            .any(|detail| detail.contains("already has current artwork")),
        "the second disc job observed the existing artwork: {cover_audits:?}"
    );

    db.cleanup().await;
}

/// ADR-0066: the production `Monstrosity (USA)` layout — numbered band
/// photographs at the discography root, album subdirectories as the ingest
/// candidates — gives the Artist a primary image and a gallery during
/// automatic ingestion.
#[tokio::test]
#[allow(clippy::too_many_lines)] // watcher scan, ingest, and artist-artwork assertions in one durable scenario
async fn watcher_attaches_numbered_band_photos_as_artist_artwork() {
    use melodee_api::job_handlers::{AutoIngestHandler, IngestHandler};
    use melodee_api::jobs_runtime;
    use melodee_api::store::auto_ingest;
    use melodee_domain::jobs::{JobId, JobKind};

    let db = TestDb::create().await;
    let space = Space::create(&db, "watcher-band-photos").await;
    // The volume mount is <root>/library; the watcher's drop tree is the
    // sibling <root>/inbound (ADR-0047).
    let mount = space.root.join("library").to_string_lossy().to_string();
    sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
        .bind(&mount)
        .bind(space.volume_id)
        .execute(&db.pool)
        .await
        .expect("mount path");
    let at = Timestamp::from_millis(1_700_000_000_000);
    auto_ingest::ensure_volume_watchers(&db.pool, at)
        .await
        .expect("seed watcher");
    // The production discography layout: the band photographs sit at the
    // discography root while the album directory (and its disc subdirectory)
    // are the watcher candidates.
    let discography = space
        .root
        .join("inbound/incoming/Inbound Band - Discography");
    let album = discography.join("2024 - Inbound Album");
    Space::tagged_mp3(
        &album.join("Disc 1"),
        "01 - Inbound Song.mp3",
        440,
        &[
            ("title", "Inbound Song"),
            ("artist", "Inbound Band"),
            ("album", "Inbound Album"),
            ("album_artist", "Inbound Band"),
            ("track", "1/1"),
            ("date", "2024"),
        ],
    );
    for (name, color) in [("Band 01.jpg", "blue"), ("Band 02.jpg", "green")] {
        let status = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                &format!(
                    "color=c={color}:s=500x500:d=1,drawbox=x=0:y=0:w=250:h=250:color=gray:t=fill"
                ),
                "-frames:v",
                "1",
                discography.join(name).to_string_lossy().as_ref(),
            ])
            .status()
            .expect("ffmpeg available for the ingest suite");
        assert!(status.success(), "band photo fixture generation failed");
    }

    let scan_payload = serde_json::json!({
        "action": "autoIngest",
        "volume": space.volume.public_id().to_hyphenated(),
    })
    .to_string();
    let enqueue_scan = |payload: String, at: Timestamp| {
        let pool = db.pool.clone();
        async move {
            let job = JobId::generate();
            melodee_api::store::jobs::enqueue_with_argument(
                &pool,
                job,
                JobKind::AutoIngest,
                0,
                &[],
                at,
                &payload,
            )
            .await
            .expect("enqueue scan");
            let internal: i64 = sqlx::query_scalar("SELECT id FROM job WHERE public_id = $1")
                .bind(job.public_id().as_uuid())
                .fetch_one(&pool)
                .await
                .expect("scan job id");
            let schedule_id: i64 =
                sqlx::query_scalar("SELECT id FROM job_schedule WHERE kind = 'auto_ingest'")
                    .fetch_one(&pool)
                    .await
                    .expect("watcher schedule");
            sqlx::query(
                "INSERT INTO job_schedule_occurrence (schedule_id, occurrence_at, job_id) \
                 VALUES ($1, now(), $2)",
            )
            .bind(schedule_id)
            .bind(internal)
            .execute(&pool)
            .await
            .expect("occurrence");
            jobs_runtime::run_once_kind(
                &pool,
                "watcher-worker",
                &AutoIngestHandler::new(),
                at,
                60_000,
                JobKind::AutoIngest,
            )
            .await
            .expect("scan run")
            .expect("scan claimed")
        }
    };
    // First sighting defers (ADR-0051); the second stable scan enqueues the
    // one album candidate.
    let first_scan = enqueue_scan(scan_payload.clone(), at).await;
    assert_eq!(first_scan.state, "succeeded", "{first_scan:?}");
    let stable_scan = enqueue_scan(
        scan_payload.clone(),
        Timestamp::from_millis(1_700_000_060_000),
    )
    .await;
    assert_eq!(stable_scan.state, "succeeded", "{stable_scan:?}");
    let enqueued: i64 =
        sqlx::query_scalar("SELECT count(*) FROM job WHERE kind = 'ingest' AND state = 'queued'")
            .fetch_one(&db.pool)
            .await
            .expect("queued ingest");
    assert_eq!(
        enqueued, 1,
        "the album disc directory enqueues one ingest job"
    );

    let ingest = jobs_runtime::run_once_kind(
        &db.pool,
        "ingest-worker",
        &IngestHandler::new(),
        Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_millis()
                .try_into()
                .unwrap_or(u64::MAX),
        ),
        120_000,
        JobKind::Ingest,
    )
    .await
    .expect("ingest run")
    .expect("ingest claimed");
    assert_eq!(ingest.state, "succeeded", "{ingest:?}");

    // The band photographs became the Artist's imagery (ADR-0066): the first
    // verifiable photograph is the primary, both are gallery additions.
    let primary: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork a \
         JOIN artist ar ON ar.public_id = a.owner_public_id \
         WHERE a.owner_kind = 'artist' AND a.role = 'primary' \
           AND a.source_kind = 'auto_ingest' AND a.retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("primary artist artwork");
    assert_eq!(
        primary, 1,
        "the first band photograph is the Artist primary"
    );
    let additional: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork a \
         JOIN artist ar ON ar.public_id = a.owner_public_id \
         WHERE a.owner_kind = 'artist' AND a.role = 'additional' \
           AND a.source_kind = 'auto_ingest' AND a.retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("additional artist artwork");
    assert_eq!(
        additional, 2,
        "both band photographs join the Artist gallery"
    );
    let audits: Vec<String> = sqlx::query_scalar(
        "SELECT action || ': ' || detail FROM operations_audit \
         WHERE action IN ('ingest.artist_artwork', 'ingest.artist_gallery') ORDER BY id",
    )
    .fetch_all(&db.pool)
    .await
    .expect("artist artwork audits");
    assert!(
        audits
            .iter()
            .any(|detail| detail.contains("ingest.artist_artwork")
                && detail.contains("attached")
                && detail.contains("origin=file:Band 01.jpg")),
        "the first band photograph attached as primary from the discography root: {audits:?}"
    );
    assert!(
        audits.iter().any(|detail| detail.contains("ingest.artist_gallery")
            && detail.contains("attached=2")),
        "the gallery attached both band photographs: {audits:?}"
    );

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end same-quality conflict scenario
async fn lossless_vs_normalized_lossless_variant_ties_and_keeps_the_incumbent() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "lossless-tie").await;
    let workspace = WorkDir::create("lossless-tie").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);

    // The watched tree lives under the inbound sibling of the volume root
    // (ADR-0047) so the ADR-0056 quarantine move is exercised for real.
    let album = space.root.join("inbound/Album");
    std::fs::create_dir_all(&album).expect("inbound album");
    let alpha = space.tone("inbound/Album/alpha.flac", 440, 1);
    let beta = space.tone("inbound/Album/beta.flac", 660, 1);

    let first_operation = OperationId::generate();
    let first = release(
        first_operation,
        "Lossless Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![
            track(&alpha, "Alpha", 1, &["Artist One"], false),
            track(&beta, "Beta", 2, &["Artist One"], false),
        ],
    );
    let first_report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &first,
        &workspace,
        now,
    )
    .await
    .expect("first ingest");
    assert_eq!(first_report.effects.tracks_created, 2);

    let beta_preferred: i64 = sqlx::query_scalar(
        "SELECT preferred_asset_id FROM track WHERE title = 'Beta' AND retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("beta preferred asset");
    let beta_lineage: Option<String> =
        sqlx::query_scalar("SELECT source_lineage FROM media_asset WHERE id = $1")
            .bind(beta_preferred)
            .fetch_one(&db.pool)
            .await
            .expect("beta lineage");
    assert_eq!(
        beta_lineage.as_deref(),
        Some("verified_lossless"),
        "a normalized FLAC records its lossless source lineage"
    );

    // A different FLAC for the same song arrives at the slot held by Alpha.
    // The incumbent Beta was normalized from lossless, so the two lossless
    // rips tie at the canonical post-normalization profile and the incumbent
    // must win instead of an endless incoming-lossless-beats-stored loop.
    let beta_other = space.tone("inbound/Album/beta-other.flac", 880, 1);
    let second_operation = OperationId::generate();
    let second = release(
        second_operation,
        "Lossless Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&beta_other, "Beta", 1, &["Artist One"], false)],
    );
    let second_report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &second,
        &workspace,
        now,
    )
    .await
    .expect("second ingest");
    assert_eq!(second_report.tracks.len(), 1);
    assert_eq!(
        second_report.tracks[0].action,
        TrackAction::Rejected,
        "the incumbent lossless asset wins the tie: {:?}",
        second_report.tracks
    );

    let still_preferred: i64 = sqlx::query_scalar(
        "SELECT preferred_asset_id FROM track WHERE title = 'Beta' AND retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("beta preferred asset after tie");
    assert_eq!(
        still_preferred, beta_preferred,
        "a tie must never swap the preferred asset"
    );
    let beta_assets: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM media_asset a JOIN track t ON t.id = a.track_id \
         WHERE t.title = 'Beta' AND t.retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("beta assets");
    assert_eq!(beta_assets, 1, "no redundant asset is published on a tie");

    assert!(
        !beta_other.exists(),
        "the losing source left the watched tree"
    );
    assert!(
        space
            .root
            .join("inbound/.quarantine-variant-conflicts/Album/beta-other.flac")
            .exists(),
        "the losing source is quarantined inside the inbound root"
    );

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end ADR-0056 replace scenario
async fn adr_0056_replace_upgrades_preferred_asset_and_records_post_swap_quality() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "replace-upgrade").await;
    let workspace = WorkDir::create("replace-upgrade").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let alpha = space.tone("alpha.mp3", 440, 1);
    let beta = space.tone("beta.mp3", 550, 1);

    let first_operation = OperationId::generate();
    let first = release(
        first_operation,
        "Replace Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![
            track(&alpha, "Alpha", 1, &["Artist One"], false),
            track(&beta, "Beta", 2, &["Artist One"], false),
        ],
    );
    let first_report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &first,
        &workspace,
        now,
    )
    .await
    .expect("first ingest");
    assert_eq!(first_report.effects.tracks_created, 2);

    let (beta_id, beta_preferred): (i64, i64) = sqlx::query_as(
        "SELECT id, preferred_asset_id FROM track WHERE title = 'Beta' AND retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("beta track");

    // A lossless arrival for the same song at the slot held by Alpha resolves
    // to the existing Beta Track and is strictly better than its lossy asset.
    let better = space.tone("beta-better.flac", 660, 1);
    let second_operation = OperationId::generate();
    let second = release(
        second_operation,
        "Replace Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&better, "Beta", 1, &["Artist One"], false)],
    );
    let second_report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &second,
        &workspace,
        now,
    )
    .await
    .expect("replace ingest");
    assert_eq!(second_report.tracks.len(), 1);
    assert_eq!(second_report.tracks[0].action, TrackAction::Published);
    assert_eq!(
        second_report.effects.tracks_reused, 1,
        "the canonical Track is reused, not created"
    );
    assert_eq!(
        second_report.effects.assets_created, 1,
        "the better audio creates the new preferred asset"
    );
    assert!(
        second_report.tracks[0].track.is_some(),
        "the report names the reused canonical Track"
    );
    assert!(
        second_report.tracks[0].asset_id.is_some(),
        "the report names the swapped asset"
    );
    assert_eq!(
        second_report.tracks[0]
            .track
            .as_ref()
            .expect("track")
            .id
            .raw(),
        beta_id
    );

    let (new_preferred, new_lineage): (i64, Option<String>) = sqlx::query_as(
        "SELECT a.id, a.source_lineage FROM media_asset a \
         JOIN track t ON t.id = a.track_id WHERE t.id = $1 \
         ORDER BY a.id DESC LIMIT 1",
    )
    .bind(beta_id)
    .fetch_one(&db.pool)
    .await
    .expect("new asset");
    assert_ne!(
        new_preferred, beta_preferred,
        "the preferred asset upgraded"
    );
    assert_eq!(new_lineage.as_deref(), Some("verified_lossless"));
    let preferred_now: i64 =
        sqlx::query_scalar("SELECT preferred_asset_id FROM track WHERE id = $1")
            .bind(beta_id)
            .fetch_one(&db.pool)
            .await
            .expect("preferred now");
    assert_eq!(preferred_now, new_preferred);

    let assessed_asset: Option<i64> = sqlx::query_scalar(
        "SELECT asset_id FROM quality_assessment \
         WHERE track_id = $1 AND retired_at IS NULL",
    )
    .bind(beta_id)
    .fetch_optional(&db.pool)
    .await
    .expect("quality assessment");
    assert_eq!(
        assessed_asset,
        Some(new_preferred),
        "the swapped asset carries a current MQS assessment"
    );

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // two ADR-0056 merge routes in one scenario
async fn adr_0056_merge_counts_reused_tracks_and_membership_additions() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "merge-counters").await;
    let workspace = WorkDir::create("merge-counters").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let gamma = space.tone("gamma.mp3", 440, 1);
    let delta = space.tone("delta.mp3", 550, 1);
    let epsilon = space.tone("epsilon.mp3", 660, 1);

    let source_release = release(
        OperationId::generate(),
        "Source Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&gamma, "Gamma", 1, &["Artist One"], false)],
    );
    pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &source_release,
        &workspace,
        now,
    )
    .await
    .expect("source release");

    let target_release = release(
        OperationId::generate(),
        "Merge Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2002,
        vec![track(&delta, "Delta", 1, &["Artist One"], false)],
    );
    pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &target_release,
        &workspace,
        now,
    )
    .await
    .expect("target release");

    // Byte-identical merge: Gamma exists on another release and collides with
    // Delta's slot, so the verified bytes are appended to this release.
    let exact_merge = release(
        OperationId::generate(),
        "Merge Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2002,
        vec![track(&gamma, "Gamma", 1, &["Artist One"], false)],
    );
    let exact_report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &exact_merge,
        &workspace,
        now,
    )
    .await
    .expect("exact merge");
    assert_eq!(exact_report.tracks[0].action, TrackAction::Reused);
    assert_eq!(exact_report.effects.tracks_reused, 1);
    assert_eq!(exact_report.effects.assets_reused, 1);
    assert_eq!(exact_report.effects.memberships_added, 1);

    // Different-bytes merge: the canonical Gamma Track is appended because the
    // incoming file is not byte-identical.
    let other_release = release(
        OperationId::generate(),
        "Other Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2003,
        vec![track(&epsilon, "Epsilon", 1, &["Artist One"], false)],
    );
    pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &other_release,
        &workspace,
        now,
    )
    .await
    .expect("other release");
    let gamma_variant = space.tone("gamma-variant.mp3", 880, 1);
    let semantic_merge = release(
        OperationId::generate(),
        "Other Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2003,
        vec![track(&gamma_variant, "Gamma", 1, &["Artist One"], false)],
    );
    let semantic_report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &semantic_merge,
        &workspace,
        now,
    )
    .await
    .expect("semantic merge");
    assert_eq!(semantic_report.tracks[0].action, TrackAction::Reused);
    assert_eq!(semantic_report.effects.tracks_reused, 1);
    assert_eq!(semantic_report.effects.memberships_added, 1);

    db.cleanup().await;
}

#[tokio::test]
async fn concurrent_end_additions_do_not_race_the_membership_position() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "addition-race").await;
    let workspace = WorkDir::create("addition-race").expect("workspace");
    let other_workspace = WorkDir::create("addition-race-other").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let alpha = space.tone("race-alpha.mp3", 440, 1);
    let base = release(
        OperationId::generate(),
        "Race Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&alpha, "Alpha", 1, &["Artist One"], false)],
    );
    pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &base,
        &workspace,
        now,
    )
    .await
    .expect("base release");

    let beta = space.tone("race-beta.mp3", 550, 1);
    let gamma = space.tone("race-gamma.mp3", 660, 1);
    let beta_release = release(
        OperationId::generate(),
        "Race Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&beta, "Beta", 1, &["Artist One"], false)],
    );
    let gamma_release = release(
        OperationId::generate(),
        "Race Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&gamma, "Gamma", 1, &["Artist One"], false)],
    );

    let (beta_result, gamma_result) = tokio::join!(
        pipeline::ingest_release(
            &db.pool,
            &space.volume,
            space.volume_id,
            space.volume.owner_epoch(),
            &beta_release,
            &workspace,
            now,
        ),
        pipeline::ingest_release(
            &db.pool,
            &space.volume,
            space.volume_id,
            space.volume.owner_epoch(),
            &gamma_release,
            &other_workspace,
            now,
        ),
    );
    let beta_report = beta_result.expect("concurrent beta ingest");
    let gamma_report = gamma_result.expect("concurrent gamma ingest");
    assert_eq!(beta_report.effects.memberships_added, 1);
    assert_eq!(gamma_report.effects.memberships_added, 1);

    let release_id: i64 = sqlx::query_scalar(
        "SELECT id FROM release WHERE title = 'Race Album' AND retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("release");
    let positions: Vec<(i16, bool)> = sqlx::query_as(
        "SELECT position, is_addition FROM release_membership \
         WHERE release_id = $1 AND disc_number = 1 ORDER BY position",
    )
    .bind(release_id)
    .fetch_all(&db.pool)
    .await
    .expect("positions");
    assert_eq!(
        positions,
        vec![(1, false), (2, true), (3, true)],
        "concurrent appends take distinct positions instead of failing"
    );

    db.cleanup().await;
}

#[tokio::test]
async fn swap_preferred_asset_refuses_a_stale_attempt() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "swap-fence").await;
    let workspace = WorkDir::create("swap-fence").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let tone = space.tone("fence.mp3", 440, 1);
    let input = release(
        OperationId::generate(),
        "Fence Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&tone, "Fence Song", 1, &["Artist One"], false)],
    );
    pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        now,
    )
    .await
    .expect("ingest");

    let track_id: i64 = sqlx::query_scalar(
        "SELECT id FROM track WHERE title = 'Fence Song' AND retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("track");
    let asset = AssetFacts {
        digest_algorithm: "sha256",
        content_digest: "0000000000000000000000000000000000000000000000000000000000000000",
        byte_size: 1,
        media_format: "mp3",
        sample_rate_hz: Some(48_000),
        channel_count: Some(2),
        duration_ms: Some(1_000),
        bitrate_kbps: Some(320),
        source_lineage: Some("verified_encoded"),
    };
    let location = LocationInput {
        volume_id: space.volume_id,
        relative_path: "never-published.mp3",
        byte_size: 1,
        generation: 1,
        owner_epoch: i64::try_from(space.volume.owner_epoch()).unwrap_or(i64::MAX),
    };
    let result = melodee_api::store::ingest::swap_preferred_asset(
        &db.pool,
        track_id,
        &asset,
        &location,
        None,
        Some(AttemptFence {
            job: 999_999,
            owner_epoch: 1,
        }),
    )
    .await;
    assert!(
        matches!(result, Err(melodee_api::store::StoreError::StaleAttempt)),
        "a stale attempt must not select the preferred asset: {result:?}"
    );

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // watcher scan, replace ingest, consume in one scenario
async fn watcher_consumes_a_drop_resolved_by_adr_0056_replace() {
    use melodee_api::job_handlers::{AutoIngestHandler, IngestHandler};
    use melodee_api::jobs_runtime;
    use melodee_api::store::auto_ingest;
    use melodee_domain::jobs::{JobId, JobKind};

    let db = TestDb::create().await;
    let space = Space::create(&db, "watcher-replace").await;
    let workspace = WorkDir::create("watcher-replace").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);

    // The canonical release already exists with two lossy Tracks. The incoming
    // drop contains a higher-bitrate copy of Song Two at the slot occupied by
    // Song One, which is exactly the ADR-0056 replace route.
    let one = space.tone("song-one.mp3", 440, 1);
    let two = space.tone("song-two.mp3", 550, 1);
    let existing = release(
        OperationId::generate(),
        "Inbound Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Inbound Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![
            track(&one, "Inbound Song One", 1, &["Inbound Artist"], false),
            track(&two, "Inbound Song Two", 2, &["Inbound Artist"], false),
        ],
    );
    pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &existing,
        &workspace,
        now,
    )
    .await
    .expect("pre-ingest canonical release");
    let (song_two_id, old_preferred): (i64, i64) = sqlx::query_as(
        "SELECT id, preferred_asset_id FROM track \
         WHERE title = 'Inbound Song Two' AND retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("song two");

    let mount = space.root.join("library").to_string_lossy().to_string();
    sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
        .bind(&mount)
        .bind(space.volume_id)
        .execute(&db.pool)
        .await
        .expect("mount path");
    auto_ingest::ensure_volume_watchers(&db.pool, now)
        .await
        .expect("seed watcher");
    let album = space
        .root
        .join("inbound/incoming/Inbound Artist - Inbound Album");
    Space::tagged_mp3(
        &album,
        "01 - Inbound Song Two.mp3",
        550,
        &[
            ("title", "Inbound Song Two"),
            ("artist", "Inbound Artist"),
            ("album", "Inbound Album"),
            ("album_artist", "Inbound Artist"),
            ("track", "1/1"),
            ("date", "2001"),
        ],
    );

    let scan_payload = serde_json::json!({
        "action": "autoIngest",
        "volume": space.volume.public_id().to_hyphenated(),
    })
    .to_string();
    let enqueue_scan = |payload: String, at: Timestamp| {
        let pool = db.pool.clone();
        async move {
            let job = JobId::generate();
            melodee_api::store::jobs::enqueue_with_argument(
                &pool,
                job,
                JobKind::AutoIngest,
                0,
                &[],
                at,
                &payload,
            )
            .await
            .expect("enqueue scan");
            let internal: i64 = sqlx::query_scalar("SELECT id FROM job WHERE public_id = $1")
                .bind(job.public_id().as_uuid())
                .fetch_one(&pool)
                .await
                .expect("scan job id");
            let schedule_id: i64 =
                sqlx::query_scalar("SELECT id FROM job_schedule WHERE kind = 'auto_ingest'")
                    .fetch_one(&pool)
                    .await
                    .expect("watcher schedule");
            sqlx::query(
                "INSERT INTO job_schedule_occurrence (schedule_id, occurrence_at, job_id) \
                 VALUES ($1, now(), $2)",
            )
            .bind(schedule_id)
            .bind(internal)
            .execute(&pool)
            .await
            .expect("occurrence");
            jobs_runtime::run_once_kind(
                &pool,
                "watcher-worker",
                &AutoIngestHandler::new(),
                at,
                60_000,
                JobKind::AutoIngest,
            )
            .await
            .expect("scan run")
            .expect("scan claimed")
        }
    };

    assert_eq!(
        enqueue_scan(scan_payload.clone(), now).await.state,
        "succeeded"
    );
    assert_eq!(
        enqueue_scan(
            scan_payload.clone(),
            Timestamp::from_millis(1_700_000_060_000)
        )
        .await
        .state,
        "succeeded"
    );
    let wall_clock = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let ingest = jobs_runtime::run_once_kind(
        &db.pool,
        "ingest-worker",
        &IngestHandler::new(),
        wall_clock,
        120_000,
        JobKind::Ingest,
    )
    .await
    .expect("ingest run")
    .expect("ingest claimed");
    assert_eq!(ingest.state, "succeeded", "{ingest:?}");

    let effect: (i32, i32) = sqlx::query_as(
        "SELECT tracks_created, tracks_reused FROM ingestion_effect \
         ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&db.pool)
    .await
    .expect("effect counters");
    assert_eq!(
        effect,
        (0, 1),
        "the replace route must report one reused Track for auto-ingest completeness"
    );

    // The next scan sees committed + reused accounting for the only audio file
    // and moves the whole drop out of incoming.
    let final_scan = enqueue_scan(scan_payload, Timestamp::from_millis(1_700_000_180_000)).await;
    assert_eq!(final_scan.state, "succeeded", "{final_scan:?}");
    assert!(
        !album.exists(),
        "a replace-resolved drop is consumed instead of stalling in incoming"
    );
    let new_preferred: i64 =
        sqlx::query_scalar("SELECT preferred_asset_id FROM track WHERE id = $1")
            .bind(song_two_id)
            .fetch_one(&db.pool)
            .await
            .expect("preferred after replace");
    assert_ne!(
        new_preferred, old_preferred,
        "the higher-bitrate drop upgraded the preferred asset"
    );

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // ADR-0059 upgrade + MQS + audit in one scenario
async fn adr_0059_same_slot_higher_quality_upgrades_the_preferred_asset() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "same-slot-upgrade").await;
    let workspace = WorkDir::create("same-slot-upgrade").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let lossy = space.tone("slot.mp3", 440, 1);

    let first = release(
        OperationId::generate(),
        "Slot Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&lossy, "Slot Song", 1, &["Artist One"], false)],
    );
    pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &first,
        &workspace,
        now,
    )
    .await
    .expect("first ingest");
    let (track_id, old_preferred): (i64, i64) = sqlx::query_as(
        "SELECT id, preferred_asset_id FROM track WHERE title = 'Slot Song' AND retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("track");

    let lossless = space.tone("slot.flac", 660, 1);
    let second = release(
        OperationId::generate(),
        "Slot Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&lossless, "Slot Song", 1, &["Artist One"], false)],
    );
    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &second,
        &workspace,
        now,
    )
    .await
    .expect("same-slot upgrade");
    assert_eq!(report.tracks[0].action, TrackAction::Published);
    assert_eq!(report.effects.tracks_reused, 1);
    assert_eq!(report.effects.assets_created, 1);
    assert_eq!(
        report.tracks[0].track.as_ref().expect("track").id.raw(),
        track_id
    );

    let (new_preferred, new_lineage): (i64, Option<String>) = sqlx::query_as(
        "SELECT id, source_lineage FROM media_asset WHERE id = \
         (SELECT preferred_asset_id FROM track WHERE id = $1)",
    )
    .bind(track_id)
    .fetch_one(&db.pool)
    .await
    .expect("new preferred");
    assert_ne!(new_preferred, old_preferred);
    assert_eq!(new_lineage.as_deref(), Some("verified_lossless"));
    let assessed: Option<i64> = sqlx::query_scalar(
        "SELECT asset_id FROM quality_assessment WHERE track_id = $1 AND retired_at IS NULL",
    )
    .bind(track_id)
    .fetch_optional(&db.pool)
    .await
    .expect("assessment");
    assert_eq!(assessed, Some(new_preferred));
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM operations_audit WHERE action = 'ingest.audio_upgraded'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("audit");
    assert_eq!(audited, 1, "every automatic upgrade is audited");

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end scenario
async fn adr_0059_same_slot_equal_or_lower_quality_keeps_the_incumbent() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "same-slot-keep").await;
    let workspace = WorkDir::create("same-slot-keep").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);

    // Scenario 1: lossless incumbent, lossy same-slot arrival.
    let lossless = space.tone("keep.flac", 440, 1);
    let first = release(
        OperationId::generate(),
        "Keep Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&lossless, "Keep Song", 1, &["Artist One"], false)],
    );
    pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &first,
        &workspace,
        now,
    )
    .await
    .expect("lossless first");
    let incumbent: i64 = sqlx::query_scalar(
        "SELECT preferred_asset_id FROM track WHERE title = 'Keep Song' AND retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("preferred");

    let lossy = space.tone("keep.mp3", 660, 1);
    let second = release(
        OperationId::generate(),
        "Keep Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&lossy, "Keep Song", 1, &["Artist One"], false)],
    );
    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &second,
        &workspace,
        now,
    )
    .await
    .expect("lossy same-slot");
    assert_eq!(report.tracks[0].action, TrackAction::Reused);
    assert_eq!(report.effects.assets_created, 0);
    assert_eq!(report.effects.assets_reused, 1);
    let after_lossy: i64 = sqlx::query_scalar(
        "SELECT preferred_asset_id FROM track WHERE id = \
                            (SELECT id FROM track WHERE title = 'Keep Song')",
    )
    .fetch_one(&db.pool)
    .await
    .expect("preferred after lossy");
    assert_eq!(
        after_lossy, incumbent,
        "a lower-quality arrival never downgrades"
    );

    // Scenario 2: a different lossless rip ties and keeps the incumbent.
    let other_lossless = space.tone("keep-other.flac", 880, 1);
    let third = release(
        OperationId::generate(),
        "Keep Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(
            &other_lossless,
            "Keep Song",
            1,
            &["Artist One"],
            false,
        )],
    );
    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &third,
        &workspace,
        now,
    )
    .await
    .expect("lossless tie");
    assert_eq!(report.tracks[0].action, TrackAction::Reused);
    assert_eq!(report.effects.assets_created, 0);
    let after_tie: i64 = sqlx::query_scalar(
        "SELECT preferred_asset_id FROM track WHERE title = 'Keep Song' AND retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("preferred after tie");
    assert_eq!(after_tie, incumbent, "a lossless tie keeps the incumbent");
    let assets: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM media_asset a JOIN track t ON t.id = a.track_id \
         WHERE t.title = 'Keep Song'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("assets");
    assert_eq!(assets, 1, "no redundant asset is published");
    let upgrades: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM operations_audit WHERE action = 'ingest.audio_upgraded'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("audit");
    assert_eq!(upgrades, 0);

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end DSD conversion scenario
async fn dsf_source_is_normalized_published_and_recorded_as_lossless() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "dsf-source").await;
    let workspace = WorkDir::create("dsf-source").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let dsf = space.dsf("inbound/DSD Album/01 - DSD Song.dsf", 862);

    let input = release(
        OperationId::generate(),
        "DSD Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&dsf, "DSD Song", 1, &["Artist One"], false)],
    );
    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        now,
    )
    .await
    .expect("DSF ingest");
    assert_eq!(report.effects.tracks_created, 1);
    assert_eq!(report.effects.assets_created, 1);

    let (format, lineage, bitrate_kbps, sample_rate_hz, content_digest): (
        String,
        Option<String>,
        Option<i32>,
        Option<i32>,
        String,
    ) = sqlx::query_as(
        "SELECT a.media_format, a.source_lineage, a.bitrate_kbps, a.sample_rate_hz, \
                a.content_digest \
         FROM media_asset a JOIN track t ON t.preferred_asset_id = a.id \
         WHERE t.title = 'DSD Song' AND t.retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("published DSD asset");
    assert_eq!(format, "mp3", "DSD is published as the stored MP3 profile");
    assert_eq!(
        lineage.as_deref(),
        Some("verified_lossless"),
        "a normalized DSD source records lossless lineage"
    );
    assert_eq!(bitrate_kbps, Some(320));
    assert_eq!(sample_rate_hz, Some(48_000));
    assert_eq!(content_digest.len(), 64);

    let source_digest: String = sqlx::query_scalar(
        "SELECT d.source_digest FROM media_asset_source_digest d \
         JOIN media_asset a ON a.id = d.media_asset_id \
         JOIN track t ON t.preferred_asset_id = a.id \
         WHERE t.title = 'DSD Song' AND t.retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("DSD source digest recorded");
    assert_ne!(
        source_digest, content_digest,
        "the source DSF digest differs from the published MP3 digest"
    );

    let relative_path: String = sqlx::query_scalar(
        "SELECT l.relative_path FROM asset_location l \
         JOIN track t ON t.preferred_asset_id = l.asset_id \
         WHERE t.title = 'DSD Song' AND t.retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("published location");
    let object = space
        .volume
        .object_path(&relative_path)
        .expect("safe published path");
    assert!(object.exists(), "the converted MP3 is published");
    assert!(
        std::path::Path::new(&relative_path)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("mp3")),
        "stored object is MP3"
    );

    db.cleanup().await;
}

#[tokio::test]
async fn aiff_source_is_normalized_published_and_recorded_as_lossless() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "aiff-source").await;
    let workspace = WorkDir::create("aiff-source").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let aiff = space.tone("aiff-source.aiff", 440, 1);

    let input = release(
        OperationId::generate(),
        "AIFF Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2002,
        vec![track(&aiff, "AIFF Song", 1, &["Artist One"], false)],
    );
    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        now,
    )
    .await
    .expect("AIFF ingest");
    assert_eq!(report.effects.tracks_created, 1);
    assert_eq!(report.effects.assets_created, 1);

    let (format, lineage, bitrate_kbps, sample_rate_hz, content_digest): (
        String,
        Option<String>,
        Option<i32>,
        Option<i32>,
        String,
    ) = sqlx::query_as(
        "SELECT a.media_format, a.source_lineage, a.bitrate_kbps, a.sample_rate_hz, \
                a.content_digest \
         FROM media_asset a JOIN track t ON t.preferred_asset_id = a.id \
         WHERE t.title = 'AIFF Song' AND t.retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("published AIFF asset");
    assert_eq!(format, "mp3", "AIFF is published as the stored MP3 profile");
    assert_eq!(
        lineage.as_deref(),
        Some("verified_lossless"),
        "uncompressed AIFF PCM records lossless lineage"
    );
    assert_eq!(bitrate_kbps, Some(320));
    assert_eq!(sample_rate_hz, Some(48_000));
    assert_eq!(content_digest.len(), 64);

    let source_digest: String = sqlx::query_scalar(
        "SELECT d.source_digest FROM media_asset_source_digest d \
         JOIN media_asset a ON a.id = d.media_asset_id \
         JOIN track t ON t.preferred_asset_id = a.id \
         WHERE t.title = 'AIFF Song' AND t.retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("AIFF source digest recorded");
    assert_ne!(
        source_digest, content_digest,
        "the source AIFF digest differs from the published MP3 digest"
    );

    let relative_path: String = sqlx::query_scalar(
        "SELECT l.relative_path FROM asset_location l \
         JOIN track t ON t.preferred_asset_id = l.asset_id \
         WHERE t.title = 'AIFF Song' AND t.retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("published location");
    let object = space
        .volume
        .object_path(&relative_path)
        .expect("safe published path");
    assert!(object.exists(), "the converted MP3 is published");
    assert!(
        Path::new(&relative_path)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("mp3")),
        "stored object is MP3"
    );

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end scenario
async fn adr_0060_identical_non_mp3_source_reuses_the_committed_asset() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "source-digest").await;
    let workspace = WorkDir::create("source-digest").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let flac = space.tone("source-digest.flac", 440, 1);

    let first = release(
        OperationId::generate(),
        "Source Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&flac, "Source Song", 1, &["Artist One"], false)],
    );
    pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &first,
        &workspace,
        now,
    )
    .await
    .expect("first ingest");

    let (asset_id, published_digest): (i64, String) =
        sqlx::query_as("SELECT id, content_digest FROM media_asset ORDER BY id LIMIT 1")
            .fetch_one(&db.pool)
            .await
            .expect("published asset");
    let recorded_source: String =
        sqlx::query_scalar("SELECT source_digest FROM media_asset_source_digest")
            .fetch_one(&db.pool)
            .await
            .expect("source digest recorded");
    assert_ne!(
        recorded_source, published_digest,
        "the source FLAC digest differs from the normalized MP3 digest"
    );
    let recorded_asset: i64 =
        sqlx::query_scalar("SELECT media_asset_id FROM media_asset_source_digest")
            .fetch_one(&db.pool)
            .await
            .expect("source digest asset");
    assert_eq!(recorded_asset, asset_id);

    // The identical FLAC on a second Release must hit the source-digest lookup
    // and reuse the committed asset instead of decoding and transcoding again.
    let second = release(
        OperationId::generate(),
        "Second Source Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2002,
        vec![track(&flac, "Source Song", 1, &["Artist One"], false)],
    );
    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &second,
        &workspace,
        now,
    )
    .await
    .expect("source-digest reuse");
    assert_eq!(report.tracks[0].action, TrackAction::Reused);
    assert_eq!(report.effects.tracks_reused, 1);
    assert_eq!(report.effects.assets_created, 0);
    assert_eq!(report.effects.memberships_added, 1);
    assert_eq!(
        report.tracks[0]
            .asset_id
            .map(melodee_domain::MediaAssetId::raw),
        Some(asset_id)
    );
    let assets: i64 = sqlx::query_scalar("SELECT count(*) FROM media_asset")
        .fetch_one(&db.pool)
        .await
        .expect("asset count");
    assert_eq!(assets, 1, "the normalized asset is not re-published");
    let source_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM media_asset_source_digest")
        .fetch_one(&db.pool)
        .await
        .expect("source rows");
    assert_eq!(
        source_rows, 1,
        "the reuse does not duplicate lookup evidence"
    );

    // The source-digest hit is byte evidence, not semantic identity: a different
    // title/Artist must enter the existing identity-conflict review instead of
    // silently attaching to the first owner.
    let conflict = release(
        OperationId::generate(),
        "Other Source Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2003,
        vec![track(&flac, "Other Source Song", 1, &["Artist One"], false)],
    );
    let conflict_report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &conflict,
        &workspace,
        now,
    )
    .await
    .expect("source-digest conflict");
    assert_eq!(conflict_report.reviews.len(), 1);
    assert_eq!(
        conflict_report.reviews[0].reason, "ingest.identity_conflict",
        "a source-digest hit still requires semantic identity compatibility"
    );
    assert_eq!(conflict_report.effects.tracks_created, 0);

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end scenario
async fn adr_0061_remaster_suffix_folds_to_the_canonical_track_and_live_stays_distinct() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "track-fold").await;
    let workspace = WorkDir::create("track-fold").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let clean = space.tone("vienna.mp3", 440, 1);

    let first = release(
        OperationId::generate(),
        "Fold Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&clean, "Vienna", 1, &["Artist One"], false)],
    );
    pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &first,
        &workspace,
        now,
    )
    .await
    .expect("clean ingest");
    let clean_track: i64 =
        sqlx::query_scalar("SELECT id FROM track WHERE title = 'Vienna' AND retired_at IS NULL")
            .fetch_one(&db.pool)
            .await
            .expect("clean track");

    // A remaster-tagged copy is the same canonical Track; the edition suffix is
    // stripped before identity matching.
    let remaster = space.tone("vienna-remaster.mp3", 660, 1);
    let second = release(
        OperationId::generate(),
        "Fold Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(
            &remaster,
            "Vienna (2008 Remaster)",
            1,
            &["Artist One"],
            false,
        )],
    );
    let folded = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &second,
        &workspace,
        now,
    )
    .await
    .expect("remaster ingest");
    assert_eq!(folded.tracks[0].action, TrackAction::Reused);
    assert_eq!(folded.effects.tracks_created, 0);
    assert_eq!(folded.effects.tracks_reused, 1);
    assert_eq!(folded.effects.memberships_added, 0);
    assert_eq!(
        folded.tracks[0].track.as_ref().expect("track").id.raw(),
        clean_track
    );
    let tracks: i64 = sqlx::query_scalar("SELECT count(*) FROM track WHERE retired_at IS NULL")
        .fetch_one(&db.pool)
        .await
        .expect("track count");
    assert_eq!(
        tracks, 1,
        "the remaster suffix does not create a duplicate Track"
    );
    let memberships: i64 = sqlx::query_scalar("SELECT count(*) FROM release_membership")
        .fetch_one(&db.pool)
        .await
        .expect("membership count");
    assert_eq!(
        memberships, 1,
        "the remaster does not append a duplicate addition"
    );

    // A genuinely different performance marker must stay distinct.
    let live = space.tone("vienna-live.mp3", 880, 1);
    let third = release(
        OperationId::generate(),
        "Fold Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&live, "Vienna (Live)", 2, &["Artist One"], false)],
    );
    let distinct = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &third,
        &workspace,
        now,
    )
    .await
    .expect("live ingest");
    assert_eq!(distinct.tracks[0].action, TrackAction::Published);
    assert_eq!(distinct.effects.tracks_created, 1);
    assert_eq!(distinct.effects.memberships_added, 1);
    let live_title: String =
        sqlx::query_scalar("SELECT title FROM track WHERE title = 'Vienna (Live)'")
            .fetch_one(&db.pool)
            .await
            .expect("live track");
    assert_eq!(live_title, "Vienna (Live)");

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end scenario
async fn adr_0062_decorated_reissue_folds_across_years_but_live_stays_distinct() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "release-fold-years").await;
    let workspace = WorkDir::create("release-fold-years").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let original = space.tone("stranger.mp3", 440, 1);

    let first = release(
        OperationId::generate(),
        "The Stranger",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        1977,
        vec![track(&original, "Vienna", 1, &["Artist One"], false)],
    );
    let first_report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &first,
        &workspace,
        now,
    )
    .await
    .expect("original release");
    assert!(first_report.release.as_ref().expect("release").created);

    // A decorated reissue tagged with its reissue year folds onto the original
    // because the incoming title carries an explicit edition suffix and the
    // incoming year is later (ADR-0062-D2b).
    let reissue = space.tone("stranger-30th.mp3", 660, 1);
    let second = release(
        OperationId::generate(),
        "The Stranger (30th Anniversary Edition)",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2008,
        vec![track(&reissue, "Vienna", 2, &["Artist One"], false)],
    );
    let second_report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &second,
        &workspace,
        now,
    )
    .await
    .expect("decorated reissue");
    assert_eq!(
        second_report.release.as_ref().expect("release").id,
        first_report.release.as_ref().expect("release").id,
        "the decorated reissue folds onto the original release"
    );
    assert!(!second_report.release.as_ref().expect("release").created);
    let releases: i64 = sqlx::query_scalar("SELECT count(*) FROM release")
        .fetch_one(&db.pool)
        .await
        .expect("release count");
    assert_eq!(releases, 1);

    // A performance marker is not an edition suffix: a live release stays
    // distinct from the studio release.
    let live = space.tone("stranger-live.mp3", 880, 1);
    let third = release(
        OperationId::generate(),
        "The Stranger (Live)",
        ReleaseKind::Real,
        ReleaseClassification::Live,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2009,
        vec![track(&live, "Vienna", 1, &["Artist One"], false)],
    );
    let third_report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &third,
        &workspace,
        now,
    )
    .await
    .expect("live release");
    assert!(third_report.release.as_ref().expect("release").created);
    let releases: i64 = sqlx::query_scalar("SELECT count(*) FROM release")
        .fetch_one(&db.pool)
        .await
        .expect("release count");
    assert_eq!(
        releases, 2,
        "a live release is not folded into the studio release"
    );

    db.cleanup().await;
}

#[tokio::test]
async fn adr_0062_creation_time_studio_title_normalization_is_audited() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "release-title-normalize").await;
    let workspace = WorkDir::create("release-title-normalize").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let decorated = space.tone("decorated.mp3", 440, 1);

    let input = release(
        OperationId::generate(),
        "The Stranger [Deluxe Edition]",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2008,
        vec![track(&decorated, "Vienna", 1, &["Artist One"], false)],
    );
    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        now,
    )
    .await
    .expect("decorated first release");
    assert!(report.release.as_ref().expect("release").created);
    let (title, key): (String, String) =
        sqlx::query_as("SELECT title, title_key FROM release LIMIT 1")
            .fetch_one(&db.pool)
            .await
            .expect("release row");
    assert_eq!(
        title, "The Stranger",
        "the studio title is stored immediately"
    );
    assert_eq!(key, "the stranger");
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM operations_audit WHERE action = 'release.title_normalized'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("normalization audit");
    assert_eq!(audited, 1, "creation-time normalization is audited");

    db.cleanup().await;
}

#[tokio::test]
async fn adr_0059_active_asset_lock_suppresses_the_same_slot_upgrade() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "asset-lock").await;
    let workspace = WorkDir::create("asset-lock").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let lossy = space.tone("locked.mp3", 440, 1);

    let first = release(
        OperationId::generate(),
        "Locked Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&lossy, "Locked Song", 1, &["Artist One"], false)],
    );
    pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &first,
        &workspace,
        now,
    )
    .await
    .expect("first ingest");
    let (track_id, track_public_id, preferred): (i64, sqlx::types::Uuid, i64) = sqlx::query_as(
        "SELECT id, public_id, preferred_asset_id FROM track \
         WHERE title = 'Locked Song' AND retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("track");
    melodee_api::store::correction::lock_track_asset(
        &db.pool,
        PublicId::<melodee_domain::kind::Track>::from_uuid(track_public_id),
        "test",
        "editorial lock",
    )
    .await
    .expect("asset lock");

    let lossless = space.tone("locked.flac", 660, 1);
    let second = release(
        OperationId::generate(),
        "Locked Album",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Artist One".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        vec![track(&lossless, "Locked Song", 1, &["Artist One"], false)],
    );
    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &second,
        &workspace,
        now,
    )
    .await
    .expect("locked same-slot");
    assert_eq!(report.tracks[0].action, TrackAction::Reused);
    assert_eq!(report.effects.assets_created, 0);
    let still: i64 = sqlx::query_scalar("SELECT preferred_asset_id FROM track WHERE id = $1")
        .bind(track_id)
        .fetch_one(&db.pool)
        .await
        .expect("preferred");
    assert_eq!(still, preferred, "the lock blocks the automatic upgrade");
    let skipped: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM operations_audit \
         WHERE action = 'ingest.variant_resolved' AND detail LIKE 'upgrade skipped%'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("skip audit");
    assert_eq!(skipped, 1, "the suppressed upgrade is audited");

    db.cleanup().await;
}

#[allow(clippy::too_many_lines)] // one end-to-end CUE split/reimport fixture
#[tokio::test]
async fn single_file_cue_image_is_split_into_published_tracks_and_reuses_on_reimport() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "cue-split").await;
    let workspace = WorkDir::create("cue-split").expect("workspace");
    let now = Timestamp::from_millis(1_700_000_000_000);
    let directory = space.root.join("ABBA - Gold (Christmas) (1996)");
    std::fs::create_dir_all(&directory).expect("release directory");
    let image = directory.join("ABBA - ABBA Gold Christmas.flac");
    let target = image.to_string_lossy().to_string();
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
            "-c:a",
            "flac",
            &target,
        ])
        .status()
        .expect("ffmpeg must be installed for the ingest suite");
    assert!(status.success(), "ffmpeg failed generating the CUE image");
    std::fs::write(
        directory.join("ABBA - ABBA Gold Christmas.cue"),
        "PERFORMER \"ABBA\"\nTITLE \"ABBA Gold Christmas\"\n\
         FILE \"ABBA - ABBA Gold Christmas.flac\" WAVE\n\
         \x20 TRACK 01 AUDIO\n    TITLE \"Crazy World\"\n    INDEX 01 00:00:00\n\
         \x20 TRACK 02 AUDIO\n    TITLE \"Summer Night City\"\n    INDEX 01 00:01:00\n",
    )
    .expect("cue sheet");

    let discovered = source::describe(&directory).expect("describe CUE release");
    assert_eq!(discovered.tracks.len(), 2);
    assert_eq!(discovered.year, Some(1996));
    assert_eq!(discovered.main_artist.as_deref(), Some("ABBA"));
    assert!(discovered.tracks[0].segment.is_some());
    let input = discovered
        .to_release_input(
            OperationId::generate(),
            SourceGeneration::first(),
            "cue-split",
            2026,
            ArtistKind::Group,
            ArtistKind::Group,
        )
        .expect("complete CUE source");

    let report = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &input,
        &workspace,
        now,
    )
    .await
    .expect("ingest CUE release");
    assert_eq!(report.tracks.len(), 2);
    assert!(
        report
            .tracks
            .iter()
            .all(|track| track.action == TrackAction::Published),
        "{:?}",
        report.tracks
    );
    assert_eq!(report.effects.tracks_created, 2);
    assert_eq!(report.effects.assets_created, 2);
    assert_eq!(report.effects.memberships_added, 2);
    let digests: Vec<String> = report
        .tracks
        .iter()
        .filter_map(|track| track.digest.clone())
        .collect();
    assert_eq!(digests.len(), 2);
    assert_ne!(
        digests[0], digests[1],
        "each segment publishes distinct bytes"
    );
    let durations: Vec<i64> = sqlx::query_scalar("SELECT duration_ms FROM media_asset ORDER BY id")
        .fetch_all(&db.pool)
        .await
        .expect("asset durations");
    assert_eq!(durations.len(), 2);
    assert!(
        durations
            .iter()
            .all(|duration| (500..=2_000).contains(duration)),
        "each published track carries its own segment duration: {durations:?}"
    );

    // Re-importing the same image reuses both segment assets instead of
    // colliding on the raw image digest or re-encoding.
    let again = discovered
        .to_release_input(
            OperationId::generate(),
            SourceGeneration::first(),
            "cue-split-again",
            2026,
            ArtistKind::Group,
            ArtistKind::Group,
        )
        .expect("complete CUE source");
    let reused = pipeline::ingest_release(
        &db.pool,
        &space.volume,
        space.volume_id,
        space.volume.owner_epoch(),
        &again,
        &workspace,
        now,
    )
    .await
    .expect("re-ingest CUE release");
    assert_eq!(reused.effects.tracks_created, 0, "{:?}", reused.tracks);
    assert_eq!(reused.effects.tracks_reused, 2, "{:?}", reused.tracks);
    assert_eq!(reused.effects.assets_reused, 2, "{:?}", reused.tracks);

    db.cleanup().await;
}

async fn insert_available_curation_release(
    pool: &PgPool,
    artist: &str,
    title: &str,
    year: i16,
) -> sqlx::types::Uuid {
    let artist_key = search_key(artist)
        .expect("artist search key")
        .as_str()
        .to_owned();
    let release_key = search_key(title)
        .expect("release search key")
        .as_str()
        .to_owned();
    let artist_public = PublicId::<melodee_domain::kind::Artist>::generate().as_uuid();
    let artist_id: i64 = sqlx::query_scalar(
        "INSERT INTO artist (public_id, kind, display_name, name_key) \
         VALUES ($1, 'group', $2, $3) RETURNING id",
    )
    .bind(artist_public)
    .bind(artist)
    .bind(&artist_key)
    .fetch_one(pool)
    .await
    .expect("insert available artist");
    let release_public = PublicId::<melodee_domain::kind::Release>::generate().as_uuid();
    let release_id: i64 = sqlx::query_scalar(
        "INSERT INTO release (public_id, title, title_key, release_kind, classification, \
                              main_artist_id, original_year, year_precision) \
         VALUES ($1, $2, $3, 'real', 'studio', $4, $5, 'year') RETURNING id",
    )
    .bind(release_public)
    .bind(title)
    .bind(&release_key)
    .bind(artist_id)
    .bind(year)
    .fetch_one(pool)
    .await
    .expect("insert available release");
    let track_public = PublicId::<melodee_domain::kind::Track>::generate().as_uuid();
    let track_id: i64 = sqlx::query_scalar(
        "INSERT INTO track (public_id, title, title_key) VALUES ($1, 'Track', 'track') RETURNING id",
    )
    .bind(track_public)
    .fetch_one(pool)
    .await
    .expect("insert available track");
    sqlx::query(
        "INSERT INTO release_membership (public_id, release_id, track_id, disc_number, position) \
         VALUES ($1, $2, $3, 1, 1)",
    )
    .bind(PublicId::<melodee_domain::kind::Membership>::generate().as_uuid())
    .bind(release_id)
    .bind(track_id)
    .execute(pool)
    .await
    .expect("insert available membership");
    release_public
}

async fn merge_curation_reference_title(pool: &PgPool, source_title: &str, target_title: &str) {
    let target_rows = sqlx::query(
        "SELECT public_id, revision FROM curation_reference \
         WHERE title = $1 AND retired_at IS NULL ORDER BY id",
    )
    .bind(target_title)
    .fetch_all(pool)
    .await
    .expect("target references");
    let Some(first) = target_rows.first() else {
        return;
    };
    let target_public: sqlx::types::Uuid = first.get("public_id");
    let mut target_revision: i64 = first.get("revision");
    for extra in target_rows.iter().skip(1) {
        let source_public: sqlx::types::Uuid = extra.get("public_id");
        let source_revision: i64 = extra.get("revision");
        merge_references(
            pool,
            source_public,
            target_public,
            source_revision,
            target_revision,
            "test-admin",
            "Fixture identity",
        )
        .await
        .expect("merge target duplicate");
        target_revision =
            sqlx::query_scalar("SELECT revision FROM curation_reference WHERE public_id = $1")
                .bind(target_public)
                .fetch_one(pool)
                .await
                .expect("target revision");
    }
    let source_rows = sqlx::query(
        "SELECT public_id, revision FROM curation_reference \
         WHERE title = $1 AND retired_at IS NULL ORDER BY id",
    )
    .bind(source_title)
    .fetch_all(pool)
    .await
    .expect("source references");
    for source in source_rows {
        let source_public: sqlx::types::Uuid = source.get("public_id");
        let source_revision: i64 = source.get("revision");
        let target_revision: i64 =
            sqlx::query_scalar("SELECT revision FROM curation_reference WHERE public_id = $1")
                .bind(target_public)
                .fetch_one(pool)
                .await
                .expect("target revision");
        merge_references(
            pool,
            source_public,
            target_public,
            source_revision,
            target_revision,
            "test-admin",
            "Fixture identity",
        )
        .await
        .expect("merge source reference");
    }
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn watched_ingest_fulfills_wanted_curation_and_availability_reverses() {
    use melodee_api::job_handlers::{AutoIngestHandler, LibraryHandlers};
    use melodee_api::jobs_runtime;
    use melodee_api::store::auto_ingest;

    let db = TestDb::create().await;
    let space = Space::create(&db, "watcher-curation").await;
    let mount = space.root.join("library").to_string_lossy().to_string();
    sqlx::query("UPDATE storage_volume SET mount_path = $1 WHERE id = $2")
        .bind(&mount)
        .bind(space.volume_id)
        .execute(&db.pool)
        .await
        .expect("mount path");
    let at = Timestamp::from_millis(1_700_000_000_000);
    auto_ingest::ensure_volume_watchers(&db.pool, at)
        .await
        .expect("seed watcher");

    for (artist, title, year) in [
        ("The Beatles", "The Beatles", 1968),
        ("September Grid", "Pale Sunset", 1979),
        ("Copper Lake", "Silent Roads", 1980),
        ("Aster Vale", "Northbound", 1980),
        ("Palm Theory", "Equal Light", 1978),
        ("Little Comet", "Short Waves", 1980),
    ] {
        insert_available_curation_release(&db.pool, artist, title, year).await;
    }

    let fixtures = [
        include_str!("../../design/curations/examples/sales-1980.melodee-curation.json"),
        include_str!("../../design/curations/examples/editors.melodee-curation.json"),
        include_str!("../../design/curations/examples/readers.melodee-curation.json"),
        include_str!("../../design/curations/examples/chronology.melodee-curation.json"),
    ];
    for fixture in fixtures {
        let parsed = parse_portable_json(fixture.as_bytes()).expect("portable fixture");
        let metadata = parsed.metadata.expect("fixture metadata");
        let created = create_import(
            &db.pool,
            NewImport {
                metadata,
                rows: parsed.rows.clone(),
                diagnostics: parsed.diagnostics.clone(),
                input_kind: "json".to_owned(),
                input_url: None,
                input_name: Some("fixture.melodee-curation.json".to_owned()),
                content_digest: None,
                requested_by: "test-admin".to_owned(),
            },
        )
        .await
        .expect("create fixture import");
        publish_import(&db.pool, created.public_id, created.revision, "test-admin")
            .await
            .expect("publish fixture");
    }
    merge_curation_reference_title(&db.pool, "The White Album", "The Beatles").await;
    merge_curation_reference_title(
        &db.pool,
        "Paper Satellites (Remastered)",
        "Paper Satellites",
    )
    .await;
    let paper_satellites: Uuid = sqlx::query_scalar(
        "SELECT public_id FROM curation_reference WHERE title = 'Paper Satellites' \
         AND retired_at IS NULL",
    )
    .fetch_one(&db.pool)
    .await
    .expect("Paper Satellites reference");
    let armed = set_preference(
        &db.pool,
        paper_satellites,
        "wanted",
        Some("Watched acquisition"),
        0,
        "test-admin",
    )
    .await
    .expect("wanted");
    assert_eq!(armed, 1);

    let initial_targets: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation_entry_target t \
         JOIN curation_entry e ON e.id = t.entry_id \
         JOIN curation c ON c.id = (SELECT curation_id FROM curation_edition WHERE id = e.edition_id) \
         WHERE c.state = 'active' AND e.edition_id = c.active_edition_id \
           AND t.review_state IN ('confirmed', 'auto_linked')",
    )
    .fetch_one(&db.pool)
    .await
    .expect("initial targets");
    assert_eq!(initial_targets, 19);
    let initial_available: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation_collection_observation o \
         JOIN curation c ON c.id = o.curation_id AND c.active_edition_id = o.edition_id \
         WHERE c.state = 'active' AND o.state = 'in_library'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("initial available");
    assert_eq!(initial_available, 11);
    let initial_completed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation c WHERE c.state = 'active' \
         AND c.active_edition_id IS NOT NULL \
         AND NOT EXISTS (SELECT 1 FROM curation_collection_observation o \
             WHERE o.curation_id = c.id AND o.edition_id = c.active_edition_id \
               AND o.state IN ('missing', 'partial', 'unavailable'))",
    )
    .fetch_one(&db.pool)
    .await
    .expect("initial completed");
    assert_eq!(initial_completed, 1);

    let album = space
        .root
        .join("inbound/incoming/North Window - Paper Satellites");
    Space::tagged_mp3(
        &album,
        "01 - Paper Satellites.mp3",
        440,
        &[
            ("title", "Paper Satellites"),
            ("artist", "North Window"),
            ("album", "Paper Satellites"),
            ("album_artist", "North Window"),
            ("track", "1/1"),
            ("date", "1980"),
        ],
    );
    let scan_payload = serde_json::json!({
        "action": "autoIngest",
        "volume": space.volume.public_id().to_hyphenated(),
    })
    .to_string();
    let enqueue_scan = |payload: String, at: Timestamp| {
        let pool = db.pool.clone();
        async move {
            let job = JobId::generate();
            melodee_api::store::jobs::enqueue_with_argument(
                &pool,
                job,
                JobKind::AutoIngest,
                0,
                &[],
                at,
                &payload,
            )
            .await
            .expect("enqueue scan");
            let internal: i64 = sqlx::query_scalar("SELECT id FROM job WHERE public_id = $1")
                .bind(job.public_id().as_uuid())
                .fetch_one(&pool)
                .await
                .expect("scan job id");
            let schedule_id: i64 =
                sqlx::query_scalar("SELECT id FROM job_schedule WHERE kind = 'auto_ingest'")
                    .fetch_one(&pool)
                    .await
                    .expect("watcher schedule");
            sqlx::query(
                "INSERT INTO job_schedule_occurrence (schedule_id, occurrence_at, job_id) \
                 VALUES ($1, now(), $2)",
            )
            .bind(schedule_id)
            .bind(internal)
            .execute(&pool)
            .await
            .expect("occurrence");
            let now = Timestamp::from_millis(
                u64::try_from(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .expect("clock")
                        .as_millis(),
                )
                .expect("millis"),
            );
            jobs_runtime::run_once_kind(
                &pool,
                "watcher-worker",
                &AutoIngestHandler::new(),
                now,
                60_000,
                JobKind::AutoIngest,
            )
            .await
            .expect("scan run")
            .expect("scan claimed")
        }
    };
    let first_scan = enqueue_scan(scan_payload.clone(), at).await;
    assert_eq!(first_scan.state, "succeeded", "{first_scan:?}");
    let second_scan = enqueue_scan(scan_payload, Timestamp::from_millis(1_700_000_060_000)).await;
    assert_eq!(second_scan.state, "succeeded", "{second_scan:?}");
    let now = Timestamp::from_millis(
        u64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_millis(),
        )
        .expect("millis"),
    );
    let ingest = jobs_runtime::run_once_kind(
        &db.pool,
        "ingest-worker",
        &LibraryHandlers::new(),
        now,
        120_000,
        JobKind::Ingest,
    )
    .await
    .expect("ingest run")
    .expect("ingest claimed");
    assert_eq!(ingest.state, "succeeded", "{ingest:?}");
    let reconcile = jobs_runtime::run_once_kind(
        &db.pool,
        "curation-worker",
        &LibraryHandlers::new(),
        current_timestamp(),
        60_000,
        JobKind::CurationReconcile,
    )
    .await
    .expect("reconcile run")
    .expect("reconcile claimed");
    assert_eq!(reconcile.state, "succeeded", "{reconcile:?}");

    let fulfilled: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation_collection_observation o \
         JOIN curation c ON c.id = o.curation_id AND c.active_edition_id = o.edition_id \
         JOIN curation_reference r ON r.id = o.reference_id \
         WHERE r.public_id = $1 AND o.state = 'in_library'",
    )
    .bind(paper_satellites)
    .fetch_one(&db.pool)
    .await
    .expect("fulfilled observations");
    assert_eq!(fulfilled, 3, "three Paper Satellites requirements");
    let wanted_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation_fulfillment_event WHERE event_kind = 'wanted_fulfilled'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("wanted events");
    assert_eq!(wanted_events, 1);
    let readers_completed: bool = sqlx::query_scalar(
        "SELECT NOT EXISTS (SELECT 1 FROM curation_collection_observation o \
             JOIN curation c ON c.id = o.curation_id AND c.active_edition_id = o.edition_id \
             WHERE c.title = 'Reader favourites' AND c.state = 'active' AND o.state = 'missing')",
    )
    .fetch_one(&db.pool)
    .await
    .expect("readers complete");
    assert!(
        readers_completed,
        "Readers must complete after the watched ingest"
    );
    let daily: (i64, i64, i64) = sqlx::query_as(
        "SELECT p.target_count::bigint, p.available_count::bigint, p.missing_count::bigint FROM curation_daily_progress p \
         JOIN curation c ON c.id = p.curation_id AND p.edition_id = c.active_edition_id \
         WHERE c.title = 'Reader favourites' ORDER BY p.day DESC LIMIT 1",
    )
    .fetch_one(&db.pool)
    .await
    .expect("daily progress snapshot");
    assert_eq!(daily, (3, 3, 0));
    let event_cause: Option<String> = sqlx::query_scalar(
        "SELECT cause FROM curation_fulfillment_event WHERE event_kind = 'wanted_fulfilled' ORDER BY id LIMIT 1",
    )
    .fetch_one(&db.pool)
    .await
    .expect("fulfillment cause");
    assert!(event_cause.is_some(), "fulfillment cause must be retained");
    let completed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation c WHERE c.state = 'active' \
         AND c.active_edition_id IS NOT NULL \
         AND NOT EXISTS (SELECT 1 FROM curation_collection_observation o \
             WHERE o.curation_id = c.id AND o.edition_id = c.active_edition_id \
               AND o.state IN ('missing', 'partial', 'unavailable'))",
    )
    .fetch_one(&db.pool)
    .await
    .expect("completed Curations");
    assert_eq!(completed, 2, "Chronology and Readers");
    let preference: (String, bool) = sqlx::query_as(
        "SELECT preference, fulfilled_at IS NOT NULL FROM curation_preference \
         WHERE reference_id = (SELECT id FROM curation_reference WHERE public_id = $1)",
    )
    .bind(paper_satellites)
    .fetch_one(&db.pool)
    .await
    .expect("fulfilled preference");
    assert_eq!(preference, ("neutral".to_owned(), true));
    let score_before: i64 = sqlx::query_scalar(
        "SELECT score_micros FROM curation_global_summary \
         JOIN curation_score_generation g ON g.id = generation_id \
         JOIN curation_reference r ON r.id = reference_id \
         WHERE g.status = 'active' AND r.public_id = $1",
    )
    .bind(paper_satellites)
    .fetch_one(&db.pool)
    .await
    .expect("score before reversal");
    assert_eq!(score_before, 209_240_744);

    let paper_release: sqlx::types::Uuid =
        sqlx::query_scalar("SELECT public_id FROM release WHERE title = 'Paper Satellites'")
            .fetch_one(&db.pool)
            .await
            .expect("Paper Satellites release");
    deletion::delete_release(
        &db.pool,
        PublicId::<melodee_domain::kind::Release>::from_uuid(paper_release),
        true,
        "test-admin",
    )
    .await
    .expect("delete watched release");
    let reconcile = jobs_runtime::run_once_kind(
        &db.pool,
        "curation-worker",
        &LibraryHandlers::new(),
        current_timestamp(),
        60_000,
        JobKind::CurationReconcile,
    )
    .await
    .expect("reversal reconcile")
    .expect("reversal reconcile claimed");
    assert_eq!(reconcile.state, "succeeded", "{reconcile:?}");
    let reversed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation_collection_observation o \
         JOIN curation_reference r ON r.id = o.reference_id \
         WHERE r.public_id = $1 AND o.state = 'missing'",
    )
    .bind(paper_satellites)
    .fetch_one(&db.pool)
    .await
    .expect("reversed observations");
    assert_eq!(reversed, 3);
    let score_after: i64 = sqlx::query_scalar(
        "SELECT score_micros FROM curation_global_summary \
         JOIN curation_score_generation g ON g.id = generation_id \
         JOIN curation_reference r ON r.id = reference_id \
         WHERE g.status = 'active' AND r.public_id = $1",
    )
    .bind(paper_satellites)
    .fetch_one(&db.pool)
    .await
    .expect("score after reversal");
    assert_eq!(score_after, score_before, "availability changes no Acclaim");
    let wanted_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation_fulfillment_event WHERE event_kind = 'wanted_fulfilled'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("wanted events after reversal");
    assert_eq!(wanted_events, 1, "reversal creates no duplicate event");

    db.cleanup().await;
}
