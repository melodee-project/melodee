//! S1-05 secured native API suite.
//!
//! Uses a disposable PostgreSQL database and a generated local audio fixture.
//! No sockets: the router is exercised in-process through `tower::oneshot`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use csv::Reader;
use melodee_api::http::{AppState, BuildInfo, NativeApi, VolumeRegistry, router_with_state};
use melodee_api::ingest::pipeline::{self, CreditLine, MainArtistInput, ReleaseInput, TrackInput};
use melodee_api::media::WorkDir;
use melodee_api::storage::Volume;
use melodee_api::store::Database;
use melodee_api::store::favorites;
use melodee_api::store::reporting::RecordOutcome;
use melodee_api::store::storage::{self as storage_store, NewVolume};
use melodee_domain::artist::ArtistKind;
use melodee_domain::credit::CreditRole;
use melodee_domain::membership::{DiscNumber, TrackNumber};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::release::{ReleaseClassification, ReleaseKind, ReleaseYear};
use melodee_domain::reporting::{OperationId, SourceGeneration, Timestamp};
use melodee_domain::text::search_key;
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool, Row};
use tower::ServiceExt;

const TEST_POOL_MAX_CONNECTIONS: u32 = 8;

struct TestDb {
    name: String,
    admin: PgPool,
    pool: PgPool,
}

impl TestDb {
    async fn create() -> Self {
        let base = std::env::var("MELODEE_TEST_DATABASE_URL").expect(
            "MELODEE_TEST_DATABASE_URL must point at a disposable PostgreSQL database \
             (run `scripts/dev-db.sh run --test api_v1`)",
        );
        let options: PgConnectOptions = base.parse().expect("database URL");
        let base_name = options.get_database().unwrap_or_default().to_owned();
        assert!(
            base_name.starts_with("melodee_test"),
            "refusing database {base_name:?}"
        );
        let unique = format!(
            "{}_{}_{}",
            base_name,
            std::process::id(),
            PublicId::<kind::StorageVolume>::generate().to_hyphenated()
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
            .max_connections(TEST_POOL_MAX_CONNECTIONS)
            .connect_with(options.database(&unique))
            .await
            .expect("test database");
        Database::from_pool(pool.clone())
            .apply_migrations()
            .await
            .expect("migrations");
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
            "melodee-api-v1-{tag}-{}-{}",
            std::process::id(),
            PublicId::<kind::StorageVolume>::generate()
        ));
        let _ = std::fs::remove_dir_all(&root);
        // ADR-0047 sibling layout: the volume mounts at <root>/library and the
        // drop tree lives at <root>/inbound, the parent of the mount.
        let library = root.join("library");
        std::fs::create_dir_all(&library).expect("fixture root");
        let volume = Volume::initialise(&library, PublicId::generate()).expect("volume");
        let volume_id = match storage_store::register_volume(
            &db.pool,
            &NewVolume {
                public_id: volume.public_id(),
                name: "api-test",
                kind: "local",
                mount_path: volume.root().to_string_lossy().as_ref(),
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

    fn mp3(&self, name: &str, frequency: u32, seconds: u32) -> PathBuf {
        let path = self.root.join(name);
        let target = path.to_string_lossy().to_string();
        let source = format!("sine=frequency={frequency}:duration={seconds}:sample_rate=44100");
        let status = Command::new("ffmpeg")
            .args([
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
                &target,
            ])
            .status()
            .expect("ffmpeg must be installed for the API suite");
        assert!(status.success(), "ffmpeg failed generating {name}");
        path
    }

    fn tagged_mp3(
        directory: &std::path::Path,
        name: &str,
        frequency: u32,
        tags: &[(&str, &str)],
    ) -> PathBuf {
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
            .expect("ffmpeg must be installed for the API suite");
        assert!(status.success(), "ffmpeg failed generating tagged {name}");
        path
    }
}

impl Drop for Space {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

struct Harness {
    db: TestDb,
    space: Space,
    app: Router,
    account_a: PublicId<kind::Account>,
    account_b: PublicId<kind::Account>,
    token_a: String,
    token_b: String,
    second_volume: Volume,
    second_volume_id: i64,
    second_root: PathBuf,
    release_id: PublicId<kind::Release>,
    track_ids: Vec<PublicId<kind::Track>>,
}

impl Harness {
    async fn create(tag: &str, track_seconds: u32, count: u16) -> Self {
        Self::create_with_delivery(tag, track_seconds, count, None).await
    }

    async fn create_with_delivery(
        tag: &str,
        track_seconds: u32,
        count: u16,
        delivery: Option<melodee_api::auth::magic_link::MagicLinkDelivery>,
    ) -> Self {
        Self::create_with_options(tag, track_seconds, count, delivery, None).await
    }

    #[allow(clippy::too_many_lines)] // explicit branch order and input breadth
    async fn create_with_google(
        tag: &str,
        track_seconds: u32,
        count: u16,
        google: melodee_api::config::GoogleSettings,
    ) -> Self {
        Self::create_full(
            tag,
            track_seconds,
            count,
            None,
            None,
            Some(google),
            vec!["127.0.0.1".to_owned()],
            None,
        )
        .await
    }

    async fn create_with_artwork_limit(tag: &str, max_artwork_bytes: usize) -> Self {
        Self::create_full(
            tag,
            1,
            1,
            None,
            None,
            None,
            vec!["127.0.0.1".to_owned()],
            Some(max_artwork_bytes),
        )
        .await
    }

    async fn create_with_options(
        tag: &str,
        track_seconds: u32,
        count: u16,
        delivery: Option<melodee_api::auth::magic_link::MagicLinkDelivery>,
        allowed_aaguids: Option<Vec<String>>,
    ) -> Self {
        Self::create_full(
            tag,
            track_seconds,
            count,
            delivery,
            allowed_aaguids,
            None,
            vec!["127.0.0.1".to_owned()],
            None,
        )
        .await
    }

    async fn create_without_provider_allowlist(tag: &str, track_seconds: u32, count: u16) -> Self {
        Self::create_full(
            tag,
            track_seconds,
            count,
            None,
            None,
            None,
            Vec::new(),
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)] // explicit fixture matrix
    async fn create_full(
        tag: &str,
        track_seconds: u32,
        count: u16,
        delivery: Option<melodee_api::auth::magic_link::MagicLinkDelivery>,
        allowed_aaguids: Option<Vec<String>>,
        google: Option<melodee_api::config::GoogleSettings>,
        provider_artwork_hosts: Vec<String>,
        max_artwork_bytes: Option<usize>,
    ) -> Self {
        let db = TestDb::create().await;
        let space = Space::create(&db, tag).await;
        let workspace = WorkDir::create(tag).expect("workspace");
        let now = Timestamp::from_millis(1_700_000_000_000);
        let tracks: Vec<TrackInput> = (1..=count)
            .map(|position| {
                let source = space.mp3(
                    &format!("{position:02}.mp3"),
                    400 + u32::from(position) * 50,
                    track_seconds,
                );
                TrackInput {
                    source,
                    source_identity: None,
                    title: format!("Api Song {position}"),
                    disc: DiscNumber::single(),
                    position: TrackNumber::new(position).expect("position"),
                    credits: vec![CreditLine {
                        billing: "Api Artist".to_owned(),
                        role: CreditRole::PrimaryArtist,
                        kind: ArtistKind::Group,
                    }],
                    is_addition: false,
                    display_title: None,
                    source_edition: None,
                    segment: None,
                }
            })
            .collect();
        let input = ReleaseInput {
            operation: OperationId::generate(),
            generation: SourceGeneration::first(),
            source_namespace: "api-suite".to_owned(),
            title: "Api Album".to_owned(),
            kind: ReleaseKind::Real,
            classification: ReleaseClassification::Studio,
            main_artist: MainArtistInput::Billing {
                name: "Api Artist".to_owned(),
                kind: ArtistKind::Group,
            },
            year: ReleaseYear::year_only(2024, 2026).expect("year"),
            source_root: tracks
                .first()
                .expect("track")
                .source
                .parent()
                .expect("source parent")
                .to_path_buf(),
            tracks,
        };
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
        .expect("ingest fixture");
        let release_id = report.release.as_ref().expect("release").public_id;
        let track_ids: Vec<PublicId<kind::Track>> = report
            .tracks
            .iter()
            .filter_map(|track| track.track.as_ref().map(|track| track.public_id))
            .collect();
        assert_eq!(
            track_ids.len(),
            usize::from(count),
            "unexpected track actions: {:?}",
            report.tracks
        );

        let account_a = PublicId::<kind::Account>::generate();
        let account_b = PublicId::<kind::Account>::generate();
        favorites::ensure_account(&db.pool, account_a, "Api Tester A")
            .await
            .expect("account a");
        favorites::ensure_account(&db.pool, account_b, "Api Tester B")
            .await
            .expect("account b");

        let second_root = std::env::temp_dir().join(format!(
            "melodee-api-v1-second-{tag}-{}-{}",
            std::process::id(),
            PublicId::<kind::StorageVolume>::generate()
        ));
        let _ = std::fs::remove_dir_all(&second_root);
        let second_volume =
            Volume::initialise(&second_root, PublicId::generate()).expect("second volume");
        let second_mount = second_root.to_string_lossy().to_string();
        let second_volume_id = match storage_store::register_volume(
            &db.pool,
            &NewVolume {
                public_id: second_volume.public_id(),
                name: "api-second",
                kind: "local",
                mount_path: &second_mount,
                identity_marker: ".melodee-volume",
                filesystem_device: Some("8:2"),
            },
        )
        .await
        .expect("register second volume")
        {
            RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
        };
        let mut volumes = VolumeRegistry::new();
        volumes.register(space.volume_id, space.volume.clone());
        volumes.register(second_volume_id, second_volume.clone());
        let mut api = NativeApi::new(db.pool.clone(), volumes);
        if let Some(delivery) = delivery {
            api = api.with_magic_link_delivery(delivery);
        }
        if let Some(google) = google {
            api = api.with_google(google);
        }
        api = api.with_webauthn(&melodee_api::config::WebauthnSettings {
            rp_id: "example.test".to_owned(),
            rp_name: "Melodee Test".to_owned(),
            origin: "https://example.test".to_owned(),
            allowed_aaguids: allowed_aaguids.unwrap_or_default(),
        });
        api = api.with_provider_artwork_hosts(&provider_artwork_hosts);
        if let Some(max_artwork_bytes) = max_artwork_bytes {
            api = api.with_max_artwork_bytes(max_artwork_bytes);
        }
        let api = Arc::new(api);
        let token_a = api
            .issue_session(account_a, "test", 3_600_000, 86_400_000)
            .await
            .expect("session a")
            .token
            .expose()
            .to_owned();
        let token_b = api
            .issue_session(account_b, "test", 3_600_000, 86_400_000)
            .await
            .expect("session b")
            .token
            .expose()
            .to_owned();
        let state = AppState::with_api(BuildInfo::new("melodee-api", "test"), Arc::clone(&api));
        let app = router_with_state(state);
        Self {
            db,
            space,
            app,
            account_a,
            account_b,
            token_a,
            token_b,
            second_volume,
            second_volume_id,
            second_root,
            release_id,
            track_ids,
        }
    }

    async fn call(
        &self,
        method: &str,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
        extra: &[(&str, &str)],
    ) -> (StatusCode, HeaderMap, Vec<u8>) {
        let mut builder = Request::builder()
            .method(Method::from_bytes(method.as_bytes()).expect("method"))
            .uri(uri);
        if let Some(token) = token {
            builder = builder.header("authorization", format!("Bearer {token}"));
        }
        for (name, value) in extra {
            builder = builder.header(*name, *value);
        }
        let request = if let Some(body) = body {
            builder
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&body).expect("json")))
                .expect("request")
        } else {
            builder.body(Body::empty()).expect("request")
        };
        let response = ServiceExt::<Request<Body>>::oneshot(self.app.clone(), request)
            .await
            .expect("in-process response");
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body")
            .to_vec();
        (status, headers, bytes)
    }

    async fn call_raw(
        &self,
        method: &str,
        uri: &str,
        token: Option<&str>,
        content_type: &str,
        body: Vec<u8>,
    ) -> (StatusCode, HeaderMap, Vec<u8>) {
        let mut builder = Request::builder()
            .method(Method::from_bytes(method.as_bytes()).expect("method"))
            .uri(uri)
            .header("content-type", content_type);
        if let Some(token) = token {
            builder = builder.header("authorization", format!("Bearer {token}"));
        }
        let request = builder.body(Body::from(body)).expect("request");
        let response = ServiceExt::<Request<Body>>::oneshot(self.app.clone(), request)
            .await
            .expect("in-process response");
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body")
            .to_vec();
        (status, headers, bytes)
    }

    async fn call_json(&self, uri: &str) -> (StatusCode, Value) {
        self.json("GET", uri, None, None).await
    }

    async fn json(
        &self,
        method: &str,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let (status, _, bytes) = self.call(method, uri, token, body, &[]).await;
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap_or(Value::Null)
        };
        (status, value)
    }

    async fn count(&self, table: &str) -> i64 {
        let query = format!("SELECT count(*) FROM {table}");
        sqlx::query_scalar(AssertSqlSafe(query))
            .fetch_one(&self.db.pool)
            .await
            .expect("count")
    }

    /// Ingest one additional Release for an Artist merge scenario.
    async fn add_release(
        &self,
        tag: &str,
        title: &str,
        artist: &str,
        track_titles: &[&str],
    ) -> (PublicId<kind::Release>, Vec<PublicId<kind::Track>>) {
        let workspace = WorkDir::create(tag).expect("workspace");
        let tracks: Vec<TrackInput> = track_titles
            .iter()
            .enumerate()
            .map(|(index, track_title)| {
                let position = u16::try_from(index + 1).expect("position");
                let source = self.space.mp3(
                    &format!("{tag}-{position}.mp3"),
                    500 + u32::from(position) * 40,
                    1,
                );
                TrackInput {
                    source,
                    source_identity: None,
                    title: (*track_title).to_owned(),
                    disc: DiscNumber::single(),
                    position: TrackNumber::new(position).expect("position"),
                    credits: vec![CreditLine {
                        billing: artist.to_owned(),
                        role: CreditRole::PrimaryArtist,
                        kind: ArtistKind::Group,
                    }],
                    is_addition: false,
                    display_title: None,
                    source_edition: None,
                    segment: None,
                }
            })
            .collect();
        let input = ReleaseInput {
            operation: OperationId::generate(),
            generation: SourceGeneration::first(),
            source_namespace: "api-suite".to_owned(),
            title: title.to_owned(),
            kind: ReleaseKind::Real,
            classification: ReleaseClassification::Studio,
            main_artist: MainArtistInput::Billing {
                name: artist.to_owned(),
                kind: ArtistKind::Group,
            },
            year: ReleaseYear::year_only(2024, 2026).expect("year"),
            source_root: tracks
                .first()
                .expect("track")
                .source
                .parent()
                .expect("source parent")
                .to_path_buf(),
            tracks,
        };
        let report = pipeline::ingest_release(
            &self.db.pool,
            &self.space.volume,
            self.space.volume_id,
            self.space.volume.owner_epoch(),
            &input,
            &workspace,
            Timestamp::from_millis(1_700_000_000_000),
        )
        .await
        .expect("additional release fixture");
        let release = report.release.expect("release");
        let track_ids = report
            .tracks
            .iter()
            .filter_map(|track| track.track.as_ref().map(|track| track.public_id))
            .collect();
        (release.public_id, track_ids)
    }

    async fn cleanup(self) {
        let _ = std::fs::remove_dir_all(&self.second_root);
        self.db.cleanup().await;
    }
}

#[tokio::test]
async fn unauthenticated_and_invalid_tokens_are_rejected_with_correlation_ids() {
    let harness = Harness::create("auth", 1, 1).await;

    let (status, headers, bytes) = harness.call("GET", "/api/v1/tracks", None, None, &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let error: Value = serde_json::from_slice(&bytes).expect("error json");
    assert_eq!(error["error"]["code"], "unauthenticated");
    assert!(headers.contains_key("x-request-id"));

    let (status, headers, bytes) = harness
        .call("GET", "/api/v1/tracks/random", None, None, &[])
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let error: Value = serde_json::from_slice(&bytes).expect("error json");
    assert_eq!(error["error"]["code"], "unauthenticated");
    assert!(headers.contains_key("x-request-id"));

    let (status, _, _) = harness
        .call("GET", "/api/v1/tracks", Some("not-a-token"), None, &[])
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _, _) = harness
        .call("GET", "/api/v1/tracks", Some(&harness.token_a), None, &[])
        .await;
    assert_eq!(status, StatusCode::OK);

    // Liveness remains public and unchanged.
    let (status, body) = harness.json("GET", "/healthz", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn browse_search_detail_and_paging_are_bounded() {
    let harness = Harness::create("browse", 1, 3).await;
    let token = harness.token_a.as_str();

    let (status, body) = harness
        .json("GET", "/api/v1/artists?limit=10", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let artists = body["items"].as_array().expect("artists");
    let api_artist = artists
        .iter()
        .find(|artist| artist["name"] == "Api Artist")
        .expect("fixture Artist is listed");
    assert!(api_artist["id"].is_string());

    let (status, first_page) = harness
        .json("GET", "/api/v1/tracks?limit=1", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first_page["items"].as_array().expect("items").len(), 1);
    let cursor = first_page["nextCursor"]
        .as_str()
        .expect("full page emits a cursor");
    let (status, second_page) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks?limit=2&cursor={cursor}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second_page["items"].as_array().expect("items").len(), 2);

    let release_uri = format!("/api/v1/releases/{}", harness.release_id.to_hyphenated());
    let (status, release) = harness.json("GET", &release_uri, Some(token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(release["title"], "Api Album");
    assert_eq!(release["kind"], "real");
    assert_eq!(release["mainArtist"]["name"], "Api Artist");
    let tracks = release["tracks"].as_array().expect("memberships");
    assert_eq!(tracks.len(), 3);
    assert_eq!(tracks[0]["position"], 1);
    assert_eq!(tracks[2]["position"], 3);

    let track_uri = format!("/api/v1/tracks/{}", harness.track_ids[0].to_hyphenated());
    let (status, track) = harness.json("GET", &track_uri, Some(token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(track["title"], "Api Song 1");
    assert_eq!(track["favorite"], false);
    assert_eq!(track["preferredAsset"]["playable"], true);
    assert_eq!(track["preferredAsset"]["format"], "mp3");
    let stream_url = track["preferredAsset"]["streamUrl"]
        .as_str()
        .expect("explicit immutable revision URL");
    assert!(stream_url.contains("?asset="), "{stream_url}");
    let (status, _, body) = harness
        .call("GET", stream_url, Some(token), None, &[])
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        std::fs::read(harness.space.root.join("01.mp3")).expect("source bytes")
    );
    let (status, _) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/tracks/{}/stream?asset={}",
                harness.track_ids[0].to_hyphenated(),
                PublicId::<kind::MediaAsset>::generate().to_hyphenated()
            ),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, found) = harness
        .json("GET", "/api/v1/search?q=Api", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["artists"].as_array().expect("artists").len(), 1);
    assert_eq!(found["releases"].as_array().expect("releases").len(), 1);
    assert_eq!(found["tracks"].as_array().expect("tracks").len(), 3);
    assert_eq!(found["counts"]["artists"], 1);
    assert_eq!(found["counts"]["releases"], 1);
    assert_eq!(found["counts"]["tracks"], 3);

    let (status, filtered) = harness
        .json("GET", "/api/v1/search?q=Api&type=tracks", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(filtered["artists"].as_array().expect("artists").len(), 0);
    assert_eq!(filtered["tracks"].as_array().expect("tracks").len(), 3);
    assert_eq!(filtered["counts"]["artists"], 1);
    assert_eq!(filtered["counts"]["releases"], 1);
    assert_eq!(filtered["counts"]["tracks"], 3);

    let (status, bounded) = harness
        .json("GET", "/api/v1/search?q=Api&limit=1", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bounded["tracks"].as_array().expect("tracks").len(), 1);
    assert_eq!(bounded["counts"]["tracks"], 3);
    assert_eq!(bounded["counts"]["artists"], 1);
    assert_eq!(bounded["counts"]["releases"], 1);
    let cursor = bounded["nextCursors"]["tracks"]
        .as_str()
        .expect("Track continuation");
    let (status, continued) = harness
        .json(
            "GET",
            &format!("/api/v1/search?q=Api&type=tracks&limit=1&cursor={cursor}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(continued["tracks"].as_array().expect("tracks").len(), 1);
    assert_eq!(continued["counts"]["tracks"], 3);
    assert_eq!(continued["counts"]["artists"], 1);
    assert_eq!(continued["counts"]["releases"], 1);

    let (status, _) = harness
        .json("GET", "/api/v1/search?q=", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = harness
        .json("GET", "/api/v1/tracks?limit=0", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = harness
        .json("GET", "/api/v1/tracks/not-a-uuid", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, capabilities) = harness
        .json("GET", "/api/v1/capabilities", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(capabilities["apiVersion"], "v1");
    assert_eq!(
        capabilities["authentication"],
        serde_json::json!(["bearer", "cookie"]),
        "browser cookie sessions must be advertised next to bearer credentials"
    );
    assert_eq!(capabilities["rangeStreaming"], true);
    assert_eq!(capabilities["streamValidator"], "sha256");
    assert_eq!(capabilities["maxArtworkBytes"], 52_428_800);
    assert!(capabilities["playPolicyRevision"].as_u64().unwrap_or(0) > 0);

    harness.cleanup().await;
}

#[tokio::test]
async fn favorites_are_account_scoped_and_idempotent() {
    let harness = Harness::create("favorite", 1, 1).await;
    let track = &harness.track_ids[0];
    let uri = format!("/api/v1/tracks/{}/favorite", track.to_hyphenated());

    let (status, body) = harness
        .json("PUT", &uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["favorite"], true);
    let (status, body) = harness
        .json("PUT", &uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["favorite"], true, "PUT is idempotent");

    let (status, body) = harness
        .json("GET", &uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["favorite"], true);

    let (status, body) = harness
        .json("GET", "/api/v1/favorites", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["items"][0]["id"], track.to_hyphenated());
    assert_eq!(body["items"][0]["favorite"], true);

    // Another account is isolated and must not see or change this state.
    let (status, body) = harness
        .json("GET", &uri, Some(&harness.token_b), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["favorite"], false);
    let (status, body) = harness
        .json("GET", "/api/v1/favorites", Some(&harness.token_b), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["items"].as_array().expect("items").len(), 0);

    let (status, body) = harness
        .json("DELETE", &uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["favorite"], false);
    let (status, body) = harness
        .json("DELETE", &uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["favorite"], false, "DELETE is idempotent");
    assert_eq!(harness.count("track_favorite").await, 0);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn stream_serves_verified_bytes_ranges_and_conditional_reads() {
    let harness = Harness::create("stream", 1, 1).await;
    let track = &harness.track_ids[0];
    let uri = format!("/api/v1/tracks/{}/stream", track.to_hyphenated());
    let source = std::fs::read(harness.space.root.join("01.mp3")).expect("source bytes");

    let (status, headers, body) = harness
        .call("GET", &uri, Some(&harness.token_a), None, &[])
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "audio/mpeg");
    assert_eq!(headers["accept-ranges"], "bytes");
    let etag = headers["etag"].to_str().expect("etag").to_owned();
    assert!(etag.starts_with("\"sha256:"), "{etag}");
    assert_eq!(body, source);

    let (status, headers, body) = harness
        .call(
            "GET",
            &uri,
            Some(&harness.token_a),
            None,
            &[("range", "bytes=0-99")],
        )
        .await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(body.len(), 100);
    assert_eq!(body, &source[..100]);
    assert_eq!(
        headers["content-range"],
        format!("bytes 0-99/{}", source.len())
    );

    let (status, _, body) = harness
        .call(
            "GET",
            &uri,
            Some(&harness.token_a),
            None,
            &[("range", "bytes=-10")],
        )
        .await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(body, &source[source.len() - 10..]);

    let (status, headers, _) = harness
        .call(
            "GET",
            &uri,
            Some(&harness.token_a),
            None,
            &[("range", "bytes=99999999-")],
        )
        .await;
    assert_eq!(status, StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(
        headers["content-range"],
        format!("bytes */{}", source.len())
    );

    let (status, headers, body) = harness
        .call(
            "GET",
            &uri,
            Some(&harness.token_a),
            None,
            &[("if-none-match", etag.as_str())],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert_eq!(body.len(), 0);
    assert_eq!(headers["etag"], etag);

    // Streaming bytes is not a play.
    assert_eq!(harness.count("listening_event").await, 0);

    // A registered database volume that this process has not mounted is
    // unavailable; the server never falls back to a local path.
    let (mismatched_root, mismatched_volume) = {
        let root = harness.space.root.join("unmounted");
        let volume = Volume::initialise(&root, PublicId::generate()).expect("second volume");
        (root, volume)
    };
    let other_volume_id = match storage_store::register_volume(
        &harness.db.pool,
        &NewVolume {
            public_id: mismatched_volume.public_id(),
            name: "unmounted",
            kind: "local",
            mount_path: "/mnt/unmounted",
            identity_marker: ".melodee-volume",
            filesystem_device: Some("8:2"),
        },
    )
    .await
    .expect("register unmounted volume")
    {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };
    let asset = melodee_api::store::query::playable_location(&harness.db.pool, track.as_uuid())
        .await
        .expect("location")
        .expect("asset");
    // Move the recorded location to the unmounted volume to prove there is no
    // fallback, then restore it for cleanup.
    sqlx::query(
        "UPDATE asset_location SET volume_id = $1 WHERE asset_id = (SELECT id FROM media_asset WHERE content_digest = $2)",
    )
    .bind(other_volume_id)
    .bind(&asset.digest)
    .execute(&harness.db.pool)
    .await
    .expect("repoint location");
    let (status, _, _) = harness
        .call("GET", &uri, Some(&harness.token_a), None, &[])
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let _ = mismatched_root;

    harness.cleanup().await;
}

#[tokio::test]
async fn stream_refuses_an_object_directory_replaced_by_a_symlink() {
    use std::os::unix::fs::symlink;

    let harness = Harness::create("stream-containment", 1, 1).await;
    let track = &harness.track_ids[0];
    let uri = format!("/api/v1/tracks/{}/stream", track.to_hyphenated());
    let source = std::fs::read(harness.space.root.join("01.mp3")).expect("source bytes");
    let location = melodee_api::store::query::playable_location(&harness.db.pool, track.as_uuid())
        .await
        .expect("query")
        .expect("playable location");
    let object = harness.space.volume.root().join(&location.relative_path);
    let shard = object.parent().expect("shard").to_path_buf();
    let real_shard = shard.with_extension("real");
    let outside = std::env::temp_dir().join(format!(
        "melodee-stream-escape-{}",
        melodee_domain::public_id::PublicId::<melodee_domain::public_id::kind::Track>::generate()
    ));
    std::fs::create_dir_all(&outside).expect("outside dir");
    std::fs::write(
        outside.join(object.file_name().expect("file name")),
        b"outside-volume-secret",
    )
    .expect("outside bytes");

    // Replace an intermediate object directory with a symlink to bytes outside
    // the volume, exactly as an attacker with write access to the object tree
    // could. The storage boundary must refuse the request and must never serve
    // the outside file under the asset's ETag.
    std::fs::rename(&shard, &real_shard).expect("move real shard");
    symlink(&outside, &shard).expect("plant symlink");

    let (status, _, body) = harness
        .call("GET", &uri, Some(&harness.token_a), None, &[])
        .await;
    assert_ne!(status, StatusCode::OK, "outside bytes must not be served");
    assert!(
        !body
            .windows(b"outside-volume-secret".len())
            .any(|window| window == b"outside-volume-secret"),
        "outside bytes leaked through the streaming endpoint"
    );

    // Normal playback still works after the hostile entry is removed.
    std::fs::remove_file(&shard).expect("remove symlink");
    std::fs::rename(&real_shard, &shard).expect("restore shard");
    let (status, _, body) = harness
        .call("GET", &uri, Some(&harness.token_a), None, &[])
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, source);

    let _ = std::fs::remove_dir_all(outside);
    harness.cleanup().await;
}

#[tokio::test]
async fn play_events_are_qualified_idempotent_and_only_explicit() {
    let harness = Harness::create("plays", 35, 1).await;
    let track = &harness.track_ids[0];
    let track_text = track.to_hyphenated();

    let (status, body) = harness
        .json(
            "POST",
            "/api/v1/plays",
            Some(&harness.token_a),
            Some(json!({
                "eventId": "evt-1",
                "trackId": track_text,
                "playedMs": 35_000,
                "completion": "completed",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["qualification"], "qualified");
    assert_eq!(body["recorded"], true);
    assert_eq!(harness.count("listening_event").await, 1);

    let (status, body) = harness
        .json(
            "POST",
            "/api/v1/plays",
            Some(&harness.token_a),
            Some(json!({
                "eventId": "evt-1",
                "trackId": track_text,
                "playedMs": 35_000,
                "completion": "completed",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["recorded"], false);
    assert_eq!(
        harness.count("listening_event").await,
        1,
        "a replay is the same event, not a second play"
    );

    let (status, body) = harness
        .json(
            "POST",
            "/api/v1/plays",
            Some(&harness.token_a),
            Some(json!({
                "eventId": "evt-short",
                "trackId": track_text,
                "playedMs": 1_000,
                "completion": "completed",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["qualification"], "not_qualified");
    assert_eq!(body["reason"], "playback_evidence_insufficient");

    let (status, body) = harness
        .json(
            "POST",
            "/api/v1/plays",
            Some(&harness.token_a),
            Some(json!({
                "eventId": "evt-bad",
                "trackId": track_text,
                "playedMs": 1_000,
                "completion": "wat",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "invalid_play");

    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/plays",
            Some(&harness.token_a),
            Some(json!({
                "eventId": "evt-missing",
                "trackId": PublicId::<kind::Track>::generate().to_hyphenated(),
                "playedMs": 35_000,
                "completion": "completed",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Another account's stream/fetch does not create a play either.
    let uri = format!("/api/v1/tracks/{track_text}/stream");
    let _ = harness
        .call("GET", &uri, Some(&harness.token_b), None, &[])
        .await;
    assert_eq!(harness.count("listening_event").await, 2);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn now_playing_uses_scrobble_presence_for_all_accounts_and_devices() {
    let harness = Harness::create("now-playing", 35, 1).await;
    let track = harness.track_ids[0].to_hyphenated();

    let (status, created_a) = harness
        .json(
            "POST",
            "/api/v1/auth/compatibility-credentials",
            Some(&harness.token_a),
            Some(json!({ "protocol": "subsonic", "label": "Phone A" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created_a}");
    let secret_a = created_a["secret"].as_str().expect("secret a").to_owned();
    let (status, created_b) = harness
        .json(
            "POST",
            "/api/v1/auth/compatibility-credentials",
            Some(&harness.token_b),
            Some(json!({ "protocol": "subsonic", "label": "Tablet B" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created_b}");
    let secret_b = created_b["secret"].as_str().expect("secret b").to_owned();

    // A `submission=false` scrobble is a now-playing notification, not a play.
    let (status, body) = harness
        .call_json(&format!(
            "/rest/scrobble.view?f=json&apiKey={secret_a}&c=DSub&id={track}&submission=false"
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["subsonic-response"]["status"], "ok");
    assert_eq!(harness.count("listening_event").await, 0);

    let (status, body) = harness
        .call_json(&format!(
            "/rest/scrobble.view?f=json&apiKey={secret_b}&c=Feishin&id={track}&submission=false"
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(harness.count("listening_event").await, 0);

    // The protocol surface is caller-scoped: A never sees B's device.
    let (status, a_view) = harness
        .call_json(&format!(
            "/rest/getNowPlaying.view?f=json&apiKey={secret_a}"
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{a_view}");
    let a_entries = a_view["subsonic-response"]["nowPlaying"]["entry"]
        .as_array()
        .expect("entries");
    assert_eq!(a_entries.len(), 1);
    assert_eq!(a_entries[0]["title"], "Api Song 1");
    assert_eq!(a_entries[0]["playerName"], "Phone A");
    assert_eq!(a_entries[0]["username"], harness.account_a.to_hyphenated());
    assert!(
        a_entries[0]["playerId"]
            .as_str()
            .is_some_and(|id| id.starts_with("subsonic:"))
    );

    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/admin/now-playing",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    melodee_api::store::operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_reports",
        "test",
    )
    .await
    .expect("capability");

    let (status, admin) = harness
        .json(
            "GET",
            "/api/v1/admin/now-playing",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{admin}");
    assert_eq!(admin["graceMillis"], 120_000);
    let items = admin["items"].as_array().expect("items");
    assert_eq!(items.len(), 2, "{admin}");
    assert!(items.iter().any(|item| {
        item["accountId"] == harness.account_a.to_hyphenated()
            && item["deviceLabel"] == "Phone A"
            && item["clientName"] == "DSub"
            && item["protocol"] == "opensubsonic"
    }));
    assert!(items.iter().any(|item| {
        item["accountId"] == harness.account_b.to_hyphenated()
            && item["deviceLabel"] == "Tablet B"
            && item["clientName"] == "Feishin"
    }));
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    validate_against_published(&document, "/api/v1/admin/now-playing", "get", 200, &admin)
        .expect("published schema");
    assert_public_identifiers(&admin);

    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/admin/now-playing?limit=0",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // The completed scrobble records the play and clears that device's presence.
    let (status, body) = harness
        .call_json(&format!(
            "/rest/scrobble.view?f=json&apiKey={secret_a}&c=DSub&id={track}&submission=true"
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(harness.count("listening_event").await, 1);
    let (status, admin) = harness
        .json(
            "GET",
            "/api/v1/admin/now-playing",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{admin}");
    let items = admin["items"].as_array().expect("items");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["accountId"], harness.account_b.to_hyphenated());

    // A stale row for another device is not reported even though it still exists.
    sqlx::query(
        "INSERT INTO playback_presence \
         (account_id, device_key, device_label, protocol, track_id, position_ms, \
          started_at, last_seen_at, state) \
         SELECT a.id, 'subsonic:stale', 'Old phone', 'opensubsonic', t.id, 0, \
                now() - interval '2 hours', now() - interval '2 hours', 'playing' \
         FROM account a, track t WHERE a.public_id = $1 AND t.public_id = $2",
    )
    .bind(harness.account_a.as_uuid())
    .bind(harness.track_ids[0].as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("stale presence");
    let (status, admin) = harness
        .json(
            "GET",
            "/api/v1/admin/now-playing",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{admin}");
    assert_eq!(
        admin["items"].as_array().expect("items").len(),
        1,
        "expired presence must not be reported as current"
    );

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn profile_is_self_or_admin_scoped_and_reports_activity_and_devices() {
    let harness = Harness::create("profile", 35, 1).await;
    let track = harness.track_ids[0].to_hyphenated();
    let track_key: i64 = sqlx::query_scalar("SELECT id FROM track WHERE public_id = $1")
        .bind(harness.track_ids[0].as_uuid())
        .fetch_one(&harness.db.pool)
        .await
        .expect("track key");

    // Seed independent listener facts on the same Track. A favorite, rating and
    // dislike are separate facts; none is synthesized from another.
    sqlx::query(
        "INSERT INTO track_favorite (account_id, track_id, source) \
         SELECT a.id, $2, 'test' FROM account a WHERE a.public_id = $1 \
         ON CONFLICT DO NOTHING",
    )
    .bind(harness.account_a.as_uuid())
    .bind(track_key)
    .execute(&harness.db.pool)
    .await
    .expect("favorite");
    sqlx::query(
        "INSERT INTO track_rating (account_id, track_id, rating, source) \
         SELECT a.id, $2, 4, 'test' FROM account a WHERE a.public_id = $1 \
         ON CONFLICT DO NOTHING",
    )
    .bind(harness.account_a.as_uuid())
    .bind(track_key)
    .execute(&harness.db.pool)
    .await
    .expect("rating");
    sqlx::query(
        "INSERT INTO track_dislike (account_id, track_id, source) \
         SELECT a.id, $2, 'test' FROM account a WHERE a.public_id = $1 \
         ON CONFLICT DO NOTHING",
    )
    .bind(harness.account_a.as_uuid())
    .bind(track_key)
    .execute(&harness.db.pool)
    .await
    .expect("dislike");

    let (status, play) = harness
        .json(
            "POST",
            "/api/v1/plays",
            Some(&harness.token_a),
            Some(json!({
                "eventId": "profile-play-1",
                "trackId": track,
                "playedMs": 35_000,
                "completion": "completed",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{play}");

    let (status, created) = harness
        .json(
            "POST",
            "/api/v1/auth/compatibility-credentials",
            Some(&harness.token_a),
            Some(json!({ "protocol": "subsonic", "label": "Phone A" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");

    // Self-service view: available to any authenticated account, including a
    // non-administrator, and marked as the caller's own profile.
    let (status, own) = harness
        .json("GET", "/api/v1/profile", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{own}");
    assert_eq!(own["account"]["id"], harness.account_a.to_hyphenated());
    assert_eq!(own["account"]["isSelf"], true);
    assert_eq!(own["counts"]["favoriteTracks"], 1);
    assert_eq!(own["counts"]["ratedTracks"], 1);
    assert_eq!(own["counts"]["dislikedTracks"], 1);
    assert_eq!(own["counts"]["qualifiedPlays"], 1);
    assert_eq!(own["counts"]["playedMillis"], 35_000);
    assert_eq!(own["stats"]["totals"]["plays"], 1);
    assert_eq!(own["recentActivity"].as_array().expect("activity").len(), 1);
    assert_eq!(own["recentActivity"][0]["trackId"], track);
    assert_eq!(own["recentActivity"][0]["playedMillis"], 35_000);
    assert_eq!(
        own["devices"]["sessions"]
            .as_array()
            .expect("sessions")
            .len(),
        1
    );
    assert_eq!(own["devices"]["sessions"][0]["current"], true);
    let credentials = own["devices"]["compatibilityCredentials"]
        .as_array()
        .expect("credentials");
    assert_eq!(credentials.len(), 1);
    assert_eq!(credentials[0]["label"], "Phone A");
    assert_eq!(credentials[0]["revoked"], false);
    assert_eq!(own["nowPlaying"].as_array().expect("now playing").len(), 0);

    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    validate_against_published(&document, "/api/v1/profile", "get", 200, &own)
        .expect("published self profile schema");
    assert_public_identifiers(&own);

    // Another account cannot read A's profile through the administrative route.
    let (status, _) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/accounts/{}/profile",
                harness.account_a.to_hyphenated()
            ),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // B's own profile is separate and empty.
    let (status, other) = harness
        .json("GET", "/api/v1/profile", Some(&harness.token_b), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{other}");
    assert_eq!(other["account"]["id"], harness.account_b.to_hyphenated());
    assert_eq!(other["counts"]["favoriteTracks"], 0);
    assert_eq!(other["counts"]["qualifiedPlays"], 0);
    assert_eq!(
        other["devices"]["compatibilityCredentials"]
            .as_array()
            .expect("credentials")
            .len(),
        0
    );

    melodee_api::store::operations::grant_capability(
        &harness.db.pool,
        harness.account_b,
        "admin_accounts",
        "test",
    )
    .await
    .expect("capability");

    let (status, admin) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/accounts/{}/profile",
                harness.account_a.to_hyphenated()
            ),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{admin}");
    assert_eq!(admin["account"]["id"], harness.account_a.to_hyphenated());
    assert_eq!(admin["account"]["isSelf"], false);
    assert_eq!(admin["counts"]["favoriteTracks"], 1);
    assert_eq!(admin["counts"]["ratedTracks"], 1);
    assert_eq!(admin["counts"]["dislikedTracks"], 1);
    assert_eq!(admin["counts"]["qualifiedPlays"], 1);
    assert_eq!(admin["stats"]["totals"]["plays"], 1);
    assert_eq!(admin["recentActivity"][0]["trackId"], track);
    assert_eq!(admin["devices"]["sessions"][0]["current"], false);
    assert_eq!(
        admin["devices"]["compatibilityCredentials"][0]["label"],
        "Phone A"
    );
    validate_against_published(
        &document,
        "/api/v1/admin/accounts/{account_id}/profile",
        "get",
        200,
        &admin,
    )
    .expect("published administrator profile schema");

    // A self-authorized caller still cannot use the administrative route without
    // holding the capability.
    let (status, _) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/accounts/{}/profile",
                harness.account_a.to_hyphenated()
            ),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/accounts/{}/profile",
                PublicId::<kind::Account>::generate().to_hyphenated()
            ),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end owner/public-profile/validation flow
async fn public_profile_settings_and_projection_are_opt_in_and_owner_controlled() {
    use melodee_api::auth::AccountId;
    use melodee_api::auth::magic_link;
    use melodee_api::store::operations;

    let harness = Harness::create("public-profile", 35, 1).await;
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let account = AccountId::from_public(harness.account_a);
    let first_contact = magic_link::add_contact(
        &harness.db.pool,
        account,
        "public-profile-maya@example.test",
        true,
        now,
    )
    .await
    .expect("first verified contact");
    let _second_contact = magic_link::add_contact(
        &harness.db.pool,
        account,
        "public-profile-maya-alt@example.test",
        true,
        now,
    )
    .await
    .expect("second verified contact");
    let _unverified = magic_link::add_contact(
        &harness.db.pool,
        account,
        "public-profile-unverified@example.test",
        false,
        now,
    )
    .await
    .expect("unverified contact");
    let _other = magic_link::add_contact(
        &harness.db.pool,
        AccountId::from_public(harness.account_b),
        "public-profile-other@example.test",
        true,
        now,
    )
    .await
    .expect("other account contact");

    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    let track = harness.track_ids[0].to_hyphenated();

    // Private facts that the public projection must never expose.
    sqlx::query(
        "INSERT INTO track_favorite (account_id, track_id, source)          SELECT a.id, t.id, 'test' FROM account a, track t          WHERE a.public_id = $1 AND t.public_id = $2 ON CONFLICT DO NOTHING",
    )
    .bind(harness.account_a.as_uuid())
    .bind(harness.track_ids[0].as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("favorite");

    let (status, created) = harness
        .json(
            "POST",
            "/api/v1/auth/compatibility-credentials",
            Some(&harness.token_a),
            Some(json!({ "protocol": "subsonic", "label": "Profile Phone" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");

    let (status, play) = harness
        .json(
            "POST",
            "/api/v1/plays",
            Some(&harness.token_a),
            Some(json!({
                "eventId": "public-profile-play-1",
                "trackId": track,
                "playedMs": 35_000,
                "completion": "completed",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{play}");

    let (status, settings) = harness
        .json(
            "GET",
            "/api/v1/profile/settings",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{settings}");
    validate_against_published(&document, "/api/v1/profile/settings", "get", 200, &settings)
        .expect("profile settings schema");
    assert_eq!(settings["isPublic"], false);
    assert_eq!(settings["displayName"], "Api Tester A");
    assert_eq!(settings["tagline"], Value::Null);
    assert_eq!(settings["showEmail"], false);
    assert_eq!(settings["email"], Value::Null);
    assert_eq!(settings["emailPath"], Value::Null);
    assert_eq!(settings["websiteUrl"], Value::Null);
    assert_eq!(settings["showWebsiteUrl"], false);
    assert_eq!(settings["avatarRevision"], Value::Null);
    let profile_key = settings["profileKey"]
        .as_str()
        .expect("profile key")
        .to_owned();
    assert_eq!(profile_key.len(), 32, "{profile_key}");
    assert_eq!(settings["profilePath"], format!("/user/{profile_key}"));

    // A private profile is indistinguishable from an unknown one.
    for identifier in [
        profile_key.clone(),
        harness.account_a.to_hyphenated(),
        "public-profile-maya@example.test".to_owned(),
        "0".repeat(32),
    ] {
        let (status, _) = harness
            .json(
                "GET",
                &format!("/api/v1/public/profiles/{identifier}"),
                None,
                None,
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{identifier}");
    }

    // Validation failures do not partially update the profile.
    let invalid_updates = [
        (
            json!({ "displayName": "Api Tester B" }),
            StatusCode::CONFLICT,
        ),
        (
            json!({ "websiteUrl": "javascript:alert(1)" }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({ "email": "public-profile-unverified@example.test" }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({ "email": "public-profile-other@example.test" }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({ "tagline": "x".repeat(201) }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            json!({ "showEmail": true, "email": null }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ];
    for (body, expected) in invalid_updates {
        let (status, response) = harness
            .json(
                "PATCH",
                "/api/v1/profile/settings",
                Some(&harness.token_a),
                Some(body),
            )
            .await;
        assert_eq!(status, expected, "{response}");
    }

    let (status, updated) = harness
        .json(
            "PATCH",
            "/api/v1/profile/settings",
            Some(&harness.token_a),
            Some(json!({
                "isPublic": true,
                "displayName": "Maya Public",
                "tagline": "Warm synths and quiet B-sides.",
                "showEmail": true,
                "email": "public-profile-maya@example.test",
                "websiteUrl": "https://example.test/maya",
                "showWebsiteUrl": true,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    validate_against_published(
        &document,
        "/api/v1/profile/settings",
        "patch",
        200,
        &updated,
    )
    .expect("updated settings schema");
    assert_eq!(updated["profileKey"], profile_key.as_str());
    assert_eq!(updated["isPublic"], true);
    assert_eq!(updated["displayName"], "Maya Public");
    assert_eq!(updated["tagline"], "Warm synths and quiet B-sides.");
    assert_eq!(updated["showEmail"], true);
    assert_eq!(updated["email"], "public-profile-maya@example.test");
    assert_eq!(
        updated["emailPath"],
        "/user/public-profile-maya%40example.test"
    );
    assert_eq!(updated["websiteUrl"], "https://example.test/maya");
    assert_eq!(updated["showWebsiteUrl"], true);

    let (status, public) = harness
        .json(
            "GET",
            &format!("/api/v1/public/profiles/{profile_key}?timezone=UTC"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{public}");
    validate_against_published(
        &document,
        "/api/v1/public/profiles/{identifier}",
        "get",
        200,
        &public,
    )
    .expect("public profile schema");
    assert_public_identifiers(&public);
    assert_eq!(public["profileKey"], profile_key.as_str());
    assert_eq!(public["profilePath"], format!("/user/{profile_key}"));
    assert_eq!(public["displayName"], "Maya Public");
    assert_eq!(public["tagline"], "Warm synths and quiet B-sides.");
    assert_eq!(public["email"], "public-profile-maya@example.test");
    assert_eq!(public["websiteUrl"], "https://example.test/maya");
    assert_eq!(public["avatarUrl"], Value::Null);
    assert_eq!(public["counts"]["qualifiedPlays"], 1);
    assert_eq!(public["stats"]["totals"]["plays"], 1);
    assert_eq!(public["stats"]["timezone"], "UTC");
    assert_eq!(public["stats"]["topTracks"][0]["trackId"], track);
    assert_eq!(public["stats"]["topTracks"][0]["artistName"], "Api Artist");
    assert_eq!(public["stats"]["topReleases"][0]["title"], "Api Album");
    assert_eq!(
        public["recentActivity"].as_array().expect("activity").len(),
        1
    );
    assert!(public.get("devices").is_none());
    assert!(public.get("nowPlaying").is_none());
    assert!(public.get("account").is_none());
    assert!(public["counts"].get("favoriteTracks").is_none());
    assert_eq!(public["playlists"].as_array().expect("playlists").len(), 0);

    // The account public id and the verified email are accepted identifiers too.
    for identifier in [
        harness.account_a.to_hyphenated(),
        "public-profile-maya@example.test".to_owned(),
    ] {
        let (status, resolved) = harness
            .json(
                "GET",
                &format!("/api/v1/public/profiles/{identifier}"),
                None,
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{resolved}");
        assert_eq!(resolved["profileKey"], profile_key.as_str());
    }

    // Hiding email and website keeps the email URL resolving but removes both
    // values from the public document.
    let (status, hidden) = harness
        .json(
            "PATCH",
            "/api/v1/profile/settings",
            Some(&harness.token_a),
            Some(json!({ "showEmail": false, "showWebsiteUrl": false })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    assert_eq!(hidden["showEmail"], false);
    assert_eq!(hidden["showWebsiteUrl"], false);
    assert_eq!(hidden["email"], "public-profile-maya@example.test");
    let (status, public_hidden) = harness
        .json(
            "GET",
            &format!("/api/v1/public/profiles/{profile_key}"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{public_hidden}");
    assert_eq!(public_hidden["email"], Value::Null);
    assert_eq!(public_hidden["websiteUrl"], Value::Null);
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/public/profiles/public-profile-maya@example.test",
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, cleared) = harness
        .json(
            "PATCH",
            "/api/v1/profile/settings",
            Some(&harness.token_a),
            Some(json!({ "tagline": null })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert_eq!(cleared["tagline"], Value::Null);

    // Retiring the selected contact clears the selection and email display.
    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("/api/v1/auth/contacts/{}", first_contact.to_hyphenated()),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, after_retire) = harness
        .json(
            "GET",
            "/api/v1/profile/settings",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{after_retire}");
    assert_eq!(after_retire["showEmail"], false);
    assert_eq!(after_retire["email"], Value::Null);
    assert_eq!(after_retire["emailPath"], Value::Null);
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/public/profiles/public-profile-maya@example.test",
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, by_second_email) = harness
        .json(
            "GET",
            "/api/v1/public/profiles/public-profile-maya-alt@example.test",
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{by_second_email}");
    assert_eq!(by_second_email["email"], Value::Null);

    // Enabling display with no explicit selection auto-selects a verified email.
    let (status, shown_again) = harness
        .json(
            "PATCH",
            "/api/v1/profile/settings",
            Some(&harness.token_a),
            Some(json!({ "showEmail": true })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{shown_again}");
    assert_eq!(shown_again["showEmail"], true);
    assert_eq!(shown_again["email"], "public-profile-maya-alt@example.test");
    let (status, public_alt) = harness
        .json(
            "GET",
            &format!("/api/v1/public/profiles/{profile_key}"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{public_alt}");
    assert_eq!(public_alt["email"], "public-profile-maya-alt@example.test");

    // An automation credential is not permitted on the interactive settings surface.
    let automation = melodee_api::auth::automation::issue(
        &harness.db.pool,
        account,
        "public-profile-settings",
        "public profile automation denial",
        &["listener.read".to_owned(), "listener.write".to_owned()],
        Timestamp::from_millis(now.as_millis().saturating_add(3_600_000)),
        "test",
        now,
    )
    .await
    .expect("automation token");
    let automation_token = automation.token.expose();
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/profile/settings",
            Some(automation_token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = harness
        .json(
            "PATCH",
            "/api/v1/profile/settings",
            Some(automation_token),
            Some(json!({ "isPublic": false })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Per ADR-0110, an aged interactive session still mutates settings without 5-minute step-up.
    sqlx::query(
        "UPDATE auth_session_family          SET created_at = now() - interval '10 minutes',              reauthenticated_at = now() - interval '10 minutes'          WHERE account_id = (SELECT id FROM account WHERE public_id = $1)",
    )
    .bind(harness.account_a.as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("age session");
    let (status, aged) = harness
        .json(
            "PATCH",
            "/api/v1/profile/settings",
            Some(&harness.token_a),
            Some(json!({ "isPublic": false })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{aged}");
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/profile/settings",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // A disabled account is not publicly resolvable.
    operations::grant_capability(
        &harness.db.pool,
        harness.account_b,
        "admin_accounts",
        "test",
    )
    .await
    .expect("admin capability");
    let (status, disabled) = harness
        .json(
            "PUT",
            &format!(
                "/api/v1/admin/accounts/{}/status",
                harness.account_a.to_hyphenated()
            ),
            Some(&harness.token_b),
            Some(json!({ "status": "disabled" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{disabled}");
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/public/profiles/{profile_key}"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end avatar lifecycle
async fn self_and_public_profile_avatars_use_the_avatar_pipeline() {
    let harness = Harness::create("public-avatar", 1, 1).await;
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    let avatar_bytes = std::fs::read("assets/artwork/artist.jpg").expect("avatar fixture");

    let (status, settings) = harness
        .json(
            "GET",
            "/api/v1/profile/settings",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{settings}");
    let profile_key = settings["profileKey"]
        .as_str()
        .expect("profile key")
        .to_owned();

    let (status, _, body) = harness
        .call_raw(
            "POST",
            "/api/v1/profile/avatar",
            Some(&harness.token_a),
            "image/jpeg",
            avatar_bytes.clone(),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let uploaded: Value = serde_json::from_slice(&body).expect("avatar json");
    validate_against_published(&document, "/api/v1/profile/avatar", "post", 201, &uploaded)
        .expect("avatar schema");
    assert_eq!(uploaded["mediaType"], "image/jpeg");

    // A private profile's avatar is not anonymously readable.
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/api/v1/public/profiles/{profile_key}/avatar"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = harness
        .json(
            "PATCH",
            "/api/v1/profile/settings",
            Some(&harness.token_a),
            Some(json!({ "isPublic": true })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, public) = harness
        .json(
            "GET",
            &format!("/api/v1/public/profiles/{profile_key}"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{public}");
    assert_eq!(
        public["avatarUrl"],
        format!("/api/v1/public/profiles/{profile_key}/avatar")
    );

    let (status, headers, bytes) = harness
        .call(
            "GET",
            &format!("/api/v1/public/profiles/{profile_key}/avatar"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get("content-type")
            .and_then(|value| value.to_str().ok()),
        Some("image/jpeg")
    );
    assert_eq!(
        headers
            .get("cache-control")
            .and_then(|value| value.to_str().ok()),
        Some("no-store")
    );
    assert_eq!(bytes, avatar_bytes);

    let (status, _, _) = harness
        .call(
            "GET",
            "/api/v1/public/profiles/unknown-profile/avatar",
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _, _) = harness
        .call(
            "DELETE",
            "/api/v1/profile/avatar",
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/api/v1/public/profiles/{profile_key}/avatar"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = harness
        .call(
            "GET",
            "/api/v1/profile/avatar",
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    harness.cleanup().await;
}

#[tokio::test]
async fn startup_volume_loader_opens_mounted_volumes_and_skips_missing_mounts() {
    let db = TestDb::create().await;
    let space = Space::create(&db, "loader").await;
    let missing = match storage_store::register_volume(
        &db.pool,
        &NewVolume {
            public_id: PublicId::generate(),
            name: "missing",
            kind: "local",
            mount_path: "/mnt/definitely-not-mounted",
            identity_marker: ".melodee-volume",
            filesystem_device: Some("8:9"),
        },
    )
    .await
    .expect("register missing")
    {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };
    let registry = melodee_api::http::api::load_volumes(&db.pool)
        .await
        .expect("load volumes");
    assert!(
        registry.get(space.volume_id).is_some(),
        "mounted volume opened"
    );
    assert!(registry.get(missing).is_none(), "missing mount is skipped");

    db.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn admin_job_controls_schedules_and_capability_are_enforced() {
    use melodee_api::store::operations;

    let harness = Harness::create("admin-jobs", 1, 1).await;

    // Without the capability, the admin surface is forbidden even with a valid
    // session.
    let (status, error) = harness
        .json(
            "GET",
            "/api/v1/admin/job-controls",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(error["error"]["code"], "forbidden");

    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_jobs",
        "test-bootstrap",
    )
    .await
    .expect("grant capability");

    let (status, controls) = harness
        .json(
            "GET",
            "/api/v1/admin/job-controls",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let probe = controls
        .as_array()
        .expect("controls")
        .iter()
        .find(|control| control["kind"] == "probe")
        .expect("probe control");
    let revision = probe["revision"].as_i64().expect("revision");
    let body = json!({
        "enabled": true,
        "paused": false,
        "maxRunning": 1,
        "priorityDelta": 0,
        "timeoutMs": 120_000,
        "maxAttempts": 2,
        "retryDelayMs": 1_000,
        "batchSize": 1,
        "expectedRevision": revision,
    });
    let (status, updated) = harness
        .json(
            "PUT",
            "/api/v1/admin/job-controls/probe",
            Some(&harness.token_a),
            Some(body.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["revision"], revision + 1);
    let (status, error) = harness
        .json(
            "PUT",
            "/api/v1/admin/job-controls/probe",
            Some(&harness.token_a),
            Some(body),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "revision_conflict");

    // A schedule due in the past enqueues exactly one coalesced occurrence.
    let (status, schedule) = harness
        .json(
            "POST",
            "/api/v1/admin/job-schedules",
            Some(&harness.token_a),
            Some(json!({
                "kind": "cleanup",
                "intervalMs": 60_000,
                "nextRunAtMillis": 1_600_000_000_000_u64,
                "overlapPolicy": "coalesce",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(schedule["kind"], "cleanup");
    let (status, ingest_job) = harness
        .json(
            "POST",
            "/api/v1/admin/jobs/ingest",
            Some(&harness.token_a),
            Some(json!({
                "volume": harness.space.volume.public_id().to_hyphenated(),
                "sourcePath": "release-one",
                "generation": 1,
                "currentYear": 2026,
                "mainArtistKind": "group",
                "creditKind": "group",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{ingest_job}");
    assert_eq!(ingest_job["state"], "queued");
    let (status, run) = harness
        .json(
            "POST",
            "/api/v1/admin/job-schedules/run-due",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(run["enqueued"], 1);
    let (status, replay) = harness
        .json(
            "POST",
            "/api/v1/admin/job-schedules/run-due",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(replay["enqueued"], 0, "the schedule is idempotent");

    let schedule_id = schedule["id"].as_str().expect("schedule id").to_owned();
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/admin/job-schedules/{schedule_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/admin/job-schedules/{schedule_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "retire is idempotent");
    let (status, schedules) = harness
        .json(
            "GET",
            "/api/v1/admin/job-schedules",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        schedules
            .as_array()
            .expect("schedules")
            .iter()
            .all(|value| value["id"] != schedule_id),
        "retired schedule must be hidden"
    );
    let occurrences: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM job_schedule_occurrence o \
         JOIN job_schedule s ON s.id = o.schedule_id WHERE s.public_id = $1",
    )
    .bind(sqlx::types::Uuid::parse_str(&schedule_id).expect("schedule uuid"))
    .fetch_one(&harness.db.pool)
    .await
    .expect("occurrences");
    assert_eq!(occurrences, 1, "occurrence history must be retained");
    let (status, _) = harness
        .json(
            "DELETE",
            "/api/v1/admin/job-schedules/01900000-0000-7000-8000-000000000000",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let job_public: sqlx::types::Uuid =
        sqlx::query_scalar("SELECT public_id FROM job WHERE dedupe_key LIKE 'schedule:%'")
            .fetch_one(&harness.db.pool)
            .await
            .expect("scheduled job");
    let job_id = job_public.to_string();
    let (status, cancelled) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/jobs/{job_id}/cancel"),
            Some(&harness.token_a),
            Some(json!({ "reason": "not needed" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cancelled["state"], "cancelled");
    let (status, retried) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/jobs/{job_id}/retry"),
            Some(&harness.token_a),
            Some(json!({ "reason": "run now" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(retried["state"], "queued");

    let (status, _, _) = harness
        .call(
            "PUT",
            &format!("/api/v1/admin/jobs/{job_id}/progress"),
            Some(&harness.token_a),
            Some(json!({ "stage": "cleanup", "percent": 50, "bytesProcessed": 512 })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, snapshot) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/jobs/{job_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(snapshot["stage"], "cleanup");
    assert_eq!(snapshot["percent"], 50);

    // A bounded SSE snapshot closes after one event and reflects the same state.
    let (status, headers, bytes) = harness
        .call(
            "GET",
            &format!("/api/v1/admin/jobs/{job_id}/events?once=true"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "text/event-stream");
    let events = String::from_utf8_lossy(&bytes);
    assert!(events.contains("event: progress"), "{events}");
    assert!(events.contains("\"stage\":\"cleanup\""), "{events}");

    // A second account without the capability is still forbidden.
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/admin/job-schedules",
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn admin_catalog_reviews_locks_merge_and_classification_are_capability_gated() {
    use melodee_api::store::reporting as reporting_store;
    use melodee_api::store::review as review_store;

    let harness = Harness::create("admin-catalog", 1, 2).await;
    let token = harness.token_a.as_str();

    let (status, _) = harness
        .json("GET", "/api/v1/admin/reviews", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    melodee_api::store::operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("capability");

    // Review queue lifecycle through the API.
    let operation = OperationId::generate();
    reporting_store::create_operation(
        &harness.db.pool,
        &reporting_store::NewOperation {
            operation,
            kind: "ingest",
            source_namespace: "api-test",
            generation: SourceGeneration::first(),
            discovered_at: Timestamp::from_millis(1_700_000_000_000),
        },
    )
    .await
    .expect("operation");
    let recorded = review_store::record_review(
        &harness.db.pool,
        &review_store::NewReview {
            operation,
            generation: SourceGeneration::first(),
            subject: "track 1: Api Song 1",
            source_path: Some("/inbound/review.flac"),
            reason_code: "required_field_missing",
            missing_fields: &["track_title"],
        },
    )
    .await
    .expect("review");
    let review_id = match recorded {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };
    let (status, reviews) = harness
        .json("GET", "/api/v1/admin/reviews", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reviews["items"].as_array().expect("reviews").len(), 1);
    let review_public = reviews["items"][0]["id"].as_str().expect("id").to_owned();
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/reviews/{review_public}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["state"], "open");
    assert_eq!(detail["subject"], "track 1: Api Song 1");
    assert_eq!(detail["sourcePath"], "review.flac");
    assert_eq!(detail["missingFields"][0], "track_title");
    assert_eq!(detail["candidateEvidenceAvailable"], true);
    assert_eq!(
        detail["candidateArtists"]
            .as_array()
            .expect("artists")
            .len(),
        0
    );
    assert_eq!(detail["availableActions"][0], "resolve");
    assert_eq!(detail["availableActions"][1], "reject");
    let (status, _, _) = harness
        .call(
            "POST",
            &format!("/api/v1/admin/reviews/{review_public}/resolve"),
            Some(token),
            Some(json!({ "state": "resolved", "note": "editor supplied the title" })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, resolved) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/reviews/{review_public}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(resolved["state"], "resolved");
    assert_eq!(
        resolved["availableActions"]
            .as_array()
            .expect("actions")
            .len(),
        0
    );
    assert_eq!(
        resolved["previousDecisions"]
            .as_array()
            .expect("decisions")
            .len(),
        1
    );
    let (status, _, _) = harness
        .call(
            "POST",
            &format!("/api/v1/admin/reviews/{review_public}/resolve"),
            Some(token),
            Some(json!({ "state": "rejected", "note": "stale duplicate" })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let state: String = sqlx::query_scalar("SELECT state FROM ingestion_review WHERE id = $1")
        .bind(review_id)
        .fetch_one(&harness.db.pool)
        .await
        .expect("review state");
    assert_eq!(state, "resolved");

    // Track field lock set/list/release.
    let track = harness.track_ids[0].to_hyphenated();
    let (status, _, _) = harness
        .call(
            "PUT",
            &format!("/api/v1/admin/tracks/{track}/locks/title"),
            Some(token),
            Some(json!({ "value": "Corrected Api Song", "reason": "manual correction" })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, locks) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/tracks/{track}/locks"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(locks["fields"][0]["field"], "title");
    assert_eq!(locks["fields"][0]["value"], "Corrected Api Song");
    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("/api/v1/admin/tracks/{track}/locks/title"),
            Some(token),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // Conditional classification correction.
    let release_id = harness.release_id.to_hyphenated();
    let release_uri = format!("/api/v1/releases/{release_id}");
    let (_, release) = harness.json("GET", &release_uri, Some(token), None).await;
    let revision = release["revision"].as_i64().expect("revision");
    assert_eq!(release["classification"], "studio");
    let (status, updated) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/releases/{release_id}/classification"),
            Some(token),
            Some(json!({
                "classification": "live",
                "expectedRevision": revision,
                "reason": "recorded live",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["revision"], revision + 1);
    let (_, release) = harness.json("GET", &release_uri, Some(token), None).await;
    assert_eq!(release["classification"], "live");
    // A stale revision is a conflict.
    let (status, error) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/releases/{release_id}/classification"),
            Some(token),
            Some(json!({
                "classification": "studio",
                "expectedRevision": revision,
                "reason": "stale",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "revision_conflict");
    // A different locked value blocks the correction.
    let (status, _, _) = harness
        .call(
            "PUT",
            &format!("/api/v1/admin/releases/{release_id}/locks/classification"),
            Some(token),
            Some(json!({ "value": "studio", "reason": "keep studio" })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let current_revision = release["revision"].as_i64().expect("revision");
    let (status, error) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/releases/{release_id}/classification"),
            Some(token),
            Some(json!({
                "classification": "compilation",
                "expectedRevision": current_revision,
                "reason": "locked",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "lock_conflict");

    // Merge then split through the API.
    let source = harness.track_ids[1].to_hyphenated();
    let (status, merged) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/tracks/{source}/merge"),
            Some(token),
            Some(json!({ "targetTrackId": track, "reason": "same recording" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(merged["to"], track);
    let merge_id = merged["mergeId"].as_str().expect("merge id").to_owned();
    let (status, _, _) = harness
        .call(
            "POST",
            &format!("/api/v1/admin/merges/{merge_id}/split"),
            Some(token),
            Some(json!({ "reason": "wrong merge" })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let live_tracks: i64 =
        sqlx::query_scalar("SELECT count(*) FROM track WHERE retired_at IS NULL")
            .fetch_one(&harness.db.pool)
            .await
            .expect("live tracks");
    assert_eq!(live_tracks, 2);
    // Merge journals are exported as evidence but never replayed by import.
    let (status, exported_merges) = harness
        .json("GET", "/api/v1/admin/corrections/export", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        exported_merges["merges"].as_array().expect("merges").len(),
        1
    );
    let (status, imported) = harness
        .json(
            "POST",
            "/api/v1/admin/corrections/import",
            Some(token),
            Some(exported_merges),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(imported["merges"]["skipped"], 1);
    assert_eq!(imported["merges"]["created"], 0);
    let still_live: i64 = sqlx::query_scalar("SELECT count(*) FROM track WHERE retired_at IS NULL")
        .fetch_one(&harness.db.pool)
        .await
        .expect("live tracks");
    assert_eq!(still_live, 2);

    // Scoped match decision and alias.
    let (status, decision) = harness
        .json(
            "POST",
            "/api/v1/admin/match-decisions",
            Some(token),
            Some(json!({
                "scopeNamespace": "synthetic",
                "scopeValue": "candidate-1",
                "subjectKind": "track",
                "subjectId": track,
                "decision": "reject",
                "reason": "different performance",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(decision["decision"], "reject");
    let artist = release["mainArtist"]["id"]
        .as_str()
        .expect("artist")
        .to_owned();
    let (status, _, _) = harness
        .call(
            "POST",
            &format!("/api/v1/admin/artists/{artist}/aliases"),
            Some(token),
            Some(json!({ "name": "Api Alias", "scope": "provider.synthetic" })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);

    // Another account has no capability.
    let (status, _) = harness
        .json("GET", "/api/v1/admin/reviews", Some(&harness.token_b), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    harness.cleanup().await;
}

#[tokio::test]
async fn review_queue_reports_global_reason_counts_independent_of_the_page() {
    use melodee_api::store::reporting as reporting_store;
    use melodee_api::store::review as review_store;

    let harness = Harness::create("review-breakdown", 1, 1).await;
    let token = harness.token_a.as_str();
    melodee_api::store::operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("capability");

    let operation = OperationId::generate();
    reporting_store::create_operation(
        &harness.db.pool,
        &reporting_store::NewOperation {
            operation,
            kind: "ingest",
            source_namespace: "api-test",
            generation: SourceGeneration::first(),
            discovered_at: Timestamp::from_millis(1_700_000_000_000),
        },
    )
    .await
    .expect("operation");
    for (subject, reason_code, missing_fields) in [
        (
            "track 1: Api Song 1",
            "required_field_missing",
            &["track_title"][..],
        ),
        ("track 2: Api Song 2", "ambiguous_match", &[][..]),
        ("track 3: Api Song 3", "ambiguous_match", &[][..]),
    ] {
        review_store::record_review(
            &harness.db.pool,
            &review_store::NewReview {
                operation,
                generation: SourceGeneration::first(),
                subject,
                source_path: Some("/inbound/review.flac"),
                reason_code,
                missing_fields,
            },
        )
        .await
        .expect("review");
    }

    // A one-row page still reports the global counts for every open reason.
    let (status, reviews) = harness
        .json("GET", "/api/v1/admin/reviews?limit=1", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{reviews}");
    assert_eq!(reviews["items"].as_array().expect("items").len(), 1);
    assert!(reviews["nextCursor"].is_string(), "{reviews}");
    let counts = reviews["reasonCounts"].as_array().expect("reason counts");
    let count_for = |code: &str| {
        counts
            .iter()
            .find(|item| item["reasonCode"] == code)
            .and_then(|item| item["count"].as_i64())
    };
    assert_eq!(count_for("required_field_missing"), Some(1), "{reviews}");
    assert_eq!(count_for("ambiguous_match"), Some(2), "{reviews}");
    assert_eq!(reviews["openTotal"].as_i64(), Some(3), "{reviews}");
    let counted: i64 = counts
        .iter()
        .map(|item| item["count"].as_i64().unwrap_or_default())
        .sum();
    assert_eq!(reviews["openTotal"].as_i64(), Some(counted), "{reviews}");

    // Bulk delete removes the selected open case (no linked Track here) and is
    // idempotent for an already-closed id.
    let review_id = reviews["items"][0]["id"]
        .as_str()
        .expect("review id")
        .to_owned();
    let (status, deleted) = harness
        .json(
            "POST",
            "/api/v1/admin/reviews/bulk-delete",
            Some(token),
            Some(serde_json::json!({"reviewIds": [review_id.clone()], "deleteTracks": true})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{deleted}");
    assert_eq!(deleted["queueItemsRemoved"].as_i64(), Some(1), "{deleted}");
    assert_eq!(deleted["tracksDeleted"].as_i64(), Some(0), "{deleted}");
    let (status, reviews) = harness
        .json("GET", "/api/v1/admin/reviews?limit=10", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reviews["openTotal"].as_i64(), Some(2), "{reviews}");
    let (status, deleted) = harness
        .json(
            "POST",
            "/api/v1/admin/reviews/bulk-delete",
            Some(token),
            Some(serde_json::json!({"reviewIds": [review_id]})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{deleted}");
    assert_eq!(deleted["queueItemsRemoved"].as_i64(), Some(0), "{deleted}");

    harness.cleanup().await;
}

#[tokio::test]
async fn security_events_reach_a_subscribed_administrator_inbox() {
    use melodee_api::notify::{Subscription, set_subscriptions};
    use melodee_api::store::operations;

    let harness = Harness::create("security-inbox", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_jobs",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    set_subscriptions(
        &harness.db.pool,
        harness.account_a.as_uuid(),
        &[Subscription {
            channel: "in_app".to_owned(),
            minimum_severity: "warning".to_owned(),
            enabled: true,
            event_kinds: Vec::new(),
        }],
    )
    .await
    .expect("subscription");
    melodee_api::auth::management::record_event(
        &harness.db.pool,
        Some(melodee_api::auth::AccountId::from_public(harness.account_a)),
        &harness.account_a.to_hyphenated(),
        "auth.replay_detected",
        None,
        "success",
        None,
    )
    .await
    .expect("auth event");

    let (status, inbox) = harness
        .json(
            "GET",
            "/api/v1/notifications?limit=10&unreadOnly=true",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{inbox}");
    let item = inbox["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["eventKind"] == "security.auth_event")
        .expect("security notification");
    assert_eq!(item["severity"].as_str(), Some("critical"), "{item}");
    assert!(
        item["summary"]
            .as_str()
            .is_some_and(|summary| summary.contains("auth.replay_detected")),
        "{item}"
    );

    harness.cleanup().await;
}

#[tokio::test]
async fn native_stream_records_now_playing_presence_without_a_play_fact() {
    use melodee_api::store::operations;

    let harness = Harness::create("native-presence", 2, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_reports",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let track = harness.track_ids[0].to_hyphenated();
    let (status, _, bytes) = harness
        .call(
            "GET",
            &format!("/api/v1/tracks/{track}/stream"),
            Some(&harness.token_a),
            None,
            &[("range", "bytes=0-1023")],
        )
        .await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_ne!(bytes.len(), 0);

    let (status, now) = harness
        .json(
            "GET",
            "/api/v1/admin/now-playing",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{now}");
    let item = now["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["trackId"] == track.as_str())
        .expect("native presence row");
    assert_eq!(item["protocol"].as_str(), Some("native_api"), "{item}");
    assert_eq!(item["state"].as_str(), Some("playing"), "{item}");
    // Streaming never creates a listening play fact. Inferred presence carries
    // no played time or threshold projection.
    assert!(item.get("playedMs").is_none(), "{item}");
    assert!(item.get("scrobbleThresholdReached").is_none(), "{item}");
    let plays: i64 = sqlx::query_scalar("SELECT count(*) FROM listening_event")
        .fetch_one(&harness.db.pool)
        .await
        .expect("listening events");
    assert_eq!(plays, 0);

    harness.cleanup().await;
}

#[tokio::test]
async fn native_stream_presence_opt_out_skips_inference() {
    let harness = Harness::create("native-presence-opt-out", 60, 1).await;
    let track = harness.track_ids[0].to_hyphenated();
    let (status, _, bytes) = harness
        .call(
            "GET",
            &format!("/api/v1/tracks/{track}/stream"),
            Some(&harness.token_a),
            None,
            &[
                ("range", "bytes=0-1023"),
                ("x-melodee-presence", "explicit"),
            ],
        )
        .await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_ne!(bytes.len(), 0);
    assert_eq!(harness.count("playback_presence").await, 0);
    assert_eq!(harness.count("listening_event").await, 0);
    harness.cleanup().await;
}

async fn put_presence(
    harness: &Harness,
    track: &str,
    playback: &str,
    position_ms: u64,
    played_ms: u64,
    state: &str,
) -> StatusCode {
    harness
        .json(
            "PUT",
            "/api/v1/playback/presence",
            Some(&harness.token_a),
            Some(json!({
                "trackId": track,
                "playbackId": playback,
                "positionMs": position_ms,
                "playedMs": played_ms,
                "state": state,
            })),
        )
        .await
        .0
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one explicit occurrence/stale/threshold lifecycle
async fn explicit_native_presence_enforces_threshold_and_stale_occurrences() {
    use melodee_api::store::operations;

    let harness = Harness::create("explicit-presence", 60, 2).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_reports",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let track_one = harness.track_ids[0].to_hyphenated();
    let track_two = harness.track_ids[1].to_hyphenated();
    let occurrence_a = PublicId::<kind::StorageVolume>::generate().to_hyphenated();
    let occurrence_b = PublicId::<kind::StorageVolume>::generate().to_hyphenated();
    let occurrence_unknown = PublicId::<kind::StorageVolume>::generate().to_hyphenated();

    // Below the 30s/50% thresholds for a 60s Track.
    assert_eq!(
        put_presence(
            &harness,
            &track_one,
            &occurrence_a,
            10_000,
            10_000,
            "playing"
        )
        .await,
        StatusCode::NO_CONTENT
    );
    let (status, admin) = harness
        .json(
            "GET",
            "/api/v1/admin/now-playing",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{admin}");
    let item = admin["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["trackId"] == track_one.as_str())
        .expect("explicit item");
    assert_eq!(item["protocol"].as_str(), Some("native_api"), "{item}");
    assert_eq!(item["playedMs"].as_i64(), Some(10_000), "{item}");
    assert_eq!(item["scrobbleThresholdReached"], false, "{item}");

    // Repeating the occurrence raises cumulative played time but a later lower
    // value cannot roll it back.
    assert_eq!(
        put_presence(
            &harness,
            &track_one,
            &occurrence_a,
            31_000,
            31_000,
            "playing"
        )
        .await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        put_presence(
            &harness,
            &track_one,
            &occurrence_a,
            32_000,
            20_000,
            "playing"
        )
        .await,
        StatusCode::NO_CONTENT
    );
    let (status, admin) = harness
        .json(
            "GET",
            "/api/v1/admin/now-playing",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{admin}");
    let item = admin["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["trackId"] == track_one.as_str())
        .expect("explicit item");
    assert_eq!(item["playedMs"].as_i64(), Some(31_000), "{item}");
    assert_eq!(item["scrobbleThresholdReached"], true, "{item}");

    // A new occurrence replaces the row and tombstones the previous one. A
    // delayed PUT/DELETE for the old occurrence is ignored.
    assert_eq!(
        put_presence(&harness, &track_one, &occurrence_b, 0, 5_000, "playing").await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        put_presence(
            &harness,
            &track_one,
            &occurrence_a,
            59_000,
            59_000,
            "playing"
        )
        .await,
        StatusCode::NO_CONTENT
    );
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/playback/presence?trackId={track_one}&playbackId={occurrence_a}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, admin) = harness
        .json(
            "GET",
            "/api/v1/admin/now-playing",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{admin}");
    let item = admin["items"][0].as_object().expect("item");
    assert_eq!(
        item.get("trackId").and_then(Value::as_str),
        Some(track_one.as_str())
    );
    assert_eq!(item.get("playedMs").and_then(Value::as_i64), Some(5_000));

    // The current occurrence can be cleared, after which a delayed PUT for that
    // occurrence also remains ignored.
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/playback/presence?trackId={track_one}&playbackId={occurrence_b}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        put_presence(&harness, &track_one, &occurrence_b, 0, 59_000, "playing").await,
        StatusCode::NO_CONTENT
    );
    let (status, admin) = harness
        .json(
            "GET",
            "/api/v1/admin/now-playing",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{admin}");
    assert!(
        admin["items"].as_array().expect("items").is_empty(),
        "{admin}"
    );

    // Paused is accepted as presence state but is not returned as likely playing.
    let occurrence_paused = PublicId::<kind::StorageVolume>::generate().to_hyphenated();
    assert_eq!(
        put_presence(&harness, &track_one, &occurrence_paused, 0, 1_000, "paused").await,
        StatusCode::NO_CONTENT
    );
    let (status, admin) = harness
        .json(
            "GET",
            "/api/v1/admin/now-playing",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{admin}");
    assert!(
        admin["items"].as_array().expect("items").is_empty(),
        "{admin}"
    );
    let (status, error) = harness
        .json(
            "PUT",
            "/api/v1/playback/presence",
            Some(&harness.token_a),
            Some(json!({
                "trackId": track_one,
                "playbackId": PublicId::<kind::StorageVolume>::generate().to_hyphenated(),
                "positionMs": 0,
                "playedMs": 1_000,
                "state": "stopped",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["error"]["code"], "invalid_presence");

    // An explicit occurrence with no verified duration keeps playedMs but has no
    // threshold projection.
    assert_eq!(
        put_presence(
            &harness,
            &track_two,
            &occurrence_unknown,
            0,
            5_000,
            "playing"
        )
        .await,
        StatusCode::NO_CONTENT
    );
    sqlx::query(
        "UPDATE media_asset SET duration_ms = NULL WHERE id = ( \
            SELECT preferred_asset_id FROM track WHERE public_id = $1)",
    )
    .bind(harness.track_ids[1].as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("unknown duration");
    let (status, admin) = harness
        .json(
            "GET",
            "/api/v1/admin/now-playing",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{admin}");
    let item = &admin["items"][0];
    assert_eq!(item["playedMs"].as_i64(), Some(5_000), "{item}");
    assert!(item.get("scrobbleThresholdReached").is_none(), "{item}");
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    validate_against_published(&document, "/api/v1/admin/now-playing", "get", 200, &admin)
        .expect("published schema");

    // Presence operations are not listening facts.
    assert_eq!(harness.count("listening_event").await, 0);
    harness.cleanup().await;
}

#[tokio::test]
async fn play_completion_clears_explicit_presence_and_remains_the_terminal_fact() {
    use melodee_api::store::operations;

    let harness = Harness::create("presence-completion", 60, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_reports",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let track = harness.track_ids[0].to_hyphenated();
    let occurrence = PublicId::<kind::StorageVolume>::generate().to_hyphenated();
    assert_eq!(
        put_presence(&harness, &track, &occurrence, 31_000, 31_000, "playing").await,
        StatusCode::NO_CONTENT
    );
    let (status, play) = harness
        .json(
            "POST",
            "/api/v1/plays",
            Some(&harness.token_a),
            Some(json!({
                "eventId": "presence-completion-1",
                "trackId": track,
                "playedMs": 31_000,
                "completion": "completed",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{play}");
    assert_eq!(play["qualification"], "qualified", "{play}");

    // Completion clears the live occurrence but preserves the terminal play.
    let (status, admin) = harness
        .json(
            "GET",
            "/api/v1/admin/now-playing",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{admin}");
    assert!(
        admin["items"].as_array().expect("items").is_empty(),
        "{admin}"
    );
    assert_eq!(harness.count("listening_event").await, 1);
    let completion: String = sqlx::query_scalar("SELECT completion_status FROM listening_event")
        .fetch_one(&harness.db.pool)
        .await
        .expect("terminal completion");
    assert_eq!(completion, "completed");

    // The cleared occurrence is tombstoned; a delayed PUT cannot resurrect it.
    assert_eq!(
        put_presence(&harness, &track, &occurrence, 0, 59_000, "playing").await,
        StatusCode::NO_CONTENT
    );
    let (status, admin) = harness
        .json(
            "GET",
            "/api/v1/admin/now-playing",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{admin}");
    assert!(
        admin["items"].as_array().expect("items").is_empty(),
        "{admin}"
    );
    assert_eq!(harness.count("listening_event").await, 1);
    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one explicit opt-in/count/omission lifecycle
async fn playlist_list_dynamic_counts_are_opt_in_bounded_and_sessionless() {
    let harness = Harness::create("playlist-counts", 1, 3).await;

    // Two policy-backed definitions differ only in their cap; a third dynamic
    // definition deliberately has no policy and a static list is not dynamic.
    for (title, max_tracks) in [("Dynamic more", 2), ("Dynamic all", 5)] {
        let (status, created) = harness
            .json(
                "POST",
                "/api/v1/playlists",
                Some(&harness.token_a),
                Some(json!({
                    "title": title,
                    "kind": "dynamic",
                    "mqlQuery": "artist.name = 'Api Artist'",
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        let id = created["id"].as_str().expect("id").to_owned();
        let (status, updated) = harness
            .json(
                "PUT",
                &format!("/api/v1/playlists/{id}"),
                Some(&harness.token_a),
                Some(json!({
                    "revision": 1,
                    "resultPolicy": {"order": "title_asc", "maxTracks": max_tracks},
                })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{updated}");
    }
    let (status, legacy) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            Some(&harness.token_a),
            Some(json!({
                "title": "Dynamic legacy",
                "kind": "dynamic",
                "mqlQuery": "artist.name = 'Api Artist'",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{legacy}");
    let (status, static_playlist) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            Some(&harness.token_a),
            Some(json!({"title": "Static list", "kind": "static"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{static_playlist}");

    // Without the opt-in the new fields are omitted even for dynamic rows.
    let (status, plain) = harness
        .json("GET", "/api/v1/playlists", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{plain}");
    let item = plain["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["title"] == "Dynamic more")
        .expect("dynamic list");
    assert!(item.get("resultCount").is_none(), "{item}");
    assert!(item.get("hasMoreMatches").is_none(), "{item}");

    // With the opt-in, policy-backed dynamic rows carry bounded counts and the
    // has-more signal; static and policy-less rows omit both fields.
    let (status, counted) = harness
        .json(
            "GET",
            "/api/v1/playlists?includeDynamicCounts=true",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{counted}");
    let items = counted["items"].as_array().expect("items");
    let more = items
        .iter()
        .find(|item| item["title"] == "Dynamic more")
        .expect("capped dynamic");
    assert_eq!(more["resultCount"], 2, "{more}");
    assert_eq!(more["hasMoreMatches"], true, "{more}");
    let all = items
        .iter()
        .find(|item| item["title"] == "Dynamic all")
        .expect("uncapped dynamic");
    assert_eq!(all["resultCount"], 3, "{all}");
    assert_eq!(all["hasMoreMatches"], false, "{all}");
    for title in ["Dynamic legacy", "Static list"] {
        let row = items
            .iter()
            .find(|item| item["title"] == title)
            .unwrap_or_else(|| panic!("missing {title}"));
        assert!(row.get("resultCount").is_none(), "{row}");
        assert!(row.get("hasMoreMatches").is_none(), "{row}");
    }
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    validate_against_published(&document, "/api/v1/playlists", "get", 200, &counted)
        .expect("published schema");
    assert_eq!(
        harness.count("playlist_evaluation").await,
        0,
        "list counts must not allocate an evaluation session"
    );

    let (status, error) = harness
        .json(
            "GET",
            "/api/v1/playlists?includeDynamicCounts=maybe",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_include_dynamic_counts");

    harness.cleanup().await;
}

#[tokio::test]
async fn configuration_and_doctor_are_read_only_and_never_expose_secrets() {
    use melodee_api::store::operations;

    let harness = Harness::create("system-doctor", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_jobs",
        "test-bootstrap",
    )
    .await
    .expect("capability");

    let (status, configuration) = harness
        .json(
            "GET",
            "/api/v1/admin/configuration",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{configuration}");
    let database = configuration["sections"]
        .as_array()
        .expect("sections")
        .iter()
        .flat_map(|section| section["values"].as_array().expect("values"))
        .find(|value| value["key"] == "MELODEE_DATABASE_URL")
        .expect("database value");
    assert_eq!(database["secret"].as_bool(), Some(true));
    assert!(database["value"].is_null(), "{database}");
    let serialized = configuration.to_string();
    assert!(!serialized.contains("postgres"), "{serialized}");

    let (status, doctor) = harness
        .json("GET", "/api/v1/admin/doctor", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{doctor}");
    let checks = doctor["checks"].as_array().expect("checks");
    for expected in [
        "database",
        "migrations",
        "clock",
        "storage",
        "configuration",
    ] {
        assert!(
            checks.iter().any(|check| check["key"] == expected),
            "missing {expected}: {doctor}"
        );
    }
    let database = checks
        .iter()
        .find(|check| check["key"] == "database")
        .expect("database check");
    assert_eq!(database["status"].as_str(), Some("ok"), "{database}");
    assert!(doctor["overall"].is_string(), "{doctor}");

    // No capability: the administrative surface is forbidden.
    let (status, _) = harness
        .json("GET", "/api/v1/admin/doctor", Some(&harness.token_b), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end linked-deletion scenario
async fn review_bulk_delete_removes_linked_track_and_reports_incomplete_release() {
    use melodee_api::store::reporting as reporting_store;
    use melodee_api::store::review as review_store;

    let harness = Harness::create("review-delete-track", 1, 2).await;
    let token = harness.token_a.as_str();
    melodee_api::store::operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("capability");

    let operation = OperationId::generate();
    reporting_store::create_operation(
        &harness.db.pool,
        &reporting_store::NewOperation {
            operation,
            kind: "ingest",
            source_namespace: "api-test",
            generation: SourceGeneration::first(),
            discovered_at: Timestamp::from_millis(1_700_000_000_000),
        },
    )
    .await
    .expect("operation");
    review_store::record_review(
        &harness.db.pool,
        &review_store::NewReview {
            operation,
            generation: SourceGeneration::first(),
            subject: "track 1: Api Song 1",
            source_path: Some("review-target.mp3"),
            reason_code: "required_field_missing",
            missing_fields: &["track_title"],
        },
    )
    .await
    .expect("review");
    let (track_key,): (i64,) = sqlx::query_as("SELECT id FROM track WHERE public_id = $1")
        .bind(harness.track_ids[0].as_uuid())
        .fetch_one(&harness.db.pool)
        .await
        .expect("track key");
    let (release_key,): (i64,) = sqlx::query_as("SELECT id FROM release WHERE public_id = $1")
        .bind(harness.release_id.as_uuid())
        .fetch_one(&harness.db.pool)
        .await
        .expect("release key");
    assert_eq!(
        review_store::link_open_to_track(
            &harness.db.pool,
            operation,
            SourceGeneration::first(),
            "review-target.mp3",
            track_key,
            release_key,
        )
        .await
        .expect("link"),
        1
    );

    let (status, reviews) = harness
        .json("GET", "/api/v1/admin/reviews?limit=10", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{reviews}");
    let review = reviews["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["subject"] == "track 1: Api Song 1")
        .expect("review row")
        .clone();
    assert_eq!(
        review["trackId"].as_str(),
        Some(harness.track_ids[0].to_hyphenated().as_str())
    );
    let review_id = review["id"].as_str().expect("id").to_owned();
    let (status, deleted) = harness
        .json(
            "POST",
            "/api/v1/admin/reviews/bulk-delete",
            Some(token),
            Some(serde_json::json!({"reviewIds": [review_id]})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{deleted}");
    assert_eq!(deleted["queueItemsRemoved"].as_i64(), Some(1), "{deleted}");
    assert_eq!(deleted["tracksDeleted"].as_i64(), Some(1), "{deleted}");
    assert!(
        deleted["releasesMarkedIncomplete"]
            .as_array()
            .is_some_and(|items| items
                .iter()
                .any(|value| value == harness.release_id.to_hyphenated().as_str())),
        "{deleted}"
    );
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{}", harness.track_ids[0].to_hyphenated()),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, reviews) = harness
        .json("GET", "/api/v1/admin/reviews?limit=10", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reviews["openTotal"].as_i64(), Some(0), "{reviews}");

    harness.cleanup().await;
}

async fn artist_public_for_release(
    harness: &Harness,
    release: &PublicId<kind::Release>,
) -> PublicId<kind::Artist> {
    let (public_id,): (sqlx::types::Uuid,) = sqlx::query_as(
        "SELECT a.public_id FROM artist a JOIN release r ON r.main_artist_id = a.id \
         WHERE r.public_id = $1",
    )
    .bind(release.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("artist public id");
    PublicId::from_uuid(public_id)
}

async fn grant_catalog_merge(harness: &Harness) {
    melodee_api::store::operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("capability");
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end merge scenario
async fn artist_merge_maps_releases_and_hard_deletes_source_artist() {
    let harness = Harness::create("artist-merge-basic", 1, 2).await;
    grant_catalog_merge(&harness).await;
    let (target_release, target_tracks) = harness
        .add_release(
            "artist-merge-target",
            "Target Album",
            "Target Artist",
            &["Api Song 1", "Api Song 2"],
        )
        .await;
    let source_artist = artist_public_for_release(&harness, &harness.release_id).await;
    let target_artist = artist_public_for_release(&harness, &target_release).await;
    let token = harness.token_a.as_str();

    let (status, preview) = harness
        .json(
            "POST",
            &format!(
                "/api/v1/admin/artists/{}/merge/preview",
                source_artist.to_hyphenated()
            ),
            Some(token),
            Some(json!({"targetArtistId": target_artist.to_hyphenated()})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(
        preview["sourceReleases"].as_array().expect("source").len(),
        1
    );
    assert_eq!(
        preview["targetReleases"].as_array().expect("target").len(),
        1
    );

    // Artwork: the target keeps its primary; source primaries become additional.
    for (owner, revision, role, path) in [
        (target_release, 1, "primary", "objects/merge-target.jpg"),
        (
            harness.release_id,
            1,
            "primary",
            "objects/merge-source-primary.jpg",
        ),
        (
            harness.release_id,
            2,
            "additional",
            "objects/merge-source-additional.jpg",
        ),
    ] {
        sqlx::query(
            "INSERT INTO artwork (public_id, owner_kind, owner_public_id, revision, source_kind, \
             content_digest, width, height, media_type, storage_volume_id, relative_path, byte_size, role) \
             SELECT $1, 'release', $2, $3, 'upload', repeat('a', 64), 100, 100, 'image/jpeg', \
                    id, $4, 100, $5 FROM storage_volume ORDER BY id LIMIT 1",
        )
        .bind(PublicId::<kind::Artwork>::generate().as_uuid())
        .bind(owner.as_uuid())
        .bind(revision)
        .bind(path)
        .bind(role)
        .execute(&harness.db.pool)
        .await
        .expect("artwork fixture");
    }

    // Release-level state must follow the surviving target Release.
    sqlx::query(
        "INSERT INTO release_credit (release_id, artist_id, role, position) \
         SELECT r.id, a.id, 'producer', 1 FROM release r, artist a \
         WHERE r.public_id = $1 AND a.public_id = $2",
    )
    .bind(harness.release_id.as_uuid())
    .bind(source_artist.as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("release credit");
    sqlx::query(
        "INSERT INTO release_favorite (account_id, release_id, source) \
         SELECT ac.id, r.id, 'native' FROM account ac, release r \
         WHERE ac.public_id = $1 AND r.public_id = $2",
    )
    .bind(harness.account_a.as_uuid())
    .bind(harness.release_id.as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("release favorite");

    let (status, report) = harness
        .json(
            "POST",
            &format!(
                "/api/v1/admin/artists/{}/merge",
                source_artist.to_hyphenated()
            ),
            Some(token),
            Some(json!({
                "targetArtistId": target_artist.to_hyphenated(),
                "reason": "Duplicate Artist identity confirmed",
                "mappings": [{
                    "sourceReleaseId": harness.release_id.to_hyphenated(),
                    "targetReleaseId": target_release.to_hyphenated()
                }]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["sourceArtistName"], "Api Artist", "{report}");
    assert_eq!(report["targetArtistName"], "Target Artist", "{report}");
    assert_eq!(
        report["counts"]["releasesMerged"].as_i64(),
        Some(1),
        "{report}"
    );
    assert_eq!(
        report["counts"]["tracksMerged"].as_i64(),
        Some(2),
        "{report}"
    );
    assert_eq!(
        report["releaseMappings"]
            .as_array()
            .expect("mappings")
            .len(),
        1
    );

    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/artists/{}", source_artist.to_hyphenated()),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{}", harness.release_id.to_hyphenated()),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, target_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{}", target_release.to_hyphenated()),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{target_detail}");
    assert_eq!(target_detail["tracks"].as_array().expect("tracks").len(), 2);
    for target_track in &target_tracks {
        let rows: (Option<sqlx::types::Uuid>,) =
            sqlx::query_as("SELECT retired_at FROM track WHERE public_id = $1")
                .bind(target_track.as_uuid())
                .fetch_one(&harness.db.pool)
                .await
                .expect("target track");
        assert!(rows.0.is_none(), "target Track must survive the tie");
    }

    let (primary_count, additional_count): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE role = 'primary'), \
                count(*) FILTER (WHERE role = 'additional') \
         FROM artwork WHERE owner_kind = 'release' AND owner_public_id = $1 \
           AND retired_at IS NULL",
    )
    .bind(target_release.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("target artwork roles");
    assert_eq!(primary_count, 1, "target primary artwork must survive");
    assert_eq!(additional_count, 2, "source artwork must become additional");
    let source_artwork: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint FROM artwork \
         WHERE owner_kind = 'release' AND owner_public_id = $1",
    )
    .bind(harness.release_id.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("source artwork moved");
    assert_eq!(source_artwork, 0);

    let (producer,): (String,) = sqlx::query_as(
        "SELECT a.public_id::text FROM release_credit c JOIN artist a ON a.id = c.artist_id \
         JOIN release r ON r.id = c.release_id \
         WHERE r.public_id = $1 AND c.role = 'producer'",
    )
    .bind(target_release.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("release producer credit");
    assert_eq!(producer, target_artist.to_hyphenated());
    let release_favorite: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM release_favorite f JOIN release r ON r.id = f.release_id \
         JOIN account a ON a.id = f.account_id \
         WHERE r.public_id = $1 AND a.public_id = $2)",
    )
    .bind(target_release.as_uuid())
    .bind(harness.account_a.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("release favorite");
    assert!(
        release_favorite,
        "release favorite must follow the target Release"
    );

    let (status, target_artist_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/artists/{}", target_artist.to_hyphenated()),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{target_artist_detail}");
    assert!(
        target_artist_detail["aliases"]
            .as_array()
            .expect("aliases")
            .iter()
            .any(|alias| alias["name"] == "Api Artist"),
        "source display name must become a target alias: {target_artist_detail}"
    );

    let report_id = report["id"].as_str().expect("report id");
    let (status, saved) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/artist-merges/{report_id}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["id"], report["id"]);
    assert_eq!(saved["releaseMappings"].as_array().expect("saved").len(), 1);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one position-conflict scenario
async fn artist_merge_appends_a_different_title_at_the_same_position() {
    let harness = Harness::create("artist-merge-addition", 1, 1).await;
    grant_catalog_merge(&harness).await;
    let (target_release, _) = harness
        .add_release(
            "artist-merge-addition-target",
            "Target Album",
            "Target Artist",
            &["Different Song"],
        )
        .await;
    let source_artist = artist_public_for_release(&harness, &harness.release_id).await;
    let target_artist = artist_public_for_release(&harness, &target_release).await;
    let token = harness.token_a.as_str();
    let (status, report) = harness
        .json(
            "POST",
            &format!(
                "/api/v1/admin/artists/{}/merge",
                source_artist.to_hyphenated()
            ),
            Some(token),
            Some(json!({
                "targetArtistId": target_artist.to_hyphenated(),
                "reason": "Duplicate Artist identity confirmed",
                "mappings": [{
                    "sourceReleaseId": harness.release_id.to_hyphenated(),
                    "targetReleaseId": target_release.to_hyphenated()
                }]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(
        report["counts"]["tracksAppended"].as_i64(),
        Some(1),
        "{report}"
    );
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{}", target_release.to_hyphenated()),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    let tracks = detail["tracks"].as_array().expect("tracks");
    assert_eq!(tracks.len(), 2, "{detail}");
    let added = tracks
        .iter()
        .find(|track| track["track"]["title"] == "Api Song 1")
        .expect("source Track added");
    assert_eq!(added["position"].as_i64(), Some(2));
    assert_eq!(added["isAddition"].as_bool(), Some(true));
    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one quality-winner scenario
async fn artist_merge_prefers_the_better_same_title_track() {
    let harness = Harness::create("artist-merge-quality", 1, 1).await;
    grant_catalog_merge(&harness).await;
    let (target_release, target_tracks) = harness
        .add_release(
            "artist-merge-quality-target",
            "Target Album",
            "Target Artist",
            &["Api Song 1"],
        )
        .await;
    let source_artist = artist_public_for_release(&harness, &harness.release_id).await;
    let target_artist = artist_public_for_release(&harness, &target_release).await;
    // Mark the source asset as verified lossless; the target asset remains
    // encoded MP3, so the source Track must win the same-title/position conflict.
    sqlx::query(
        "UPDATE media_asset SET source_lineage = 'verified_lossless', \
                bitrate_kbps = 320, sample_rate_hz = 48000 \
         WHERE track_id = (SELECT id FROM track WHERE public_id = $1)",
    )
    .bind(harness.track_ids[0].as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("quality fixture");
    let (status, report) = harness
        .json(
            "POST",
            &format!(
                "/api/v1/admin/artists/{}/merge",
                source_artist.to_hyphenated()
            ),
            Some(harness.token_a.as_str()),
            Some(json!({
                "targetArtistId": target_artist.to_hyphenated(),
                "reason": "Duplicate Artist identity confirmed",
                "mappings": [{
                    "sourceReleaseId": harness.release_id.to_hyphenated(),
                    "targetReleaseId": target_release.to_hyphenated()
                }]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(
        report["counts"]["tracksMerged"].as_i64(),
        Some(1),
        "{report}"
    );
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{}", target_release.to_hyphenated()),
            Some(harness.token_a.as_str()),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    let track = &detail["tracks"].as_array().expect("tracks")[0];
    assert_eq!(
        track["track"]["id"].as_str(),
        Some(harness.track_ids[0].to_hyphenated().as_str()),
        "better source Track must survive: {detail}"
    );
    let retired: bool =
        sqlx::query_scalar("SELECT retired_at IS NOT NULL FROM track WHERE public_id = $1")
            .bind(target_tracks[0].as_uuid())
            .fetch_one(&harness.db.pool)
            .await
            .expect("target track");
    assert!(retired, "losing target Track must be retired");
    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn artist_merge_preview_suggests_title_year_and_rejects_invalid_requests() {
    let harness = Harness::create("artist-merge-validation", 1, 1).await;
    grant_catalog_merge(&harness).await;
    let (target_release, _) = harness
        .add_release(
            "artist-merge-validation-target",
            "Api Album",
            "Target Artist",
            &["Target Song"],
        )
        .await;
    let source_artist = artist_public_for_release(&harness, &harness.release_id).await;
    let target_artist = artist_public_for_release(&harness, &target_release).await;
    let token = harness.token_a.as_str();
    let (status, preview) = harness
        .json(
            "POST",
            &format!(
                "/api/v1/admin/artists/{}/merge/preview",
                source_artist.to_hyphenated()
            ),
            Some(token),
            Some(json!({"targetArtistId": target_artist.to_hyphenated()})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(
        preview["suggestions"][0]["targetReleaseId"].as_str(),
        Some(target_release.to_hyphenated().as_str())
    );

    let (status, _) = harness
        .json(
            "POST",
            &format!(
                "/api/v1/admin/artists/{}/merge/preview",
                source_artist.to_hyphenated()
            ),
            Some(harness.token_b.as_str()),
            Some(json!({"targetArtistId": target_artist.to_hyphenated()})),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (system_public,): (sqlx::types::Uuid,) =
        sqlx::query_as("SELECT public_id FROM artist WHERE system_key IS NOT NULL LIMIT 1")
            .fetch_one(&harness.db.pool)
            .await
            .expect("system artist");
    let system_artist = PublicId::<kind::Artist>::from_uuid(system_public);
    let (status, _) = harness
        .json(
            "POST",
            &format!(
                "/api/v1/admin/artists/{}/merge/preview",
                source_artist.to_hyphenated()
            ),
            Some(token),
            Some(json!({"targetArtistId": system_artist.to_hyphenated()})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = harness
        .json(
            "POST",
            &format!(
                "/api/v1/admin/artists/{}/merge/preview",
                source_artist.to_hyphenated()
            ),
            Some(token),
            Some(json!({"targetArtistId": source_artist.to_hyphenated()})),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = harness
        .json(
            "POST",
            &format!(
                "/api/v1/admin/artists/{}/merge",
                source_artist.to_hyphenated()
            ),
            Some(token),
            Some(json!({
                "targetArtistId": target_artist.to_hyphenated(),
                "reason": "Duplicate Artist identity confirmed",
                "mappings": []
            })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = harness
        .json(
            "POST",
            &format!(
                "/api/v1/admin/artists/{}/merge",
                source_artist.to_hyphenated()
            ),
            Some(token),
            Some(json!({
                "targetArtistId": target_artist.to_hyphenated(),
                "reason": "Duplicate Artist identity confirmed",
                "mappings": [{
                    "sourceReleaseId": harness.release_id.to_hyphenated(),
                    "targetReleaseId": harness.release_id.to_hyphenated()
                }]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one unmapped-release/state scenario
async fn artist_merge_moves_unmapped_release_and_transfers_artist_state() {
    let harness = Harness::create("artist-merge-move", 1, 1).await;
    grant_catalog_merge(&harness).await;
    let (target_release, _) = harness
        .add_release(
            "artist-merge-move-target",
            "Target Album",
            "Target Artist",
            &["Target Song"],
        )
        .await;
    let source_artist = artist_public_for_release(&harness, &harness.release_id).await;
    let target_artist = artist_public_for_release(&harness, &target_release).await;
    sqlx::query(
        "INSERT INTO artist_alias (artist_id, name, name_key, scope) \
         SELECT id, 'Old Alias', 'old alias', 'editorial' FROM artist WHERE public_id = $1",
    )
    .bind(source_artist.as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("alias");
    sqlx::query(
        "INSERT INTO artist_external_identifier \
         (artist_id, namespace, value, status, evidence_ref) \
         SELECT id, 'musicbrainz', 'source-mbid', 'accepted', 'test' \
         FROM artist WHERE public_id = $1",
    )
    .bind(source_artist.as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("external id");
    sqlx::query(
        "INSERT INTO artist_favorite (account_id, artist_id, source) \
         SELECT ac.id, ar.id, 'native' FROM account ac, artist ar \
         WHERE ac.public_id = $1 AND ar.public_id = $2",
    )
    .bind(harness.account_a.as_uuid())
    .bind(source_artist.as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("artist favorite");
    sqlx::query(
        "INSERT INTO release_credit (release_id, artist_id, role, position) \
         SELECT r.id, a.id, 'producer', 1 FROM release r, artist a \
         WHERE r.public_id = $1 AND a.public_id = $2",
    )
    .bind(harness.release_id.as_uuid())
    .bind(source_artist.as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("release credit");

    let third_public = PublicId::<kind::Artist>::generate();
    sqlx::query(
        "INSERT INTO artist (public_id, display_name, name_key, kind) \
         VALUES ($1, 'Third Artist', 'third artist', 'group')",
    )
    .bind(third_public.as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("third artist");
    for (source, target) in [(source_artist, third_public), (target_artist, third_public)] {
        sqlx::query(
            "INSERT INTO artist_relationship (public_id, source_artist_id, target_artist_id, \
             relationship_type, verification_status) \
             SELECT $1, a.id, b.id, 'member_of', 'verified' \
             FROM artist a, artist b WHERE a.public_id = $2 AND b.public_id = $3",
        )
        .bind(PublicId::<kind::Merge>::generate().as_uuid())
        .bind(source.as_uuid())
        .bind(target.as_uuid())
        .execute(&harness.db.pool)
        .await
        .expect("relationship");
    }

    let (status, report) = harness
        .json(
            "POST",
            &format!(
                "/api/v1/admin/artists/{}/merge",
                source_artist.to_hyphenated()
            ),
            Some(harness.token_a.as_str()),
            Some(json!({
                "targetArtistId": target_artist.to_hyphenated(),
                "reason": "Duplicate Artist identity confirmed",
                "mappings": [{
                    "sourceReleaseId": harness.release_id.to_hyphenated(),
                    "targetReleaseId": null
                }]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(
        report["counts"]["releasesMoved"].as_i64(),
        Some(1),
        "{report}"
    );
    assert_eq!(
        report["counts"]["releasesMerged"].as_i64(),
        Some(0),
        "{report}"
    );
    let (status, moved_release) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{}", harness.release_id.to_hyphenated()),
            Some(harness.token_a.as_str()),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{moved_release}");
    assert_eq!(
        moved_release["mainArtist"]["id"].as_str(),
        Some(target_artist.to_hyphenated().as_str())
    );
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/artists/{}", source_artist.to_hyphenated()),
            Some(harness.token_a.as_str()),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, target_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/artists/{}", target_artist.to_hyphenated()),
            Some(harness.token_a.as_str()),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{target_detail}");
    let aliases = target_detail["aliases"].as_array().expect("aliases");
    assert!(aliases.iter().any(|alias| alias["name"] == "Old Alias"));
    assert!(aliases.iter().any(|alias| alias["name"] == "Api Artist"));
    let external: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM artist_external_identifier e JOIN artist a ON a.id = e.artist_id \
         WHERE a.public_id = $1 AND e.namespace = 'musicbrainz' AND e.value = 'source-mbid')",
    )
    .bind(target_artist.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("external id moved");
    assert!(external);
    let relationship_target: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM artist_relationship r \
         JOIN artist a ON a.id = r.source_artist_id \
         JOIN artist b ON b.id = r.target_artist_id \
         WHERE a.public_id = $1 AND b.public_id = $2 AND r.relationship_type = 'member_of')",
    )
    .bind(target_artist.as_uuid())
    .bind(third_public.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("relationship retargeted");
    assert!(relationship_target);
    assert_eq!(
        report["counts"]["relationshipsDeduplicated"].as_i64(),
        Some(1),
        "{report}"
    );

    let favorite: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM artist_favorite f JOIN artist a ON a.id = f.artist_id \
         JOIN account ac ON ac.id = f.account_id \
         WHERE a.public_id = $1 AND ac.public_id = $2)",
    )
    .bind(target_artist.as_uuid())
    .bind(harness.account_a.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("artist favorite");
    assert!(favorite);
    let producer: String = sqlx::query_scalar(
        "SELECT a.public_id::text FROM release_credit c JOIN artist a ON a.id = c.artist_id \
         WHERE c.release_id = (SELECT id FROM release WHERE public_id = $1) AND c.role = 'producer'",
    )
    .bind(harness.release_id.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("release producer");
    assert_eq!(producer, target_artist.to_hyphenated());
    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn reports_cover_catalog_storage_and_idempotent_ingestion_rollups() {
    use melodee_api::ingest::{self, CaptureContext};
    use melodee_api::store::jobs as jobs_store;
    use melodee_api::store::operations;
    use melodee_api::store::review as review_store;
    use melodee_domain::jobs::{FailureClass, JobId as DomainJobId, JobKind, ResourceClass};
    use melodee_domain::reporting::{
        AudioDisposition, CommittedEffects, IngestionOutcome, MembershipAction, MetadataEffect,
        TerminalOutcome,
    };

    let harness = Harness::create("reports", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_reports",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("catalog capability");

    // One durable committed effect to report.
    let now = Timestamp::from_millis(1_700_000_000_000);
    let capture = CaptureContext {
        operation: OperationId::generate(),
        generation: SourceGeneration::first(),
        policy_revision: 1,
        registry_version: 1,
    };
    jobs_store::enqueue(
        &harness.db.pool,
        DomainJobId::generate(),
        JobKind::Probe,
        0,
        &[ResourceClass::Subprocess],
        now,
    )
    .await
    .expect("enqueue");
    let started = ingest::begin(&harness.db.pool, "reports", capture, now, 30_000)
        .await
        .expect("begin")
        .expect("claim");
    let outcome = IngestionOutcome {
        terminal: TerminalOutcome::NewPublication,
        audio: AudioDisposition::NewAsset,
        membership: MembershipAction::Added,
        metadata: MetadataEffect::Unchanged,
        reason: None,
        effects: CommittedEffects {
            tracks_created: 1,
            assets_created: 1,
            memberships_added: 1,
            ..CommittedEffects::default()
        },
    };
    ingest::complete_success(&harness.db.pool, &started, &outcome, now)
        .await
        .expect("effect");
    review_store::record_review(
        &harness.db.pool,
        &review_store::NewReview {
            operation: capture.operation,
            generation: SourceGeneration::first(),
            subject: "quality fixture",
            source_path: Some("/inbound/quality.flac"),
            reason_code: "required_field_missing",
            missing_fields: &["track_title"],
        },
    )
    .await
    .expect("review");
    let _ = FailureClass::Transient;

    let (status, catalog) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/catalog",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(catalog["tracks"], 1);
    assert_eq!(catalog["releases"], 1);
    assert_eq!(catalog["playableTracks"], 1);
    assert_eq!(catalog["unknownDurationTracks"], 0);
    assert_eq!(catalog["tracksWithoutPreferredAsset"], 0);
    assert_eq!(catalog["dictionaryVersion"], 1);
    let (status, csv_headers, csv_bytes) = harness
        .call(
            "GET",
            "/api/v1/admin/reports/catalog?format=csv",
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(csv_headers["content-type"], "text/csv; charset=utf-8");
    let timing = csv_headers["server-timing"].to_str().expect("timing");
    assert!(timing.contains("report;desc=\"catalog\";dur="), "{timing}");
    let catalog_csv = String::from_utf8_lossy(&csv_bytes);
    assert!(catalog_csv.starts_with("metric,value\n"), "{catalog_csv}");
    assert!(catalog_csv.contains("tracks,1"), "{catalog_csv}");
    assert!(
        catalog_csv.contains("tracksWithoutPreferredAsset,0"),
        "{catalog_csv}"
    );

    let (status, storage) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/storage",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(storage["assetsByLifecycle"]["available"], 1);
    assert!(storage["availableBytes"].as_i64().unwrap_or(0) > 0);

    let (status, jobs) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/jobs",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(jobs["byState"]["succeeded"], 1);
    assert_eq!(jobs["byKind"]["probe"], 1);
    let (status, providers) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/providers",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(providers["cacheEntries"], 0);
    assert_eq!(providers["circuits"], 0);
    assert_eq!(providers["openCircuits"], 0);
    assert_eq!(providers["dictionaryVersion"], 1);
    assert!(providers["generatedAt"].as_str().is_some());
    let (status, quality) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/quality",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(quality["openReviews"], 1);
    assert_eq!(quality["reviewByState"]["open"], 1);
    assert_eq!(quality["assessmentCoverage"], "current");
    assert!(quality["oldestOpenReviewAgeMs"].as_i64().is_some());
    let track = harness.track_ids[0].to_hyphenated();
    let (status, assessment) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/tracks/{track}/quality"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(assessment["coverage"], "current");
    assert_eq!(assessment["revision"], 1);
    assert_eq!(assessment["policyRevision"], 1);
    assert!(assessment["metadataScore"].as_i64().unwrap_or(0) > 0);
    // Measured WAV source lineage makes AQS and the combined score available;
    // unknown is never substituted for zero.
    assert!(assessment["audioScore"].as_i64().unwrap_or(0) > 0);
    assert!(assessment["combinedScore"].as_i64().unwrap_or(0) > 0);
    assert_eq!(assessment["metadataStatus"], "current");
    assert!(
        !assessment["flags"]
            .as_array()
            .expect("flags")
            .iter()
            .any(|flag| flag == "source_lineage_unknown")
    );
    // Policy drift makes the current row stale; bounded reassessment appends a
    // fresh revision from stored Catalog metadata.
    sqlx::query("UPDATE quality_assessment SET policy_revision = 2 WHERE retired_at IS NULL")
        .execute(&harness.db.pool)
        .await
        .expect("mark stale");
    let (status, reassessed) = harness
        .json(
            "POST",
            "/api/v1/admin/quality/reassess?limit=10",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reassessed["scanned"], 1);
    assert_eq!(reassessed["reassessed"], 1);
    assert_eq!(reassessed["failed"], 0);
    let (_, assessment) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/tracks/{track}/quality"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(assessment["revision"], 2);
    assert_eq!(assessment["policyRevision"], 1);
    // The registered Reassess job handler performs the same bounded sweep through
    // the durable runner (scheduled by the binary/worker wiring).
    sqlx::query("UPDATE quality_assessment SET policy_revision = 2 WHERE retired_at IS NULL")
        .execute(&harness.db.pool)
        .await
        .expect("mark stale again");
    let worker_now = melodee_domain::reporting::Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    jobs_store::enqueue(
        &harness.db.pool,
        DomainJobId::generate(),
        JobKind::Reassess,
        0,
        &[ResourceClass::Subprocess],
        worker_now,
    )
    .await
    .expect("enqueue reassess");
    let report = melodee_api::jobs_runtime::run_once(
        &harness.db.pool,
        "test-worker",
        &melodee_api::job_handlers::ReassessHandler::new(),
        worker_now,
        30_000,
    )
    .await
    .expect("runner")
    .expect("claimed");
    assert_eq!(report.state, "succeeded");
    let (_, assessment) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/tracks/{track}/quality"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(assessment["revision"], 3);
    assert_eq!(assessment["policyRevision"], 1);
    let (status, calibration) = harness
        .json(
            "GET",
            "/api/v1/admin/quality/calibration",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(calibration["evidenceScope"], "synthetic_reference");
    assert_eq!(calibration["automaticUpgradeEnabled"], false);
    assert_eq!(calibration["automaticUpgrades"], 0);
    assert_eq!(
        calibration["failures"].as_array().expect("failures").len(),
        0
    );
    // Immutable report snapshot capture/list/read.
    let (status, snapshot) = harness
        .json(
            "POST",
            "/api/v1/admin/reports/snapshots",
            Some(&harness.token_a),
            Some(json!({ "kind": "catalog" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let snapshot_id = snapshot["id"].as_str().expect("snapshot id").to_owned();
    let (status, snapshots) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/snapshots",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(snapshots[0]["kind"], "catalog");
    let (status, payload) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/reports/snapshots/{snapshot_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["tracks"], 1);
    assert_eq!(payload["dictionaryVersion"], 1);

    // 2023-11-14 UTC day containing the fixture effect.
    let day_start = 1_699_920_000_000_u64;
    let day_end = day_start + 86_399_999;
    let uri = format!("/api/v1/admin/reports/ingestion?fromMillis={day_start}&toMillis={day_end}");
    let (status, report) = harness
        .json("GET", &uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(report["coverage"], "complete");
    assert_eq!(report["days"].as_array().expect("days").len(), 1);
    assert_eq!(report["totals"]["ingestion.committedEffects"], 1);
    assert_eq!(report["totals"]["ingestion.tracksCreated"], 1);
    assert_eq!(report["totals"]["ingestion.assetsCreated"], 1);
    assert_eq!(report["dictionaryVersion"], 1);
    assert_eq!(report["timezone"], "UTC");
    // Explicit reporting timezone uses local-day buckets without mixing with UTC.
    let (status, local) = harness
        .json(
            "GET",
            &format!("{uri}&timezone=America/New_York"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(local["timezone"], "America/New_York");
    assert_eq!(local["totals"]["ingestion.committedEffects"], 1);
    assert_eq!(local["totals"]["ingestion.tracksCreated"], 1);
    let (status, error) = harness
        .json(
            "GET",
            &format!("{uri}&timezone=Not/AZone"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["error"]["code"], "invalid_input");
    let (status, error) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/reports/ingestion?fromMillis={day_end}&toMillis={day_start}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_range");
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/reports/ingestion?fromMillis=0&toMillis={day_end}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "range is bounded to 366 days"
    );
    let (status, headers, csv) = harness
        .call(
            "GET",
            &format!("{uri}&format=csv"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "text/csv; charset=utf-8");
    assert!(String::from_utf8_lossy(&csv).starts_with("metric,day,value,coverage"));

    // Re-running replaces buckets, it does not append.
    let (_, again) = harness
        .json("GET", &uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(again["totals"], report["totals"]);

    // A late correction is reflected by the next recomputation for the same day.
    sqlx::query("UPDATE ingestion_effect SET assets_created = assets_created + 1")
        .execute(&harness.db.pool)
        .await
        .expect("late correction");
    let (_, corrected) = harness
        .json("GET", &uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(corrected["totals"]["ingestion.assetsCreated"], 2);
    assert_eq!(corrected["totals"]["ingestion.committedEffects"], 1);

    let (status, headers, bytes) = harness
        .call(
            "GET",
            &format!("{uri}&format=csv"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "text/csv; charset=utf-8");
    let csv = String::from_utf8_lossy(&bytes);
    assert!(csv.starts_with("metric,day,value,coverage\n"), "{csv}");
    assert!(csv.contains("ingestion.committedEffects,2023-11-14,1,complete"));

    // Bounded/validated range and capability isolation.
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/ingestion?fromMillis=100&toMillis=1",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/catalog",
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end artwork lifecycle scenario
async fn missing_artwork_reports_clear_after_primary_artwork_upload() {
    use melodee_api::store::operations;

    let harness = Harness::create("missing-artwork", 1, 1).await;
    for capability in ["admin_reports", "admin_catalog"] {
        operations::grant_capability(
            &harness.db.pool,
            harness.account_a,
            capability,
            "test-bootstrap",
        )
        .await
        .expect("capability");
    }
    let token = harness.token_a.as_str();
    let release = harness.release_id.to_hyphenated();

    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{release}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    let artist = detail["mainArtist"]["id"]
        .as_str()
        .expect("main artist")
        .to_owned();
    assert_eq!(
        detail["hasPrimaryArtwork"], false,
        "a Release without artwork must report no primary artwork"
    );
    let (status, artist_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/artists/{artist}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{artist_detail}");
    let artist_release = artist_detail["releases"]["items"]
        .as_array()
        .expect("artist releases")
        .iter()
        .find(|row| row["id"] == release.as_str())
        .expect("artist release row");
    assert_eq!(artist_release["hasPrimaryArtwork"], false);

    // The harness ingests a release and tracks but no artwork, so both reports
    // list the new catalog rows with hasAdditionalArtwork=false.
    let (status, releases) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/releases/missing-artwork",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{releases}");
    let release_items = releases["items"].as_array().expect("release items");
    let release_row = release_items
        .iter()
        .find(|row| row["publicId"] == release.as_str())
        .expect("release row");
    assert_eq!(release_row["title"], "Api Album");
    assert_eq!(release_row["artist"], "Api Artist");
    assert_eq!(release_row["artistId"], artist.as_str());
    assert_eq!(release_row["releaseKind"], "real");
    assert_eq!(release_row["trackCount"], 1);
    assert_eq!(release_row["hasAdditionalArtwork"], false);
    assert_eq!(
        releases["count"].as_u64(),
        Some(u64::try_from(release_items.len()).unwrap_or(u64::MAX))
    );

    let (status, artists) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/artists/missing-artwork",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{artists}");
    let artist_items = artists["items"].as_array().expect("artist items");
    let artist_row = artist_items
        .iter()
        .find(|row| row["publicId"] == artist.as_str())
        .expect("artist row");
    assert_eq!(artist_row["displayName"], "Api Artist");
    assert!(
        artist_row["releaseCount"].as_i64().unwrap_or_default() >= 1,
        "{artists}"
    );
    assert_eq!(artist_row["hasAdditionalArtwork"], false);

    // CSV headers are the stable report contract.
    let (status, headers, bytes) = harness
        .call(
            "GET",
            "/api/v1/admin/reports/releases/missing-artwork?format=csv",
            Some(token),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "text/csv; charset=utf-8");
    let release_csv = String::from_utf8_lossy(&bytes);
    assert!(
        release_csv.starts_with(
            "release_public_id,title,artist,artist_id,year,release_kind,track_count,has_additional_artwork\n"
        ),
        "{release_csv}"
    );
    let (status, headers, bytes) = harness
        .call(
            "GET",
            "/api/v1/admin/reports/artists/missing-artwork?format=csv",
            Some(token),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "text/csv; charset=utf-8");
    let artist_csv = String::from_utf8_lossy(&bytes);
    assert!(
        artist_csv.starts_with(
            "artist_public_id,display_name,kind,release_count,has_additional_artwork\n"
        ),
        "{artist_csv}"
    );

    let source = std::env::temp_dir().join(format!(
        "melodee-missing-artwork-{}-{}.png",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    let generated = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=600x600:d=1,drawbox=x=0:y=0:w=300:h=300:color=gray:t=fill",
        ])
        .args(["-frames:v", "1"])
        .arg(&source)
        .status()
        .expect("ffmpeg");
    assert!(generated.success());
    let image = std::fs::read(&source).expect("source");
    let _ = std::fs::remove_file(&source);
    for (owner_kind, owner) in [("release", release.as_str()), ("artist", artist.as_str())] {
        let (status, _, body) = harness
            .call_raw(
                "POST",
                &format!("/api/v1/admin/artworks/{owner_kind}/{owner}"),
                Some(token),
                "image/png",
                image.clone(),
            )
            .await;
        assert_eq!(
            status,
            StatusCode::CREATED,
            "{owner_kind}: {}",
            String::from_utf8_lossy(&body)
        );
    }

    let (status, releases) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/releases/missing-artwork",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{releases}");
    assert!(
        releases["items"]
            .as_array()
            .expect("release items")
            .is_empty(),
        "{releases}"
    );
    let (status, artists) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/artists/missing-artwork",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{artists}");
    assert!(
        artists["items"]
            .as_array()
            .expect("artist items")
            .is_empty(),
        "{artists}"
    );

    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{release}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(
        detail["hasPrimaryArtwork"], true,
        "a Release with current primary artwork must report it"
    );
    let (status, artist_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/artists/{artist}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{artist_detail}");
    let artist_release = artist_detail["releases"]["items"]
        .as_array()
        .expect("artist releases")
        .iter()
        .find(|row| row["id"] == release.as_str())
        .expect("artist release row");
    assert_eq!(artist_release["hasPrimaryArtwork"], true);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn storage_admin_controls_volumes_and_moves_an_asset_with_owner_fencing() {
    use melodee_api::store::operations;

    let harness = Harness::create("storage-admin", 1, 1).await;
    let token = harness.token_a.as_str();
    let (status, _) = harness
        .json("GET", "/api/v1/admin/storage/volumes", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_storage",
        "test-bootstrap",
    )
    .await
    .expect("capability");

    let (status, volumes) = harness
        .json("GET", "/api/v1/admin/storage/volumes", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let source = volumes
        .as_array()
        .expect("volumes")
        .iter()
        .find(|volume| volume["name"] == "api-test")
        .expect("source volume");
    let source_id = source["id"].as_str().expect("id").to_owned();
    let source_epoch = source["ownerEpoch"].as_i64().expect("epoch");
    let target = volumes
        .as_array()
        .expect("volumes")
        .iter()
        .find(|volume| volume["name"] == "api-second")
        .expect("target volume");
    let target_id = target["id"].as_str().expect("id").to_owned();
    let target_epoch = target["ownerEpoch"].as_i64().expect("epoch");

    let (status, updated) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/storage/volumes/{source_id}"),
            Some(token),
            Some(json!({
                "status": "locked",
                "priority": 5,
                "minFreeBytes": 1024,
                "expectedOwnerEpoch": source_epoch,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["status"], "locked");
    assert_eq!(updated["ownerEpoch"], source_epoch + 1);
    // Stale epoch is a conflict.
    let (status, error) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/storage/volumes/{source_id}"),
            Some(token),
            Some(json!({
                "status": "active",
                "priority": 5,
                "minFreeBytes": 1024,
                "expectedOwnerEpoch": source_epoch,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "revision_conflict");
    // Restore active and use the new epoch.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/storage/volumes/{source_id}"),
            Some(token),
            Some(json!({
                "status": "active",
                "priority": 10,
                "minFreeBytes": 0,
                "expectedOwnerEpoch": source_epoch + 1,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let asset_public: sqlx::types::Uuid =
        sqlx::query_scalar("SELECT public_id FROM media_asset LIMIT 1")
            .fetch_one(&harness.db.pool)
            .await
            .expect("asset");
    let (status, moved) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/storage/assets/{asset_public}/move"),
            Some(token),
            Some(json!({
                "targetVolumeId": target_id,
                "targetOwnerEpoch": target_epoch,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(moved["generation"], 2);
    assert_eq!(moved["oldReclaimed"], true);
    let target_path = harness
        .second_volume
        .object_path(moved["relativePath"].as_str().expect("path"))
        .expect("target path");
    assert!(target_path.exists(), "target copy exists");
    let locations: Vec<(i32, String, i64)> = sqlx::query_as(
        "SELECT generation, state, volume_id FROM asset_location ORDER BY generation",
    )
    .fetch_all(&harness.db.pool)
    .await
    .expect("locations");
    assert_eq!(locations.len(), 2);
    assert_eq!(locations[0].1, "reclaimed");
    assert_eq!(locations[1].0, 2);
    assert_eq!(locations[1].2, harness.second_volume_id);

    harness.cleanup().await;
}

#[tokio::test]
async fn principal_reports_effective_authority_without_resource_probes() {
    use melodee_api::store::operations;

    let harness = Harness::create("principal", 1, 1).await;
    let (status, principal) = harness
        .json(
            "GET",
            "/api/v1/auth/principal",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{principal}");
    assert_eq!(principal["accountId"], harness.account_a.to_hyphenated());
    assert_eq!(principal["status"], "active");
    assert_eq!(principal["capabilities"], json!([]));
    assert!(principal["automationScopes"].is_null());
    assert!(principal["authenticatedAtMillis"].as_u64().is_some());
    assert!(principal["displayName"].as_str().is_some());

    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_reports", "test")
        .await
        .expect("grant");
    let (status, principal) = harness
        .json(
            "GET",
            "/api/v1/auth/principal",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(principal["capabilities"], json!(["admin_reports"]));

    // An automation credential reports its own scopes and no session freshness.
    let now: u64 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX);
    let (status, issued) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "reports",
                "purpose": "read reports",
                "expiresAtMillis": now + 3_600_000,
                "scopes": ["reporting.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    let token = issued["token"].as_str().expect("token");
    let (status, principal) = harness
        .json("GET", "/api/v1/auth/principal", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{principal}");
    assert_eq!(principal["automationScopes"], json!(["reporting.read"]));
    assert_eq!(principal["capabilities"], json!(["admin_reports"]));
    assert!(principal["authenticatedAtMillis"].is_null());
    // Disabling the account fails closed for the principal too.
    sqlx::query("UPDATE account SET status = 'disabled' WHERE public_id = $1")
        .bind(harness.account_a.as_uuid())
        .execute(&harness.db.pool)
        .await
        .expect("disable");
    let (status, _) = harness
        .json("GET", "/api/v1/auth/principal", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    harness.cleanup().await;
}

#[tokio::test]
async fn limited_token_never_advertises_or_reaches_account_administration() {
    use melodee_api::store::operations;

    let harness = Harness::create("principal-intersection", 1, 1).await;
    for capability in ["admin_jobs", "admin_accounts", "admin_storage"] {
        operations::grant_capability(&harness.db.pool, harness.account_a, capability, "test")
            .await
            .expect("grant");
    }
    let now: u64 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX);
    let (status, issued) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "limited",
                "purpose": "jobs only",
                "expiresAtMillis": now + 3_600_000,
                "scopes": ["operations.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    let token = issued["token"].as_str().expect("token").to_owned();

    let (status, principal) = harness
        .json("GET", "/api/v1/auth/principal", Some(&token), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{principal}");
    assert_eq!(
        principal["capabilities"],
        json!(["admin_jobs"]),
        "operations scope must not advertise account/storage administration"
    );

    let (status, _) = harness
        .json("GET", "/api/v1/admin/accounts", Some(&token), None)
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "account administration is interactive-only"
    );
    let (status, _) = harness
        .json("GET", "/api/v1/admin/storage/volumes", Some(&token), None)
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "storage administration is interactive-only"
    );
    // The same credential still reaches the authority it does hold.
    let (status, _) = harness
        .json("GET", "/api/v1/admin/metrics", Some(&token), None)
        .await;
    assert_eq!(status, StatusCode::OK);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one scope matrix across every listener surface
async fn automation_scopes_reach_jobs_collection_and_listener_state() {
    use melodee_api::store::operations;

    let harness = Harness::create("automation-routes", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_jobs", "test")
        .await
        .expect("grant");
    let now: u64 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX);
    let (status, ops_token) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "routes",
                "purpose": "route coverage",
                "expiresAtMillis": now + 3_600_000,
                "scopes": ["operations.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{ops_token}");
    let ops_token = ops_token["token"].as_str().expect("token").to_owned();
    // The collection route is classified exactly like its child routes.
    let (status, _) = harness
        .json("GET", "/api/v1/admin/jobs", Some(&ops_token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/admin/jobs/ingest",
            Some(&ops_token),
            Some(json!({})),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "operations.read cannot mutate"
    );
    // An unclassified near-match path is denied by default rather than being
    // treated as the jobs collection (which would leak route existence).
    let (status, _) = harness
        .json("GET", "/api/v1/admin/jobs-extra", Some(&ops_token), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, listener_token) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "routes",
                "purpose": "listener coverage",
                "expiresAtMillis": now + 3_600_000,
                "scopes": ["listener.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{listener_token}");
    let listener_token = listener_token["token"].as_str().expect("token").to_owned();
    let (status, _) = harness
        .json("GET", "/api/v1/playlists", Some(&listener_token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            Some(&listener_token),
            Some(json!({ "name": "Not allowed" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "listener.read cannot write");

    // Every published listener read surface is classified, including the ones
    // that were previously denied by omission.
    let track = harness.track_ids[0].to_hyphenated();
    for (method, path, body) in [
        (
            "GET",
            format!("/api/v1/tracks/{track}/listener-state"),
            None,
        ),
        ("GET", "/api/v1/genres".to_owned(), None),
        ("GET", "/api/v1/playback/autoplay".to_owned(), None),
        ("GET", "/api/v1/tracks/random".to_owned(), None),
        (
            "GET",
            "/api/v1/stats/listening?fromMillis=1767225600000&toMillis=1769904000000".to_owned(),
            None,
        ),
        ("GET", "/api/v1/stats/catalog".to_owned(), None),
        (
            "POST",
            "/api/v1/mql/validate".to_owned(),
            Some(json!({ "query": "genre:Rock" })),
        ),
        (
            "POST",
            "/api/v1/mql/execute".to_owned(),
            Some(json!({ "query": "genre:Rock", "limit": 5 })),
        ),
    ] {
        let (status, _) = harness
            .json(method, &path, Some(&listener_token), body)
            .await;
        if path.starts_with("/api/v1/mql/") {
            // The authorization decision precedes query validation; an invalid
            // literal is a 400, not a scope failure.
            assert_ne!(
                status,
                StatusCode::FORBIDDEN,
                "listener.read must reach {method} {path}"
            );
            assert_ne!(status, StatusCode::UNAUTHORIZED);
        } else {
            assert_eq!(
                status,
                StatusCode::OK,
                "listener.read must reach {method} {path}"
            );
        }
    }

    let (status, writer_token) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "routes",
                "purpose": "listener writes",
                "expiresAtMillis": now + 3_600_000,
                "scopes": ["listener.write"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{writer_token}");
    let writer_token = writer_token["token"].as_str().expect("token").to_owned();
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{track}/rating"),
            Some(&writer_token),
            Some(json!({ "rating": 4 })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "listener.write may rate");
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{track}/dislike"),
            Some(&writer_token),
            Some(json!({ "dislike": true })),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "listener.write may set dislike"
    );
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{track}/rating"),
            Some(&listener_token),
            Some(json!({ "rating": 2 })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "listener.read cannot rate");

    // Catalog reads do not imply private listener state.
    let (status, catalog_token) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "routes",
                "purpose": "catalog reads",
                "expiresAtMillis": now + 3_600_000,
                "scopes": ["catalog.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{catalog_token}");
    let catalog_token = catalog_token["token"].as_str().expect("token").to_owned();
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track}/listener-state"),
            Some(&catalog_token),
            None,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "catalog.read cannot read another listener surface"
    );
    let (status, _) = harness
        .json("GET", "/api/v1/tracks/random", Some(&catalog_token), None)
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "random Tracks share the autoplay listener.read requirement"
    );
    harness.cleanup().await;
}

#[tokio::test]
async fn terminal_job_event_is_emitted_once_and_closes_the_stream() {
    use melodee_api::store::jobs as jobs_store;
    use melodee_api::store::operations;
    use melodee_domain::jobs::{JobId, JobKind};

    let harness = Harness::create("job-terminal-sse", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_jobs", "test")
        .await
        .expect("grant");
    let job = JobId::generate();
    let now = Timestamp::from_millis(1_700_000_000_000);
    jobs_store::enqueue(&harness.db.pool, job, JobKind::Cleanup, 0, &[], now)
        .await
        .expect("enqueue");
    sqlx::query("UPDATE job SET state = 'succeeded' WHERE public_id = $1")
        .bind(job.public_id().as_uuid())
        .execute(&harness.db.pool)
        .await
        .expect("finish job");

    let uri = format!(
        "/api/v1/admin/jobs/{}/events",
        job.public_id().to_hyphenated()
    );
    let (status, _headers, bytes) = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        harness.call("GET", &uri, Some(&harness.token_a), None, &[]),
    )
    .await
    .expect("terminal stream closed instead of polling forever");
    assert_eq!(status, StatusCode::OK);
    let events = String::from_utf8_lossy(&bytes);
    assert_eq!(events.matches("event: terminal").count(), 1, "{events}");
    assert!(!events.contains("event: progress"), "{events}");
    assert!(events.contains("\"state\":\"succeeded\""), "{events}");
    harness.cleanup().await;
}

#[tokio::test]
async fn provider_administration_uses_the_provider_capability() {
    use melodee_api::store::operations;

    let harness = Harness::create("provider-capability", 1, 1).await;
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/admin/providers/circuits",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_providers",
        "test",
    )
    .await
    .expect("grant");
    let (status, circuits) = harness
        .json(
            "GET",
            "/api/v1/admin/providers/circuits",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{circuits}");
    assert!(circuits.as_array().is_some());
    // The provider capability grants no catalog administration.
    let (status, _) = harness
        .json("GET", "/api/v1/admin/reviews", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Scoped automation credentials use the matching provider scopes.
    let now: u64 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX);
    let (status, issued) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "provider ops",
                "purpose": "provider circuits",
                "expiresAtMillis": now + 3_600_000,
                "scopes": ["providers.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    let token = issued["token"].as_str().expect("token");
    let (status, _) = harness
        .json("GET", "/api/v1/admin/providers/circuits", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = harness
        .json("GET", "/api/v1/admin/reviews", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    harness.cleanup().await;
}

#[tokio::test]
async fn mail_delivery_latency_is_not_observable_from_link_requests() {
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    let delivery: melodee_api::auth::magic_link::MagicLinkDelivery =
        Arc::new(|_email, _token, _purpose, _expires| {
            Box::pin(async {
                tokio::time::sleep(Duration::from_millis(1500)).await;
                Ok(())
            })
        });
    let harness = Harness::create_with_delivery("mail-timing", 1, 1, Some(delivery)).await;
    sqlx::query(
        "INSERT INTO auth_contact (public_id, account_id, kind, address, verified_at, created_at) \
         SELECT $1, a.id, 'email', 'known@example.test', now(), now() FROM account a \
         WHERE a.public_id = $2",
    )
    .bind(
        melodee_domain::public_id::PublicId::<melodee_domain::kind::Account>::generate().as_uuid(),
    )
    .bind(harness.account_a.as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("contact");

    // A known verified contact would send mail; an unknown address sends none.
    // Both responses must return well before the simulated SMTP transaction
    // completes, so delivery latency is not an account-existence oracle.
    for email in ["known@example.test", "unknown@example.test"] {
        let started = Instant::now();
        let (status, body) = harness
            .json(
                "POST",
                "/api/v1/auth/magic-links",
                None,
                Some(json!({ "email": email })),
            )
            .await;
        let elapsed = started.elapsed();
        assert_eq!(status, StatusCode::ACCEPTED, "{email}: {body}");
        assert!(
            elapsed < Duration::from_millis(700),
            "{email} waited {elapsed:?} for mail delivery"
        );
    }
    harness.cleanup().await;
}

#[tokio::test]
async fn anonymous_magic_link_requests_are_admission_bounded() {
    use std::sync::Arc;
    let delivery: melodee_api::auth::magic_link::MagicLinkDelivery =
        Arc::new(|_email, _token, _purpose, _expires| Box::pin(async { Ok(()) }));
    let harness = Harness::create_with_delivery("admission", 1, 1, Some(delivery)).await;
    for attempt in 0..melodee_api::auth::budget::MAGIC_LINK_REQUEST.per_source {
        let (status, body) = harness
            .json(
                "POST",
                "/api/v1/auth/magic-links",
                None,
                Some(json!({ "email": format!("nobody-{attempt}@example.test") })),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    }
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/auth/magic-links",
            None,
            Some(json!({ "email": "nobody@example.test" })),
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{error}");
    assert_eq!(error["error"]["code"], "auth_requests_limited");
    // Sign-in and recovery share one mail-request budget, so alternating
    // endpoints cannot double the outbound-mail capacity.
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/auth/recovery",
            None,
            Some(json!({ "email": "nobody@example.test" })),
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{error}");
    harness.cleanup().await;
}

#[tokio::test]
async fn device_lookup_shares_the_approval_attempt_budget() {
    let harness = Harness::create("device-attempts", 1, 1).await;
    // Unknown codes consume the same per-account budget as a known code, so the
    // response boundary cannot be used to enumerate valid user codes.
    for attempt in 0..10 {
        let (status, _) = harness
            .json(
                "GET",
                "/api/v1/auth/device/approval?userCode=ZZZZ-ZZZZ",
                Some(&harness.token_a),
                None,
            )
            .await;
        assert_ne!(
            status,
            StatusCode::TOO_MANY_REQUESTS,
            "attempt {attempt} is inside the budget"
        );
    }
    let (status, error) = harness
        .json(
            "GET",
            "/api/v1/auth/device/approval?userCode=ZZZZ-ZZZZ",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{error}");
    // Approval and denial cannot bypass the shared budget.
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/device/approve",
            Some(&harness.token_a),
            Some(json!({
                "userCode": "ZZZZ-ZZZZ",
                "clientId": "melodee-cli",
                "scopes": ["catalog.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    harness.cleanup().await;
}

#[tokio::test]
async fn automation_authority_never_exceeds_account_capabilities() {
    use melodee_api::store::operations;

    let harness = Harness::create("automation-authority", 1, 1).await;
    let now: u64 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX);
    let expires = now + 3_600_000;

    // A capability-free account cannot delegate the operations scope.
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "ops",
                "purpose": "not delegated",
                "expiresAtMillis": expires,
                "scopes": ["operations.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{error}");
    let (status, _) = harness
        .json("GET", "/api/v1/admin/metrics", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Granting the capability makes the same account able to delegate the scope
    // and read metrics with an interactive session.
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_jobs", "test")
        .await
        .expect("grant");
    let (status, issued) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "ops",
                "purpose": "operations",
                "expiresAtMillis": expires,
                "scopes": ["operations.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    let ops_token = issued["token"].as_str().expect("token").to_owned();
    let (status, _, body) = harness
        .call("GET", "/api/v1/admin/metrics", Some(&ops_token), None, &[])
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        String::from_utf8_lossy(&body).contains("melodee_up 1"),
        "metrics body"
    );

    // Revoking the account capability immediately denies the already-issued
    // credential; a later re-grant restores it within the same issued scope.
    operations::revoke_capability(&harness.db.pool, harness.account_a, "admin_jobs", "test")
        .await
        .expect("revoke");
    let (status, _) = harness
        .json("GET", "/api/v1/admin/metrics", Some(&ops_token), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_jobs", "test")
        .await
        .expect("regrant");
    let (status, _) = harness
        .json("GET", "/api/v1/admin/metrics", Some(&ops_token), None)
        .await;
    assert_eq!(status, StatusCode::OK);

    // A credential issued before the grant but without the scope never gains it.
    let (status, narrow) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "read only",
                "purpose": "catalog",
                "expiresAtMillis": expires,
                "scopes": ["catalog.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{narrow}");
    let narrow_token = narrow["token"].as_str().expect("token").to_owned();
    let (status, _) = harness
        .json("GET", "/api/v1/admin/metrics", Some(&narrow_token), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Disabling the account invalidates every credential it issued.
    sqlx::query("UPDATE account SET status = 'disabled' WHERE public_id = $1")
        .bind(harness.account_a.as_uuid())
        .execute(&harness.db.pool)
        .await
        .expect("disable account");
    let (status, _) = harness
        .json("GET", "/api/v1/admin/metrics", Some(&ops_token), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn scoped_automation_tokens_are_limited_to_their_scopes_and_revocable() {
    let harness = Harness::create("automation", 1, 1).await;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX);
    let expires = now + 3_600_000;
    let (status, issued) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "reporting script",
                "purpose": "read catalog",
                "expiresAtMillis": expires,
                "scopes": ["catalog.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let read_token = issued["token"].as_str().expect("token").to_owned();
    // Only the digest is stored.
    let digest: String = sqlx::query_scalar("SELECT token_digest FROM auth_automation_token")
        .fetch_one(&harness.db.pool)
        .await
        .expect("digest");
    assert_ne!(digest, read_token);
    assert_eq!(digest.len(), 64);

    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "bad scope",
                "purpose": "must reject",
                "expiresAtMillis": expires,
                "scopes": ["root"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["error"]["code"], "invalid_automation_token");
    // An ordinary account cannot delegate administrative scopes.
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "all scopes",
                "purpose": "must be refused",
                "expiresAtMillis": expires,
                "scopes": melodee_api::auth::automation::SCOPES,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{error}");
    assert_eq!(error["error"]["code"], "forbidden");
    // The ordinary account-scope set is still delegable.
    let (status, all_scopes) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "account scopes",
                "purpose": "contract coverage",
                "expiresAtMillis": expires,
                "scopes": ["catalog.read", "catalog.favorite.write", "playback.report"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{all_scopes}");
    assert_eq!(
        all_scopes["scopes"].as_array().expect("scopes").len(),
        3,
        "{all_scopes}"
    );
    let (status, _) = harness
        .json("GET", "/api/v1/tracks", Some(&read_token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let track = harness.track_ids[0].to_hyphenated();
    let (status, error) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{track}/favorite"),
            Some(&read_token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(error["error"]["code"], "forbidden");
    // Administrative routes and credential minting are closed to automation.
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/catalog",
            Some(&read_token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&read_token),
            Some(json!({
                "name": "nested",
                "purpose": "escalate",
                "expiresAtMillis": expires,
                "scopes": ["catalog.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, writable) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "favorite script",
                "purpose": "manage favorites and plays",
                "expiresAtMillis": expires,
                "scopes": ["catalog.read", "catalog.favorite.write", "playback.report"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let write_token = writable["token"].as_str().expect("token").to_owned();
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{track}/favorite"),
            Some(&write_token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, play) = harness
        .json(
            "POST",
            "/api/v1/plays",
            Some(&write_token),
            Some(json!({
                "eventId": "automation-play-1",
                "trackId": track,
                "playedMs": 500,
                "completion": "completed",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert!(play["qualification"].is_string());

    let (status, tokens) = harness
        .json(
            "GET",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(tokens.as_array().expect("tokens").len(), 3);
    let read_id = issued["id"].as_str().expect("id");
    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("/api/v1/auth/automation-tokens/{read_id}"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = harness
        .json("GET", "/api/v1/tracks", Some(&read_token), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "bad",
                "purpose": "bad scope",
                "expiresAtMillis": expires,
                "scopes": ["admin.jobs"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Per ADR-0110, an aged interactive session can still mint credentials
    // or request contact changes without a five-minute step-up check.
    let digest = melodee_api::auth::TokenDigest::of(&harness.token_a).to_hex();
    sqlx::query(
        "UPDATE auth_session_family f SET created_at = now() - interval '2 hours' \
         FROM auth_session s \
         WHERE s.family_id = f.id AND s.token_digest = $1",
    )
    .bind(&digest)
    .execute(&harness.db.pool)
    .await
    .expect("age session");
    let (status, issued) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "aged-session-pat",
                "purpose": "allowed without 5m step-up",
                "expiresAtMillis": expires,
                "scopes": ["catalog.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    let (status, contact_res) = harness
        .json(
            "POST",
            "/api/v1/auth/contacts",
            Some(&harness.token_a),
            Some(json!({ "email": "aged@example.test" })),
        )
        .await;
    assert_ne!(status, StatusCode::FORBIDDEN, "{contact_res}");
    assert_ne!(contact_res["error"]["code"], "reauthentication_required");
    // Fresh sign-in restores the step-up window.
    let fresh = melodee_api::auth::durable::issue(
        &harness.db.pool,
        melodee_api::auth::AccountId::from_public(harness.account_a),
        "test",
        melodee_domain::reporting::Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_millis()
                .try_into()
                .unwrap_or(u64::MAX),
        ),
        3_600_000,
        86_400_000,
    )
    .await
    .expect("fresh session");
    let fresh_token = fresh.token.expose().to_owned();
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&fresh_token),
            Some(json!({
                "name": "fresh",
                "purpose": "step-up restored",
                "expiresAtMillis": expires,
                "scopes": ["catalog.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn magic_link_request_never_enumerates_and_confirms_one_time_sessions() {
    use futures_util::future::ready;
    use melodee_api::auth::AccountId;
    use melodee_api::auth::magic_link;
    use std::sync::{Arc, Mutex};

    let captured: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&captured);
    let delivery: melodee_api::auth::magic_link::MagicLinkDelivery =
        Arc::new(move |email, token, _purpose, _expires| {
            sink.lock().expect("sink").push((email, token));
            Box::pin(ready(Ok(())))
        });
    let harness = Harness::create_with_delivery("magic-link", 1, 1, Some(delivery)).await;
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    magic_link::add_contact(
        &harness.db.pool,
        AccountId::from_public(harness.account_a),
        "listener@example.test",
        true,
        now,
    )
    .await
    .expect("contact");

    // Unknown address: same accepted response and no delivery.
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/magic-links",
            None,
            Some(json!({ "email": "unknown@example.test" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert!(captured.lock().expect("sink").is_empty());

    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/magic-links",
            None,
            Some(json!({ "email": "Listener@Example.Test" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    // Delivery is off the request path; wait for the intended send.
    for _ in 0..300 {
        if !captured.lock().expect("sink").is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let delivered = captured.lock().expect("sink").clone();
    assert_eq!(delivered.len(), 1);
    assert_eq!(delivered[0].0, "listener@example.test");
    let link_token = delivered[0].1.clone();

    let (status, headers, bytes) = harness
        .call(
            "POST",
            "/api/v1/auth/magic-links/confirm",
            None,
            Some(json!({ "token": link_token })),
            &[("origin", "http://127.0.0.1:3080")],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let session: Value = serde_json::from_slice(&bytes).expect("session");
    assert!(
        session.get("token").is_none(),
        "a browser sign-in response must not carry a reusable bearer"
    );
    assert!(session["accountId"].as_str().is_some());
    assert!(session["sessionExpiresAtMillis"].as_u64().is_some());
    let cookies: Vec<String> = headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok().map(str::to_owned))
        .collect();
    let session_cookie = cookies
        .iter()
        .find(|value| value.starts_with("melodee_session="))
        .expect("HttpOnly session cookie");
    assert!(session_cookie.contains("HttpOnly"));
    let csrf_cookie = cookies
        .iter()
        .find(|value| value.starts_with("melodee_csrf="))
        .expect("CSRF cookie");
    let cookie_header = format!(
        "{}; {}",
        session_cookie.split(';').next().expect("session pair"),
        csrf_cookie.split(';').next().expect("csrf pair")
    );
    let csrf = csrf_cookie
        .split(';')
        .next()
        .and_then(|pair| pair.split_once('='))
        .map(|(_, value)| value.to_owned())
        .expect("csrf value");
    let (status, _, _) = harness
        .call(
            "GET",
            "/api/v1/tracks",
            None,
            None,
            &[("cookie", &cookie_header)],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = harness
        .call(
            "PUT",
            &format!(
                "/api/v1/tracks/{}/favorite",
                harness.track_ids[0].to_hyphenated()
            ),
            None,
            None,
            &[("cookie", &cookie_header)],
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "cookie mutation needs CSRF");
    let (status, _, _) = harness
        .call(
            "PUT",
            &format!(
                "/api/v1/tracks/{}/favorite",
                harness.track_ids[0].to_hyphenated()
            ),
            None,
            None,
            &[
                ("cookie", &cookie_header),
                ("x-csrf-token", &csrf),
                ("origin", "http://127.0.0.1:3080"),
            ],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = harness
        .call(
            "PUT",
            &format!(
                "/api/v1/tracks/{}/favorite",
                harness.track_ids[0].to_hyphenated()
            ),
            None,
            None,
            &[
                ("cookie", &cookie_header),
                ("x-csrf-token", &csrf),
                ("origin", "https://evil.example"),
            ],
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, logout_headers, _) = harness
        .call(
            "POST",
            "/api/v1/auth/logout",
            None,
            None,
            &[
                ("cookie", &cookie_header),
                ("x-csrf-token", &csrf),
                ("origin", "http://127.0.0.1:3080"),
            ],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(
        logout_headers
            .get_all("set-cookie")
            .iter()
            .filter_map(|value| value.to_str().ok())
            .all(|value| value.to_ascii_lowercase().contains("max-age=0")),
        "logout must clear session and CSRF cookies"
    );
    let (status, _, _) = harness
        .call(
            "GET",
            "/api/v1/tracks",
            None,
            None,
            &[("cookie", &cookie_header)],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let login_events: i64 =
        sqlx::query_scalar("SELECT count(*) FROM auth_event WHERE kind = 'auth.login'")
            .fetch_one(&harness.db.pool)
            .await
            .expect("login events");
    assert_eq!(login_events, 1);

    // A native client (no browser headers) receives the bearer once and no
    // browser cookies; the two client families never share a response shape.
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/magic-links",
            None,
            Some(json!({ "email": "listener@example.test" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    for _ in 0..300 {
        if captured.lock().expect("sink").len() >= 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let native_link = captured
        .lock()
        .expect("sink")
        .last()
        .expect("delivery")
        .1
        .clone();
    let (status, native_headers, native_bytes) = harness
        .call(
            "POST",
            "/api/v1/auth/magic-links/confirm",
            None,
            Some(json!({ "token": native_link })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        native_headers.get_all("set-cookie").iter().count(),
        0,
        "native responses must not receive browser cookies"
    );
    let native_session: Value = serde_json::from_slice(&native_bytes).expect("session");
    assert_eq!(native_session["tokenType"], "Bearer");
    assert!(native_session["rotateAtMillis"].as_u64().is_some());
    let native_token = native_session["token"]
        .as_str()
        .expect("native bearer")
        .to_owned();
    let (status, _) = harness
        .json("GET", "/api/v1/tracks", Some(&native_token), None)
        .await;
    assert_eq!(status, StatusCode::OK);

    // One-time consumption.
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/magic-links/confirm",
            None,
            Some(json!({ "token": link_token })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // Invalid shape is a client error, not an account oracle.
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/magic-links",
            None,
            Some(json!({ "email": "not-an-email" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // The fixed window allows five deliveries for the verified contact.
    for _ in 0..6 {
        let (status, _) = harness
            .json(
                "POST",
                "/api/v1/auth/magic-links",
                None,
                Some(json!({ "email": "listener@example.test" })),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED);
    }
    assert!(captured.lock().expect("sink").len() <= 6);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn contact_enrollment_verifies_before_magic_link_sign_in() {
    use futures_util::future::ready;
    use std::sync::{Arc, Mutex};

    let captured: Arc<Mutex<Vec<(String, String, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&captured);
    let delivery: melodee_api::auth::magic_link::MagicLinkDelivery =
        Arc::new(move |email, token, purpose, _expires| {
            sink.lock()
                .expect("sink")
                .push((email, token, purpose.as_str().to_owned()));
            Box::pin(ready(Ok(())))
        });
    let harness = Harness::create_with_delivery("contacts", 1, 1, Some(delivery)).await;

    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/contacts",
            Some(&harness.token_a),
            Some(json!({ "email": "Listener@Example.Test" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    for _ in 0..300 {
        if !captured.lock().expect("sink").is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let delivered = captured.lock().expect("sink").clone();
    assert_eq!(delivered.len(), 1);
    assert_eq!(delivered[0].0, "listener@example.test");
    assert_eq!(delivered[0].2, "verify_contact");
    let verification = delivered[0].1.clone();

    let (status, contacts) = harness
        .json("GET", "/api/v1/auth/contacts", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(contacts[0]["verified"], false);
    // The verification endpoint is public and consumes once.
    let (status, _, _) = harness
        .call(
            "POST",
            "/api/v1/auth/contacts/verify",
            None,
            Some(json!({ "token": verification })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = harness
        .call(
            "POST",
            "/api/v1/auth/contacts/verify",
            None,
            Some(json!({ "token": verification })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (_, contacts) = harness
        .json("GET", "/api/v1/auth/contacts", Some(&harness.token_a), None)
        .await;
    assert_eq!(contacts[0]["verified"], true);

    // Another account cannot claim the verified address.
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/auth/contacts",
            Some(&harness.token_b),
            Some(json!({ "email": "listener@example.test" })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "contact_unavailable");

    // The verified contact can now receive a sign-in link.
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/magic-links",
            None,
            Some(json!({ "email": "listener@example.test" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    for _ in 0..300 {
        if captured
            .lock()
            .expect("sink")
            .iter()
            .any(|(_, _, purpose)| purpose == "sign_in")
        {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let delivered = captured.lock().expect("sink").clone();
    let sign_in = delivered
        .iter()
        .find(|(_, _, purpose)| purpose == "sign_in")
        .expect("sign-in delivery")
        .1
        .clone();
    let (status, session) = harness
        .json(
            "POST",
            "/api/v1/auth/magic-links/confirm",
            None,
            Some(json!({ "token": sign_in })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let token = session["token"].as_str().expect("token");
    let (status, _) = harness
        .json("GET", "/api/v1/tracks", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn sessions_are_listed_revocable_and_other_device_logout_keeps_the_caller() {
    use melodee_api::auth::{AccountId, durable};
    use std::time::{SystemTime, UNIX_EPOCH};

    let harness = Harness::create("sessions", 1, 1).await;
    let now = melodee_domain::reporting::Timestamp::from_millis(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let second = durable::issue(
        &harness.db.pool,
        AccountId::from_public(harness.account_a),
        "test",
        now,
        3_600_000,
        86_400_000,
    )
    .await
    .expect("second session");
    let second_token = second.token.expose().to_owned();

    let (status, sessions) = harness
        .json("GET", "/api/v1/auth/sessions", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let sessions = sessions.as_array().expect("sessions");
    assert_eq!(sessions.len(), 2);
    assert_eq!(
        sessions
            .iter()
            .filter(|session| session["current"].as_bool() == Some(true))
            .count(),
        1
    );
    let other = sessions
        .iter()
        .find(|session| session["current"].as_bool() == Some(false))
        .expect("other session");
    let other_id = other["id"].as_str().expect("id").to_owned();
    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("/api/v1/auth/sessions/{other_id}"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = harness
        .json("GET", "/api/v1/tracks", Some(&second_token), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // The caller's own session still works.
    let (status, _) = harness
        .json("GET", "/api/v1/tracks", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);

    let third = durable::issue(
        &harness.db.pool,
        AccountId::from_public(harness.account_a),
        "test",
        now,
        3_600_000,
        86_400_000,
    )
    .await
    .expect("third session");
    let third_token = third.token.expose().to_owned();
    let (status, revoked) = harness
        .json(
            "DELETE",
            "/api/v1/auth/sessions",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(revoked["revoked"], 1);
    let (status, _) = harness
        .json("GET", "/api/v1/tracks", Some(&third_token), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = harness
        .json("GET", "/api/v1/tracks", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);

    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth_event WHERE kind LIKE 'auth.session.revoke%'",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("events");
    assert_eq!(events, 2);
    // Another account cannot enumerate or revoke the session id.
    let (status, _) = harness
        .json("GET", "/api/v1/auth/sessions", Some(&harness.token_b), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("/api/v1/auth/sessions/{other_id}"),
            Some(&harness.token_b),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn artwork_upload_precomputes_immutable_square_variants() {
    use melodee_api::store::operations;
    use std::process::Command;

    let harness = Harness::create("artwork", 1, 1).await;
    let release = harness.release_id.to_hyphenated();

    // A valid owner without artwork gets the built-in placeholder, not a 404.
    let (status, headers, placeholder) = harness
        .call(
            "GET",
            &format!("/api/v1/artworks/release/{release}"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "image/jpeg");
    assert_eq!(&placeholder[..2], &[0xFF, 0xD8], "placeholder JPEG magic");
    let placeholder_cache = headers["cache-control"].to_str().expect("cache");
    assert!(
        placeholder_cache.contains("no-cache"),
        "the stable owner URL must revalidate so a replaced cover is visible: {placeholder_cache}"
    );
    assert!(
        !placeholder_cache.contains("immutable"),
        "the owner URL is stable, so it must not be cached as immutable"
    );
    let placeholder_etag = headers["etag"].to_str().expect("etag").to_owned();
    let (status, conditional_headers, _) = harness
        .call(
            "GET",
            &format!("/api/v1/artworks/release/{release}"),
            None,
            None,
            &[("if-none-match", placeholder_etag.as_str())],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert_eq!(conditional_headers["etag"], placeholder_etag);

    // Artist owners resolve to the Artist-specific placeholder.
    let (_, release_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{release}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    let artist = release_detail["mainArtist"]["id"]
        .as_str()
        .expect("main artist")
        .to_owned();
    let (status, headers, artist_placeholder) = harness
        .call(
            "GET",
            &format!("/api/v1/artworks/artist/{artist}"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "image/jpeg");
    assert_eq!(
        &artist_placeholder[..2],
        &[0xFF, 0xD8],
        "artist placeholder JPEG magic"
    );
    assert_ne!(
        artist_placeholder, placeholder,
        "artist and release placeholders are distinct reviewed assets"
    );

    // Unknown owners still 404: a typo must not look like placeholder artwork.
    let unknown = PublicId::<kind::Release>::generate();
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/api/v1/artworks/release/{}", unknown.to_hyphenated()),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/api/v1/artworks/album/{release}"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _, _) = harness
        .call_raw(
            "POST",
            &format!("/api/v1/admin/artworks/release/{release}"),
            Some(&harness.token_a),
            "image/png",
            vec![0_u8; 128],
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("capability");

    // Unsupported and malformed payloads are rejected before any artwork row.
    let (status, _, _) = harness
        .call_raw(
            "POST",
            &format!("/api/v1/admin/artworks/release/{release}"),
            Some(&harness.token_a),
            "image/gif",
            vec![0_u8; 128],
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = harness
        .call_raw(
            "POST",
            &format!("/api/v1/admin/artworks/release/{release}"),
            Some(&harness.token_a),
            "image/png",
            b"not an image".to_vec(),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let artwork_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM artwork")
        .fetch_one(&harness.db.pool)
        .await
        .expect("artwork rows");
    assert_eq!(artwork_rows, 0, "rejected uploads must not create rows");

    // Generate a non-square source so the square crop is exercised.
    let source = std::env::temp_dir().join(format!(
        "melodee-cover-source-{}-{}.png",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    let generated = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=800x600:d=1,drawbox=x=0:y=0:w=400:h=300:color=gray:t=fill",
        ])
        .args(["-frames:v", "1"])
        .arg(&source)
        .status()
        .expect("ffmpeg");
    assert!(generated.success());
    let bytes = std::fs::read(&source).expect("source");
    let _ = std::fs::remove_file(&source);

    let (status, headers, body) = harness
        .call_raw(
            "POST",
            &format!("/api/v1/admin/artworks/release/{release}"),
            Some(&harness.token_a),
            "image/png",
            bytes.clone(),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&body)
    );
    let dto: Value = serde_json::from_slice(&body).expect("dto");
    assert_eq!(dto["revision"], 1);
    assert_eq!(dto["width"], 800);
    assert_eq!(dto["height"], 600);
    assert_eq!(dto["sizes"], json!([100, 250, 500]));
    assert_eq!(headers["content-type"], "application/json");
    let base = dto["basePath"].as_str().expect("base path").to_owned();

    // The stable owner route now resolves to the uploaded 500px derivative.
    let (status, headers, revision1_owner_cover) = harness
        .call(
            "GET",
            &format!("/api/v1/artworks/release/{release}"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "image/jpeg");
    assert_eq!(
        &revision1_owner_cover[..2],
        &[0xFF, 0xD8],
        "owner JPEG magic"
    );
    assert!(
        !headers["cache-control"]
            .to_str()
            .expect("cache")
            .contains("immutable"),
        "new artwork must be observable through the stable owner URL"
    );
    let revision1_owner_etag = headers["etag"].to_str().expect("etag").to_owned();

    let (status, headers, cover) = harness
        .call_raw("GET", &format!("{base}/100"), None, "image/png", Vec::new())
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "image/jpeg");
    assert!(
        headers["cache-control"]
            .to_str()
            .expect("cache")
            .contains("immutable")
    );
    assert_eq!(&cover[..2], &[0xFF, 0xD8], "JPEG magic");
    let etag = headers["etag"].to_str().expect("etag").to_owned();
    // Conditional revalidation uses the strong digest validator.
    let builder = Request::builder()
        .method(Method::GET)
        .uri(format!("{base}/100"))
        .header("if-none-match", etag);
    let response = harness
        .app
        .clone()
        .oneshot(builder.body(Body::empty()).expect("request"))
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::NOT_MODIFIED);

    // Every configured size resolves from the same immutable revision.
    for size in [250_u32, 500] {
        let (status, _, bytes) = harness
            .call_raw("GET", &format!("{base}/{size}"), None, "", Vec::new())
            .await;
        assert_eq!(status, StatusCode::OK);
        assert!(bytes.len() > 100);
    }
    // Replacing artwork advances the revision; the old URL remains valid. Use
    // different pixels so derivative files are not shared with revision 1.
    let replacement_source = source.with_file_name(format!(
        "melodee-cover-replacement-{}-{}.png",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    let generated = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=800x600:d=1,drawbox=x=0:y=0:w=400:h=300:color=gray:t=fill",
        ])
        .args(["-frames:v", "1"])
        .arg(&replacement_source)
        .status()
        .expect("ffmpeg replacement");
    assert!(generated.success());
    let replacement_bytes = std::fs::read(&replacement_source).expect("replacement source");
    let _ = std::fs::remove_file(&replacement_source);
    let (status, _, body) = harness
        .call_raw(
            "POST",
            &format!("/api/v1/admin/artworks/release/{release}"),
            Some(&harness.token_a),
            "image/png",
            replacement_bytes,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&body)
    );
    let replacement: Value = serde_json::from_slice(&body).expect("replacement");
    assert_eq!(replacement["revision"], 2);
    // The replaced cover must be observable through the stable owner URL on the
    // very next request: revalidation returns the new bytes under a new digest
    // validator, so a client that loaded the owner URL moments earlier can never
    // be served a stale cached copy from a freshness window.
    let (status, headers, replaced_owner_cover) = harness
        .call(
            "GET",
            &format!("/api/v1/artworks/release/{release}"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        &replaced_owner_cover[..2],
        &[0xFF, 0xD8],
        "owner JPEG magic"
    );
    assert_ne!(
        replaced_owner_cover, revision1_owner_cover,
        "the replaced cover must be observable through the stable owner URL"
    );
    let replaced_owner_etag = headers["etag"].to_str().expect("etag");
    assert_ne!(
        replaced_owner_etag, revision1_owner_etag,
        "the digest validator must change with the cover"
    );
    assert!(
        headers["cache-control"]
            .to_str()
            .expect("cache")
            .contains("no-cache"),
        "the owner route revalidates instead of serving a stale cached copy"
    );
    // A conditional request with the current validator is still a cheap 304.
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/api/v1/artworks/release/{release}"),
            None,
            None,
            &[("if-none-match", replaced_owner_etag)],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    let (status, _, _) = harness
        .call_raw("GET", &format!("{base}/100"), None, "", Vec::new())
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = harness
        .call_raw(
            "GET",
            &format!("{}/100", replacement["basePath"].as_str().expect("path")),
            None,
            "",
            Vec::new(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    // Unknown size/revision is not served.
    let (status, _, _) = harness
        .call_raw("GET", &format!("{base}/999"), None, "", Vec::new())
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let variants: i64 = sqlx::query_scalar("SELECT count(*) FROM artwork_variant")
        .fetch_one(&harness.db.pool)
        .await
        .expect("variants");
    assert_eq!(variants, 6, "three sizes for each of two revisions");
    let (digest_bytes, paths): (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE relative_path LIKE 'objects/aux/artwork/%') \
         FROM artwork_variant",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("paths");
    assert_eq!(digest_bytes, 6);
    assert_eq!(paths, 6);

    let (artwork_rows, retired_rows): (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE retired_at IS NOT NULL) FROM artwork",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("artwork rows");
    assert_eq!(artwork_rows, 2);
    assert_eq!(retired_rows, 1);
    let stale_candidates: i64 = sqlx::query_scalar(
        "WITH current_max AS ( \
           SELECT owner_kind, owner_public_id, MAX(revision) AS max_revision \
           FROM artwork GROUP BY owner_kind, owner_public_id \
         ) \
         SELECT count(*) FROM artwork a JOIN current_max m \
           ON a.owner_kind = m.owner_kind AND a.owner_public_id = m.owner_public_id \
         WHERE a.revision < m.max_revision AND a.revision <= m.max_revision - 0",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("stale candidates");
    assert_eq!(stale_candidates, 1);
    // Cache pruning removes derivatives for retired revisions but keeps the
    // current revision and immutable source rows.
    let (status, pruned) = harness
        .json(
            "POST",
            "/api/v1/admin/artworks/prune",
            Some(&harness.token_a),
            Some(json!({ "keepRevisions": 0 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pruned["keepRevisions"], 0);
    assert_eq!(pruned["removed"], 3);
    assert_eq!(pruned["filesRemoved"], 3);
    let (status, _, _) = harness
        .call_raw("GET", &format!("{base}/100"), None, "", Vec::new())
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = harness
        .call_raw(
            "GET",
            &format!("{}/100", replacement["basePath"].as_str().expect("path")),
            None,
            "",
            Vec::new(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let remaining_variants: i64 = sqlx::query_scalar("SELECT count(*) FROM artwork_variant")
        .fetch_one(&harness.db.pool)
        .await
        .expect("remaining variants");
    assert_eq!(remaining_variants, 3);

    // Restoring the pruned retained original must regenerate derivatives.
    let (status, restored) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/artworks/release/{release}/restore"),
            Some(&harness.token_a),
            Some(json!({
                "artworkId": dto["id"].as_str().expect("retained artwork"),
                "expectedArtworkId": replacement["id"].as_str().expect("current artwork"),
                "expectedRevision": 2,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{restored}");
    assert_eq!(restored["revision"], 3);
    let (status, _, restored_cover) = harness
        .call(
            "GET",
            &format!("/api/v1/artworks/release/{release}"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(&restored_cover[..2], &[0xFF, 0xD8]);
    let restored_variants: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM artwork_variant v JOIN artwork a ON a.id = v.artwork_id          WHERE a.owner_kind = 'release' AND a.owner_public_id = $1 AND a.retired_at IS NULL",
    )
    .bind(harness.release_id.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("restored variants");
    assert_eq!(
        restored_variants, 3,
        "restoring a pruned retained revision must regenerate its derivatives"
    );

    // Invalid bytes are rejected before publication.
    let (status, _, _) = harness
        .call_raw(
            "POST",
            &format!("/api/v1/admin/artworks/release/{release}"),
            Some(&harness.token_a),
            "image/png",
            vec![0_u8; 256],
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    harness.cleanup().await;
}

#[tokio::test]
async fn webp_artwork_uploads_are_accepted_for_release_and_artist() {
    use melodee_api::store::operations;
    use std::process::Command;

    let harness = Harness::create("artwork-webp", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let release = harness.release_id.to_hyphenated();
    let (status, release_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{release}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{release_detail}");
    let artist = release_detail["mainArtist"]["id"]
        .as_str()
        .expect("main artist")
        .to_owned();

    let source = std::env::temp_dir().join(format!(
        "melodee-webp-source-{}-{}.webp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    let generated = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=green:s=480x360:d=1,drawbox=x=0:y=0:w=240:h=180:color=gray:t=fill",
        ])
        .args(["-frames:v", "1", "-c:v", "libwebp"])
        .arg(&source)
        .status()
        .expect("ffmpeg");
    assert!(generated.success());
    let bytes = std::fs::read(&source).expect("webp source");
    let _ = std::fs::remove_file(&source);
    assert_eq!(&bytes[..4], b"RIFF", "synthetic WebP container");
    assert_eq!(&bytes[8..12], b"WEBP");

    for (owner_kind, owner) in [("release", release.as_str()), ("artist", artist.as_str())] {
        let (status, _, body) = harness
            .call_raw(
                "POST",
                &format!("/api/v1/admin/artworks/{owner_kind}/{owner}"),
                Some(&harness.token_a),
                "image/webp",
                bytes.clone(),
            )
            .await;
        assert_eq!(
            status,
            StatusCode::CREATED,
            "{owner_kind}: {}",
            String::from_utf8_lossy(&body)
        );
        let dto: Value = serde_json::from_slice(&body).expect("dto");
        assert_eq!(dto["width"], 480);
        assert_eq!(dto["height"], 360);
        let base = dto["basePath"].as_str().expect("base path");
        let (status, headers, derivative) = harness
            .call_raw("GET", &format!("{base}/100"), None, "", Vec::new())
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers["content-type"], "image/jpeg");
        assert_eq!(&derivative[..2], &[0xFF, 0xD8], "JPEG derivative magic");
    }

    let stored: Vec<(String, String)> = sqlx::query_as(
        "SELECT media_type, relative_path FROM artwork \
         WHERE owner_kind IN ('artist', 'release') ORDER BY owner_kind",
    )
    .fetch_all(&harness.db.pool)
    .await
    .expect("stored artwork");
    assert_eq!(stored.len(), 2);
    for (media_type, relative_path) in stored {
        assert_eq!(media_type, "image/webp");
        assert!(
            std::path::Path::new(&relative_path)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("webp")),
            "original path must carry its WebP extension: {relative_path}"
        );
    }

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn recovery_revokes_existing_sessions_and_issues_one_fresh_session() {
    use futures_util::future::ready;
    use melodee_api::auth::AccountId;
    use melodee_api::auth::magic_link;
    use std::sync::{Arc, Mutex};

    let captured: Arc<Mutex<Vec<(String, String, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&captured);
    let delivery: melodee_api::auth::magic_link::MagicLinkDelivery =
        Arc::new(move |email, token, purpose, _expires| {
            sink.lock()
                .expect("sink")
                .push((email, token, purpose.as_str().to_owned()));
            Box::pin(ready(Ok(())))
        });
    let harness = Harness::create_with_delivery("recovery", 1, 1, Some(delivery)).await;
    let now = melodee_domain::reporting::Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    magic_link::add_contact(
        &harness.db.pool,
        AccountId::from_public(harness.account_a),
        "recover@example.test",
        true,
        now,
    )
    .await
    .expect("contact");

    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/recovery",
            None,
            Some(json!({ "email": "recover@example.test" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    for _ in 0..300 {
        if !captured.lock().expect("sink").is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let delivered = captured.lock().expect("sink").clone();
    assert_eq!(delivered.len(), 1);
    assert_eq!(delivered[0].2, "recovery");
    let token = delivered[0].1.clone();
    let (status, session) = harness
        .json(
            "POST",
            "/api/v1/auth/recovery/confirm",
            None,
            Some(json!({ "token": token })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let fresh = session["token"].as_str().expect("token").to_owned();
    // Existing devices are revoked, the fresh session works.
    let (status, _) = harness
        .json("GET", "/api/v1/tracks", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = harness
        .json("GET", "/api/v1/tracks", Some(&fresh), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    // One-time.
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/recovery/confirm",
            None,
            Some(json!({ "token": token })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // Unknown address is indistinguishable on the request endpoint.
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/recovery",
            None,
            Some(json!({ "email": "absent@example.test" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(captured.lock().expect("sink").len(), 1);
    let events: i64 =
        sqlx::query_scalar("SELECT count(*) FROM auth_event WHERE kind = 'auth.recovery'")
            .fetch_one(&harness.db.pool)
            .await
            .expect("events");
    assert_eq!(events, 1);
    let logins: i64 =
        sqlx::query_scalar("SELECT count(*) FROM auth_event WHERE kind = 'auth.login'")
            .fetch_one(&harness.db.pool)
            .await
            .expect("login events");
    assert_eq!(logins, 1);

    harness.cleanup().await;
}

#[tokio::test]
async fn linked_identities_are_listed_and_unlinked_only_with_a_remaining_path() {
    use melodee_api::auth::AccountId;
    use melodee_api::auth::linking;

    let harness = Harness::create("identities", 1, 1).await;
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let linked = linking::link_verified(
        &harness.db.pool,
        AccountId::from_public(harness.account_a),
        "google",
        "https://accounts.google.com",
        "api-subject",
        now,
    )
    .await
    .expect("link");
    // Without a second path, unlinking is refused.
    let (status, error) = harness
        .json(
            "DELETE",
            &format!(
                "/api/v1/auth/identities/{}",
                linked.public_id.to_hyphenated()
            ),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "last_usable_path");

    melodee_api::auth::magic_link::add_contact(
        &harness.db.pool,
        AccountId::from_public(harness.account_a),
        "identity@example.test",
        true,
        now,
    )
    .await
    .expect("contact");
    let (status, identities) = harness
        .json(
            "GET",
            "/api/v1/auth/identities",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(identities.as_array().expect("identities").len(), 1);
    assert_eq!(identities[0]["provider"], "google");
    assert_eq!(identities[0]["subject"], "api-subject");
    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!(
                "/api/v1/auth/identities/{}",
                linked.public_id.to_hyphenated()
            ),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, identities) = harness
        .json(
            "GET",
            "/api/v1/auth/identities",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(identities.as_array().expect("identities").len(), 0);
    // Cross-account id is indistinguishable from unknown.
    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!(
                "/api/v1/auth/identities/{}",
                linked.public_id.to_hyphenated()
            ),
            Some(&harness.token_b),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn corrections_export_and_import_are_idempotent_and_conflict_safe() {
    use melodee_api::corrections::CorrectionDocument;
    use melodee_api::store::operations;
    use melodee_domain::ArtistId;
    use melodee_domain::artist::ArtistAlias;

    let harness = Harness::create("corrections", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let artist_public: sqlx::types::Uuid = sqlx::query_scalar(
        "SELECT a.public_id FROM artist a JOIN release r ON r.main_artist_id = a.id \
         WHERE r.public_id = $1",
    )
    .bind(harness.release_id.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("artist");
    let artist_key: i64 = sqlx::query_scalar("SELECT id FROM artist WHERE public_id = $1")
        .bind(artist_public)
        .fetch_one(&harness.db.pool)
        .await
        .expect("artist key");
    let artist_id = ArtistId::new(artist_key).expect("artist id");
    melodee_api::store::catalog::add_artist_alias(
        &harness.db.pool,
        &ArtistAlias::new(artist_id, "Exported Alias", "legacy").expect("alias"),
    )
    .await
    .expect("add alias");
    let track = harness.track_ids[0];
    melodee_api::store::correction::record_match_decision(
        &harness.db.pool,
        &melodee_api::store::correction::NewMatchDecision {
            scope_namespace: "legacy",
            scope_value: "candidate-export",
            subject_kind: "track",
            subject_public_id: track.as_uuid(),
            decision: "reject",
            evidence_ref: Some("seed"),
            actor: "seed",
            reason: "export fixture",
        },
    )
    .await
    .expect("decision");
    melodee_api::store::correction::lock_track_field(
        &harness.db.pool,
        track,
        "title",
        "Locked Export Title",
        "seed",
        "export fixture",
    )
    .await
    .expect("track lock");
    melodee_api::store::correction::lock_track_asset(&harness.db.pool, track, "seed", "keep asset")
        .await
        .expect("asset lock");

    let (status, exported) = harness
        .json(
            "GET",
            "/api/v1/admin/corrections/export",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(exported["schemaVersion"], 1);
    assert_eq!(exported["aliases"].as_array().expect("aliases").len(), 1);
    assert_eq!(
        exported["decisions"].as_array().expect("decisions").len(),
        1
    );
    assert_eq!(exported["fieldLocks"].as_array().expect("locks").len(), 1);
    assert_eq!(exported["assetLocks"].as_array().expect("assets").len(), 1);
    let document: CorrectionDocument = serde_json::from_value(exported.clone()).expect("document");

    // Dry run reports skips without writing.
    let (status, report) = harness
        .json(
            "POST",
            "/api/v1/admin/corrections/import?dryRun=true",
            Some(&harness.token_a),
            Some(json!(document)),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(report["dryRun"], true);
    assert_eq!(report["aliases"]["skipped"], 1);
    assert_eq!(report["decisions"]["skipped"], 1);
    assert_eq!(report["fieldLocks"]["skipped"], 1);
    assert_eq!(report["assetLocks"]["skipped"], 1);

    // A real replay is idempotent.
    let (status, report) = harness
        .json(
            "POST",
            "/api/v1/admin/corrections/import",
            Some(&harness.token_a),
            Some(json!(document)),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(report["aliases"]["created"], 0);
    assert_eq!(report["decisions"]["created"], 0);
    let aliases_after: i64 = sqlx::query_scalar("SELECT count(*) FROM artist_alias")
        .fetch_one(&harness.db.pool)
        .await
        .expect("aliases");
    assert_eq!(aliases_after, 1);

    // New entries import; a different value for an existing lock is a conflict.
    let mut next = document.clone();
    next.exported_at_ms += 1;
    next.aliases.push(melodee_api::corrections::AliasEntry {
        artist_id: artist_public.to_string(),
        name: "Second Alias".to_owned(),
        scope: "legacy".to_owned(),
    });
    next.decisions
        .push(melodee_api::corrections::DecisionEntry {
            scope_namespace: "legacy".to_owned(),
            scope_value: "candidate-imported".to_owned(),
            subject_kind: "track".to_owned(),
            subject_id: track.to_hyphenated(),
            decision: "accept".to_owned(),
            evidence_ref: None,
            actor: "legacy".to_owned(),
            reason: "imported".to_owned(),
        });
    next.field_locks[0].value = "Different Locked Title".to_owned();
    let (status, report) = harness
        .json(
            "POST",
            "/api/v1/admin/corrections/import",
            Some(&harness.token_a),
            Some(json!(next)),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(report["aliases"]["created"], 1);
    assert_eq!(report["decisions"]["created"], 1);
    assert_eq!(report["fieldLocks"]["conflicts"], 1);
    let decisions: i64 = sqlx::query_scalar("SELECT count(*) FROM match_decision")
        .fetch_one(&harness.db.pool)
        .await
        .expect("decisions");
    assert_eq!(decisions, 2);
    // The conflicting lock value was not overwritten.
    let locked: String =
        sqlx::query_scalar("SELECT locked_value FROM track_field_lock WHERE released_at IS NULL")
            .fetch_one(&harness.db.pool)
            .await
            .expect("lock");
    assert_eq!(locked, "Locked Export Title");

    // Unsupported schema is rejected before writing.
    let mut bad = document.clone();
    bad.schema_version = 99;
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/admin/corrections/import",
            Some(&harness.token_a),
            Some(json!(bad)),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_correction_document");

    harness.cleanup().await;
}

#[tokio::test]
async fn passkey_registration_start_persists_a_durable_ceremony() {
    let harness = Harness::create("passkey-ceremony", 1, 1).await;
    let (status, challenge) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/register/start",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(challenge["challenge"].as_str().is_some());
    assert_eq!(challenge["rp"]["id"], "example.test");
    assert!(challenge["pubKeyCredParams"].is_array());
    let ceremonies: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth_passkey_ceremony WHERE purpose = 'register' AND consumed_at IS NULL",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("ceremonies");
    assert_eq!(ceremonies, 1);

    // Without a registered passkey there is no authentication ceremony.
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/authenticate/start",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "no_passkeys");

    harness.cleanup().await;
}

/// Synthetic Ed25519 authenticator for the passkey ceremony test.
struct TestAuthenticator {
    key: ed25519_dalek::SigningKey,
    credential_id: Vec<u8>,
    counter: u32,
}

impl TestAuthenticator {
    fn new() -> Self {
        Self {
            key: ed25519_dalek::SigningKey::from_bytes(&[9_u8; 32]),
            credential_id: b"test-credential-0001".to_vec(),
            counter: 0,
        }
    }

    fn cose(&self) -> Vec<u8> {
        use ciborium::value::Value as CborValue;
        let public = self.key.verifying_key().to_bytes().to_vec();
        let map = CborValue::Map(vec![
            (CborValue::Integer(1.into()), CborValue::Integer(1.into())),
            (
                CborValue::Integer(3.into()),
                CborValue::Integer((-8).into()),
            ),
            (
                CborValue::Integer((-1).into()),
                CborValue::Integer(6.into()),
            ),
            (CborValue::Integer((-2).into()), CborValue::Bytes(public)),
        ]);
        let mut out = Vec::new();
        ciborium::ser::into_writer(&map, &mut out).expect("cbor");
        out
    }

    fn auth_data_register(&self) -> Vec<u8> {
        use sha2::Digest;
        let mut buf = Vec::new();
        buf.extend_from_slice(&sha2::Sha256::digest(b"example.test"));
        buf.push(0b0100_0101); // UP|UV|AT
        buf.extend_from_slice(&self.counter.to_be_bytes());
        buf.extend_from_slice(&[0_u8; 16]);
        buf.extend_from_slice(
            &u16::try_from(self.credential_id.len())
                .expect("credential length")
                .to_be_bytes(),
        );
        buf.extend_from_slice(&self.credential_id);
        buf.extend_from_slice(&self.cose());
        buf
    }

    fn attestation_object(&self) -> Vec<u8> {
        use ciborium::value::Value as CborValue;
        let map = CborValue::Map(vec![
            (
                CborValue::Text("fmt".into()),
                CborValue::Text("none".into()),
            ),
            (
                CborValue::Text("attStmt".into()),
                CborValue::Map(Vec::new()),
            ),
            (
                CborValue::Text("authData".into()),
                CborValue::Bytes(self.auth_data_register()),
            ),
        ]);
        let mut out = Vec::new();
        ciborium::ser::into_writer(&map, &mut out).expect("cbor");
        out
    }

    fn auth_data_authenticate(&mut self) -> Vec<u8> {
        use sha2::Digest;
        self.counter += 1;
        let mut buf = Vec::new();
        buf.extend_from_slice(&sha2::Sha256::digest(b"example.test"));
        buf.push(0b0000_0101); // UP|UV, no AT
        buf.extend_from_slice(&self.counter.to_be_bytes());
        buf
    }

    fn sign(&self, auth_data: &[u8], client_data: &[u8]) -> Vec<u8> {
        use ed25519_dalek::Signer;
        use sha2::Digest;
        let mut message = auth_data.to_vec();
        message.extend_from_slice(&sha2::Sha256::digest(client_data));
        self.key.sign(&message).to_bytes().to_vec()
    }
}

fn client_data(kind: &str, challenge: &str) -> (Vec<u8>, String) {
    use base64::Engine;
    let raw = format!(
        r#"{{"type":"{kind}","challenge":"{challenge}","origin":"https://example.test","crossOrigin":false}}"#
    )
    .into_bytes();
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&raw);
    (raw, encoded)
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn passkey_registration_and_authentication_finish_verify_end_to_end() {
    use base64::Engine;

    let harness = Harness::create("passkey-finish", 1, 1).await;
    let mut authenticator = TestAuthenticator::new();

    let (status, challenge) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/register/start",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let challenge_text = challenge["challenge"].as_str().expect("challenge");
    let (_, client_data_json) = client_data("webauthn.create", challenge_text);
    let (status, registered) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/register/finish",
            Some(&harness.token_a),
            Some(serde_json::json!({
                "id": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&authenticator.credential_id),
                "transports": ["internal"],
                "attestationObject": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(authenticator.attestation_object()),
                "clientDataJSON": client_data_json,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{registered}");
    assert_eq!(registered["signCount"], 0);
    assert_eq!(registered["backedUp"], false);

    let (status, challenge) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/authenticate/start",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let challenge_text = challenge["challenge"].as_str().expect("challenge");
    let (client_data_raw, client_data_json) = client_data("webauthn.get", challenge_text);
    let auth_data = authenticator.auth_data_authenticate();
    let signature = authenticator.sign(&auth_data, &client_data_raw);
    let (account_uuid,): (sqlx::types::Uuid,) =
        sqlx::query_as("SELECT public_id FROM account WHERE display_name = 'Api Tester A'")
            .fetch_one(&harness.db.pool)
            .await
            .expect("account");
    let user_handle =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(account_uuid.as_bytes());
    let (status, authenticated) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/authenticate/finish",
            Some(&harness.token_a),
            Some(serde_json::json!({
                "id": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&authenticator.credential_id),
                "authenticatorData": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&auth_data),
                "signature": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&signature),
                "clientDataJSON": client_data_json,
                "userHandle": user_handle,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{authenticated}");
    assert_eq!(authenticated["userVerified"], true);
    assert_eq!(authenticated["newCounter"], 1);
    let (status, keys) = harness
        .json("GET", "/api/v1/auth/passkeys", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys.as_array().expect("keys").len(), 1);
    assert_eq!(keys[0]["signCount"], 1);

    // Public discoverable sign-in: the cookie binds ceremony state, the
    // authenticator returns its user handle and signs the new challenge.
    let (status, headers, challenge_bytes) = harness
        .call(
            "GET",
            "/api/v1/auth/passkeys/sign-in/start",
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let challenge: Value = serde_json::from_slice(&challenge_bytes).expect("challenge");
    let challenge_text = challenge["challenge"].as_str().expect("challenge");
    let (client_data_raw, client_data_json) = client_data("webauthn.get", challenge_text);
    let auth_data = authenticator.auth_data_authenticate();
    let signature = authenticator.sign(&auth_data, &client_data_raw);
    let set_cookie = headers
        .get("set-cookie")
        .and_then(|value| value.to_str().ok())
        .expect("flow cookie");
    let cookie = set_cookie.split(';').next().expect("cookie pair");
    let (status, _, body) = harness
        .call(
            "POST",
            "/api/v1/auth/passkeys/sign-in/finish",
            None,
            Some(serde_json::json!({
                "id": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&authenticator.credential_id),
                "authenticatorData": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&auth_data),
                "signature": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&signature),
                "clientDataJSON": client_data_json,
                "userHandle": user_handle,
            })),
            &[("cookie", cookie)],
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let signed_in: Value = serde_json::from_slice(&body).expect("session");
    let passkey_token = signed_in["token"].as_str().expect("token");
    let (status, _) = harness
        .json("GET", "/api/v1/tracks", Some(passkey_token), None)
        .await;
    assert_eq!(status, StatusCode::OK);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn passkey_step_up_refreshes_recent_authentication_and_credential_metadata() {
    use base64::Engine;

    let harness = Harness::create("passkey-step-up", 1, 1).await;
    let mut authenticator = TestAuthenticator::new();
    let (status, challenge) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/register/start",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let challenge_text = challenge["challenge"].as_str().expect("challenge");
    let (_, client_data_json) = client_data("webauthn.create", challenge_text);
    let (status, registered) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/register/finish",
            Some(&harness.token_a),
            Some(serde_json::json!({
                "id": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&authenticator.credential_id),
                "transports": ["internal"],
                "attestationObject": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(authenticator.attestation_object()),
                "clientDataJSON": client_data_json,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{registered}");
    let passkey_id = registered["id"].as_str().expect("passkey id").to_owned();

    // Labels are account-owned metadata; there is no protected-object identifier.
    let (status, _, _) = harness
        .call(
            "PUT",
            &format!("/api/v1/auth/passkeys/{passkey_id}"),
            Some(&harness.token_a),
            Some(serde_json::json!({ "label": "YubiKey 5C" })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, keys) = harness
        .json("GET", "/api/v1/auth/passkeys", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys[0]["label"], "YubiKey 5C");
    assert!(keys[0]["createdAtMillis"].as_i64().is_some());
    assert!(keys[0].get("objectId").is_none());
    assert!(keys[0].get("credentialId").is_none());

    // Per ADR-0110, an aged interactive session still starts passkey registration
    // without a 5-minute step-up gate.
    sqlx::query(
        "UPDATE auth_session_family f SET created_at = now() - interval '10 minutes' \
         FROM auth_session s \
         WHERE s.family_id = f.id \
           AND s.account_id = (SELECT id FROM account WHERE public_id = $1) \
           AND s.state = 'active'",
    )
    .bind(harness.account_a.as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("age session");
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/register/start",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // Passkey step-up is a real assertion, not a self-asserted flag.
    let (status, challenge) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/step-up/start",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let challenge_text = challenge["challenge"].as_str().expect("challenge");
    let (client_data_raw, client_data_json) = client_data("webauthn.get", challenge_text);
    let auth_data = authenticator.auth_data_authenticate();
    let signature = authenticator.sign(&auth_data, &client_data_raw);
    let (account_uuid,): (sqlx::types::Uuid,) =
        sqlx::query_as("SELECT public_id FROM account WHERE display_name = 'Api Tester A'")
            .fetch_one(&harness.db.pool)
            .await
            .expect("account");
    let user_handle =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(account_uuid.as_bytes());
    let (status, stepped) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/step-up/finish",
            Some(&harness.token_a),
            Some(serde_json::json!({
                "id": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&authenticator.credential_id),
                "authenticatorData": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&auth_data),
                "signature": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&signature),
                "clientDataJSON": client_data_json,
                "userHandle": user_handle,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{stepped}");
    assert_eq!(stepped["userVerified"], true);
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/register/start",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, keys) = harness
        .json("GET", "/api/v1/auth/passkeys", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(keys[0]["signCount"], 1);
    assert!(keys[0]["lastUsedAtMillis"].as_i64().is_some());
    // The step-up ceremony cannot be replayed.
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/step-up/finish",
            Some(&harness.token_a),
            Some(serde_json::json!({
                "id": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&authenticator.credential_id),
                "authenticatorData": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&auth_data),
                "signature": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&signature),
                "clientDataJSON": client_data_json,
                "userHandle": user_handle,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    harness.cleanup().await;
}

#[tokio::test]
async fn auth_capabilities_report_configuration_and_bootstrap_state_publicly() {
    let harness = Harness::create("auth-capabilities", 1, 1).await;
    let (status, body) = harness
        .json("GET", "/api/v1/auth/capabilities", None, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["passkey"]["enabled"], true);
    assert_eq!(body["passkey"]["rpId"], "example.test");
    assert_eq!(body["passkey"]["origin"], "https://example.test");
    assert_eq!(body["passkey"]["protectedStorageWritable"], true);
    assert_eq!(body["magicLink"]["enabled"], false);
    assert_eq!(body["google"]["enabled"], false);
    assert_eq!(body["browserSessions"], true);
    assert_eq!(body["bootstrap"], "uninitialized");
    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn installation_bootstrap_is_one_time_and_resumable_only_without_a_sign_in_path() {
    use melodee_api::auth::AccountId;
    use melodee_api::store::bootstrap;
    use melodee_domain::reporting::Timestamp;

    let harness = Harness::create("bootstrap", 1, 1).await;
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let challenge = bootstrap::provision(
        &harness.db.pool,
        "Initial Administrator",
        now,
        30 * 60 * 1_000,
        false,
    )
    .await
    .expect("provision");
    assert!(!challenge.resumed);
    assert_eq!(
        bootstrap::state(&harness.db.pool).await.expect("state"),
        bootstrap::BootstrapState::Pending
    );

    // Native completion returns one bearer session and no cookies.
    let (status, headers, body) = harness
        .call(
            "POST",
            "/api/v1/auth/bootstrap",
            None,
            Some(json!({ "code": challenge.code })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get_all("set-cookie").iter().count(), 0);
    let session: Value = serde_json::from_slice(&body).expect("session");
    let token = session["token"].as_str().expect("token").to_owned();
    assert_eq!(session["accountId"], challenge.account_id);

    // The first administrator can administer the installation.
    for path in [
        "/api/v1/admin/jobs",
        "/api/v1/admin/storage/volumes",
        "/api/v1/admin/reports/catalog",
    ] {
        let (status, _) = harness.json("GET", path, Some(&token), None).await;
        assert_eq!(status, StatusCode::OK, "{path}");
    }

    // Exactly one completion per challenge and no silent re-initialization.
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/auth/bootstrap",
            None,
            Some(json!({ "code": challenge.code })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "bootstrap_complete");
    assert!(matches!(
        bootstrap::provision(&harness.db.pool, "Again", now, 60_000, false).await,
        Err(bootstrap::BootstrapError::AlreadyComplete)
    ));

    // A completed installation with no sign-in path can be resumed explicitly;
    // this is the interrupted-bootstrap recovery path.
    let resumed = bootstrap::provision(
        &harness.db.pool,
        "Initial Administrator",
        now,
        30 * 60 * 1_000,
        true,
    )
    .await
    .expect("resume");
    assert!(resumed.resumed);
    assert_ne!(resumed.code, challenge.code);
    // The previous challenge is replaced, not reused.
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/bootstrap",
            None,
            Some(json!({ "code": challenge.code })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/bootstrap",
            None,
            Some(json!({ "code": resumed.code })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // Once a verified path exists, re-opening is refused for good.
    let account = AccountId::from_public(
        PublicId::<kind::Account>::parse(&resumed.account_id).expect("account id"),
    );
    melodee_api::auth::magic_link::add_contact(
        &harness.db.pool,
        account,
        "admin@example.test",
        true,
        now,
    )
    .await
    .expect("verified contact");
    assert!(matches!(
        bootstrap::provision(&harness.db.pool, "Again", now, 60_000, true).await,
        Err(bootstrap::BootstrapError::AlreadyComplete)
    ));

    harness.cleanup().await;
}

#[tokio::test]
async fn browser_refresh_rotates_the_cookie_without_exposing_a_bearer() {
    let harness = Harness::create("auth-refresh-browser", 1, 1).await;
    let cookie = format!(
        "melodee_session={}; melodee_csrf=csrf-value",
        harness.token_a
    );
    let (status, headers, body) = harness
        .call(
            "POST",
            "/api/v1/auth/refresh",
            None,
            None,
            &[
                ("cookie", cookie.as_str()),
                ("origin", "http://127.0.0.1:3080"),
                ("x-csrf-token", "csrf-value"),
            ],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let rotated: Value = serde_json::from_slice(&body).expect("browser refresh");
    assert!(rotated.get("accessToken").is_none());
    assert!(rotated.get("token").is_none());
    assert!(rotated["sessionExpiresAtMillis"].as_u64().is_some());
    let set_cookies: Vec<String> = headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok().map(str::to_owned))
        .collect();
    let session_cookie = set_cookies
        .iter()
        .find(|value| value.starts_with("melodee_session="))
        .expect("rotated session cookie");
    assert!(session_cookie.contains("HttpOnly"));
    let rotated_pair = session_cookie.split(';').next().expect("pair").to_owned();
    assert_ne!(rotated_pair, format!("melodee_session={}", harness.token_a));
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/tracks",
            Some(&rotated_pair["melodee_session=".len()..]),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // A cookie-authenticated refresh requires both the origin and the CSRF
    // double-submit proof. The token is never accepted from the cookie alone.
    let other = Harness::create("auth-refresh-browser-origin", 1, 1).await;
    let other_cookie = format!("melodee_session={}; melodee_csrf=csrf-value", other.token_a);
    let (status, _) = other.json("POST", "/api/v1/auth/refresh", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "no body and no cookie");
    let (status, _, _) = other
        .call(
            "POST",
            "/api/v1/auth/refresh",
            None,
            None,
            &[
                ("cookie", other_cookie.as_str()),
                ("origin", "http://127.0.0.1:3080"),
            ],
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "a cookie refresh without X-CSRF-Token is refused"
    );
    let (status, _, _) = other
        .call(
            "POST",
            "/api/v1/auth/refresh",
            None,
            None,
            &[
                ("cookie", other_cookie.as_str()),
                ("origin", "http://127.0.0.1:3080"),
                ("x-csrf-token", "wrong-value"),
            ],
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "a mismatched CSRF token is refused"
    );
    let (status, _, _) = other
        .call(
            "POST",
            "/api/v1/auth/refresh",
            None,
            None,
            &[
                ("cookie", other_cookie.as_str()),
                ("origin", "https://evil.example"),
                ("x-csrf-token", "csrf-value"),
            ],
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    other.cleanup().await;
    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn authentication_boundary_responses_validate_against_published_schemas() {
    use base64::Engine;
    use futures_util::future::ready;
    use melodee_api::auth::AccountId;
    use melodee_api::auth::magic_link;
    use melodee_api::store::bootstrap;
    use std::sync::{Arc, Mutex};

    let captured: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&captured);
    let delivery: magic_link::MagicLinkDelivery =
        Arc::new(move |email, token, _purpose, _expires| {
            sink.lock().expect("sink").push((email, token));
            Box::pin(ready(Ok(())))
        });
    let harness = Harness::create_with_delivery("auth-contract", 1, 1, Some(delivery)).await;
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    magic_link::add_contact(
        &harness.db.pool,
        AccountId::from_public(harness.account_a),
        "boundary@example.test",
        true,
        now,
    )
    .await
    .expect("verified contact");

    let request_link = || async {
        let response = harness
            .json(
                "POST",
                "/api/v1/auth/magic-links",
                None,
                Some(json!({ "email": "boundary@example.test" })),
            )
            .await;
        // Delivery is off the request path.
        for _ in 0..300 {
            if !captured.lock().expect("sink").is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        response
    };

    // Browser magic-link sign-in: cookie-only session.
    let (status, _) = request_link().await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let link = captured.lock().expect("sink").pop().expect("link").1;
    let (status, headers, bytes) = harness
        .call(
            "POST",
            "/api/v1/auth/magic-links/confirm",
            None,
            Some(json!({ "token": link })),
            &[("origin", "http://127.0.0.1:3080")],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let body: Value = serde_json::from_slice(&bytes).expect("browser session");
    validate_against_published(
        &document,
        "/api/v1/auth/magic-links/confirm",
        "post",
        200,
        &body,
    )
    .unwrap_or_else(|errors| panic!("browser session schema: {errors:?}\n{body}"));
    let set_cookies: Vec<String> = headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok().map(str::to_owned))
        .collect();
    let pairs: Vec<&str> = set_cookies
        .iter()
        .filter_map(|value| value.split(';').next())
        .collect();
    let cookie_header = pairs.join("; ");
    let csrf = pairs
        .iter()
        .find_map(|pair| pair.strip_prefix("melodee_csrf="))
        .expect("csrf cookie")
        .to_owned();

    // Browser refresh: rotated cookies, no JSON bearer. The API requires the
    // double-submit CSRF proof for cookie-authenticated refresh.
    let (status, _, bytes) = harness
        .call(
            "POST",
            "/api/v1/auth/refresh",
            None,
            None,
            &[
                ("cookie", cookie_header.as_str()),
                ("origin", "http://127.0.0.1:3080"),
                ("x-csrf-token", csrf.as_str()),
            ],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let body: Value = serde_json::from_slice(&bytes).expect("browser refresh");
    validate_against_published(&document, "/api/v1/auth/refresh", "post", 200, &body)
        .unwrap_or_else(|errors| panic!("browser refresh schema: {errors:?}\n{body}"));

    // Native magic-link sign-in then native refresh.
    let (status, _) = request_link().await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let link = captured.lock().expect("sink").pop().expect("link").1;
    let (status, _, bytes) = harness
        .call(
            "POST",
            "/api/v1/auth/magic-links/confirm",
            None,
            Some(json!({ "token": link })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let body: Value = serde_json::from_slice(&bytes).expect("native session");
    validate_against_published(
        &document,
        "/api/v1/auth/magic-links/confirm",
        "post",
        200,
        &body,
    )
    .unwrap_or_else(|errors| panic!("native session schema: {errors:?}\n{body}"));
    let native_token = body["token"].as_str().expect("token").to_owned();
    let (status, _, bytes) = harness
        .call(
            "POST",
            "/api/v1/auth/refresh",
            None,
            Some(json!({ "refreshToken": native_token })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let body: Value = serde_json::from_slice(&bytes).expect("native refresh");
    validate_against_published(&document, "/api/v1/auth/refresh", "post", 200, &body)
        .unwrap_or_else(|errors| panic!("native refresh schema: {errors:?}\n{body}"));

    // Public capability discovery.
    let (status, body) = harness
        .json("GET", "/api/v1/auth/capabilities", None, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    validate_against_published(&document, "/api/v1/auth/capabilities", "get", 200, &body)
        .unwrap_or_else(|errors| panic!("capabilities schema: {errors:?}\n{body}"));

    // Passkey enrollment, list, label and step-up.
    let mut authenticator = TestAuthenticator::new();
    let (status, challenge) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/register/start",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    validate_against_published(
        &document,
        "/api/v1/auth/passkeys/register/start",
        "post",
        200,
        &challenge,
    )
    .unwrap_or_else(|errors| panic!("registration challenge schema: {errors:?}"));
    let challenge_text = challenge["challenge"].as_str().expect("challenge");
    let (_, client_data_json) = client_data("webauthn.create", challenge_text);
    let (status, registered) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/register/finish",
            Some(&harness.token_a),
            Some(serde_json::json!({
                "id": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&authenticator.credential_id),
                "transports": ["internal"],
                "attestationObject": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(authenticator.attestation_object()),
                "clientDataJSON": client_data_json,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{registered}");
    validate_against_published(
        &document,
        "/api/v1/auth/passkeys/register/finish",
        "post",
        200,
        &registered,
    )
    .unwrap_or_else(|errors| panic!("registration result schema: {errors:?}"));
    let passkey_id = registered["id"].as_str().expect("id").to_owned();
    let (status, keys) = harness
        .json("GET", "/api/v1/auth/passkeys", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    validate_against_published(&document, "/api/v1/auth/passkeys", "get", 200, &keys)
        .unwrap_or_else(|errors| panic!("passkey list schema: {errors:?}"));
    let (status, _, _) = harness
        .call(
            "PUT",
            &format!("/api/v1/auth/passkeys/{passkey_id}"),
            Some(&harness.token_a),
            Some(serde_json::json!({ "label": "Boundary Key" })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, challenge) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/step-up/start",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    validate_against_published(
        &document,
        "/api/v1/auth/passkeys/step-up/start",
        "post",
        200,
        &challenge,
    )
    .unwrap_or_else(|errors| panic!("step-up challenge schema: {errors:?}"));
    let challenge_text = challenge["challenge"].as_str().expect("challenge");
    let (client_data_raw, client_data_json) = client_data("webauthn.get", challenge_text);
    let auth_data = authenticator.auth_data_authenticate();
    let signature = authenticator.sign(&auth_data, &client_data_raw);
    let (account_uuid,): (sqlx::types::Uuid,) =
        sqlx::query_as("SELECT public_id FROM account WHERE display_name = 'Api Tester A'")
            .fetch_one(&harness.db.pool)
            .await
            .expect("account");
    let user_handle =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(account_uuid.as_bytes());
    let (status, stepped) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/step-up/finish",
            Some(&harness.token_a),
            Some(serde_json::json!({
                "id": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&authenticator.credential_id),
                "authenticatorData": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&auth_data),
                "signature": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&signature),
                "clientDataJSON": client_data_json,
                "userHandle": user_handle,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{stepped}");
    validate_against_published(
        &document,
        "/api/v1/auth/passkeys/step-up/finish",
        "post",
        200,
        &stepped,
    )
    .unwrap_or_else(|errors| panic!("step-up result schema: {errors:?}"));

    // Installation bootstrap completion.
    let challenge = bootstrap::provision(
        &harness.db.pool,
        "Contract Administrator",
        now,
        30 * 60 * 1_000,
        false,
    )
    .await
    .expect("provision");
    let (status, _, bytes) = harness
        .call(
            "POST",
            "/api/v1/auth/bootstrap",
            None,
            Some(json!({ "code": challenge.code })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let body: Value = serde_json::from_slice(&bytes).expect("bootstrap session");
    validate_against_published(&document, "/api/v1/auth/bootstrap", "post", 200, &body)
        .unwrap_or_else(|errors| panic!("bootstrap schema: {errors:?}\n{body}"));

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn administrative_accounts_manage_lifecycle_capabilities_and_sessions() {
    use melodee_api::store::operations;

    let harness = Harness::create("admin-accounts", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_accounts",
        "test",
    )
    .await
    .expect("capability");

    let (status, page) = harness
        .json(
            "GET",
            "/api/v1/admin/accounts?q=Api&limit=10",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let items = page["items"].as_array().expect("items");
    assert!(items.len() >= 2);
    let first = &items[0];
    assert!(first["id"].as_str().is_some());
    assert!(first.get("mountPath").is_none());
    assert!(first.get("token").is_none());
    assert!(first.get("email").is_none());

    let account_b = items
        .iter()
        .find(|item| item["displayName"] == "Api Tester B")
        .and_then(|item| item["id"].as_str())
        .expect("account b")
        .to_owned();
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/accounts/{account_b}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["status"], "active");
    assert_eq!(detail["displayName"], "Api Tester B");

    // Administrators cannot change their own status (lockout guard).
    let account_a = harness.account_a.to_hyphenated();
    let (status, error) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/accounts/{account_a}/status"),
            Some(&harness.token_a),
            Some(json!({ "status": "disabled" })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "cannot_change_own_status");

    // A scoped automation credential exists before disablement.
    let (status, issued) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_b),
            Some(json!({
                "name": "lifecycle",
                "purpose": "test",
                "expiresAtMillis": Timestamp::from_millis(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .expect("clock")
                        .as_millis()
                        .try_into()
                        .unwrap_or(u64::MAX)
                        + 3_600_000,
                )
                .as_millis(),
                "scopes": ["catalog.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    let script_token = issued["token"].as_str().expect("token").to_owned();
    let (status, _) = harness
        .json("GET", "/api/v1/tracks", Some(&script_token), None)
        .await;
    assert_eq!(status, StatusCode::OK);

    // Capability grant/revoke is idempotent and validated.
    let (status, _, _) = harness
        .call(
            "PUT",
            &format!("/api/v1/admin/accounts/{account_b}/capabilities/admin_reports"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = harness
        .call(
            "PUT",
            &format!("/api/v1/admin/accounts/{account_b}/capabilities/admin_reports"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, bytes) = harness
        .call(
            "PUT",
            &format!("/api/v1/admin/accounts/{account_b}/capabilities/root"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    let error: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_capability");

    // Disabling revokes sessions and immediately rejects automation credentials.
    let (status, disabled) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/accounts/{account_b}/status"),
            Some(&harness.token_a),
            Some(json!({ "status": "disabled" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{disabled}");
    assert_eq!(disabled["status"], "disabled");
    let (status, _) = harness
        .json("GET", "/api/v1/tracks", Some(&harness.token_b), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = harness
        .json("GET", "/api/v1/tracks", Some(&script_token), None)
        .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "a disabled account's automation credential must stop working"
    );
    let (status, error) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/accounts/{account_b}/capabilities/admin_reports"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{error}");

    // Re-enabling restores administration but not the revoked sessions.
    let (status, enabled) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/accounts/{account_b}/status"),
            Some(&harness.token_a),
            Some(json!({ "status": "active" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{enabled}");
    assert_eq!(enabled["status"], "active");
    let (status, _) = harness
        .json("GET", "/api/v1/tracks", Some(&harness.token_b), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, revoked) = harness
        .json(
            "DELETE",
            &format!("/api/v1/admin/accounts/{account_b}/sessions"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{revoked}");
    assert!(revoked["revoked"].as_u64().is_some());

    // The last account administrator cannot revoke their own administration.
    let (status, error) = harness
        .json(
            "DELETE",
            &format!("/api/v1/admin/accounts/{account_a}/capabilities/admin_accounts"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "last_account_administrator");

    // A session without the capability is refused (a fresh session is needed
    // because disabling the account revoked the original one).
    let fresh = melodee_api::auth::durable::issue(
        &harness.db.pool,
        melodee_api::auth::AccountId::from_public(
            PublicId::<kind::Account>::parse(&account_b).expect("account id"),
        ),
        "test",
        Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_millis()
                .try_into()
                .unwrap_or(u64::MAX),
        ),
        3_600_000,
        86_400_000,
    )
    .await
    .expect("fresh session");
    let (status, error) = harness
        .json(
            "GET",
            "/api/v1/admin/accounts",
            Some(fresh.token.expose()),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{error}");

    harness.cleanup().await;
}

const GOOGLE_TEST_JWKS: &str = r#"{"keys":[{"kty":"RSA","kid":"test-key","use":"sig","alg":"RS256","n":"t0levdTA-xV-aIKqkMji_JHOVnP76w9tPbNdt5wUVsIeRbwHaX0GMcdzU4NwdJWAWXDP8HsjNeX3SEyLmGMfBPQgChf6IWftcBVfgc4ALiC0z8WFaU65fTGOILn7WVHvqXPGfLRgGhaczDdQ0Xo7TnDZriA8k1_bRMlh0W7ETU_4topvIeGgB78vyvDPBvj9ZyrLw6-abdyPRvBzJssIwdP0g9MDaw1m-fgNIHHhJtsO0lTPd2I8Fs7DzX2kPCPtRii-h5CU6IlNlG3HbYhk1IBcsFc5yPDfIRdWZKr-RYqe4F1Vj0OLoywuKJeplAgbO6HwUy9JjJ5NMG05I2c76w","e":"AQAB"}]}"#;

const GOOGLE_TEST_TOKEN: &str = "eyJhbGciOiJSUzI1NiIsImtpZCI6InRlc3Qta2V5IiwidHlwIjoiSldUIn0.eyJpc3MiOiJodHRwczovL2FjY291bnRzLmdvb2dsZS5jb20iLCJhdWQiOiJ0ZXN0LWNsaWVudCIsInN1YiI6Imdvb2dsZS1zdWJqZWN0LTEiLCJleHAiOjQxMDI0NDQ4MDAsImlhdCI6MTcwMDAwMDAwMCwibm9uY2UiOiJ0ZXN0LW5vbmNlLTEyMyJ9.JACzOA3bjOua8j4gj-VAIbY9VXguxZoZfvb_kYgHE4U-FOBlv1fcF22bXzYGNaxjPqzXX4o4YPm_QSBvSrgmWFpzSjwKUAXsqtwvGetoV3RNvyWfhUpMDus9oO5KI0xzN7br7ZYmf1JzMsf3yXywri8Qw7WFF6Avz39IKR0jyDGeuU5nNbL2Ip2JFCZmdp1tGNzjopHgZtOHdI5cPt_h-rRxViMs9eFccc7S1Y3ToQckj9XU-4wC4PQqRwZ_2uK0g3JM8v-E-izQk4P3EE_PHpPyPX9eWTWJ3kjFU5gqxSwlUbvnhA3UGInHj9AWmU6hmpYn0tO926IPoGJpCS3liw";

async fn google_jwks_server() -> String {
    let app = Router::new().route("/certs", axum::routing::get(|| async { GOOGLE_TEST_JWKS }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener");
    let address = listener.local_addr().expect("address");
    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("serve");
    });
    format!("http://{address}/certs")
}

async fn insert_google_sign_in_nonce(harness: &Harness, nonce: &str) {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(nonce.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(hex, "{byte:02x}");
    }
    sqlx::query(
        "INSERT INTO auth_google_sign_in_nonce (public_id, nonce_digest, created_at, expires_at) \
         VALUES (gen_random_uuid(), $1, now(), now() + interval '5 minutes') \
         ON CONFLICT (nonce_digest) DO NOTHING",
    )
    .bind(&hex)
    .execute(&harness.db.pool)
    .await
    .expect("nonce");
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn native_google_sign_in_validates_nonce_identity_and_account_state() {
    let harness = Harness::create_with_google(
        "google-native",
        1,
        1,
        melodee_api::config::GoogleSettings {
            client_id: "test-client".to_owned(),
            issuer: "https://accounts.google.com".to_owned(),
            jwks_url: google_jwks_server().await,
            client_secret: None,
            redirect_uri: None,
            auth_url: "https://accounts.google.com/o/oauth2/v2/auth".to_owned(),
            token_url: "https://oauth2.googleapis.com/token".to_owned(),
        },
    )
    .await;
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    melodee_api::auth::linking::link_verified(
        &harness.db.pool,
        melodee_api::auth::AccountId::from_public(harness.account_a),
        "google",
        "https://accounts.google.com",
        "google-subject-1",
        now,
    )
    .await
    .expect("link");

    // The public nonce endpoint issues a bounded one-time nonce.
    let (status, issued) = harness
        .json("POST", "/api/v1/auth/google/sign-in/nonce", None, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{issued}");
    validate_against_published(
        &document,
        "/api/v1/auth/google/sign-in/nonce",
        "post",
        200,
        &issued,
    )
    .unwrap_or_else(|errors| panic!("nonce schema: {errors:?}"));

    // A valid token whose nonce was never issued is refused.
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/auth/google/sign-in/token",
            None,
            Some(json!({ "idToken": GOOGLE_TEST_TOKEN })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{error}");

    // Issue the matching nonce, then exchange the verified token.
    insert_google_sign_in_nonce(&harness, "test-nonce-123").await;
    let (status, _, bytes) = harness
        .call(
            "POST",
            "/api/v1/auth/google/sign-in/token",
            None,
            Some(json!({ "idToken": GOOGLE_TEST_TOKEN })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let body: Value = serde_json::from_slice(&bytes).expect("session");
    validate_against_published(
        &document,
        "/api/v1/auth/google/sign-in/token",
        "post",
        200,
        &body,
    )
    .unwrap_or_else(|errors| panic!("sign-in schema: {errors:?}"));
    let token = body["token"].as_str().expect("token").to_owned();
    let (status, _) = harness
        .json("GET", "/api/v1/tracks", Some(&token), None)
        .await;
    assert_eq!(status, StatusCode::OK);

    // The nonce is consumed: replaying the same token cannot sign in again.
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/google/sign-in/token",
            None,
            Some(json!({ "idToken": GOOGLE_TEST_TOKEN })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // A disabled account cannot exchange a valid token for a session.
    insert_google_sign_in_nonce(&harness, "test-nonce-123").await;
    sqlx::query("UPDATE account SET status = 'disabled' WHERE public_id = $1")
        .bind(harness.account_a.as_uuid())
        .execute(&harness.db.pool)
        .await
        .expect("disable");
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/google/sign-in/token",
            None,
            Some(json!({ "idToken": GOOGLE_TEST_TOKEN })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    sqlx::query("UPDATE account SET status = 'active' WHERE public_id = $1")
        .bind(harness.account_a.as_uuid())
        .execute(&harness.db.pool)
        .await
        .expect("enable");

    // An unlinked provider identity never creates or joins an account.
    insert_google_sign_in_nonce(&harness, "test-nonce-123").await;
    sqlx::query("UPDATE auth_external_identity SET unlinked_at = now()")
        .execute(&harness.db.pool)
        .await
        .expect("unlink");
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/auth/google/sign-in/token",
            None,
            Some(json!({ "idToken": GOOGLE_TEST_TOKEN })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{error}");
    let accounts: i64 = sqlx::query_scalar("SELECT count(*) FROM account")
        .fetch_one(&harness.db.pool)
        .await
        .expect("accounts");
    assert_eq!(accounts, 2, "no account was created by provider sign-in");

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn listener_state_keeps_favorite_rating_dislike_and_genre_exclusions_separate() {
    use melodee_api::store::operations;

    let harness = Harness::create("listener-state", 1, 1).await;
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    let track = harness.track_ids[0].to_hyphenated();

    // Facts start absent, not synthesized from one another.
    let (status, state) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{state}");
    assert_eq!(state["favorite"], false);
    assert!(state["rating"].is_null());
    assert_eq!(state["disliked"], false);
    validate_against_published(
        &document,
        "/api/v1/tracks/{track_id}/listener-state",
        "get",
        200,
        &state,
    )
    .unwrap_or_else(|errors| panic!("listener state schema: {errors:?}"));

    // Favorite and rating coexist as independent facts.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{track}/favorite"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{track}/rating"),
            Some(&harness.token_a),
            Some(json!({ "rating": 5 })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, error) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{track}/rating"),
            Some(&harness.token_a),
            Some(json!({ "rating": 0 })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_rating");
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{track}/dislike"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, state) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(state["favorite"], true);
    assert_eq!(state["rating"], 5);
    assert_eq!(state["disliked"], true);

    // Another account sees its own state.
    let (_, other) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track}/listener-state"),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(other["favorite"], false);
    assert!(other["rating"].is_null());

    // The genre registry is closed, versioned and complete.
    let (status, registry) = harness
        .json("GET", "/api/v1/genres", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(registry["registryVersion"], 1);
    validate_against_published(&document, "/api/v1/genres", "get", 200, &registry)
        .unwrap_or_else(|errors| panic!("genre registry schema: {errors:?}"));
    let items = registry["items"].as_array().expect("items");
    assert_eq!(items.len(), 129);
    let christmas = items
        .iter()
        .find(|genre| genre["name"] == "Christmas")
        .expect("christmas");
    assert_eq!(christmas["extension"], true);
    let christmas_id = christmas["id"].as_str().expect("genre id").to_owned();

    // Preferences round-trip; excluded genre ids are validated.
    let (status, preferences) = harness
        .json(
            "PUT",
            "/api/v1/auth/preferences",
            Some(&harness.token_a),
            Some(json!({
                "autoplayEnabled": true,
                "preferLossless": true,
                "scrobbleEnabled": false,
                "excludedGenreIds": [christmas_id],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{preferences}");
    assert_eq!(preferences["preferLossless"], true);
    assert_eq!(preferences["excludedGenreIds"][0], christmas_id);
    validate_against_published(
        &document,
        "/api/v1/auth/preferences",
        "put",
        200,
        &preferences,
    )
    .unwrap_or_else(|errors| panic!("preferences schema: {errors:?}"));
    let (status, error) = harness
        .json(
            "PUT",
            "/api/v1/auth/preferences",
            Some(&harness.token_a),
            Some(json!({
                "autoplayEnabled": true,
                "preferLossless": false,
                "scrobbleEnabled": true,
                "excludedGenreIds": ["00000000-0000-4000-8000-000000000000"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{error}");

    // Editorial genre assignment uses the canonical registry only.
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("capability");
    let (status, assigned) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/tracks/{track}/genres"),
            Some(&harness.token_a),
            Some(json!({ "genres": ["Rock", "Christmas"] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{assigned}");
    assert_eq!(assigned, json!(["Rock", "Christmas"]));
    let (status, error) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/tracks/{track}/genres"),
            Some(&harness.token_a),
            Some(json!({ "genres": ["Melodee Scrapecore"] })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
    assert_eq!(error["error"]["code"], "invalid_genres");
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["genres"], json!(["Rock", "Christmas"]));

    // Automatic selection honours the dislike and the excluded genre, while
    // explicit search/detail/playback remain unaffected.
    let (status, page) = harness
        .json(
            "GET",
            "/api/v1/playback/autoplay?limit=10&seed=test",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    validate_against_published(&document, "/api/v1/playback/autoplay", "get", 200, &page)
        .unwrap_or_else(|errors| panic!("autoplay schema: {errors:?}"));
    assert_eq!(page["policy"]["excludesDisliked"], true);
    assert_eq!(page["policy"]["affectsExplicitPlayback"], false);
    assert_eq!(
        page["items"].as_array().expect("items").len(),
        0,
        "the only Track is disliked and carries an excluded genre"
    );
    let (status, _) = harness
        .json("GET", "/api/v1/search?q=Api", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/api/v1/tracks/{track}/stream"),
            Some(&harness.token_a),
            None,
            &[("range", "bytes=0-99")],
        )
        .await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);

    // Removing the dislike and the exclusion restores candidates.
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/tracks/{track}/dislike"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = harness
        .json(
            "PUT",
            "/api/v1/auth/preferences",
            Some(&harness.token_a),
            Some(json!({
                "autoplayEnabled": true,
                "preferLossless": false,
                "scrobbleEnabled": true,
                "excludedGenreIds": [],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, page) = harness
        .json(
            "GET",
            "/api/v1/playback/autoplay?limit=10",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["items"].as_array().expect("items").len(), 1);
    assert_eq!(page["items"][0]["favorite"], true);

    // Disabling autoplay returns an empty, explicit selection.
    let (status, _) = harness
        .json(
            "PUT",
            "/api/v1/auth/preferences",
            Some(&harness.token_a),
            Some(json!({
                "autoplayEnabled": false,
                "preferLossless": false,
                "scrobbleEnabled": true,
                "excludedGenreIds": [],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, page) = harness
        .json(
            "GET",
            "/api/v1/playback/autoplay?limit=10",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["policy"]["enabled"], false);
    assert_eq!(page["items"].as_array().expect("items").len(), 0);

    // Ratings clear independently and do not remove the favorite.
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/tracks/{track}/rating"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, state) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert!(state["rating"].is_null());
    assert_eq!(state["favorite"], true);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn mql_validates_types_with_positions_and_executes_parameterized_queries() {
    use melodee_api::store::operations;

    let harness = Harness::create("mql", 1, 3).await;
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");

    // The registry is versioned and typed.
    let (status, registry) = harness
        .json("GET", "/api/v1/mql/fields", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(registry["version"], "mql/1");
    let fields = registry["fields"].as_array().expect("fields");
    assert_eq!(fields.len(), 23);
    for name in [
        "artist.preference.favorite",
        "artist.preference.rating",
        "release.preference.favorite",
        "release.preference.rating",
    ] {
        assert!(fields.iter().any(|field| field["name"] == name), "{name}");
    }
    assert!(
        fields
            .iter()
            .any(|field| field["name"] == "preference.rating")
    );
    assert!(fields.iter().any(|field| {
        field["name"] == "community.has_rating"
            && field["scope"] == "community"
            && field["sortable"] == false
    }));
    validate_against_published(&document, "/api/v1/mql/fields", "get", 200, &registry)
        .unwrap_or_else(|errors| panic!("registry schema: {errors:?}"));

    // Validation reports stable codes and byte positions without executing.
    let (status, valid) = harness
        .json(
            "POST",
            "/api/v1/mql/validate",
            Some(&harness.token_a),
            Some(json!({ "query": "track.title contains 'Api' and preference.rating >= 4" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(valid["valid"], true);
    assert!(valid["nodeCount"].as_u64().is_some());
    let (status, invalid) = harness
        .json(
            "POST",
            "/api/v1/mql/validate",
            Some(&harness.token_a),
            Some(json!({ "query": "track.title = 5" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(invalid["valid"], false);
    assert_eq!(invalid["errors"][0]["code"], "type_mismatch");
    assert_eq!(invalid["errors"][0]["start"], 14);
    validate_against_published(&document, "/api/v1/mql/validate", "post", 200, &invalid)
        .unwrap_or_else(|errors| panic!("validation schema: {errors:?}"));

    // Execution rejects invalid MQL with positions in the error envelope.
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/mql/execute",
            Some(&harness.token_a),
            Some(json!({ "query": "unknown.field = 1" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_mql");
    assert_eq!(error["error"]["fields"][0]["code"], "unknown_field");

    let execute = |query: &str, limit: Option<u32>, cursor: Option<&str>| {
        let body = json!({
            "query": query,
            "limit": limit,
            "cursor": cursor,
        });
        harness.json(
            "POST",
            "/api/v1/mql/execute",
            Some(&harness.token_a),
            Some(body),
        )
    };

    // Strings, artist participation and history.
    let (status, page) = execute("track.title contains 'Api'", None, None).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["items"].as_array().expect("items").len(), 3);
    validate_against_published(&document, "/api/v1/mql/execute", "post", 200, &page)
        .unwrap_or_else(|errors| panic!("execution schema: {errors:?}"));
    let (status, page) = execute("artist.name = 'Api Artist'", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["items"].as_array().expect("items").len(), 3);
    let (status, page) = execute(
        "history.play_count = 0 and quality.eligible is not null",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");

    // The account identity is server-injected: B has no state of its own.
    let (status, _) = harness
        .json(
            "PUT",
            &format!(
                "/api/v1/tracks/{}/favorite",
                harness.track_ids[0].to_hyphenated()
            ),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = harness
        .json(
            "PUT",
            &format!(
                "/api/v1/tracks/{}/rating",
                harness.track_ids[0].to_hyphenated()
            ),
            Some(&harness.token_a),
            Some(json!({ "rating": 5 })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, page) = execute(
        "preference.favorite = true and preference.rating >= 4",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["items"].as_array().expect("items").len(), 1);
    let (status, page) = harness
        .json(
            "POST",
            "/api/v1/mql/execute",
            Some(&harness.token_b),
            Some(json!({ "query": "preference.favorite = true" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        page["items"].as_array().expect("items").len(),
        0,
        "another account must not observe account A's favorites"
    );
    // Null semantics: unrated rows are unknown, not a match.
    let (status, page) = harness
        .json(
            "POST",
            "/api/v1/mql/execute",
            Some(&harness.token_b),
            Some(json!({ "query": "preference.rating is null" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["items"].as_array().expect("items").len(), 3);

    // Genres use the closed canonical registry.
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("capability");
    let (status, _) = harness
        .json(
            "PUT",
            &format!(
                "/api/v1/admin/tracks/{}/genres",
                harness.track_ids[1].to_hyphenated()
            ),
            Some(&harness.token_a),
            Some(json!({ "genres": ["Rock"] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, page) = execute("genre.name = 'Rock'", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["items"].as_array().expect("items").len(), 1);
    assert_eq!(page["items"][0]["id"], harness.track_ids[1].to_hyphenated());

    // A quoted literal cannot become SQL.
    let (status, page) = execute("track.title = \"' OR 1=1 --\"", None, None).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["items"].as_array().expect("items").len(), 0);
    let (status, page) = execute("track.title contains '%'", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        page["items"].as_array().expect("items").len(),
        0,
        "a percent sign is a literal, not a wildcard"
    );

    // Deterministic keyset pagination with no duplicates or omissions.
    let (status, first) = execute("track.title contains 'Api'", Some(1), None).await;
    assert_eq!(status, StatusCode::OK);
    let first_item = first["items"][0]["id"].as_str().expect("id").to_owned();
    let cursor = first["nextCursor"].as_str().expect("cursor").to_owned();
    let (status, second) = execute("track.title contains 'Api'", Some(1), Some(&cursor)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second["items"].as_array().expect("items").len(), 1);
    assert_ne!(second["items"][0]["id"], first_item.as_str());
    let (status, error) =
        execute("track.title contains 'Api'", Some(1), Some("not-a-cursor")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_cursor");
    let (status, _) = execute("track.title contains 'Api'", Some(101), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Bounded complexity is rejected, not executed.
    let complex = (0..60)
        .map(|index| format!("track.title = 'title {index}'"))
        .collect::<Vec<_>>()
        .join(" or ");
    let (status, error) = execute(&complex, None, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_mql");
    assert!(
        error["error"]["fields"]
            .as_array()
            .expect("fields")
            .iter()
            .any(|field| field["code"] == "query_too_complex")
    );

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn playlists_support_entries_revisions_modes_import_export_and_merge() {
    use melodee_api::store::operations;

    let harness = Harness::create("playlists", 1, 3).await;
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    let first = harness.track_ids[0].to_hyphenated();
    let second = harness.track_ids[1].to_hyphenated();
    let third = harness.track_ids[2].to_hyphenated();

    // Static playlist.
    let (status, created) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            Some(&harness.token_a),
            Some(json!({
                "title": "Road Trip",
                "kind": "static",
                "description": "Ordered by mood",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    validate_against_published(&document, "/api/v1/playlists", "post", 201, &created)
        .unwrap_or_else(|errors| panic!("create schema: {errors:?}"));
    let playlist = created["id"].as_str().expect("id").to_owned();
    assert_eq!(created["revision"], 1);
    assert_eq!(created["kind"], "static");
    assert_eq!(created["visibility"], "private");

    // Append, insert at a position, and repeat the same Track intentionally.
    let (status, added) = harness
        .json(
            "POST",
            &format!("/api/v1/playlists/{playlist}/entries"),
            Some(&harness.token_a),
            Some(json!({ "revision": 1, "trackId": first })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    assert_eq!(added["revision"], 2);
    let (status, added) = harness
        .json(
            "POST",
            &format!("/api/v1/playlists/{playlist}/entries"),
            Some(&harness.token_a),
            Some(json!({ "revision": 2, "trackId": second, "position": 1 })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    let second_entry = added["entryId"].as_str().expect("entry").to_owned();
    let (status, added) = harness
        .json(
            "POST",
            &format!("/api/v1/playlists/{playlist}/entries"),
            Some(&harness.token_a),
            Some(json!({ "revision": 3, "trackId": first, "section": "Encore", "note": "second time" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    let repeated_entry = added["entryId"].as_str().expect("entry").to_owned();

    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{playlist}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    validate_against_published(
        &document,
        "/api/v1/playlists/{playlist_id}",
        "get",
        200,
        &detail,
    )
    .unwrap_or_else(|errors| panic!("detail schema: {errors:?}"));
    let entries = detail["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0]["trackId"], second);
    assert_eq!(entries[1]["trackId"], first);
    assert_eq!(entries[2]["trackId"], first);
    assert_ne!(entries[1]["id"], entries[2]["id"]);
    assert_eq!(entries[2]["section"], "Encore");
    assert_eq!(entries[2]["available"], true);
    assert_eq!(detail["revision"], 4);

    // Optional playlist artwork uses the revisioned artwork pipeline.
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("capability");
    let cover_source = std::env::temp_dir().join(format!(
        "melodee-playlist-cover-{}-{}.png",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    let generated = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=400x400:d=1,drawbox=x=0:y=0:w=200:h=200:color=gray:t=fill",
        ])
        .args(["-frames:v", "1"])
        .arg(&cover_source)
        .status()
        .expect("ffmpeg");
    assert!(generated.success());
    let cover = std::fs::read(&cover_source).expect("cover");
    let _ = std::fs::remove_file(&cover_source);
    let (status, _, body) = harness
        .call_raw(
            "POST",
            &format!("/api/v1/admin/artworks/playlist/{playlist}"),
            Some(&harness.token_a),
            "image/png",
            cover,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&body)
    );
    let (_, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{playlist}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert!(
        detail["artworkUrl"]
            .as_str()
            .is_some_and(|url| url.starts_with("/api/v1/artworks/") && url.ends_with("/500"))
    );

    // Bounds and stale revisions.
    let (status, error) = harness
        .json(
            "POST",
            &format!("/api/v1/playlists/{playlist}/entries"),
            Some(&harness.token_a),
            Some(json!({ "revision": 2, "trackId": third })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "revision_conflict");
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            Some(&harness.token_a),
            Some(json!({ "title": "Bad", "kind": "dynamic" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_mql");

    // Move the repeated occurrence to the front.
    let (status, moved) = harness
        .json(
            "PUT",
            &format!("/api/v1/playlists/{playlist}/entries/{repeated_entry}"),
            Some(&harness.token_a),
            Some(json!({ "revision": 4, "position": 1 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    assert_eq!(moved["revision"], 5);
    let (_, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{playlist}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    let entries = detail["entries"].as_array().expect("entries");
    assert_eq!(entries[0]["id"], repeated_entry);
    assert_eq!(entries[0]["position"], 1);
    assert_eq!(entries[1]["trackId"], second);
    assert_eq!(entries[2]["trackId"], first);

    // Full reorder must name every occurrence exactly once.
    let ids: Vec<String> = entries
        .iter()
        .map(|entry| entry["id"].as_str().expect("id").to_owned())
        .collect();
    let mut reversed = ids.clone();
    reversed.reverse();
    let (status, reordered) = harness
        .json(
            "PUT",
            &format!("/api/v1/playlists/{playlist}/order"),
            Some(&harness.token_a),
            Some(json!({ "revision": 5, "entryIds": reversed })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reordered}");
    let (status, error) = harness
        .json(
            "PUT",
            &format!("/api/v1/playlists/{playlist}/order"),
            Some(&harness.token_a),
            Some(json!({ "revision": 6, "entryIds": [ids[0]] })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_input");

    // Removing the inserted occurrence keeps the same Track available at the
    // other position and closes the numbering gap.
    let (status, removed) = harness
        .json(
            "DELETE",
            &format!("/api/v1/playlists/{playlist}/entries/{second_entry}?revision=6"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    let (_, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{playlist}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    let entries = detail["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 2);
    let positions: Vec<i64> = entries
        .iter()
        .map(|entry| entry["position"].as_i64().expect("position"))
        .collect();
    assert_eq!(positions, vec![1, 2]);

    // Export is a revision-bound snapshot.
    let revision = detail["revision"].as_i64().expect("revision");
    let (status, exported) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{playlist}/export?revision={revision}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{exported}");
    validate_against_published(
        &document,
        "/api/v1/playlists/{playlist_id}/export",
        "get",
        200,
        &exported,
    )
    .unwrap_or_else(|errors| panic!("export schema: {errors:?}"));
    assert_eq!(exported["schema"], "melodee-playlist/1");
    assert_eq!(exported["revision"], revision);
    assert_eq!(exported["entries"].as_array().expect("entries").len(), 2);
    let (status, error) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{playlist}/export?revision=1"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "revision_conflict");

    // Replace import with idempotent replay.
    let import_body = json!({
        "mode": "replace",
        "idempotencyKey": "replace-1",
        "playlistId": playlist,
        "revision": revision,
        "entries": [
            { "trackId": third, "section": "Set 1" },
            { "trackId": third, "section": "Set 2", "note": "encore" },
        ],
    });
    let (status, imported) = harness
        .json(
            "POST",
            "/api/v1/playlists/import",
            Some(&harness.token_a),
            Some(import_body.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{imported}");
    assert_eq!(imported["entriesWritten"], 2);
    assert_eq!(imported["replayed"], false);
    let (status, replay) = harness
        .json(
            "POST",
            "/api/v1/playlists/import",
            Some(&harness.token_a),
            Some(import_body),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{replay}");
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["revision"], imported["revision"]);
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/playlists/import",
            Some(&harness.token_a),
            Some(json!({
                "mode": "replace",
                "idempotencyKey": "replace-1",
                "playlistId": playlist,
                "revision": imported["revision"],
                "entries": [{ "trackId": first }],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_input");

    // Create import builds a new playlist atomically with stable entry ids.
    let (status, created_import) = harness
        .json(
            "POST",
            "/api/v1/playlists/import",
            Some(&harness.token_a),
            Some(json!({
                "mode": "create",
                "idempotencyKey": "concert-1",
                "playlist": {
                    "title": "Live at the Hall",
                    "kind": "concert",
                    "visibility": "public",
                    "concert": {
                        "artistId": harness.release_id.to_hyphenated(),
                        "date": "2026-05-01",
                        "venue": "The Hall",
                        "city": "Springfield"
                    }
                },
                "entries": [
                    { "trackId": first, "section": "Opening act" },
                    { "trackId": second, "section": "Encore", "note": "guest" },
                    { "trackId": second, "section": "Encore", "note": "reprise" }
                ],
            })),
        )
        .await;
    // An unknown headline Artist id is rejected instead of being silently dropped.
    assert_eq!(status, StatusCode::NOT_FOUND, "{created_import}");
    let (status, created_import) = harness
        .json(
            "POST",
            "/api/v1/playlists/import",
            Some(&harness.token_a),
            Some(json!({
                "mode": "create",
                "idempotencyKey": "concert-2",
                "playlist": {
                    "title": "Live at the Hall",
                    "kind": "concert",
                    "visibility": "public",
                    "concert": {
                        "date": "2026-05-01",
                        "venue": "The Hall",
                        "city": "Springfield"
                    }
                },
                "entries": [
                    { "trackId": first, "section": "Opening act" },
                    { "trackId": second, "section": "Encore", "note": "guest" },
                    { "trackId": second, "section": "Encore", "note": "reprise" }
                ],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created_import}");
    let concert = created_import["playlistId"]
        .as_str()
        .expect("playlist")
        .to_owned();
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{concert}"),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "public playlists are readable: {detail}"
    );
    assert_eq!(detail["kind"], "concert");
    assert_eq!(detail["concert"]["date"], "2026-05-01");
    assert_eq!(detail["visibility"], "public");
    assert_eq!(detail["owned"], false);
    let entries = detail["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[2]["note"], "reprise");

    // Dynamic playlist evaluation uses saved MQL and has no stored entries.
    let (status, dynamic) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            Some(&harness.token_a),
            Some(json!({
                "title": "All Api Artist",
                "kind": "dynamic",
                "mqlQuery": "artist.name = 'Api Artist'",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{dynamic}");
    let dynamic_id = dynamic["id"].as_str().expect("id").to_owned();
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{dynamic_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["entries"].as_array().expect("entries").len(), 0);
    assert_eq!(
        detail["evaluated"]["items"]
            .as_array()
            .expect("items")
            .len(),
        3
    );
    let (status, error) = harness
        .json(
            "POST",
            &format!("/api/v1/playlists/{dynamic_id}/entries"),
            Some(&harness.token_a),
            Some(json!({ "revision": 1, "trackId": first })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "invalid_state");

    // Ownership: another account cannot mutate or even see a private playlist.
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{playlist}"),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/playlists/{concert}"),
            Some(&harness.token_b),
            Some(json!({ "revision": 1, "title": "Hijacked" })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, page) = harness
        .json("GET", "/api/v1/playlists", Some(&harness.token_b), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let visible = page["items"].as_array().expect("items");
    assert!(visible.iter().all(|item| item["id"] != playlist.as_str()));
    assert!(visible.iter().any(|item| item["id"] == concert.as_str()));

    // Unavailable Tracks remain listed but marked unavailable.
    sqlx::query("UPDATE media_asset SET lifecycle_state = 'quarantined', quarantined_at = now()")
        .execute(&harness.db.pool)
        .await
        .expect("quarantine assets");
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{concert}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let entries = detail["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 3);
    assert!(entries.iter().all(|entry| entry["available"] == false));

    // A merge moves occurrences to the survivor; a split restores them.
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("capability");
    let (status, merge) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/tracks/{first}/merge"),
            Some(&harness.token_a),
            Some(json!({ "targetTrackId": third, "reason": "same recording" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{merge}");
    let (_, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{concert}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    let entries = detail["entries"].as_array().expect("entries");
    assert_eq!(
        entries[0]["trackId"], third,
        "merged occurrence follows canonical identity"
    );
    let merge_id = merge["mergeId"].as_str().expect("merge id").to_owned();
    let (status, split) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/merges/{merge_id}/split"),
            Some(&harness.token_a),
            Some(json!({ "reason": "wrong merge" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{split}");
    let (_, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{concert}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    let entries = detail["entries"].as_array().expect("entries");
    assert_eq!(entries[0]["trackId"], first);
    assert_eq!(entries[1]["trackId"], second);
    assert_eq!(entries[2]["trackId"], second);

    // Retire under a revision check; repeated delete is a conflict, not a 500.
    let current = detail["revision"].as_i64().expect("revision");
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/playlists/{concert}?revision={current}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/playlists/{concert}?revision={current}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn listening_history_and_charts_report_only_qualified_account_plays() {
    let harness = Harness::create("history", 40, 2).await;
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    let first = harness.track_ids[0].to_hyphenated();
    let second = harness.track_ids[1].to_hyphenated();
    // Fixed instants let the timezone bucket assertions be exact.
    let play_at_three = 1_768_446_000_000_i64; // 2026-01-15T03:00:00Z
    let play_at_four = 1_768_449_600_000_i64; // 2026-01-15T04:00:00Z
    let from = 1_767_225_600_000_i64; // 2026-01-01T00:00:00Z
    let to = 1_769_904_000_000_i64; // 2026-02-01T00:00:00Z

    let play = |event: &str, track: &str, played: u64, at: i64| {
        harness.json(
            "POST",
            "/api/v1/plays",
            Some(&harness.token_a),
            Some(json!({
                "eventId": event,
                "trackId": track,
                "playedMs": played,
                "completion": "completed",
                "occurredAtMillis": at,
            })),
        )
    };
    let (status, first_play) = play("history-1", &first, 30_000, play_at_three).await;
    assert_eq!(status, StatusCode::CREATED, "{first_play}");
    assert_eq!(first_play["qualification"], "qualified");
    assert_eq!(first_play["recorded"], true);
    let (status, replay) = play("history-1", &first, 30_000, play_at_three).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "an idempotent replay is not a new event"
    );
    assert_eq!(replay["recorded"], false, "duplicate delivery is one play");
    let (status, second_play) = play("history-2", &second, 40_000, play_at_four).await;
    assert_eq!(status, StatusCode::CREATED, "{second_play}");
    assert_eq!(second_play["qualification"], "qualified");
    // A skip below the policy is recorded but never reported as a play.
    let (status, skipped) = play("history-3", &first, 1_000, play_at_four).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(skipped["qualification"], "not_qualified");

    let (status, page) = harness
        .json(
            "GET",
            &format!("/api/v1/history?fromMillis={from}&toMillis={to}&limit=10"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    validate_against_published(&document, "/api/v1/history", "get", 200, &page)
        .unwrap_or_else(|errors| panic!("history schema: {errors:?}"));
    let items = page["items"].as_array().expect("items");
    assert_eq!(items.len(), 2, "only qualified plays are reported");
    assert_eq!(items[0]["trackId"], second);
    assert_eq!(items[0]["playedMillis"], 40_000);
    assert_eq!(items[1]["trackId"], first);
    assert!(page["nextCursor"].is_null());

    // Keyset pagination is stable and complete.
    let (status, first_page) = harness
        .json(
            "GET",
            &format!("/api/v1/history?fromMillis={from}&toMillis={to}&limit=1"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let cursor = first_page["nextCursor"]
        .as_str()
        .expect("cursor")
        .to_owned();
    let (status, second_page) = harness
        .json(
            "GET",
            &format!("/api/v1/history?fromMillis={from}&toMillis={to}&limit=1&cursor={cursor}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second_page["items"].as_array().expect("items").len(), 1);
    assert_eq!(second_page["items"][0]["trackId"], first);
    let (status, error) = harness
        .json(
            "GET",
            &format!("/api/v1/history?fromMillis={from}&toMillis={to}&cursor=bogus"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_cursor");

    // Recently played Tracks are distinct with their own counts.
    let (status, recent) = harness
        .json(
            "GET",
            "/api/v1/history/recent?limit=10",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{recent}");
    validate_against_published(&document, "/api/v1/history/recent", "get", 200, &recent)
        .unwrap_or_else(|errors| panic!("recent schema: {errors:?}"));
    let items = recent["items"].as_array().expect("items");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["trackId"], second);
    assert_eq!(items[0]["playCount"], 1);

    // Charts and totals, with local-day timezone bucketing.
    let (status, summary) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/stats/listening?fromMillis={from}&toMillis={to}&timezone=UTC&limit=10"
            ),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{summary}");
    validate_against_published(&document, "/api/v1/stats/listening", "get", 200, &summary)
        .unwrap_or_else(|errors| panic!("stats schema: {errors:?}"));
    assert_eq!(summary["timezone"], "UTC");
    assert_eq!(summary["totals"]["plays"], 2);
    assert_eq!(summary["totals"]["playedMillis"], 70_000);
    assert_eq!(summary["totals"]["distinctTracks"], 2);
    assert_eq!(summary["totals"]["distinctArtists"], 1);
    assert_eq!(summary["totals"]["distinctReleases"], 1);
    assert_eq!(summary["days"][0]["date"], "2026-01-15");
    assert_eq!(summary["topTracks"].as_array().expect("tracks").len(), 2);
    assert_eq!(summary["topTracks"][0]["plays"], 1);
    assert_eq!(summary["topArtists"][0]["name"], "Api Artist");
    assert_eq!(summary["topReleases"][0]["title"], "Api Album");

    // Instance-wide totals are not scoped to the requesting account: account B
    // has no plays, yet sees the two qualified plays account A recorded.
    let (status, catalog) = harness
        .json("GET", "/api/v1/stats/catalog", Some(&harness.token_b), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{catalog}");
    validate_against_published(&document, "/api/v1/stats/catalog", "get", 200, &catalog)
        .unwrap_or_else(|errors| panic!("catalog stats schema: {errors:?}"));
    assert_eq!(catalog["plays"], 2);
    assert_eq!(catalog["tracks"], 2);
    assert_eq!(catalog["releases"], 1);
    assert!(catalog["artists"].as_i64().unwrap_or(0) >= 1);
    assert!(catalog["totalDurationMs"].as_i64().unwrap_or(0) > 0);

    let (status, local) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/stats/listening?fromMillis={from}&toMillis={to}&timezone=America/Chicago"
            ),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(local["timezone"], "America/Chicago");
    assert_eq!(
        local["days"][0]["date"], "2026-01-14",
        "the same instants fall on the previous local day"
    );

    // Privacy: another account sees nothing.
    let (status, other) = harness
        .json(
            "GET",
            &format!("/api/v1/history?fromMillis={from}&toMillis={to}"),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(other["items"].as_array().expect("items").len(), 0);

    // Bounded ranges, limits and timezones.
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/history?fromMillis={to}&toMillis={from}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, error) = harness
        .json(
            "GET",
            "/api/v1/stats/listening?fromMillis=0&toMillis=400000000000",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "range_too_large");
    let (status, error) = harness
        .json(
            "GET",
            "/api/v1/stats/listening?timezone=Not/AZone",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_timezone");
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/history?limit=0",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn user_state_portability_previews_applies_and_round_trips() {
    use melodee_api::job_handlers::ImportStateHandler;
    use melodee_api::jobs_runtime;
    use melodee_domain::jobs::JobKind;

    let harness = Harness::create("portability", 1, 2).await;
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    let first = harness.track_ids[0].to_hyphenated();
    let second = harness.track_ids[1].to_hyphenated();

    // A pre-existing local fact that an import must not overwrite.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{first}/favorite"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{second}/rating"),
            Some(&harness.token_a),
            Some(json!({ "rating": 4 })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // Export the current state as a portable document.
    let (status, exported) = harness
        .json(
            "GET",
            "/api/v1/user-state/export",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{exported}");
    validate_against_published(
        &document,
        "/api/v1/user-state/export",
        "get",
        200,
        &exported,
    )
    .unwrap_or_else(|errors| panic!("export schema: {errors:?}"));
    assert_eq!(exported["document"]["schema"], "melodee-user-state/1");
    assert_eq!(
        exported["document"]["favorites"][0]["track"]["trackId"],
        first
    );
    assert_eq!(exported["document"]["ratings"][0]["rating"], 4);
    assert_eq!(exported["digest"].as_str().expect("digest").len(), 64);

    // A synthetic legacy export exercises every supported fact.
    let import_document = json!({
        "schema": "melodee-user-state/1",
        "source": {
            "namespace": "legacy-melodee",
            "instance": "instance-1",
            "exportedAtMillis": 1_700_000_000_000_i64,
        },
        "favorites": [
            { "track": { "trackId": first }, "favoritedAtMillis": 1_650_000_000_000_i64 },
            { "track": { "trackId": second }, "favoritedAtMillis": 1_650_000_000_000_i64 },
            { "track": { "legacyRef": "legacy-999", "title": "Lost Song", "artist": "Unknown" } }
        ],
        "ratings": [
            { "track": { "trackId": first }, "rating": 5, "ratedAtMillis": 1_650_000_000_000_i64 },
            { "track": { "trackId": second }, "rating": 1, "ratedAtMillis": 1_600_000_000_000_i64 },
            { "track": { "trackId": second }, "rating": 2 }
        ],
        "dislikes": [
            { "track": { "trackId": first }, "dislikedAtMillis": 1_650_000_000_000_i64 }
        ],
        "history": {
            "events": [
                {
                    "id": "legacy-event-1",
                    "track": { "trackId": first },
                    "occurredAtMillis": 1_768_446_000_000_i64,
                    "playedMs": 90_000,
                    "source": "legacy",
                    "qualification": "qualified"
                }
            ],
            "summaries": [
                {
                    "track": { "trackId": second },
                    "playCount": 42,
                    "playedMs": 1_234_000,
                    "lastPlayedAtMillis": 1_650_000_000_000_i64
                },
                {
                    "track": { "trackId": second },
                    "playCount": 7
                }
            ]
        },
        "playlists": [
            {
                "id": "legacy-list-1",
                "title": "Imported Set",
                "kind": "concert",
                "visibility": "private",
                "concert": { "date": "2026-05-01", "venue": "The Hall", "city": "Springfield" },
                "entries": [
                    { "track": { "trackId": first }, "section": "Opening act" },
                    { "track": { "trackId": first }, "section": "Encore", "note": "reprise" },
                    { "track": { "trackId": second }, "section": "Encore" }
                ]
            }
        ],
        "preferences": {
            "autoplayEnabled": true,
            "preferLossless": true,
            "scrobbleEnabled": false,
            "excludedGenres": ["Christmas"]
        }
    });
    let preview_body = json!({
        "document": import_document,
        "idempotencyKey": "legacy-import-1",
    });
    let (status, preview) = harness
        .json(
            "POST",
            "/api/v1/user-state/import/preview",
            Some(&harness.token_a),
            Some(preview_body.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{preview}");
    validate_against_published(
        &document,
        "/api/v1/user-state/import/preview",
        "post",
        201,
        &preview,
    )
    .unwrap_or_else(|errors| panic!("preview schema: {errors:?}"));
    let plan_id = preview["plan"]["id"].as_str().expect("plan id").to_owned();
    let plan_revision = preview["plan"]["planRevision"].as_i64().expect("revision");
    assert!(preview["plan"]["itemCount"].as_i64().expect("items") >= 11);
    assert!(
        preview["unresolved"]
            .as_array()
            .expect("unresolved")
            .iter()
            .any(|item| item["sourceRef"] == "legacy-999")
    );
    assert!(
        preview["conflicts"]
            .as_array()
            .expect("conflicts")
            .iter()
            .any(|item| item["kind"] == "rating")
    );

    // The same key and document replay the same plan; a different document is refused.
    let (status, replay) = harness
        .json(
            "POST",
            "/api/v1/user-state/import/preview",
            Some(&harness.token_a),
            Some(preview_body),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{replay}");
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["plan"]["id"], plan_id);
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/user-state/import/preview",
            Some(&harness.token_a),
            Some(json!({
                "document": {
                    "schema": "melodee-user-state/1",
                    "source": { "namespace": "legacy-melodee", "instance": "instance-1", "exportedAtMillis": 1 },
                    "favorites": [{ "track": { "trackId": first } }]
                },
                "idempotencyKey": "legacy-import-1",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_import");

    // Another account cannot see the plan.
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/user-state/imports/{plan_id}"),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A stale revision is refused before any batch runs.
    let (status, error) = harness
        .json(
            "POST",
            &format!("/api/v1/user-state/imports/{plan_id}/apply"),
            Some(&harness.token_a),
            Some(json!({ "planRevision": plan_revision - 1 })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "revision_conflict");

    // Bounded, resumable batches.
    let mut revision = plan_revision;
    let mut total_applied = 0_i64;
    loop {
        let (status, applied) = harness
            .json(
                "POST",
                &format!("/api/v1/user-state/imports/{plan_id}/apply"),
                Some(&harness.token_a),
                Some(json!({ "planRevision": revision, "limit": 2 })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{applied}");
        validate_against_published(
            &document,
            "/api/v1/user-state/imports/{plan_id}/apply",
            "post",
            200,
            &applied,
        )
        .unwrap_or_else(|errors| panic!("apply schema: {errors:?}"));
        revision = applied["planRevision"].as_i64().expect("revision");
        total_applied += applied["appliedNow"].as_i64().expect("applied");
        if applied["status"] == "applied" {
            assert_eq!(applied["remaining"], 0);
            break;
        }
    }
    assert!(total_applied >= 7, "applied {total_applied} items");
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/user-state/imports/{plan_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    validate_against_published(
        &document,
        "/api/v1/user-state/imports/{plan_id}",
        "get",
        200,
        &detail,
    )
    .unwrap_or_else(|errors| panic!("plan schema: {errors:?}"));
    assert_eq!(detail["plan"]["status"], "applied");

    // Facts landed, and local-newer/conflict rules held.
    let (_, state) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{first}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(state["favorite"], true);
    assert_eq!(state["rating"], 5);
    assert_eq!(state["disliked"], true);
    let (_, state) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{second}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(state["favorite"], true);
    assert_eq!(state["rating"], 4, "the newer local rating is kept");
    let (_, preferences) = harness
        .json(
            "GET",
            "/api/v1/auth/preferences",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(preferences["preferLossless"], true);
    assert_eq!(preferences["scrobbleEnabled"], false);
    assert_eq!(
        preferences["excludedGenreIds"]
            .as_array()
            .expect("genres")
            .len(),
        1
    );

    // The imported playlist preserves repeated occurrence identity.
    let (status, page) = harness
        .json("GET", "/api/v1/playlists", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let imported_playlist = page["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["title"] == "Imported Set")
        .and_then(|item| item["id"].as_str())
        .expect("imported playlist")
        .to_owned();
    let (_, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{imported_playlist}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    let entries = detail["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0]["trackId"], first);
    assert_eq!(entries[1]["trackId"], first);
    assert_ne!(entries[0]["id"], entries[1]["id"]);

    // Imported dated events are unknown-coverage evidence: not reported as plays,
    // and historical summaries are not charts.
    let (_, history) = harness
        .json(
            "GET",
            "/api/v1/history?fromMillis=1767225600000&toMillis=1769904000000",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(history["items"].as_array().expect("items").len(), 0);
    let (_, summary_stats) = harness
        .json(
            "GET",
            "/api/v1/stats/listening?fromMillis=1767225600000&toMillis=1769904000000",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(summary_stats["totals"]["plays"], 0);

    // A second preview of the same source playlist is a conflict, never a rewrite.
    let (status, second_preview) = harness
        .json(
            "POST",
            "/api/v1/user-state/import/preview",
            Some(&harness.token_a),
            Some(json!({
                "document": {
                    "schema": "melodee-user-state/1",
                    "source": { "namespace": "legacy-melodee", "instance": "instance-1", "exportedAtMillis": 1_700_000_000_001_i64 },
                    "playlists": [{
                        "id": "legacy-list-1",
                        "title": "Imported Set",
                        "kind": "static",
                        "entries": []
                    }]
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{second_preview}");
    assert!(
        second_preview["conflicts"]
            .as_array()
            .expect("conflicts")
            .iter()
            .any(|item| item["kind"] == "playlist")
    );

    // Unresolved references are reviewable and resolvable, then become applicable.
    let (_, unresolved) = harness
        .json(
            "GET",
            "/api/v1/user-state/unresolved",
            Some(&harness.token_a),
            None,
        )
        .await;
    validate_against_published(
        &document,
        "/api/v1/user-state/unresolved",
        "get",
        200,
        &unresolved,
    )
    .unwrap_or_else(|errors| panic!("unresolved schema: {errors:?}"));
    let reference = unresolved["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["legacyRef"] == "legacy-999")
        .expect("unresolved reference");
    let unresolved_id = reference["id"].as_str().expect("id").to_owned();
    let (status, _) = harness
        .json(
            "POST",
            &format!("/api/v1/user-state/unresolved/{unresolved_id}/resolve"),
            Some(&harness.token_a),
            Some(json!({ "trackId": second })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, resolved_preview) = harness
        .json(
            "POST",
            "/api/v1/user-state/import/preview",
            Some(&harness.token_a),
            Some(json!({
                "document": {
                    "schema": "melodee-user-state/1",
                    "source": { "namespace": "legacy-melodee", "instance": "instance-1", "exportedAtMillis": 1_700_000_000_002_i64 },
                    "favorites": [{ "track": { "legacyRef": "legacy-999" } }]
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{resolved_preview}");
    assert_eq!(resolved_preview["plan"]["unresolvedCount"], 0);
    assert_eq!(
        resolved_preview["unresolved"]
            .as_array()
            .expect("unresolved")
            .len(),
        0
    );

    // The durable ImportState job applies a plan in bounded batches.
    let (status, job_plan) = harness
        .json(
            "POST",
            "/api/v1/user-state/import/preview",
            Some(&harness.token_a),
            Some(json!({
                "document": {
                    "schema": "melodee-user-state/1",
                    "source": { "namespace": "legacy-melodee", "instance": "instance-2", "exportedAtMillis": 1_700_000_000_003_i64 },
                    "dislikes": [{ "track": { "trackId": second } }],
                    "history": {
                        "events": [{
                            "id": "job-event",
                            "track": { "trackId": first },
                            "occurredAtMillis": 1_700_000_000_000_i64,
                            "playedMs": 1000
                        }]
                    }
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{job_plan}");
    let job_plan_id = job_plan["plan"]["id"].as_str().expect("plan").to_owned();
    let (status, queued) = harness
        .json(
            "POST",
            &format!("/api/v1/user-state/imports/{job_plan_id}/apply-job"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{queued}");
    assert!(PublicId::<kind::Job>::parse(queued["jobId"].as_str().expect("job id")).is_ok());
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let run = jobs_runtime::run_once_kind(
        &harness.db.pool,
        "portability-test-worker",
        &ImportStateHandler::new(),
        now,
        30_000,
        JobKind::ImportState,
    )
    .await
    .expect("run job");
    assert!(run.is_some(), "the queued import job must be claimed");
    let (_, job_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/user-state/imports/{job_plan_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(job_detail["plan"]["status"], "applied");
    let (_, state) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{second}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(state["disliked"], true);

    // A fresh export now carries the imported facts and remains importable.
    let (status, exported) = harness
        .json(
            "GET",
            "/api/v1/user-state/export",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        exported["document"]["playlists"]
            .as_array()
            .expect("playlists")
            .iter()
            .any(|playlist| playlist["title"] == "Imported Set")
    );
    assert!(
        exported["document"]["history"]["summaries"]
            .as_array()
            .expect("summaries")
            .iter()
            .any(|summary| summary["playCount"] == 42)
    );

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn portable_dislikes_and_pins_import_export() {
    let harness = Harness::create("portable-pins", 1, 2).await;
    let release_id = harness.release_id.to_hyphenated();
    let track_one = harness.track_ids[0].to_hyphenated();
    let (status, release) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{release_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{release}");
    let artist_id = release["mainArtist"]["id"]
        .as_str()
        .expect("artist id")
        .to_owned();
    let document = json!({
        "schema": "melodee-user-state/1",
        "source": {
            "namespace": "legacy-pins",
            "instance": "instance-1",
            "exportedAtMillis": 1_700_000_000_000_i64
        },
        "artistDislikes": [
            { "artist": { "artistId": artist_id } },
            { "artist": { "legacyRef": "legacy-artist-missing", "name": "Missing Artist" } }
        ],
        "releaseDislikes": [{ "release": { "releaseId": release_id } }],
        "trackPins": [{
            "track": { "trackId": track_one },
            "pinnedAtMillis": 1_650_000_000_000_i64,
            "sortOrder": 2
        }],
        "artistPins": [{
            "artist": { "artistId": artist_id },
            "pinnedAtMillis": 1_650_000_000_000_i64,
            "sortOrder": 1
        }],
        "releasePins": [{
            "release": { "releaseId": release_id },
            "pinnedAtMillis": 1_650_000_000_000_i64,
            "sortOrder": 3
        }]
    });
    let (status, preview) = harness
        .json(
            "POST",
            "/api/v1/user-state/import/preview",
            Some(&harness.token_a),
            Some(json!({ "document": document, "idempotencyKey": "portable-pins-1" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{preview}");
    assert_eq!(preview["plan"]["itemCount"], 6);
    assert_eq!(preview["plan"]["unresolvedCount"], 1);
    assert_eq!(preview["stats"]["missingArtists"], 1);
    let plan_id = preview["plan"]["id"].as_str().expect("plan").to_owned();
    let revision = preview["plan"]["planRevision"].as_i64().expect("revision");
    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/user-state/imports/{plan_id}/apply"),
            Some(&harness.token_a),
            Some(json!({ "planRevision": revision, "limit": 50 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    assert_eq!(applied["status"], "applied");
    assert_eq!(applied["appliedNow"], 5);

    let (_, state) = harness
        .json(
            "GET",
            &format!("/api/v1/artists/{artist_id}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(state["disliked"], true);
    assert_eq!(state["pinned"], true);
    let (_, state) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{release_id}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(state["disliked"], true);
    assert_eq!(state["pinned"], true);
    let (_, state) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track_one}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(state["pinned"], true);

    let (status, exported) = harness
        .json(
            "GET",
            "/api/v1/user-state/export",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{exported}");
    let document = &exported["document"];
    assert!(
        document["artistDislikes"]
            .as_array()
            .expect("artistDislikes")
            .iter()
            .any(|row| row["artist"]["artistId"] == artist_id)
    );
    assert!(
        document["releaseDislikes"]
            .as_array()
            .expect("releaseDislikes")
            .iter()
            .any(|row| row["release"]["releaseId"] == release_id)
    );
    assert_eq!(document["trackPins"][0]["sortOrder"], 2);
    assert_eq!(document["artistPins"][0]["sortOrder"], 1);
    assert_eq!(document["releasePins"][0]["sortOrder"], 3);

    harness.cleanup().await;
}
#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn portable_entity_state_imports_exports_and_keeps_unresolved_hints() {
    let harness = Harness::create("portable-entity", 1, 2).await;
    let release_id = harness.release_id.to_hyphenated();
    let (status, release) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{release_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{release}");
    let artist_id = release["mainArtist"]["id"]
        .as_str()
        .expect("artist id")
        .to_owned();

    let document = json!({
        "schema": "melodee-user-state/1",
        "source": {
            "namespace": "legacy-entity",
            "instance": "instance-1",
            "exportedAtMillis": 1_700_000_000_000_i64
        },
        "artistFavorites": [{
            "artist": { "artistId": artist_id },
            "favoritedAtMillis": 1_650_000_000_000_i64
        }],
        "artistRatings": [{
            "artist": { "artistId": artist_id },
            "rating": 4,
            "ratedAtMillis": 1_650_000_000_000_i64
        }],
        "releaseFavorites": [{
            "release": { "releaseId": release_id },
            "favoritedAtMillis": 1_650_000_000_000_i64
        }],
        "releaseRatings": [{
            "release": { "releaseId": release_id },
            "rating": 5,
            "ratedAtMillis": 1_650_000_000_000_i64
        }],
        "artistFavoritesUnresolved": []
    });
    // Remove the invalid extra key before sending; the schema is strict.
    let mut document = document;
    document
        .as_object_mut()
        .expect("object")
        .remove("artistFavoritesUnresolved");
    document["artistFavorites"] = json!([
        { "artist": { "artistId": artist_id }, "favoritedAtMillis": 1_650_000_000_000_i64 },
        { "artist": { "legacyRef": "legacy-artist-missing", "name": "Missing Artist" } }
    ]);
    document["releaseFavorites"] = json!([
        { "release": { "releaseId": release_id }, "favoritedAtMillis": 1_650_000_000_000_i64 },
        {
            "release": {
                "legacyRef": "legacy-release-missing",
                "title": "Missing Release",
                "artist": "Missing Artist"
            }
        }
    ]);

    let (status, preview) = harness
        .json(
            "POST",
            "/api/v1/user-state/import/preview",
            Some(&harness.token_a),
            Some(json!({ "document": document, "idempotencyKey": "portable-entity-1" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{preview}");
    assert_eq!(preview["plan"]["itemCount"], 6);
    assert_eq!(preview["plan"]["unresolvedCount"], 2);
    assert_eq!(preview["stats"]["missingArtists"], 1);
    assert_eq!(preview["stats"]["missingReleases"], 1);
    let plan_id = preview["plan"]["id"].as_str().expect("plan").to_owned();
    let revision = preview["plan"]["planRevision"].as_i64().expect("revision");
    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/user-state/imports/{plan_id}/apply"),
            Some(&harness.token_a),
            Some(json!({ "planRevision": revision, "limit": 50 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    assert_eq!(applied["status"], "applied");
    assert_eq!(applied["appliedNow"], 4);

    let (_, favorites) = harness
        .json(
            "GET",
            "/api/v1/favorites/artists",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert!(
        favorites["items"]
            .as_array()
            .expect("items")
            .iter()
            .any(|artist| artist["id"] == artist_id)
    );
    let (_, rated) = harness
        .json(
            "GET",
            "/api/v1/ratings/releases?minRating=5",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert!(
        rated["items"]
            .as_array()
            .expect("items")
            .iter()
            .any(|release| release["id"] == release_id && release["rating"] == 5)
    );

    let (status, exported) = harness
        .json(
            "GET",
            "/api/v1/user-state/export",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{exported}");
    let exported_document = &exported["document"];
    assert!(
        exported_document["artistFavorites"]
            .as_array()
            .expect("artistFavorites")
            .iter()
            .any(|favorite| favorite["artist"]["artistId"] == artist_id)
    );
    assert!(
        exported_document["releaseRatings"]
            .as_array()
            .expect("releaseRatings")
            .iter()
            .any(|rating| rating["release"]["releaseId"] == release_id)
    );

    harness.cleanup().await;
}
fn assert_detail_listener_state(
    body: &Value,
    favorite: bool,
    rating: Option<i64>,
    disliked: bool,
    pinned: bool,
) {
    let state = body
        .get("listenerState")
        .unwrap_or_else(|| panic!("listenerState missing: {body}"));
    assert_eq!(state["favorite"], favorite, "{body}");
    match rating {
        Some(value) => assert_eq!(state["rating"], json!(value), "{body}"),
        None => assert!(state["rating"].is_null(), "{body}"),
    }
    assert_eq!(state["disliked"], disliked, "{body}");
    assert_eq!(state["pinned"], pinned, "{body}");
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn catalog_details_embed_account_scoped_listener_state() {
    let harness = Harness::create("detail-listener-state", 2, 2).await;
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    let release_id = harness.release_id.to_hyphenated();
    let track_one = harness.track_ids[0].to_hyphenated();
    let track_two = harness.track_ids[1].to_hyphenated();

    let (status, release_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{release_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{release_detail}");
    let artist_id = release_detail["mainArtist"]["id"]
        .as_str()
        .expect("artist id")
        .to_owned();

    // Account A sets every independent fact on all three entity kinds.
    for (path, body) in [
        (format!("/api/v1/artists/{artist_id}/favorite"), None),
        (
            format!("/api/v1/artists/{artist_id}/rating"),
            Some(json!({ "rating": 5 })),
        ),
        (format!("/api/v1/artists/{artist_id}/dislike"), None),
        (format!("/api/v1/artists/{artist_id}/pin"), None),
        (format!("/api/v1/releases/{release_id}/favorite"), None),
        (
            format!("/api/v1/releases/{release_id}/rating"),
            Some(json!({ "rating": 4 })),
        ),
        (format!("/api/v1/releases/{release_id}/pin"), None),
        (format!("/api/v1/tracks/{track_one}/favorite"), None),
        (
            format!("/api/v1/tracks/{track_one}/rating"),
            Some(json!({ "rating": 3 })),
        ),
        (format!("/api/v1/tracks/{track_one}/dislike"), None),
        (format!("/api/v1/tracks/{track_one}/pin"), None),
    ] {
        let (status, payload) = harness
            .json("PUT", &path, Some(&harness.token_a), body)
            .await;
        assert!(status.is_success(), "PUT {path}: {status} {payload}");
    }

    // Account B has deliberately different state on the same canonical rows.
    for (path, body) in [
        (
            format!("/api/v1/artists/{artist_id}/rating"),
            Some(json!({ "rating": 1 })),
        ),
        (
            format!("/api/v1/releases/{release_id}/rating"),
            Some(json!({ "rating": 2 })),
        ),
        (format!("/api/v1/releases/{release_id}/dislike"), None),
        (
            format!("/api/v1/tracks/{track_one}/rating"),
            Some(json!({ "rating": 1 })),
        ),
        (format!("/api/v1/tracks/{track_one}/pin"), None),
    ] {
        let (status, payload) = harness
            .json("PUT", &path, Some(&harness.token_b), body)
            .await;
        assert!(status.is_success(), "PUT {path} as B: {status} {payload}");
    }

    let artist_uri = format!("/api/v1/artists/{artist_id}");
    let release_uri = format!("/api/v1/releases/{release_id}");
    let track_one_uri = format!("/api/v1/tracks/{track_one}");
    let track_two_uri = format!("/api/v1/tracks/{track_two}");

    // Each detail returns the owning account's complete state.
    let (status, detail) = harness
        .json("GET", &artist_uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_detail_listener_state(&detail, true, Some(5), true, true);
    validate_against_published(
        &document,
        "/api/v1/artists/{artist_id}",
        "get",
        200,
        &detail,
    )
    .unwrap_or_else(|errors| panic!("ArtistDetail schema: {errors:?}\n{detail}"));

    let (status, detail) = harness
        .json("GET", &release_uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_detail_listener_state(&detail, true, Some(4), false, true);
    validate_against_published(
        &document,
        "/api/v1/releases/{release_id}",
        "get",
        200,
        &detail,
    )
    .unwrap_or_else(|errors| panic!("ReleaseDetail schema: {errors:?}\n{detail}"));

    let (status, detail) = harness
        .json("GET", &track_one_uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_detail_listener_state(&detail, true, Some(3), true, true);
    validate_against_published(&document, "/api/v1/tracks/{track_id}", "get", 200, &detail)
        .unwrap_or_else(|errors| panic!("TrackDetail schema: {errors:?}\n{detail}"));

    // A second account sees only its own state on the same entities.
    let (_, detail) = harness
        .json("GET", &artist_uri, Some(&harness.token_b), None)
        .await;
    assert_detail_listener_state(&detail, false, Some(1), false, false);
    let (_, detail) = harness
        .json("GET", &release_uri, Some(&harness.token_b), None)
        .await;
    assert_detail_listener_state(&detail, false, Some(2), true, false);
    let (_, detail) = harness
        .json("GET", &track_one_uri, Some(&harness.token_b), None)
        .await;
    assert_detail_listener_state(&detail, false, Some(1), false, true);

    // An unrated entity returns an explicit null rating, not zero.
    let (_, detail) = harness
        .json("GET", &track_two_uri, Some(&harness.token_a), None)
        .await;
    assert_detail_listener_state(&detail, false, None, false, false);

    // The detail routes remain authenticated. Anonymous requests get the normal
    // error envelope and never receive listener state.
    for uri in [&artist_uri, &release_uri, &track_one_uri] {
        let (status, detail) = harness.json("GET", uri, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri}: {detail}");
        assert_eq!(
            detail["error"]["code"], "unauthenticated",
            "{uri}: {detail}"
        );
        assert!(
            detail.get("listenerState").is_none(),
            "{uri} exposed listener state anonymously: {detail}"
        );
    }

    // Unknown canonical ids still return 404, not an empty listener state.
    for (label, uri) in [
        (
            "artist",
            format!(
                "/api/v1/artists/{}",
                PublicId::<kind::Artist>::generate().to_hyphenated()
            ),
        ),
        (
            "release",
            format!(
                "/api/v1/releases/{}",
                PublicId::<kind::Release>::generate().to_hyphenated()
            ),
        ),
        (
            "track",
            format!(
                "/api/v1/tracks/{}",
                PublicId::<kind::Track>::generate().to_hyphenated()
            ),
        ),
    ] {
        let (status, detail) = harness
            .json("GET", &uri, Some(&harness.token_a), None)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{label}: {detail}");
        assert_eq!(detail["error"]["code"], "not_found", "{label}: {detail}");
    }

    // The contract publishes one shared shape and keeps it additive/optional for
    // strict consumers while the server always emits it when authenticated.
    let listener_state = &document["components"]["schemas"]["ListenerState"];
    assert_eq!(
        listener_state["required"],
        json!(["favorite", "rating", "disliked", "pinned"])
    );
    assert_eq!(
        document["components"]["schemas"]["ArtistDetail"]["properties"]["listenerState"]["$ref"],
        "#/components/schemas/ListenerState"
    );
    assert_eq!(
        document["components"]["schemas"]["ReleaseDetail"]["allOf"][1]["properties"]["listenerState"]
            ["$ref"],
        "#/components/schemas/ListenerState"
    );
    assert_eq!(
        document["components"]["schemas"]["TrackDetail"]["allOf"][1]["properties"]["listenerState"]
            ["$ref"],
        "#/components/schemas/ListenerState"
    );

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn artist_and_release_listener_state_is_toggleable_ratable_and_queryable() {
    let harness = Harness::create("entity-state", 2, 2).await;
    let release_id = harness.release_id.to_hyphenated();
    let track_one = harness.track_ids[0].to_hyphenated();
    let track_two = harness.track_ids[1].to_hyphenated();
    let (status, release) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{release_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{release}");
    let artist_id = release["mainArtist"]["id"]
        .as_str()
        .expect("artist id")
        .to_owned();

    // Artist favorite: set, read, list, account isolation.
    let (status, state) = harness
        .json(
            "PUT",
            &format!("/api/v1/artists/{artist_id}/favorite"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{state}");
    assert_eq!(state["favorite"], true);
    let (status, state) = harness
        .json(
            "GET",
            &format!("/api/v1/artists/{artist_id}/favorite"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(state["favorite"], true);
    let (status, page) = harness
        .json(
            "GET",
            "/api/v1/favorites/artists",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page["items"]
            .as_array()
            .expect("items")
            .iter()
            .any(|artist| artist["id"] == artist_id),
        "{page}"
    );
    let (_, other) = harness
        .json(
            "GET",
            "/api/v1/favorites/artists",
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(
        other["items"].as_array().expect("items"),
        &Vec::<serde_json::Value>::new()
    );

    // Artist rating: set, filter, invalid value, replace.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/artists/{artist_id}/rating"),
            Some(&harness.token_a),
            Some(json!({ "rating": 5 })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, rated) = harness
        .json(
            "GET",
            "/api/v1/ratings/artists?minRating=4",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rated}");
    assert!(
        rated["items"]
            .as_array()
            .expect("items")
            .iter()
            .any(|artist| artist["id"] == artist_id && artist["rating"] == 5),
        "{rated}"
    );
    let (_, low) = harness
        .json(
            "GET",
            "/api/v1/ratings/artists?maxRating=3",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(
        low["items"].as_array().expect("items"),
        &Vec::<serde_json::Value>::new()
    );
    let (status, error) = harness
        .json(
            "PUT",
            &format!("/api/v1/artists/{artist_id}/rating"),
            Some(&harness.token_a),
            Some(json!({ "rating": 0 })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_rating");
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/artists/{artist_id}/rating"),
            Some(&harness.token_a),
            Some(json!({ "rating": 4 })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // Release favorite and rating.
    let (status, state) = harness
        .json(
            "PUT",
            &format!("/api/v1/releases/{release_id}/favorite"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{state}");
    assert_eq!(state["favorite"], true);
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/releases/{release_id}/rating"),
            Some(&harness.token_a),
            Some(json!({ "rating": 4 })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, state) = harness
        .json(
            "GET",
            &format!("/api/v1/artists/{artist_id}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{state}");
    assert_eq!(state["favorite"], true);
    assert_eq!(state["rating"], 4);
    let (status, state) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{release_id}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{state}");
    assert_eq!(state["favorite"], true);
    assert_eq!(state["rating"], 4);

    // Explicit dislike and pin mutations.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/artists/{artist_id}/dislike"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, state) = harness
        .json(
            "GET",
            &format!("/api/v1/artists/{artist_id}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(state["disliked"], true);
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/artists/{artist_id}/dislike"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, pin) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{track_one}/pin"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{pin}");
    assert_eq!(pin["pinned"], true);
    let (_, state) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track_one}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(state["pinned"], true);
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/tracks/{track_one}/pin"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, pin) = harness
        .json(
            "PUT",
            &format!("/api/v1/releases/{release_id}/pin"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{pin}");
    assert_eq!(pin["pinned"], true);
    let (_, rated) = harness
        .json(
            "GET",
            "/api/v1/ratings/releases?minRating=4",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert!(
        rated["items"]
            .as_array()
            .expect("items")
            .iter()
            .any(|release| release["id"] == release_id && release["rating"] == 4),
        "{rated}"
    );

    // Track ratings list and the existing track favorites list.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{track_one}/rating"),
            Some(&harness.token_a),
            Some(json!({ "rating": 5 })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{track_two}/rating"),
            Some(&harness.token_a),
            Some(json!({ "rating": 2 })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, rated) = harness
        .json(
            "GET",
            "/api/v1/ratings/tracks?minRating=4",
            Some(&harness.token_a),
            None,
        )
        .await;
    let rated = rated["items"].as_array().expect("items");
    assert!(rated.iter().any(|track| track["id"] == track_one));
    assert!(!rated.iter().any(|track| track["id"] == track_two));
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{track_one}/favorite"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, favorites) = harness
        .json("GET", "/api/v1/favorites", Some(&harness.token_a), None)
        .await;
    assert!(
        favorites["items"]
            .as_array()
            .expect("items")
            .iter()
            .any(|track| track["id"] == track_one),
        "{favorites}"
    );

    // MQL sees Track ratings and the Track's Artist/Release state.
    for (query, expected_track) in [
        ("preference.rating > 3", &track_one),
        ("artist.preference.favorite", &track_one),
        ("artist.preference.rating >= 4", &track_one),
        ("release.preference.favorite", &track_one),
        ("release.preference.rating >= 4", &track_one),
    ] {
        let (status, result) = harness
            .json(
                "POST",
                "/api/v1/mql/execute",
                Some(&harness.token_a),
                Some(json!({ "query": query, "limit": 50 })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{query}: {result}");
        assert!(
            result["items"]
                .as_array()
                .expect("items")
                .iter()
                .any(|track| track["id"] == *expected_track),
            "{query}: {result}"
        );
    }

    // Clearing the entity state removes it from the lists.
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/artists/{artist_id}/favorite"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, page) = harness
        .json(
            "GET",
            "/api/v1/favorites/artists",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(
        page["items"].as_array().expect("items"),
        &Vec::<serde_json::Value>::new()
    );

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn user_state_import_matches_legacy_evidence_and_is_repeatable() {
    let harness = Harness::create("portability-evidence", 2, 2).await;
    let track = harness.track_ids[0].to_hyphenated();
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    let title = detail["title"].as_str().expect("title").to_owned();
    let duration_ms = detail["durationMs"].as_i64().expect("duration");
    let document = json!({
        "schema": "melodee-user-state/1",
        "source": {
            "namespace": "legacy-csharp",
            "instance": "evidence-instance",
            "exportedAtMillis": 1_700_000_000_000_i64
        },
        "favorites": [{
            "track": {
                "legacyRef": "legacy-evidence-1",
                "title": title,
                "artist": "Api Artist",
                "durationMs": duration_ms
            },
            "favoritedAtMillis": 1_650_000_000_000_i64
        }]
    });
    let (status, preview) = harness
        .json(
            "POST",
            "/api/v1/user-state/import/preview",
            Some(&harness.token_a),
            Some(json!({ "document": document.clone(), "idempotencyKey": "evidence-1" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{preview}");
    assert_eq!(
        preview["unresolved"].as_array().expect("unresolved").len(),
        0,
        "{preview}"
    );
    assert_eq!(preview["stats"]["total"], 1);
    assert_eq!(preview["stats"]["added"], 0);
    assert_eq!(preview["stats"]["pending"], 1);
    assert_eq!(preview["stats"]["unresolved"], 0);
    assert_eq!(preview["stats"]["missingTracks"], 0);
    assert_eq!(preview["stats"]["foundPercent"], 100.0);
    let plan_id = preview["plan"]["id"].as_str().expect("plan").to_owned();
    let revision = preview["plan"]["planRevision"].as_i64().expect("revision");
    let (status, plans) = harness
        .json(
            "GET",
            "/api/v1/user-state/imports",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{plans}");
    assert!(
        plans["items"]
            .as_array()
            .expect("plans")
            .iter()
            .any(|plan| plan["id"] == plan_id),
        "{plans}"
    );
    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/user-state/imports/{plan_id}/apply"),
            Some(&harness.token_a),
            Some(json!({ "planRevision": revision, "limit": 10 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    assert_eq!(applied["status"], "applied");
    let (status, applied_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/user-state/imports/{plan_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied_detail}");
    assert_eq!(applied_detail["stats"]["added"], 1);
    assert_eq!(applied_detail["stats"]["pending"], 0);
    assert_eq!(applied_detail["stats"]["completedPercent"], 100.0);
    let (_, state) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(state["favorite"], true);

    // Re-running resolves the same reference and sees the fact as already present.
    let (status, replay) = harness
        .json(
            "POST",
            "/api/v1/user-state/import/preview",
            Some(&harness.token_a),
            Some(json!({ "document": document, "idempotencyKey": "evidence-2" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{replay}");
    assert_eq!(
        replay["unresolved"].as_array().expect("unresolved").len(),
        0
    );
    assert_eq!(replay["plan"]["itemCount"], 1);
    assert_eq!(replay["conflicts"].as_array().expect("conflicts").len(), 0);

    // Evidence that does not name the credited Artist stays unresolved instead of
    // guessing.
    let mut unknown = json!({
        "schema": "melodee-user-state/1",
        "source": {
            "namespace": "legacy-csharp",
            "instance": "evidence-instance",
            "exportedAtMillis": 1_700_000_000_000_i64
        },
        "favorites": [{
            "track": {
                "legacyRef": "legacy-evidence-unknown",
                "title": detail["title"],
                "artist": "Not The Artist",
                "durationMs": detail["durationMs"]
            }
        }]
    });
    unknown["favorites"][0]["track"]["title"] = detail["title"].clone();
    let (status, unresolved) = harness
        .json(
            "POST",
            "/api/v1/user-state/import/preview",
            Some(&harness.token_a),
            Some(json!({ "document": unknown, "idempotencyKey": "evidence-3" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{unresolved}");
    assert_eq!(
        unresolved["unresolved"]
            .as_array()
            .expect("unresolved")
            .len(),
        1
    );

    harness.cleanup().await;
}

#[tokio::test]
async fn user_state_import_duration_evidence_accepts_longer_native_tracks() {
    let harness = Harness::create("portability-duration", 12, 1).await;
    let track = harness.track_ids[0].to_hyphenated();
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    let title = detail["title"].as_str().expect("title").to_owned();
    let duration_ms = detail["durationMs"].as_i64().expect("duration");

    // A longer native Track is positive evidence regardless of the difference;
    // a shorter native Track remains acceptable within the two-second tolerance.
    let document = json!({
        "schema": "melodee-user-state/1",
        "source": {
            "namespace": "legacy-csharp",
            "instance": "duration-evidence",
            "exportedAtMillis": 1_700_000_000_000_i64
        },
        "favorites": [{
            "track": {
                "legacyRef": "duration-longer-native",
                "title": title,
                "artist": "Api Artist",
                "durationMs": duration_ms - 5_000
            },
            "favoritedAtMillis": 1_650_000_000_000_i64
        }],
        "ratings": [{
            "track": {
                "legacyRef": "duration-within-shorter-tolerance",
                "title": title,
                "artist": "Api Artist",
                "durationMs": duration_ms + 1_000
            },
            "rating": 4,
            "ratedAtMillis": 1_650_000_000_000_i64
        }]
    });
    let (status, preview) = harness
        .json(
            "POST",
            "/api/v1/user-state/import/preview",
            Some(&harness.token_a),
            Some(json!({ "document": document, "idempotencyKey": "duration-1" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{preview}");
    assert_eq!(
        preview["unresolved"].as_array().expect("unresolved").len(),
        0,
        "{preview}"
    );
    assert_eq!(preview["stats"]["total"], 2);
    assert_eq!(preview["stats"]["pending"], 2);
    assert_eq!(preview["stats"]["unresolved"], 0);
    assert_eq!(preview["stats"]["missingTracks"], 0);

    // A native Track more than two seconds shorter still lacks enough evidence.
    let too_short = json!({
        "schema": "melodee-user-state/1",
        "source": {
            "namespace": "legacy-csharp",
            "instance": "duration-evidence",
            "exportedAtMillis": 1_700_000_000_000_i64
        },
        "favorites": [{
            "track": {
                "legacyRef": "duration-native-too-short",
                "title": title,
                "artist": "Api Artist",
                "durationMs": duration_ms + 5_000
            },
            "favoritedAtMillis": 1_650_000_000_000_i64
        }]
    });
    let (status, unresolved) = harness
        .json(
            "POST",
            "/api/v1/user-state/import/preview",
            Some(&harness.token_a),
            Some(json!({ "document": too_short, "idempotencyKey": "duration-2" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{unresolved}");
    assert_eq!(
        unresolved["unresolved"]
            .as_array()
            .expect("unresolved")
            .len(),
        1,
        "{unresolved}"
    );
    assert_eq!(unresolved["stats"]["total"], 1);
    assert_eq!(unresolved["stats"]["unresolved"], 1);
    assert_eq!(unresolved["stats"]["missingTracks"], 1);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn s4_vertical_proof_preserves_listener_state_across_releases_import_and_replacement() {
    use melodee_api::store::operations;

    let harness = Harness::create("s4-exit", 40, 2).await;
    let first = harness.track_ids[0].to_hyphenated();
    let second = harness.track_ids[1].to_hyphenated();
    let play_at = 1_768_446_000_000_i64;
    let from = 1_767_225_600_000_i64;
    let to = 1_769_904_000_000_i64;

    // 1. A second Release represents the same canonical Tracks.
    let workspace = melodee_api::media::WorkDir::create("s4-exit").expect("workspace");
    let tracks: Vec<TrackInput> = [1_u16, 2]
        .iter()
        .map(|position| TrackInput {
            source: harness.space.mp3(
                &format!("comp-{position:02}.mp3"),
                900 + u32::from(*position),
                40,
            ),
            source_identity: None,
            title: format!("Api Song {position}"),
            disc: DiscNumber::single(),
            position: TrackNumber::new(*position).expect("position"),
            credits: vec![CreditLine {
                billing: "Api Artist".to_owned(),
                role: CreditRole::PrimaryArtist,
                kind: ArtistKind::Group,
            }],
            is_addition: false,
            display_title: None,
            source_edition: None,
            segment: None,
        })
        .collect();
    let compilation = ReleaseInput {
        operation: OperationId::generate(),
        generation: SourceGeneration::first(),
        source_namespace: "s4-exit-compilation".to_owned(),
        title: "Api Collection".to_owned(),
        kind: ReleaseKind::Real,
        classification: ReleaseClassification::Compilation,
        main_artist: MainArtistInput::Billing {
            name: "Api Artist".to_owned(),
            kind: ArtistKind::Group,
        },
        year: ReleaseYear::year_only(2025, 2026).expect("year"),
        source_root: tracks
            .first()
            .expect("track")
            .source
            .parent()
            .expect("source parent")
            .to_path_buf(),
        tracks,
    };
    let report = pipeline::ingest_release(
        &harness.db.pool,
        &harness.space.volume,
        harness.space.volume_id,
        harness.space.volume.owner_epoch(),
        &compilation,
        &workspace,
        Timestamp::from_millis(1_768_000_000_000),
    )
    .await
    .expect("ingest compilation");
    let compilation_id = report
        .release
        .as_ref()
        .expect("release")
        .public_id
        .to_hyphenated();
    let canonical: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM track WHERE title = 'Api Song 1' AND retired_at IS NULL",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("tracks");
    assert_eq!(canonical, 1, "one canonical Track identity across Releases");
    let memberships: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM release_membership m JOIN track t ON t.id = m.track_id \
         WHERE t.public_id = $1",
    )
    .bind(harness.track_ids[0].as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("memberships");
    assert_eq!(memberships, 2);

    // 2. Favorite and rate the canonical Track, then read it through the other
    // Release membership.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{first}/favorite"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{first}/rating"),
            Some(&harness.token_a),
            Some(json!({ "rating": 5 })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{compilation_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    let member_track = detail["tracks"]
        .as_array()
        .expect("tracks")
        .iter()
        .map(|membership| membership["track"]["id"].as_str().expect("id"))
        .find(|id| *id == first)
        .expect("same canonical Track in the compilation");
    assert_eq!(member_track, first);
    let (_, state) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{first}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(state["favorite"], true);
    assert_eq!(state["rating"], 5);

    // 3. Listener preferences.
    let (status, preferences) = harness
        .json("GET", "/api/v1/genres", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let christmas_id = preferences["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|genre| genre["name"] == "Christmas")
        .and_then(|genre| genre["id"].as_str())
        .expect("genre")
        .to_owned();
    let (status, _) = harness
        .json(
            "PUT",
            "/api/v1/auth/preferences",
            Some(&harness.token_a),
            Some(json!({
                "autoplayEnabled": true,
                "preferLossless": true,
                "scrobbleEnabled": true,
                "excludedGenreIds": [christmas_id],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // 4. Static, dynamic and concert playlists (with a repeated Track).
    let (_, static_playlist) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            Some(&harness.token_a),
            Some(json!({ "title": "S4 Static", "kind": "static" })),
        )
        .await;
    let static_id = static_playlist["id"].as_str().expect("id").to_owned();
    let (status, _) = harness
        .json(
            "POST",
            &format!("/api/v1/playlists/{static_id}/entries"),
            Some(&harness.token_a),
            Some(json!({ "revision": 1, "trackId": first })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = harness
        .json(
            "POST",
            &format!("/api/v1/playlists/{static_id}/entries"),
            Some(&harness.token_a),
            Some(json!({ "revision": 2, "trackId": first, "note": "reprise" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (_, static_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{static_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    let entry_ids: Vec<String> = static_detail["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .map(|entry| entry["id"].as_str().expect("id").to_owned())
        .collect();
    assert_eq!(entry_ids.len(), 2);
    assert_ne!(entry_ids[0], entry_ids[1]);
    let (status, dynamic_playlist) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            Some(&harness.token_a),
            Some(json!({
                "title": "S4 Dynamic",
                "kind": "dynamic",
                "mqlQuery": "preference.favorite = true",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{dynamic_playlist}");
    let dynamic_id = dynamic_playlist["id"].as_str().expect("id").to_owned();
    let (_, dynamic_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{dynamic_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(
        dynamic_detail["evaluated"]["items"]
            .as_array()
            .expect("items")
            .len(),
        1
    );
    let (status, concert_playlist) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            Some(&harness.token_a),
            Some(json!({
                "title": "S4 Concert",
                "kind": "concert",
                "concert": { "date": "2026-05-01", "venue": "The Hall", "city": "Springfield" },
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{concert_playlist}");
    let concert_id = concert_playlist["id"].as_str().expect("id").to_owned();
    let (status, _) = harness
        .json(
            "POST",
            &format!("/api/v1/playlists/{concert_id}/entries"),
            Some(&harness.token_a),
            Some(json!({ "revision": 1, "trackId": first, "section": "Opening act" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = harness
        .json(
            "POST",
            &format!("/api/v1/playlists/{concert_id}/entries"),
            Some(&harness.token_a),
            Some(json!({ "revision": 2, "trackId": second, "section": "Encore", "note": "guest" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);

    // 5. Qualifying playback.
    let (status, play) = harness
        .json(
            "POST",
            "/api/v1/plays",
            Some(&harness.token_a),
            Some(json!({
                "eventId": "s4-exit-play-1",
                "trackId": first,
                "playedMs": 30_000,
                "completion": "completed",
                "occurredAtMillis": play_at,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{play}");
    assert_eq!(play["qualification"], "qualified");

    // 6. Export and import into a second account.
    let (status, exported) = harness
        .json(
            "GET",
            "/api/v1/user-state/export",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        exported["document"]["favorites"][0]["track"]["trackId"],
        first
    );
    assert_eq!(
        exported["document"]["playlists"]
            .as_array()
            .expect("playlists")
            .len(),
        3
    );
    let (status, preview) = harness
        .json(
            "POST",
            "/api/v1/user-state/import/preview",
            Some(&harness.token_b),
            Some(json!({ "document": exported["document"] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{preview}");
    let plan_id = preview["plan"]["id"].as_str().expect("plan").to_owned();
    let mut revision = preview["plan"]["planRevision"].as_i64().expect("revision");
    loop {
        let (status, applied) = harness
            .json(
                "POST",
                &format!("/api/v1/user-state/imports/{plan_id}/apply"),
                Some(&harness.token_b),
                Some(json!({ "planRevision": revision, "limit": 100 })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{applied}");
        revision = applied["planRevision"].as_i64().expect("revision");
        if applied["status"] == "applied" {
            break;
        }
    }
    let (_, b_state) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{first}/listener-state"),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(
        b_state["favorite"], true,
        "favorite ported to the second account"
    );
    assert_eq!(b_state["rating"], 5);
    let (_, b_page) = harness
        .json("GET", "/api/v1/playlists", Some(&harness.token_b), None)
        .await;
    assert_eq!(
        b_page["items"].as_array().expect("items").len(),
        3,
        "playlists ported"
    );
    let b_dynamic = b_page["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["title"] == "S4 Dynamic")
        .and_then(|item| item["id"].as_str())
        .expect("dynamic playlist")
        .to_owned();
    let (_, b_dynamic_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{b_dynamic}"),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(
        b_dynamic_detail["evaluated"]["items"]
            .as_array()
            .expect("items")
            .len(),
        1,
        "the ported dynamic playlist evaluates with the new account's state"
    );

    // 7. Legacy duplicate identity reconciliation.
    let (status, legacy_preview) = harness
        .json(
            "POST",
            "/api/v1/user-state/import/preview",
            Some(&harness.token_b),
            Some(json!({
                "document": {
                    "schema": "melodee-user-state/1",
                    "source": {
                        "namespace": "legacy-s4",
                        "instance": "old-instance",
                        "exportedAtMillis": 1_700_000_000_000_i64
                    },
                    "favorites": [{
                        "track": { "legacyRef": "old-track-1", "title": "Api Song 1" }
                    }]
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{legacy_preview}");
    assert_eq!(legacy_preview["plan"]["unresolvedCount"], 1);
    let (_, unresolved) = harness
        .json(
            "GET",
            "/api/v1/user-state/unresolved",
            Some(&harness.token_b),
            None,
        )
        .await;
    let unresolved_id = unresolved["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["legacyRef"] == "old-track-1")
        .and_then(|item| item["id"].as_str())
        .expect("reference")
        .to_owned();
    let (status, _) = harness
        .json(
            "POST",
            &format!("/api/v1/user-state/unresolved/{unresolved_id}/resolve"),
            Some(&harness.token_b),
            Some(json!({ "trackId": first })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // 8. Listening history and charts for the qualifying play.
    let (status, history) = harness
        .json(
            "GET",
            &format!("/api/v1/history?fromMillis={from}&toMillis={to}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{history}");
    assert_eq!(history["items"].as_array().expect("items").len(), 1);
    assert_eq!(history["items"][0]["trackId"], first);
    let (status, chart_stats) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/stats/listening?fromMillis={from}&toMillis={to}&timezone=America/Chicago"
            ),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{chart_stats}");
    assert_eq!(chart_stats["totals"]["plays"], 1);
    assert_eq!(chart_stats["topTracks"][0]["trackId"], first);
    assert_eq!(chart_stats["topArtists"][0]["name"], "Api Artist");

    // 9. Preferred-asset replacement preserves listener state and occurrence ids.
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("capability");
    let before_digest = {
        let (_, detail) = harness
            .json(
                "GET",
                &format!("/api/v1/tracks/{first}"),
                Some(&harness.token_a),
                None,
            )
            .await;
        detail["preferredAsset"]["digest"]
            .as_str()
            .expect("digest")
            .to_owned()
    };
    let (asset_raw, asset_public): (i64, sqlx::types::Uuid) = sqlx::query_as(
        "INSERT INTO media_asset \
         (public_id, track_id, digest_algorithm, content_digest, byte_size, media_format, \
          sample_rate_hz, channel_count, duration_ms, lifecycle_state) \
         SELECT gen_random_uuid(), id, 'sha256', repeat('c', 64), 1000, 'mp3', \
                44100, 2, 40000, 'available' \
         FROM track WHERE public_id = $1 RETURNING id, public_id",
    )
    .bind(harness.track_ids[0].as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("asset");
    sqlx::query(
        "INSERT INTO asset_location \
         (asset_id, volume_id, relative_path, byte_size, state, generation, owner_epoch, \
          published_at, verified_at) \
         VALUES ($1, $2, $3, 1000, 'verified', 1, $4, now(), now())",
    )
    .bind(asset_raw)
    .bind(harness.space.volume_id)
    .bind(format!("objects/sha256/s4-exit/{asset_public}.mp3"))
    .bind(i64::try_from(harness.space.volume.owner_epoch()).expect("epoch"))
    .execute(&harness.db.pool)
    .await
    .expect("location");
    let (status, body) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/tracks/{first}/preferred"),
            Some(&harness.token_a),
            Some(json!({ "assetId": asset_public.to_string() })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (_, after_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{first}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_ne!(
        after_detail["preferredAsset"]["digest"], before_digest,
        "the preferred media was replaced"
    );
    let (_, after_state) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{first}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(after_state["favorite"], true);
    assert_eq!(after_state["rating"], 5);
    let (_, after_playlist) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{static_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    let after_ids: Vec<String> = after_playlist["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .map(|entry| entry["id"].as_str().expect("id").to_owned())
        .collect();
    assert_eq!(
        after_ids, entry_ids,
        "playlist occurrence identity survives"
    );
    let (_, after_history) = harness
        .json(
            "GET",
            &format!("/api/v1/history?fromMillis={from}&toMillis={to}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(after_history["items"].as_array().expect("items").len(), 1);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn public_shares_are_explicit_bounded_revocable_and_scope_limited() {
    let harness = Harness::create("shares", 1, 2).await;
    let first = harness.track_ids[0].to_hyphenated();
    let second = harness.track_ids[1].to_hyphenated();
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");

    let (_, playlist) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            Some(&harness.token_a),
            Some(json!({ "title": "Shared Set", "kind": "static", "visibility": "private" })),
        )
        .await;
    let playlist_id = playlist["id"].as_str().expect("playlist").to_owned();
    for (revision, track) in [(1_i64, first.as_str()), (2, first.as_str())] {
        let (status, _) = harness
            .json(
                "POST",
                &format!("/api/v1/playlists/{playlist_id}/entries"),
                Some(&harness.token_a),
                Some(json!({ "revision": revision, "trackId": track })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }

    let (status, created) = harness
        .json(
            "POST",
            "/api/v1/shares",
            Some(&harness.token_a),
            Some(json!({
                "targetKind": "playlist",
                "targetId": playlist_id,
                "expiresInDays": 1,
                "maxUses": 2,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    validate_against_published(&document, "/api/v1/shares", "post", 201, &created)
        .unwrap_or_else(|errors| panic!("share create schema: {errors:?}"));
    let share_id = created["id"].as_str().expect("id").to_owned();
    let token = created["token"].as_str().expect("token").to_owned();
    assert_eq!(token.len(), 64, "256-bit recipient token");
    assert_eq!(
        created["sharePath"],
        format!("/api/v1/public/shares/{token}")
    );
    let stored: (String, String) =
        sqlx::query_as("SELECT token_digest, target_kind FROM public_share WHERE public_id = $1")
            .bind(
                PublicId::<kind::Operation>::parse(&share_id)
                    .expect("share id")
                    .as_uuid(),
            )
            .fetch_one(&harness.db.pool)
            .await
            .expect("share row");
    assert_eq!(stored.1, "playlist");
    assert_ne!(stored.0, token, "the token is never stored in cleartext");
    assert_eq!(stored.0.len(), 64, "only a digest is stored");

    // The owner inventory never exposes the token.
    let (status, list) = harness
        .json("GET", "/api/v1/shares", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    validate_against_published(&document, "/api/v1/shares", "get", 200, &list)
        .unwrap_or_else(|errors| panic!("share list schema: {errors:?}"));
    assert_eq!(list["items"].as_array().expect("items").len(), 1);
    assert!(list["items"][0].get("token").is_none());
    assert!(list["items"][0].get("tokenDigest").is_none());

    // Recipient access is public and exposes only the shared scope.
    let (status, view) = harness
        .json("GET", &format!("/api/v1/public/shares/{token}"), None, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{view}");
    validate_against_published(
        &document,
        "/api/v1/public/shares/{token}",
        "get",
        200,
        &view,
    )
    .unwrap_or_else(|errors| panic!("recipient schema: {errors:?}"));
    assert_eq!(view["kind"], "playlist");
    assert_eq!(view["title"], "Shared Set");
    let items = view["items"].as_array().expect("items");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["trackId"], first);
    assert_eq!(items[1]["trackId"], first);
    assert_ne!(items[0]["trackId"], second);
    assert!(items[0]["streamPath"].as_str().is_some());
    for forbidden in ["favorite", "rating", "disliked", "ownerId", "accountId"] {
        assert!(
            view.get(forbidden).is_none(),
            "share must not expose {forbidden}"
        );
        assert!(
            items[0].get(forbidden).is_none(),
            "share item must not expose {forbidden}"
        );
    }

    // Ranged playback through the share token.
    let (status, headers, body) = harness
        .call(
            "GET",
            &format!("/api/v1/public/shares/{token}/tracks/{first}/stream"),
            None,
            None,
            &[("range", "bytes=0-99")],
        )
        .await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(headers["accept-ranges"], "bytes");
    assert_eq!(body.len(), 100);
    assert!(
        headers["etag"]
            .to_str()
            .expect("etag")
            .starts_with("\"sha256:")
    );
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/api/v1/public/shares/{token}/tracks/{second}/stream"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "out-of-scope Track is invisible"
    );

    // The metadata use budget is enforced.
    let (status, _) = harness
        .json("GET", &format!("/api/v1/public/shares/{token}"), None, None)
        .await;
    assert_eq!(status, StatusCode::OK, "second use is allowed");
    let (status, _) = harness
        .json("GET", &format!("/api/v1/public/shares/{token}"), None, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "the use budget is exhausted");

    // Release and Track shares are bounded to their scope.
    let (status, release_share) = harness
        .json(
            "POST",
            "/api/v1/shares",
            Some(&harness.token_a),
            Some(json!({
                "targetKind": "release",
                "targetId": harness.release_id.to_hyphenated(),
                "expiresInDays": 1,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{release_share}");
    let release_token = release_share["token"].as_str().expect("token").to_owned();
    let (_, release_view) = harness
        .json(
            "GET",
            &format!("/api/v1/public/shares/{release_token}"),
            None,
            None,
        )
        .await;
    assert_eq!(release_view["kind"], "release");
    assert_eq!(release_view["items"].as_array().expect("items").len(), 2);
    let (status, track_share) = harness
        .json(
            "POST",
            "/api/v1/shares",
            Some(&harness.token_a),
            Some(json!({
                "targetKind": "track",
                "targetId": second,
                "expiresInDays": 1,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{track_share}");
    let track_token = track_share["token"].as_str().expect("token").to_owned();
    let (_, track_view) = harness
        .json(
            "GET",
            &format!("/api/v1/public/shares/{track_token}"),
            None,
            None,
        )
        .await;
    assert_eq!(track_view["kind"], "track");
    assert_eq!(track_view["items"].as_array().expect("items").len(), 1);

    // A dynamic playlist cannot be shared (its contents depend on private state).
    let (_, dynamic) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            Some(&harness.token_a),
            Some(json!({
                "title": "Private Query",
                "kind": "dynamic",
                "mqlQuery": "preference.favorite = true",
            })),
        )
        .await;
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/shares",
            Some(&harness.token_a),
            Some(json!({
                "targetKind": "playlist",
                "targetId": dynamic["id"],
                "expiresInDays": 1,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_share");

    // Revocation is immediate and owner-scoped.
    let (status, _) = harness
        .json(
            "DELETE",
            &format!(
                "/api/v1/shares/{release_share_id}",
                release_share_id = release_share["id"].as_str().expect("id")
            ),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "another account cannot revoke"
    );
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/shares/{share_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = harness
        .json("GET", &format!("/api/v1/public/shares/{token}"), None, None)
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a revoked share stops working"
    );

    // Expiry is enforced on access.
    sqlx::query(
        "UPDATE public_share SET created_at = now() - interval '2 days', \
                expires_at = now() - interval '1 day' WHERE public_id = $1",
    )
    .bind(
        PublicId::<kind::Operation>::parse(track_share["id"].as_str().expect("id"))
            .expect("id")
            .as_uuid(),
    )
    .execute(&harness.db.pool)
    .await
    .expect("expire");
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/public/shares/{track_token}"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Invalid tokens are indistinguishable from expired or revoked ones.
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/public/shares/{}", "0".repeat(64)),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end scope fixture
async fn public_share_pagination_is_stable_for_duplicates_and_multi_disc() {
    let harness = Harness::create("share-pages", 1, 2).await;
    let first = harness.track_ids[0].to_hyphenated();
    let second = harness.track_ids[1].to_hyphenated();

    let (_, playlist) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            Some(&harness.token_a),
            Some(json!({ "title": "Long Shared Set", "kind": "static", "visibility": "private" })),
        )
        .await;
    let playlist_id = playlist["id"].as_str().expect("playlist").to_owned();
    // Duplicate entries are intentional occurrences; the cursor must page by
    // occurrence, never by Track identity.
    for (revision, track) in [
        (1_i64, first.as_str()),
        (2, second.as_str()),
        (3, first.as_str()),
        (4, second.as_str()),
        (5, first.as_str()),
    ] {
        let (status, _) = harness
            .json(
                "POST",
                &format!("/api/v1/playlists/{playlist_id}/entries"),
                Some(&harness.token_a),
                Some(json!({ "revision": revision, "trackId": track })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }
    let (status, created) = harness
        .json(
            "POST",
            "/api/v1/shares",
            Some(&harness.token_a),
            Some(json!({
                "targetKind": "playlist",
                "targetId": playlist_id,
                "expiresInDays": 1,
                "maxUses": 20,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let token = created["token"].as_str().expect("token").to_owned();
    let share_public = PublicId::<kind::Operation>::parse(created["id"].as_str().expect("id"))
        .expect("share id")
        .as_uuid();

    let mut positions = Vec::new();
    let mut cursor: Option<String> = None;
    for page_index in 0..3 {
        let path = match &cursor {
            Some(cursor) => format!(
                "/api/v1/public/shares/{token}?limit=2&cursor={}",
                urlencoding(cursor)
            ),
            None => format!("/api/v1/public/shares/{token}?limit=2"),
        };
        let (status, view) = harness.json("GET", &path, None, None).await;
        assert_eq!(status, StatusCode::OK, "page {page_index}: {view}");
        let items = view["items"].as_array().expect("items");
        if page_index < 2 {
            assert_eq!(items.len(), 2, "full intermediate page");
            cursor = view["nextCursor"].as_str().map(ToOwned::to_owned);
            assert!(cursor.is_some(), "page {page_index} has a successor");
        } else {
            assert_eq!(items.len(), 1, "the final page can be short");
            assert!(
                view["nextCursor"].is_null(),
                "no cursor after the final page"
            );
        }
        for item in items {
            positions.push(item["position"].as_i64().expect("position"));
        }
    }
    assert_eq!(
        positions,
        vec![1, 2, 3, 4, 5],
        "no duplicate or skipped occurrence"
    );

    // An exact page boundary must not invent a sixth page.
    let (status, exact) = harness
        .json(
            "GET",
            &format!("/api/v1/public/shares/{token}?limit=5"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(exact["items"].as_array().expect("items").len(), 5);
    assert!(exact["nextCursor"].is_null());

    // A malformed cursor is rejected before the metadata budget is charged.
    let before: (i32,) = sqlx::query_as("SELECT use_count FROM public_share WHERE public_id = $1")
        .bind(share_public)
        .fetch_one(&harness.db.pool)
        .await
        .expect("use count");
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/public/shares/{token}?limit=2&cursor=not-a-cursor"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let after: (i32,) = sqlx::query_as("SELECT use_count FROM public_share WHERE public_id = $1")
        .bind(share_public)
        .fetch_one(&harness.db.pool)
        .await
        .expect("use count");
    assert_eq!(before.0, after.0, "invalid cursor does not consume a use");

    // Multi-disc Releases order by (disc, position); a position-only cursor
    // would repeat disc 1 position 1 or skip disc 2.
    sqlx::query(
        "UPDATE release_membership m SET disc_number = 2, position = 1 \
         FROM track t WHERE t.id = m.track_id AND t.public_id = $1",
    )
    .bind(harness.track_ids[1].as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("second disc");
    let (status, release_share) = harness
        .json(
            "POST",
            "/api/v1/shares",
            Some(&harness.token_a),
            Some(json!({
                "targetKind": "release",
                "targetId": harness.release_id.to_hyphenated(),
                "expiresInDays": 1,
                "maxUses": 10,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{release_share}");
    let release_token = release_share["token"].as_str().expect("token").to_owned();
    let (status, disc_one) = harness
        .json(
            "GET",
            &format!("/api/v1/public/shares/{release_token}?limit=1"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(disc_one["items"][0]["discNumber"], 1);
    let disc_cursor = disc_one["nextCursor"]
        .as_str()
        .expect("disc one has a successor")
        .to_owned();
    let (status, disc_two) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/public/shares/{release_token}?limit=1&cursor={}",
                urlencoding(&disc_cursor)
            ),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(disc_two["items"][0]["discNumber"], 2);
    assert!(disc_two["nextCursor"].is_null());

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end scope fixture
async fn one_use_share_authorizes_bounded_playback_and_revocation() {
    let harness = Harness::create("share-one-use", 1, 2).await;
    let first = harness.track_ids[0].to_hyphenated();
    let second = harness.track_ids[1].to_hyphenated();
    let (_, playlist) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            Some(&harness.token_a),
            Some(json!({ "title": "One Use", "kind": "static", "visibility": "private" })),
        )
        .await;
    let playlist_id = playlist["id"].as_str().expect("playlist").to_owned();
    for (revision, track) in [(1_i64, first.as_str()), (2, second.as_str())] {
        let (status, _) = harness
            .json(
                "POST",
                &format!("/api/v1/playlists/{playlist_id}/entries"),
                Some(&harness.token_a),
                Some(json!({ "revision": revision, "trackId": track })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }
    let (status, created) = harness
        .json(
            "POST",
            "/api/v1/shares",
            Some(&harness.token_a),
            Some(json!({
                "targetKind": "playlist",
                "targetId": playlist_id,
                "expiresInDays": 1,
                "maxUses": 1,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let token = created["token"].as_str().expect("token").to_owned();
    let share_public = PublicId::<kind::Operation>::parse(created["id"].as_str().expect("id"))
        .expect("share id")
        .as_uuid();

    let (status, view) = harness
        .json("GET", &format!("/api/v1/public/shares/{token}"), None, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{view}");
    let playback_expires = view["playbackExpiresAtMillis"]
        .as_i64()
        .expect("bounded playback window");
    assert!(playback_expires > 0);
    assert_eq!(view["items"].as_array().expect("items").len(), 2);

    // The documented metadata-open budget is exhausted...
    let (status, _) = harness
        .json("GET", &format!("/api/v1/public/shares/{token}"), None, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // ...but the one open's bounded playback authorization still works, for
    // ranges and for every Track in the shared scope.
    let (status, headers, body) = harness
        .call(
            "GET",
            &format!("/api/v1/public/shares/{token}/tracks/{first}/stream"),
            None,
            None,
            &[("range", "bytes=0-99")],
        )
        .await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(body.len(), 100);
    assert_eq!(headers["accept-ranges"], "bytes");
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/api/v1/public/shares/{token}/tracks/{second}/stream"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // Concurrent opens cannot oversubscribe the one-use budget.
    let (_, second_share) = harness
        .json(
            "POST",
            "/api/v1/shares",
            Some(&harness.token_a),
            Some(json!({
                "targetKind": "playlist",
                "targetId": playlist_id,
                "expiresInDays": 1,
                "maxUses": 1,
            })),
        )
        .await;
    let second_token = second_share["token"].as_str().expect("token").to_owned();
    let share_path = format!("/api/v1/public/shares/{second_token}");
    let opens = (0..8)
        .map(|_| share_path.as_str())
        .map(|path| harness.json("GET", path, None, None));
    let results = futures_util::future::join_all(opens).await;
    let successes = results
        .iter()
        .filter(|(status, _)| *status == StatusCode::OK)
        .count();
    assert_eq!(successes, 1, "exactly one concurrent open wins the budget");

    // Expiry/revocation of the share also ends the playback authorization.
    let before_revoke: (i32,) =
        sqlx::query_as("SELECT use_count FROM public_share WHERE public_id = $1")
            .bind(share_public)
            .fetch_one(&harness.db.pool)
            .await
            .expect("use count");
    assert_eq!(before_revoke.0, 1);
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/shares/{}", created["id"].as_str().expect("id")),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/api/v1/public/shares/{token}/tracks/{first}/stream"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "revocation ends playback");

    // A window that has elapsed cannot be renewed after the budget is spent.
    sqlx::query(
        "UPDATE public_share SET revoked_at = NULL, \
                playback_authorized_at = now() - interval '2 hours' \
         WHERE public_id = $1",
    )
    .bind(share_public)
    .execute(&harness.db.pool)
    .await
    .expect("expire playback window");
    let (status, _) = harness
        .json("GET", &format!("/api/v1/public/shares/{token}"), None, None)
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "an exhausted share cannot renew playback authorization"
    );
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/api/v1/public/shares/{token}/tracks/{first}/stream"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "the old window is bounded");

    harness.cleanup().await;
}

fn urlencoding(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(byte).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

#[tokio::test]
async fn metrics_require_operational_authority_and_expose_only_readiness_facts() {
    use melodee_api::store::operations;

    let harness = Harness::create("metrics", 1, 1).await;
    let (status, _) = harness
        .json("GET", "/api/v1/admin/metrics", Some(&harness.token_a), None)
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "a plain session cannot read metrics"
    );
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_jobs", "test")
        .await
        .expect("capability");
    let (status, headers, body) = harness
        .call(
            "GET",
            "/api/v1/admin/metrics",
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers["content-type"]
            .to_str()
            .expect("content type")
            .starts_with("text/plain")
    );
    let text = String::from_utf8(body).expect("utf8");
    assert!(text.contains("melodee_up 1"));
    assert!(text.contains("melodee_db_ready 1"));
    assert!(text.contains("melodee_storage_writable 1"));
    assert!(text.contains("melodee_build_info{version=\""));
    for forbidden in ["track", "account", "listening", "token"] {
        assert!(
            !text.contains(forbidden),
            "metrics must not expose {forbidden}"
        );
    }
    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn notifications_support_subscriptions_inbox_aggregation_and_channel_status() {
    use melodee_api::notify;
    use melodee_api::store::operations;

    let harness = Harness::create("notifications", 1, 1).await;
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");

    let (status, inbox) = harness
        .json("GET", "/api/v1/notifications", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(inbox["items"].as_array().expect("items").len(), 0);

    // Subscription contract validation.
    let (status, _) = harness
        .json(
            "PUT",
            "/api/v1/auth/notification-subscriptions",
            Some(&harness.token_a),
            Some(json!({ "items": [{ "channel": "sms", "minimumSeverity": "info", "enabled": true }] })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = harness
        .json(
            "PUT",
            "/api/v1/auth/notification-subscriptions",
            Some(&harness.token_a),
            Some(json!({ "items": [
                { "channel": "in_app", "minimumSeverity": "info", "enabled": true,
                  "eventKinds": ["test"] }
            ] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, subscriptions) = harness
        .json(
            "GET",
            "/api/v1/auth/notification-subscriptions",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    validate_against_published(
        &document,
        "/api/v1/auth/notification-subscriptions",
        "get",
        200,
        &subscriptions,
    )
    .unwrap_or_else(|errors| panic!("subscription schema: {errors:?}"));
    assert_eq!(subscriptions["items"][0]["channel"], "in_app");
    assert_eq!(subscriptions["items"][0]["eventKinds"][0], "test");

    // The admin test delivery fans out to subscribed in-app recipients.
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_jobs", "test")
        .await
        .expect("capability");
    let (status, tested) = harness
        .json(
            "POST",
            "/api/v1/admin/notifications/test",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{tested}");
    assert_eq!(tested["queued"], true);
    let (status, inbox) = harness
        .json("GET", "/api/v1/notifications", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{inbox}");
    validate_against_published(&document, "/api/v1/notifications", "get", 200, &inbox)
        .unwrap_or_else(|errors| panic!("inbox schema: {errors:?}"));
    assert_eq!(inbox["items"].as_array().expect("items").len(), 1);
    assert_eq!(inbox["items"][0]["occurrences"], 1);
    assert!(inbox["items"][0]["readAtMillis"].is_null());

    // Deduplicated events aggregate per recipient and reset the read state.
    let (status, _) = harness
        .json(
            "PUT",
            &format!(
                "/api/v1/notifications/{}/read",
                inbox["items"][0]["id"].as_str().expect("id")
            ),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    notify::publish(
        &harness.db.pool,
        "test",
        "warning",
        "Melodee test notification",
        Some("aggregate-1"),
        false,
        false,
    )
    .await
    .expect("publish");
    notify::publish(
        &harness.db.pool,
        "test",
        "warning",
        "Melodee test notification",
        Some("aggregate-1"),
        false,
        false,
    )
    .await
    .expect("publish");
    let (_, inbox) = harness
        .json("GET", "/api/v1/notifications", Some(&harness.token_a), None)
        .await;
    let items = inbox["items"].as_array().expect("items");
    assert_eq!(items.len(), 2);
    let aggregated = items
        .iter()
        .find(|item| item["occurrences"] == 2)
        .expect("aggregated notification");
    assert!(aggregated["readAtMillis"].is_null());
    let (status, marked) = harness
        .json(
            "PUT",
            "/api/v1/notifications/read-all",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        marked["updated"], 1,
        "only the unread aggregated row is updated"
    );
    let (_, unread) = harness
        .json(
            "GET",
            "/api/v1/notifications?unreadOnly=true",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(unread["items"].as_array().expect("items").len(), 0);
    let (status, _) = harness
        .json(
            "PUT",
            &format!(
                "/api/v1/notifications/{}/read",
                items[0]["id"].as_str().expect("id")
            ),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "already read is not found");

    // Severity threshold and event allowlist filtering.
    let (status, _) = harness
        .json(
            "PUT",
            "/api/v1/auth/notification-subscriptions",
            Some(&harness.token_a),
            Some(json!({ "items": [
                { "channel": "in_app", "minimumSeverity": "critical", "enabled": true,
                  "eventKinds": ["test"] }
            ] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let before = notify::inbox(&harness.db.pool, harness.account_a.as_uuid(), 100, false)
        .await
        .expect("inbox")
        .len();
    notify::publish(
        &harness.db.pool,
        "test",
        "warning",
        "Filtered warning",
        Some("filter-warning"),
        false,
        false,
    )
    .await
    .expect("publish");
    notify::publish(
        &harness.db.pool,
        "job.failure",
        "critical",
        "Filtered event kind",
        Some("filter-kind"),
        false,
        false,
    )
    .await
    .expect("publish");
    let after = notify::inbox(&harness.db.pool, harness.account_a.as_uuid(), 100, false)
        .await
        .expect("inbox")
        .len();
    assert_eq!(after, before, "severity and allowlist suppress delivery");
    notify::publish(
        &harness.db.pool,
        "test",
        "critical",
        "Allowed critical",
        Some("filter-critical"),
        false,
        false,
    )
    .await
    .expect("publish");
    let (_, inbox) = harness
        .json("GET", "/api/v1/notifications", Some(&harness.token_a), None)
        .await;
    assert!(
        inbox["items"]
            .as_array()
            .expect("items")
            .iter()
            .any(|item| item["summary"] == "Allowed critical")
    );

    // Email subscriptions report truthful delivery status without a contact or
    // SMTP configuration, and with a verified contact but no relay.
    let (status, _) = harness
        .json(
            "PUT",
            "/api/v1/auth/notification-subscriptions",
            Some(&harness.token_a),
            Some(json!({ "items": [
                { "channel": "email", "minimumSeverity": "info", "enabled": true }
            ] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    notify::publish(
        &harness.db.pool,
        "test",
        "info",
        "Email without contact",
        Some("email-no-contact"),
        false,
        false,
    )
    .await
    .expect("publish");
    let (_, admin_rows) = harness
        .json(
            "GET",
            "/api/v1/admin/notifications",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert!(admin_rows.as_array().expect("rows").iter().any(|row| {
        row["channel"] == "email" && row["lastErrorClass"] == "no_verified_contact"
    }));
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    melodee_api::auth::magic_link::add_contact(
        &harness.db.pool,
        melodee_api::auth::AccountId::from_public(harness.account_a),
        "notify@example.test",
        true,
        now,
    )
    .await
    .expect("contact");
    notify::publish(
        &harness.db.pool,
        "test",
        "info",
        "Email without relay",
        Some("email-no-relay"),
        false,
        false,
    )
    .await
    .expect("publish");
    let (_, admin_rows) = harness
        .json(
            "GET",
            "/api/v1/admin/notifications",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert!(admin_rows.as_array().expect("rows").iter().any(|row| {
        row["channel"] == "email" && row["lastErrorClass"] == "channel_unconfigured"
    }));

    // Automation credentials cannot use the interactive notification surface.
    let (status, issued) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "notify",
                "purpose": "test",
                "expiresAtMillis": now.as_millis() + 3_600_000,
                "scopes": ["operations.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    let script = issued["token"].as_str().expect("token");
    let (status, _) = harness
        .json("GET", "/api/v1/notifications", Some(script), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn opensubsonic_adapter_uses_canonical_services_and_revocable_credentials() {
    let harness = Harness::create("subsonic", 1, 1).await;
    let track = harness.track_ids[0].to_hyphenated();
    let release = harness.release_id.to_hyphenated();

    let (status, created) = harness
        .json(
            "POST",
            "/api/v1/auth/compatibility-credentials",
            Some(&harness.token_a),
            Some(json!({ "protocol": "subsonic", "label": "Test client" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let secret = created["secret"].as_str().expect("secret").to_owned();
    let username = created["username"].as_str().expect("username").to_owned();
    assert_eq!(secret.len(), 64);
    let (status, listed) = harness
        .json(
            "GET",
            "/api/v1/auth/compatibility-credentials?protocol=subsonic",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed["items"][0]["label"], "Test client");
    assert!(listed["items"][0].get("secret").is_none());

    let base = format!("/rest/{{operation}}?c=test&v=1.16.1&apiKey={secret}");
    let (status, headers, body) = harness
        .call(
            "GET",
            &base
                .replace("{operation}", "ping.view")
                .replace("&apiKey", "&f=json&apiKey"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers["content-type"]
            .to_str()
            .expect("ct")
            .starts_with("application/json")
    );
    let ping: Value = serde_json::from_slice(&body).expect("ping JSON");
    assert_eq!(ping["subsonic-response"]["status"], "ok");
    assert_eq!(ping["subsonic-response"]["version"], "1.16.1");
    assert_eq!(ping["subsonic-response"]["openSubsonic"], true);
    assert_eq!(ping["subsonic-response"]["type"], "melodee");

    // XML envelope and escaping, plus credential username/password auth.
    let mut encoded = String::with_capacity(secret.len() * 2);
    {
        use std::fmt::Write as _;
        for byte in secret.as_bytes() {
            let _ = write!(encoded, "{byte:02x}");
        }
    }
    let xml_path = format!("/rest/ping.view?c=test&v=1.16.1&u={username}&p=enc:{encoded}");
    let (status, headers, body) = harness.call("GET", &xml_path, None, None, &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers["content-type"]
            .to_str()
            .expect("ct")
            .starts_with("application/xml")
    );
    let xml = String::from_utf8(body).expect("xml");
    assert!(xml.contains("status=\"ok\""));
    assert!(xml.contains("openSubsonic=\"true\""));

    // Wrong/missing credentials and unsupported token auth are protocol failures.
    let (status, _, body) = harness
        .call(
            "GET",
            "/rest/ping.view?c=test&v=1.16.1&f=json",
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let error: Value = serde_json::from_slice(&body).expect("error JSON");
    assert_eq!(error["subsonic-response"]["status"], "failed");
    assert_eq!(error["subsonic-response"]["error"]["code"], 40);
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/rest/ping.view?c=test&v=1.16.1&u={username}&t=deadbeef&s=abcd&f=json"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let auth = format!("apiKey={secret}&f=json");
    let (_, artists) = harness
        .call_json(&format!("/rest/getArtists.view?c=test&v=1.16.1&{auth}"))
        .await;
    assert_eq!(artists["subsonic-response"]["status"], "ok", "{artists}");
    let index = artists["subsonic-response"]["artists"]["index"]
        .as_array()
        .expect("indexes");
    assert_ne!(index.len(), 0);
    let artist_id = index[0]["artist"][0]["id"].as_str().expect("artist");
    let (_, artist) = harness
        .call_json(&format!(
            "/rest/getArtist.view?c=test&v=1.16.1&id={artist_id}&{auth}"
        ))
        .await;
    assert_eq!(
        artist["subsonic-response"]["artist"]["id"], artist_id,
        "{artist}"
    );
    let (_, album) = harness
        .call_json(&format!(
            "/rest/getAlbum.view?c=test&v=1.16.1&id={release}&{auth}"
        ))
        .await;
    assert_eq!(
        album["subsonic-response"]["album"]["songCount"], 1,
        "{album}"
    );
    // coverArt is always a requestable owner id: the Album cover is the Release
    // id and the Artist cover is the Artist id, with or without stored artwork.
    assert_eq!(
        album["subsonic-response"]["album"]["coverArt"], release,
        "{album}"
    );
    assert_eq!(
        artist["subsonic-response"]["artist"]["coverArt"], artist_id,
        "{artist}"
    );
    let (status, headers, _) = harness
        .call(
            "GET",
            &format!("/rest/getCoverArt.view?c=test&v=1.16.1&id={release}&size=300&{auth}"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FOUND,
        "a missing cover must redirect to the placeholder, not return 404"
    );
    let cover_location = headers["location"]
        .to_str()
        .expect("cover location")
        .to_owned();
    assert_eq!(
        cover_location,
        format!("/api/v1/artworks/release/{release}"),
        "an unregistered cover resolves to the owner placeholder route"
    );
    let (status, headers, body) = harness.call("GET", &cover_location, None, None, &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "image/jpeg");
    assert_eq!(&body[..2], &[0xFF, 0xD8], "placeholder JPEG magic");
    let (_, search) = harness
        .call_json(&format!(
            "/rest/search3.view?c=test&v=1.16.1&query=Api&{auth}"
        ))
        .await;
    assert_ne!(
        search["subsonic-response"]["searchResult3"]["song"]
            .as_array()
            .expect("songs")
            .len(),
        0
    );
    let (_, albums) = harness
        .call_json(&format!(
            "/rest/getAlbumList2.view?c=test&v=1.16.1&type=newest&{auth}"
        ))
        .await;
    assert_ne!(
        albums["subsonic-response"]["albumList2"]["album"]
            .as_array()
            .unwrap_or_else(|| panic!("albums: {albums}"))
            .len(),
        0
    );

    // Ranged streaming passes through canonical bytes.
    let (status, headers, body) = harness
        .call(
            "GET",
            &format!("/rest/stream.view?c=test&v=1.16.1&id={track}&{auth}"),
            None,
            None,
            &[("range", "bytes=0-49")],
        )
        .await;
    assert_eq!(
        status,
        StatusCode::PARTIAL_CONTENT,
        "{}",
        String::from_utf8_lossy(&body)
    );
    assert_eq!(body.len(), 50);
    assert!(
        headers["etag"]
            .to_str()
            .expect("etag")
            .starts_with("\"sha256:")
    );

    // Favorites and ratings are the same canonical listener facts.
    let (_, _) = harness
        .call_json(&format!(
            "/rest/star.view?c=test&v=1.16.1&id={track}&{auth}"
        ))
        .await;
    let (_, starred) = harness
        .call_json(&format!("/rest/getStarred2.view?c=test&v=1.16.1&{auth}"))
        .await;
    assert!(
        starred["subsonic-response"]["starred2"]["song"]
            .as_array()
            .expect("songs")
            .iter()
            .any(|song| song["id"] == track)
    );
    let (_, _) = harness
        .call_json(&format!(
            "/rest/setRating.view?c=test&v=1.16.1&id={track}&rating=4&{auth}"
        ))
        .await;
    let (_, state) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(state["rating"], 4, "rating is visible to the native API");
    let (_, scrobbled) = harness
        .call_json(&format!(
            "/rest/scrobble.view?c=test&v=1.16.1&id={track}&submission=true&{auth}"
        ))
        .await;
    assert_eq!(
        scrobbled["subsonic-response"]["status"], "ok",
        "{scrobbled}"
    );
    let stored_events: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint FROM listening_event WHERE playback_source = 'opensubsonic'",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("scrobbles");
    assert_eq!(
        stored_events, 1,
        "the scrobble is stored under canonical identity"
    );
    let (_, _) = harness
        .call_json(&format!(
            "/rest/unstar.view?c=test&v=1.16.1&id={track}&{auth}"
        ))
        .await;

    // Playlists use the shared occurrence-preserving store.
    let (status, _, body) = harness
        .call(
            "GET",
            &format!(
                "/rest/createPlaylist.view?c=test&v=1.16.1&name=Client+Set&songId={track}&{auth}"
            ),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let created_playlist: Value = serde_json::from_slice(&body).expect("playlist JSON");
    let playlist_id = created_playlist["subsonic-response"]["playlist"]["id"]
        .as_str()
        .expect("playlist id")
        .to_owned();
    let (_, detail) = harness
        .call_json(&format!(
            "/rest/getPlaylist.view?c=test&v=1.16.1&id={playlist_id}&{auth}"
        ))
        .await;
    assert_eq!(
        detail["subsonic-response"]["playlist"]["entry"][0]["id"],
        track
    );
    let (_, updated) = harness
        .call_json(&format!(
            "/rest/updatePlaylist.view?c=test&v=1.16.1&playlistId={playlist_id}&songIdToAdd={track}&{auth}"
        ))
        .await;
    assert_eq!(updated["subsonic-response"]["status"], "ok", "{updated}");
    let (_, detail) = harness
        .call_json(&format!(
            "/rest/getPlaylist.view?c=test&v=1.16.1&id={playlist_id}&{auth}"
        ))
        .await;
    assert_eq!(
        detail["subsonic-response"]["playlist"]["entry"]
            .as_array()
            .expect("entries")
            .len(),
        2,
        "the same Track occurs twice intentionally"
    );
    let (_, _) = harness
        .call_json(&format!(
            "/rest/deletePlaylist.view?c=test&v=1.16.1&id={playlist_id}&{auth}"
        ))
        .await;
    let (_, playlists) = harness
        .call_json(&format!("/rest/getPlaylists.view?c=test&v=1.16.1&{auth}"))
        .await;
    assert_eq!(
        playlists["subsonic-response"]["playlists"]["playlist"]
            .as_array()
            .expect("playlists")
            .len(),
        0
    );

    // Cross-account isolation: another account cannot see the private playlist.
    let (status, other) = harness
        .json(
            "POST",
            "/api/v1/auth/compatibility-credentials",
            Some(&harness.token_b),
            Some(json!({ "protocol": "subsonic", "label": "Other" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let other_secret = other["secret"].as_str().expect("secret");
    let (_, private) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            Some(&harness.token_a),
            Some(json!({ "title": "Private Set", "kind": "static", "visibility": "private" })),
        )
        .await;
    let private_id = private["id"].as_str().expect("id");
    let (status, _, body) = harness
        .call(
            "GET",
            &format!(
                "/rest/getPlaylist.view?c=test&v=1.16.1&id={private_id}&apiKey={other_secret}&f=json"
            ),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK, "protocol errors use HTTP 200");
    let failure: Value = serde_json::from_slice(&body).expect("failure JSON");
    assert_eq!(failure["subsonic-response"]["status"], "failed");
    assert_eq!(failure["subsonic-response"]["error"]["code"], 70);

    // Revocation is immediate.
    let credential_id = created["id"].as_str().expect("id");
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/auth/compatibility-credentials/{credential_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/rest/ping.view?c=test&v=1.16.1&{auth}"),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn jellyfin_music_surface_uses_canonical_items_and_revocable_credentials() {
    let harness = Harness::create("jellyfin", 1, 1).await;
    let track = harness.track_ids[0].to_hyphenated();
    let track32 = harness.track_ids[0].as_uuid().simple().to_string();
    let release32 = harness.release_id.as_uuid().simple().to_string();
    let account32 = harness.account_a.as_uuid().simple().to_string();

    let (status, created) = harness
        .json(
            "POST",
            "/api/v1/auth/compatibility-credentials",
            Some(&harness.token_a),
            Some(json!({ "protocol": "jellyfin", "label": "Jellyfin client" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let secret = created["secret"].as_str().expect("secret").to_owned();

    let (status, public) = harness.json("GET", "/System/Info/Public", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(public["ServerName"], "Melodee");
    assert_eq!(public["StartupWizardCompleted"], true);

    let (status, session) = harness
        .json(
            "POST",
            "/Users/AuthenticateByName",
            None,
            Some(json!({ "Username": account32, "Pw": secret })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{session}");
    assert_eq!(session["AccessToken"], secret);
    assert_eq!(session["User"]["Id"], account32);
    let (status, _) = harness
        .json(
            "POST",
            "/Users/AuthenticateByName",
            None,
            Some(json!({ "Username": account32, "Pw": "0".repeat(64) })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let auth = [("x-emby-token", secret.as_str())];
    let (status, me, _) = {
        let (status, headers, body) = harness.call("GET", "/Users/Me", None, None, &auth).await;
        let _ = headers;
        let value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        (status, value, body)
    };
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["Id"], account32);
    let (status, _, _) = harness
        .call(
            "GET",
            "/Users/Me",
            None,
            None,
            &[("x-emby-token", "0".repeat(64).as_str())],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _) = harness
        .json(
            "GET",
            &format!("/Users/{account32}/Views"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "an interactive native session is not a protocol credential"
    );
    let (status, _) = harness
        .json(
            "GET",
            &format!("/Users/{account32}/Views"),
            Some(&secret),
            None,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the protocol credential is accepted as a Bearer token"
    );
    let (status, headers, body) = harness
        .call(
            "GET",
            &format!("/Users/{account32}/Views"),
            None,
            None,
            &auth,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers["content-type"]
            .to_str()
            .expect("ct")
            .starts_with("application/json")
    );
    let views: Value = serde_json::from_slice(&body).expect("views");
    assert_eq!(views["Items"][0]["CollectionType"], "music");
    let library = views["Items"][0]["Id"]
        .as_str()
        .expect("library")
        .to_owned();

    let (_, _, body) = harness
        .call(
            "GET",
            &format!("/Items?parentId={library}&includeItemTypes=MusicAlbum"),
            None,
            None,
            &auth,
        )
        .await;
    let albums: Value = serde_json::from_slice(&body).expect("albums");
    assert_eq!(albums["Items"][0]["Id"], release32);
    assert!(
        albums["Items"][0]["AlbumArtists"][0]["Id"]
            .as_str()
            .is_some()
    );
    let (_, _, body) = harness
        .call(
            "GET",
            &format!("/Items?parentId={release32}&includeItemTypes=Audio"),
            None,
            None,
            &auth,
        )
        .await;
    let songs: Value = serde_json::from_slice(&body).expect("songs");
    assert_eq!(songs["Items"][0]["Id"], track32, "{songs}");
    assert_eq!(songs["Items"][0]["Type"], "Audio");
    assert!(songs["Items"][0]["RunTimeTicks"].as_i64().unwrap_or(0) > 0);
    let (_, _, body) = harness
        .call(
            "GET",
            "/Items?searchTerm=Api&includeItemTypes=Audio",
            None,
            None,
            &auth,
        )
        .await;
    let search: Value = serde_json::from_slice(&body).expect("search");
    assert!(
        search["Items"]
            .as_array()
            .expect("items")
            .iter()
            .any(|item| item["Id"] == track32)
    );
    let (_, _, body) = harness
        .call("GET", &format!("/Items/{track32}"), None, None, &auth)
        .await;
    let item: Value = serde_json::from_slice(&body).expect("item");
    assert_eq!(item["Id"], track32);
    assert_eq!(item["AlbumId"], release32);
    assert_eq!(item["UserData"]["IsFavorite"], false);
    // The fixture registers no artwork, so the adapter must answer with the
    // placeholder redirect instead of a 404 that aborts the client image load.
    let (status, headers, _) = harness
        .call(
            "GET",
            &format!("/Items/{track32}/Images/Primary"),
            None,
            None,
            &auth,
        )
        .await;
    assert_eq!(status, StatusCode::FOUND);
    let placeholder = headers["location"]
        .to_str()
        .expect("placeholder location")
        .to_owned();
    assert!(
        placeholder.starts_with("/api/v1/artworks/track/"),
        "{placeholder}"
    );
    let (status, headers, body) = harness.call("GET", &placeholder, None, None, &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "image/jpeg");
    assert_eq!(&body[..2], &[0xFF, 0xD8], "placeholder JPEG magic");

    let (status, _, stream) = harness
        .call(
            "GET",
            &format!("/Audio/{track32}/stream"),
            None,
            None,
            &[("x-emby-token", secret.as_str()), ("range", "bytes=0-63")],
        )
        .await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(stream.len(), 64);

    // Favorites and likes are canonical listener facts.
    let (status, _, _) = harness
        .call(
            "POST",
            &format!("/Users/{account32}/FavoriteItems/{track32}"),
            None,
            None,
            &auth,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, state) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(state["favorite"], true);
    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("/Users/{account32}/FavoriteItems/{track32}"),
            None,
            None,
            &auth,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = harness
        .call(
            "POST",
            &format!("/Users/{account32}/Items/{track32}/Rating?likes=true"),
            None,
            None,
            &auth,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, state) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track}/listener-state"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(state["rating"], 5);

    // A start request records presence only; the stopped request records the play.
    let (status, _, _) = harness
        .call(
            "POST",
            "/Sessions/Playing",
            None,
            Some(json!({
                "ItemId": track32,
                "PositionTicks": 0i64,
                "Client": "Jellyfin Web"
            })),
            &auth,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (presence, protocol): (i64, String) = sqlx::query_as(
        "SELECT count(*)::bigint, min(protocol) FROM playback_presence WHERE protocol = 'jellyfin'",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("jellyfin presence");
    assert_eq!(presence, 1);
    assert_eq!(protocol, "jellyfin");

    // A stopped session records a canonical Jellyfin listening event.
    let (status, _, _) = harness
        .call(
            "POST",
            "/Sessions/Playing/Stopped",
            None,
            Some(json!({ "ItemId": track32, "PositionTicks": 1_000_000_000i64 })),
            &auth,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint FROM listening_event WHERE playback_source = 'jellyfin'",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("events");
    assert_eq!(events, 1);

    // Playlists use the shared occurrence-preserving store.
    let (status, _, body) = harness
        .call(
            "POST",
            "/Playlists",
            None,
            Some(json!({ "Name": "Jellyfin Set" })),
            &auth,
        )
        .await;
    let playlist: Value = serde_json::from_slice(&body).expect("playlist");
    assert_eq!(status, StatusCode::OK, "{playlist}");
    let playlist_id = playlist["Id"].as_str().expect("playlist id").to_owned();
    let (status, _, _) = harness
        .call(
            "POST",
            &format!("/Playlists/{playlist_id}/Items?ids={track32}"),
            None,
            None,
            &auth,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, _, body) = harness
        .call(
            "GET",
            &format!("/Playlists/{playlist_id}"),
            None,
            None,
            &auth,
        )
        .await;
    let detail: Value = serde_json::from_slice(&body).expect("playlist detail");
    assert_eq!(detail["ChildCount"], 1);
    assert_eq!(detail["Items"][0]["Id"], track32);
    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("/Playlists/{playlist_id}"),
            None,
            None,
            &auth,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, _, body) = harness.call("GET", "/Playlists", None, None, &auth).await;
    let playlists: Value = serde_json::from_slice(&body).expect("playlists");
    assert_eq!(playlists["TotalRecordCount"], 0);

    // Cross-account isolation.
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/Users/{account32}/Views"),
            None,
            None,
            &auth,
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    harness.cleanup().await;
}

#[tokio::test]
async fn provider_artwork_fetch_is_enabled_without_an_allowlist_and_rejects_non_public_targets() {
    use melodee_api::store::operations;

    let harness = Harness::create_without_provider_allowlist("artwork-fetch-public", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let release = harness.release_id.to_hyphenated();

    // With no allowlist configured the operation is enabled; malformed,
    // credentialed and non-public URLs are rejected by policy before any
    // network request rather than by the old "not configured" 503 gate.
    for url in [
        "not-a-url",
        "https://user:secret@imgs.search.brave.com/cover.jpg",
        "http://127.0.0.1:1/cover.png",
        "https://127.0.0.1/cover.png",
        "https://10.0.0.1/cover.png",
    ] {
        let (status, error) = harness
            .json(
                "POST",
                &format!("/api/v1/admin/artworks/release/{release}/fetch"),
                Some(&harness.token_a),
                Some(serde_json::json!({ "url": url })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{url}: {error}");
        assert_eq!(
            error["error"]["code"], "invalid_provider_url",
            "{url}: {error}"
        );
    }
    let circuits = melodee_api::store::provider_circuit::list(&harness.db.pool)
        .await
        .expect("circuits");
    assert!(
        circuits.is_empty(),
        "client-policy rejections must not open the host circuit: {circuits:?}"
    );

    harness.cleanup().await;
}

#[tokio::test]
async fn configured_artwork_limit_applies_to_catalog_and_avatar_uploads() {
    use melodee_api::store::operations;

    let limit = 3 * 1024 * 1024;
    let harness = Harness::create_with_artwork_limit("artwork-upload-limit", limit).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let release = harness.release_id.to_hyphenated();

    let (status, capabilities) = harness
        .json("GET", "/api/v1/capabilities", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{capabilities}");
    assert_eq!(capabilities["maxArtworkBytes"], limit as u64);

    let over_limit = vec![0_u8; limit + 1];
    let (status, _, _) = harness
        .call_raw(
            "POST",
            &format!("/api/v1/admin/artworks/release/{release}"),
            Some(&harness.token_a),
            "image/png",
            over_limit.clone(),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::PAYLOAD_TOO_LARGE,
        "catalog artwork must use the configured route limit"
    );
    let (status, _, _) = harness
        .call_raw(
            "POST",
            "/api/v1/profile/avatar",
            Some(&harness.token_a),
            "image/png",
            over_limit,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::PAYLOAD_TOO_LARGE,
        "the self avatar route must use the configured route limit"
    );

    // A body above Axum's historical 2 MiB default but below the configured
    // limit must reach image validation instead of being rejected by the route.
    let over_old_default = vec![0_u8; 2 * 1024 * 1024 + 512];
    let (status, _, _) = harness
        .call_raw(
            "POST",
            &format!("/api/v1/admin/artworks/release/{release}"),
            Some(&harness.token_a),
            "image/png",
            over_old_default.clone(),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = harness
        .call_raw(
            "POST",
            "/api/v1/profile/avatar",
            Some(&harness.token_a),
            "image/png",
            over_old_default,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    harness.cleanup().await;
}

#[tokio::test]
async fn provider_artwork_fetch_uses_the_configured_maximum() {
    use axum::routing::get;
    use melodee_api::store::operations;

    let harness = Harness::create_with_artwork_limit("provider-artwork-limit", 1024).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let payload = axum::body::Bytes::from(vec![0_u8; 2048]);
    let app = axum::Router::new().route(
        "/cover.png",
        get(move || {
            let payload = payload.clone();
            async move { ([(axum::http::header::CONTENT_TYPE, "image/png")], payload) }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener");
    let address = listener.local_addr().expect("address");
    tokio::spawn(async move { axum::serve(listener, app).await.expect("serve") });

    let release = harness.release_id.to_hyphenated();
    let (status, error) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/artworks/release/{release}/fetch"),
            Some(&harness.token_a),
            Some(serde_json::json!({
                "url": format!("http://127.0.0.1:{}/cover.png", address.port())
            })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
    assert_eq!(error["error"]["code"], "provider_image_too_large");

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn provider_artwork_fetch_is_allowlisted_bounded_and_imported() {
    use axum::routing::get;
    use melodee_api::store::operations;
    use std::process::Command;

    let harness = Harness::create("provider-artwork", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let source = std::env::temp_dir().join(format!(
        "melodee-provider-source-{}-{}.png",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    let generated = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=640x480:d=1,drawbox=x=0:y=0:w=320:h=240:color=gray:t=fill",
        ])
        .args(["-frames:v", "1"])
        .arg(&source)
        .status()
        .expect("ffmpeg");
    assert!(generated.success());
    let image = std::fs::read(&source).expect("image");
    let _ = std::fs::remove_file(&source);
    let bytes = axum::body::Bytes::from(image);
    let app = axum::Router::new().route(
        "/cover.png",
        get(move || {
            let bytes = bytes.clone();
            async move { ([(axum::http::header::CONTENT_TYPE, "image/png")], bytes) }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener");
    let address = listener.local_addr().expect("address");
    tokio::spawn(async move { axum::serve(listener, app).await.expect("serve") });

    let release = harness.release_id.to_hyphenated();
    let (status, artwork) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/artworks/release/{release}/fetch"),
            Some(&harness.token_a),
            Some(serde_json::json!({ "url": format!("http://127.0.0.1:{}/cover.png", address.port()) })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{artwork}");
    assert_eq!(artwork["width"], 640);
    let base = artwork["basePath"].as_str().expect("base path");
    let (status, headers, body) = harness
        .call(
            "GET",
            &format!("{base}/100"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "image/jpeg");
    assert_eq!(&body[..2], &[0xFF, 0xD8]);

    // A host outside the explicit allowlist and insecure public HTTP are refused.
    for url in [
        "https://example.com/cover.png",
        "http://127.0.0.1.evil.test/cover.png",
    ] {
        let (status, error) = harness
            .json(
                "POST",
                &format!("/api/v1/admin/artworks/release/{release}/fetch"),
                Some(&harness.token_a),
                Some(serde_json::json!({ "url": url })),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
        assert_eq!(error["error"]["code"], "invalid_provider_url");
    }

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn artwork_cache_budget_prunes_retired_variants_and_protects_current() {
    use melodee_api::store::operations;
    use std::process::Command;

    fn generate(path: &std::path::Path, color: &str) {
        let status = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                &format!(
                    "color=c={color}:s=600x600:d=1,drawbox=x=0:y=0:w=300:h=300:color=gray:t=fill"
                ),
            ])
            .args(["-frames:v", "1"])
            .arg(path)
            .status()
            .expect("ffmpeg");
        assert!(status.success());
    }

    let harness = Harness::create("artwork-budget", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let release = harness.release_id.to_hyphenated();
    let mut bases = Vec::new();
    for color in ["red", "blue"] {
        let source = std::env::temp_dir().join(format!(
            "melodee-budget-{color}-{}-{}.png",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        generate(&source, color);
        let bytes = std::fs::read(&source).expect("image");
        let _ = std::fs::remove_file(&source);
        let (status, _, body) = harness
            .call_raw(
                "POST",
                &format!("/api/v1/admin/artworks/release/{release}"),
                Some(&harness.token_a),
                "image/png",
                bytes,
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        let artwork: Value = serde_json::from_slice(&body).expect("artwork");
        bases.push(artwork["basePath"].as_str().expect("base").to_owned());
    }
    let (status, budget) = harness
        .json(
            "POST",
            "/api/v1/admin/artworks/prune-cache",
            Some(&harness.token_a),
            Some(json!({ "maxBytes": 1 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{budget}");
    assert!(budget["beforeBytes"].as_i64().expect("before") > 0);
    assert_eq!(budget["removedVariants"], 3);
    assert_eq!(budget["filesRemoved"], 3);
    // The retired revision's derivatives are gone; the current revision remains
    // because the source/current artwork is never evicted by this cache budget.
    let (status, _, _) = harness
        .call_raw("GET", &format!("{}/100", bases[0]), None, "", Vec::new())
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = harness
        .call_raw("GET", &format!("{}/100", bases[1]), None, "", Vec::new())
        .await;
    assert_eq!(status, StatusCode::OK);
    let remaining: i64 = sqlx::query_scalar("SELECT count(*) FROM artwork_variant")
        .fetch_one(&harness.db.pool)
        .await
        .expect("remaining");
    assert_eq!(remaining, 3);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // desktop device grant covers request, scopes and refresh
async fn device_authorization_accepts_the_desktop_client_id() {
    let harness = Harness::create("device-grant-meloamp", 1, 1).await;
    let scopes = serde_json::json!([
        "catalog.read",
        "catalog.favorite.write",
        "listener.read",
        "listener.write",
        "playback.report"
    ]);
    let (status, started) = harness
        .json(
            "POST",
            "/api/v1/auth/device/code",
            None,
            Some(serde_json::json!({ "clientId": "meloamp", "scopes": scopes })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    let device_code = started["deviceCode"].as_str().expect("device code");
    let user_code = started["userCode"].as_str().expect("user code");

    let (status, approval) = harness
        .json(
            "GET",
            &format!("/api/v1/auth/device/approval?userCode={user_code}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{approval}");
    assert_eq!(approval["clientId"], "meloamp");

    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/device/approve",
            Some(&harness.token_a),
            Some(serde_json::json!({
                "userCode": user_code,
                "clientId": "meloamp",
                "scopes": scopes,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, token) = harness
        .json(
            "POST",
            "/api/v1/auth/device/token",
            None,
            Some(serde_json::json!({ "clientId": "meloamp", "deviceCode": device_code })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{token}");
    assert_eq!(token["tokenType"], "Bearer");
    let access = token["accessToken"].as_str().expect("access token");
    let (status, tracks) = harness
        .json("GET", "/api/v1/tracks", Some(access), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{tracks}");
    let track = harness.track_ids[0].to_hyphenated();

    // Granted scopes work: favourite write, rating write, listener-state read.
    let (status, favorite) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{track}/favorite"),
            Some(access),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{favorite}");
    assert_eq!(favorite["favorite"], true);
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{track}/rating"),
            Some(access),
            Some(serde_json::json!({ "rating": 4 })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, state) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track}/listener-state"),
            Some(access),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{state}");
    assert_eq!(state["favorite"], true);
    assert_eq!(state["rating"], 4);
    assert_eq!(state["disliked"], false);

    // Browser-session-only routes stay closed to a device credential.
    let (status, me) = harness.json("GET", "/api/v1/me", Some(access), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{me}");

    // An id outside the registered set is refused before any code is stored.
    let (status, unknown) = harness
        .json(
            "POST",
            "/api/v1/auth/device/code",
            None,
            Some(serde_json::json!({ "clientId": "someone-elses-app", "scopes": scopes })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{unknown}");
    assert_eq!(unknown["error"]["code"], "invalid_client");

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn device_authorization_issues_one_scoped_cli_credential_after_approval() {
    let harness = Harness::create("device-grant", 1, 1).await;
    let (status, started) = harness
        .json(
            "POST",
            "/api/v1/auth/device/code",
            None,
            Some(serde_json::json!({
                "clientId": "melodee-cli",
                "scopes": ["catalog.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    assert_eq!(
        started["verificationUri"], "http://127.0.0.1:3080/auth/device",
        "clients must receive an absolute verification URI"
    );
    let device_code = started["deviceCode"].as_str().expect("device code");
    let user_code = started["userCode"].as_str().expect("user code");

    let (status, approval) = harness
        .json(
            "GET",
            &format!("/api/v1/auth/device/approval?userCode={user_code}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{approval}");
    assert_eq!(approval["accountId"], harness.account_a.to_string());
    assert_eq!(approval["clientId"], "melodee-cli");
    assert_eq!(approval["scopes"][0], "catalog.read");
    assert!(approval["expiresAtMs"].is_number());
    let (status, pending) = harness
        .json(
            "POST",
            "/api/v1/auth/device/token",
            None,
            Some(serde_json::json!({
                "clientId": "melodee-cli",
                "deviceCode": device_code,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(pending["error"]["code"], "authorization_pending");

    let (status, approved) = harness
        .json(
            "POST",
            "/api/v1/auth/device/approve",
            Some(&harness.token_a),
            Some(serde_json::json!({
                "userCode": user_code,
                "clientId": "melodee-cli",
                "scopes": ["catalog.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{approved}");
    assert_eq!(approved["scopes"][0], "catalog.read");

    let (status, token) = harness
        .json(
            "POST",
            "/api/v1/auth/device/token",
            None,
            Some(serde_json::json!({
                "clientId": "melodee-cli",
                "deviceCode": device_code,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{token}");
    let access = token["accessToken"].as_str().expect("access token");
    let (status, _) = harness
        .json("GET", "/api/v1/tracks", Some(access), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let logins: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth_event WHERE kind = 'auth.login' AND reason_code LIKE '%device%'",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("device login event");
    assert_eq!(logins, 1);
    // One-time consumption.
    let (status, replay) = harness
        .json(
            "POST",
            "/api/v1/auth/device/token",
            None,
            Some(serde_json::json!({
                "clientId": "melodee-cli",
                "deviceCode": device_code,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(replay["error"]["code"], "expired_token");
    // Denial is terminal and yields access_denied without a credential.
    let (_, denied) = harness
        .json(
            "POST",
            "/api/v1/auth/device/code",
            None,
            Some(serde_json::json!({
                "clientId": "melodee-cli",
                "scopes": ["catalog.read"],
            })),
        )
        .await;
    let denied_device = denied["deviceCode"].as_str().expect("device code");
    let denied_user = denied["userCode"].as_str().expect("user code");
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/device/deny",
            Some(&harness.token_a),
            Some(serde_json::json!({ "userCode": denied_user })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, denied_poll) = harness
        .json(
            "POST",
            "/api/v1/auth/device/token",
            None,
            Some(serde_json::json!({
                "clientId": "melodee-cli",
                "deviceCode": denied_device,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(denied_poll["error"]["code"], "access_denied");

    // Approval attempts are budgeted per account in a 15-minute window.
    let (_, rate_limited_code) = harness
        .json(
            "POST",
            "/api/v1/auth/device/code",
            None,
            Some(serde_json::json!({
                "clientId": "melodee-cli",
                "scopes": ["catalog.read"],
            })),
        )
        .await;
    let rate_limited_user = rate_limited_code["userCode"].as_str().expect("user code");
    sqlx::query(
        "INSERT INTO auth_device_attempt (account_id, attempted_at) \
         SELECT a.id, now() FROM account a CROSS JOIN generate_series(1, 10) \
         WHERE a.display_name = 'Api Tester A'",
    )
    .execute(&harness.db.pool)
    .await
    .expect("attempts");
    let (status, limited) = harness
        .json(
            "POST",
            "/api/v1/auth/device/approve",
            Some(&harness.token_a),
            Some(serde_json::json!({
                "userCode": rate_limited_user,
                "clientId": "melodee-cli",
                "scopes": ["catalog.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(limited["error"]["code"], "too_many_device_attempts");

    // A different client id is rejected before code lookup.
    let (status, invalid) = harness
        .json(
            "POST",
            "/api/v1/auth/device/code",
            None,
            Some(serde_json::json!({
                "clientId": "other-client",
                "scopes": ["catalog.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(invalid["error"]["code"], "invalid_client");

    harness.cleanup().await;
}

#[tokio::test]
async fn legacy_reconciliation_reports_candidates_without_writing_catalog() {
    use melodee_api::store::operations;

    let harness = Harness::create("legacy-reconcile", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM track")
        .fetch_one(&harness.db.pool)
        .await
        .expect("tracks");
    let (status, report) = harness
        .json(
            "POST",
            "/api/v1/admin/legacy/reconcile",
            Some(&harness.token_a),
            Some(json!({
                "schemaVersion": 1,
                "tracks": [
                    {"Id": "legacy-1", "Title": "Api Song 1", "Duration": 1000},
                    {"Id": "legacy-2", "Title": "No Such Song", "Duration": 1000},
                ],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["rows"], 2);
    assert_eq!(report["matched"], 1);
    assert_eq!(report["unmatched"], 1);
    assert_eq!(report["ambiguous"], 0);
    assert_eq!(report["writes"], false);
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    validate_against_published(
        &document,
        "/api/v1/admin/legacy/reconcile",
        "post",
        200,
        &report,
    )
    .unwrap_or_else(|errors| panic!("legacy reconcile schema failed: {errors:?}\n{report}"));
    assert_eq!(report["outcomes"][0]["status"], "matched");
    assert_eq!(
        report["outcomes"][0]["candidates"][0]["trackId"],
        harness.track_ids[0].to_hyphenated()
    );
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM track")
        .fetch_one(&harness.db.pool)
        .await
        .expect("tracks");
    assert_eq!(after, before, "reconciliation must not write Catalog rows");

    harness.cleanup().await;
}

#[tokio::test]
async fn legacy_reconciliation_duration_hints_follow_asymmetric_rule() {
    use melodee_api::store::operations;

    let harness = Harness::create("legacy-reconcile-duration", 12, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let track = harness.track_ids[0].to_hyphenated();
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    let title = detail["title"].as_str().expect("title").to_owned();
    let duration_ms = detail["durationMs"].as_i64().expect("duration");
    let (status, report) = harness
        .json(
            "POST",
            "/api/v1/admin/legacy/reconcile",
            Some(&harness.token_a),
            Some(json!({
                "schemaVersion": 1,
                "tracks": [
                    {
                        "Id": "legacy-longer-native",
                        "Title": title,
                        "Duration": duration_ms - 5_000,
                    },
                    {
                        "Id": "legacy-native-too-short",
                        "Title": title,
                        "Duration": duration_ms + 5_000,
                    },
                ],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["rows"], 2);
    assert_eq!(report["matched"], 1);
    assert_eq!(report["unmatched"], 1);
    assert_eq!(report["ambiguous"], 0);
    assert_eq!(report["writes"], false);
    assert_eq!(report["outcomes"][0]["status"], "matched");
    assert_eq!(
        report["outcomes"][0]["candidates"][0]["trackId"],
        harness.track_ids[0].to_hyphenated()
    );
    assert_eq!(report["outcomes"][1]["status"], "unmatched");
    assert_eq!(report["outcomes"][1]["candidates"], json!([]));

    harness.cleanup().await;
}

#[tokio::test]
async fn passkey_registration_rejects_aaguid_outside_the_allowlist() {
    use base64::Engine;

    let harness = Harness::create_with_options(
        "passkey-aaguid",
        1,
        1,
        None,
        Some(vec!["11111111111111111111111111111111".to_owned()]),
    )
    .await;
    let authenticator = TestAuthenticator::new();
    let (status, challenge) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/register/start",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let challenge_text = challenge["challenge"].as_str().expect("challenge");
    let (_, client_data_json) = client_data("webauthn.create", challenge_text);
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/register/finish",
            Some(&harness.token_a),
            Some(serde_json::json!({
                "id": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&authenticator.credential_id),
                "transports": ["internal"],
                "attestationObject": base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(authenticator.attestation_object()),
                "clientDataJSON": client_data_json,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
    assert_eq!(error["error"]["code"], "passkey_attestation_not_allowed");
    let credentials: i64 = sqlx::query_scalar("SELECT count(*) FROM auth_passkey_credential")
        .fetch_one(&harness.db.pool)
        .await
        .expect("credentials");
    assert_eq!(credentials, 0);
    // The disallowed authenticator is rejected before any protected object is
    // published, so there is nothing to retire or clean up.
    let objects: i64 = sqlx::query_scalar("SELECT count(*) FROM auth_protected_object")
        .fetch_one(&harness.db.pool)
        .await
        .expect("objects");
    assert_eq!(objects, 0, "no protected object may be persisted");

    harness.cleanup().await;
}

fn resolve_schema_refs(value: &mut Value, root: &Value) {
    if let Some(reference) = value.get("$ref").and_then(Value::as_str) {
        let name = reference
            .strip_prefix("#/components/schemas/")
            .expect("only component refs are used");
        let mut resolved = root["components"]["schemas"][name].clone();
        resolve_schema_refs(&mut resolved, root);
        *value = resolved;
        return;
    }
    match value {
        Value::Object(object) => {
            for child in object.values_mut() {
                resolve_schema_refs(child, root);
            }
        }
        Value::Array(items) => {
            for child in items {
                resolve_schema_refs(child, root);
            }
        }
        _ => {}
    }
}

fn validate_against_published(
    document: &Value,
    path: &str,
    method: &str,
    status: u16,
    body: &Value,
) -> Result<(), Vec<String>> {
    let mut schema = document["paths"][path][method]["responses"][status.to_string()]["content"]
        ["application/json"]["schema"]
        .clone();
    assert!(
        !schema.is_null(),
        "missing schema for {method} {path} {status}"
    );
    resolve_schema_refs(&mut schema, document);
    let validator = jsonschema::options()
        .should_validate_formats(true)
        .build(&schema)
        .expect("schema compiles");
    validator
        .validate(body)
        .map_err(|error| vec![error.to_string()])
}

fn assert_public_identifiers(value: &Value) {
    match value {
        Value::Object(object) => {
            for (name, child) in object {
                assert!(
                    !(name.ends_with("Id") && child.is_number()),
                    "internal numeric identifier exposed in {name}: {child}"
                );
                if matches!(name.as_str(), "streamUrl" | "basePath") {
                    let text = child.as_str().expect("public URL must be a string");
                    assert!(
                        text.split('/')
                            .any(|segment| { sqlx::types::Uuid::parse_str(segment).is_ok() }),
                        "public URL {name} must contain a UUID: {text}"
                    );
                }
                if matches!(
                    name.as_str(),
                    "id" | "trackId" | "releaseId" | "accountId" | "nextCursor" | "correlationId"
                ) {
                    let text = child.as_str().unwrap_or_else(|| {
                        panic!("public identifier {name} must be a string, got {child}")
                    });
                    sqlx::types::Uuid::parse_str(text).unwrap_or_else(|_| {
                        panic!("public identifier {name} is not a UUID: {text}")
                    });
                }
                assert_public_identifiers(child);
            }
        }
        Value::Array(items) => {
            for child in items {
                assert_public_identifiers(child);
            }
        }
        _ => {}
    }
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn serialized_responses_validate_against_published_openapi_schemas() {
    use sqlx::types::Uuid;

    let harness = Harness::create("contract-schemas", 1, 1).await;
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    let release = harness.release_id.to_hyphenated();
    let track = harness.track_ids[0].to_hyphenated();

    let cases = [
        ("/api/v1/artists?limit=1", "GET", 200_u16),
        ("/api/v1/releases?limit=1", "GET", 200),
        (&format!("/api/v1/releases/{release}"), "GET", 200),
        ("/api/v1/tracks?limit=1", "GET", 200),
        (&format!("/api/v1/tracks/{track}"), "GET", 200),
        (&format!("/api/v1/tracks/{track}/favorite"), "GET", 200),
        ("/api/v1/favorites?limit=1", "GET", 200),
        ("/api/v1/search?q=Api", "GET", 200),
        ("/api/v1/tracks?limit=0", "GET", 400),
        (
            "/api/v1/tracks/00000000-0000-4000-8000-000000000000",
            "GET",
            404,
        ),
    ];
    for (path, method, status) in cases {
        let (actual, body) = harness
            .json(method, path, Some(&harness.token_a), None)
            .await;
        assert_eq!(actual.as_u16(), status, "{path}");
        let schema_path = path.split('?').next().expect("path");
        let schema_path = if schema_path.contains("/tracks/0000") {
            "/api/v1/tracks/{track_id}"
        } else if schema_path.contains(&format!("/tracks/{track}/favorite")) {
            "/api/v1/tracks/{track_id}/favorite"
        } else if schema_path.contains(&format!("/releases/{release}")) {
            "/api/v1/releases/{release_id}"
        } else if schema_path.contains(&format!("/tracks/{track}")) {
            "/api/v1/tracks/{track_id}"
        } else {
            schema_path
        };
        validate_against_published(
            &document,
            schema_path,
            &method.to_ascii_lowercase(),
            status,
            &body,
        )
        .unwrap_or_else(|errors| panic!("{path} failed schema: {errors:?}\n{body}"));
        assert_public_identifiers(&body);
    }

    // Nested Membership.track is the actual TrackRef shape, not full Track.
    let (_, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{release}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    let membership_track = &detail["tracks"][0]["track"];
    assert!(membership_track.get("favorite").is_none());
    assert_eq!(membership_track.as_object().expect("track ref").len(), 2);

    // Nullability: an unknown duration serializes as JSON null and still
    // validates against the published `integer|null` schema.
    sqlx::query(
        "UPDATE media_asset SET duration_ms = NULL WHERE id = ( \
            SELECT preferred_asset_id FROM track WHERE public_id = $1)",
    )
    .bind(harness.track_ids[0].as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("null duration");
    let (_, unknown_duration) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert!(unknown_duration["durationMs"].is_null());
    validate_against_published(
        &document,
        "/api/v1/tracks/{track_id}",
        "get",
        200,
        &unknown_duration,
    )
    .unwrap_or_else(|errors| panic!("null duration schema failed: {errors:?}"));

    // Error envelopes validate and contain no internal numeric ids.
    let (_, unauthorized) = harness.json("GET", "/api/v1/tracks", None, None).await;
    validate_against_published(&document, "/api/v1/tracks", "get", 401, &unauthorized)
        .unwrap_or_else(|errors| panic!("401 schema failed: {errors:?}\n{unauthorized}"));
    assert_public_identifiers(&unauthorized);

    // A cursor is a public UUID, never an internal sequence.
    let (_, page) = harness
        .json(
            "GET",
            "/api/v1/tracks?limit=1",
            Some(&harness.token_a),
            None,
        )
        .await;
    if let Some(cursor) = page.get("nextCursor").and_then(Value::as_str) {
        Uuid::parse_str(cursor).expect("cursor is a public uuid");
    }

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn explicit_preferred_switch_preserves_identity_and_favorite_without_auto_upgrade() {
    use melodee_api::store::operations;

    let harness = Harness::create("preferred-switch", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let track = harness.track_ids[0];
    let track_text = track.to_hyphenated();
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{track_text}/favorite"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, before) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track_text}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let before_digest = before["preferredAsset"]["digest"]
        .as_str()
        .expect("digest")
        .to_owned();

    let (asset_raw, asset_public): (i64, sqlx::types::Uuid) = sqlx::query_as(
        "INSERT INTO media_asset \
         (public_id, track_id, digest_algorithm, content_digest, byte_size, media_format, \
          sample_rate_hz, channel_count, duration_ms, lifecycle_state) \
         SELECT gen_random_uuid(), id, 'sha256', repeat('b', 64), 1000, 'mp3', \
                44100, 2, 1000, 'available' \
         FROM track WHERE public_id = $1 RETURNING id, public_id",
    )
    .bind(track.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("asset");
    sqlx::query(
        "INSERT INTO asset_location \
         (asset_id, volume_id, relative_path, byte_size, state, generation, owner_epoch, \
          published_at, verified_at) \
         VALUES ($1, $2, $3, 1000, 'verified', 1, $4, now(), now())",
    )
    .bind(asset_raw)
    .bind(harness.space.volume_id)
    .bind(format!("objects/sha256/preferred/{asset_public}.mp3"))
    .bind(i64::try_from(harness.space.volume.owner_epoch()).expect("epoch"))
    .execute(&harness.db.pool)
    .await
    .expect("location");

    let (status, body) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/tracks/{track_text}/preferred"),
            Some(&harness.token_a),
            Some(json!({ "assetId": asset_public.to_string() })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (status, after) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track_text}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(after["id"], track_text);
    assert_eq!(after["favorite"], true);
    assert_eq!(
        after["preferredAsset"]["id"],
        asset_public.to_string(),
        "explicit accepted asset must be exposed"
    );
    assert_ne!(after["preferredAsset"]["digest"], before_digest);
    let audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM operations_audit WHERE action = 'track.preferred'",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("audit");
    assert_eq!(audit, 1);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn queued_storage_move_job_executes_through_the_durable_worker_handler() {
    use melodee_api::job_handlers::MoveHandler;
    use melodee_api::jobs_runtime;
    use melodee_api::store::operations;
    use melodee_domain::jobs::JobKind;

    let harness = Harness::create("move-job", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_storage",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let (asset_public,): (sqlx::types::Uuid,) = sqlx::query_as(
        "SELECT a.public_id FROM media_asset a \
         JOIN track t ON t.preferred_asset_id = a.id WHERE t.public_id = $1",
    )
    .bind(harness.track_ids[0].as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("preferred asset");
    let asset_text = asset_public.to_string();
    let (status, queued) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/storage/assets/{asset_text}/move-jobs"),
            Some(&harness.token_a),
            Some(json!({ "targetVolumeId": harness.second_volume.public_id().to_hyphenated() })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{queued}");
    assert_eq!(queued["state"], "queued");

    // The handler opens the mounted source/target by their recorded paths and
    // executes the same verified copy/switch/reclaim move as the synchronous API.
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let outcome = jobs_runtime::run_once_kind(
        &harness.db.pool,
        "move-worker",
        &MoveHandler::new(),
        now,
        30_000,
        JobKind::Publish,
    )
    .await
    .expect("run move")
    .expect("job claimed");
    assert_eq!(outcome.state, "succeeded", "{outcome:?}");
    let volume: i64 = sqlx::query_scalar(
        "SELECT l.volume_id FROM asset_location l \
         JOIN media_asset a ON a.id = l.asset_id \
         WHERE a.public_id = $1 AND l.state = 'verified'",
    )
    .bind(asset_public)
    .fetch_one(&harness.db.pool)
    .await
    .expect("moved location");
    assert_eq!(volume, harness.second_volume_id);

    harness.cleanup().await;
}

#[tokio::test]
async fn automation_credential_can_revoke_itself_without_a_session() {
    let harness = Harness::create("self-revoke", 1, 1).await;
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let issued = melodee_api::auth::automation::issue(
        &harness.db.pool,
        melodee_api::auth::AccountId::from_public(harness.account_a),
        "self-revoke",
        "self revocation test",
        &["catalog.read".to_owned()],
        Timestamp::from_millis(now.as_millis().saturating_add(3_600_000)),
        "test",
        now,
    )
    .await
    .expect("token");
    let token = issued.token.expose();
    let (status, _, _) = harness
        .call(
            "DELETE",
            "/api/v1/auth/automation-tokens/self",
            Some(token),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = harness
        .call("GET", "/api/v1/tracks", Some(token), None, &[])
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // An interactive session cannot use the self endpoint.
    let (status, _, _) = harness
        .call(
            "DELETE",
            "/api/v1/auth/automation-tokens/self",
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    harness.cleanup().await;
}

#[tokio::test]
async fn provider_circuit_admin_can_list_and_reset_an_open_host() {
    use melodee_api::store::operations;
    use melodee_api::store::provider_circuit;

    let harness = Harness::create("provider-circuit", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_providers",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let now = Timestamp::from_millis(1_700_000_000_000);
    for _ in 0..5 {
        provider_circuit::record_failure(&harness.db.pool, "provider.example", now)
            .await
            .expect("failure");
    }
    let (status, circuits) = harness
        .json(
            "GET",
            "/api/v1/admin/providers/circuits",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{circuits}");
    assert_eq!(circuits[0]["host"], "provider.example");
    assert_eq!(circuits[0]["consecutiveFailures"], 5);
    assert!(circuits[0]["openedUntilMs"].is_number());
    assert!(
        !provider_circuit::allow(&harness.db.pool, "provider.example", now)
            .await
            .expect("open")
    );
    let (status, _) = harness
        .json(
            "DELETE",
            "/api/v1/admin/providers/circuits/provider.example",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(
        provider_circuit::allow(&harness.db.pool, "provider.example", now)
            .await
            .expect("reset")
    );

    harness.cleanup().await;
}

#[tokio::test]
async fn quarantined_asset_is_unplayable_without_deleting_locations_and_can_be_released() {
    use melodee_api::store::operations;

    let harness = Harness::create("quarantine", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_storage",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let track = harness.track_ids[0].to_hyphenated();
    let (asset,): (sqlx::types::Uuid,) = sqlx::query_as(
        "SELECT a.public_id FROM media_asset a \
         JOIN track t ON t.preferred_asset_id = a.id WHERE t.public_id = $1",
    )
    .bind(harness.track_ids[0].as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("asset");
    let asset = asset.to_string();
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/api/v1/tracks/{track}/stream"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/storage/assets/{asset}/quarantine"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(detail["preferredAsset"]["playable"], false);
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/api/v1/tracks/{track}/stream"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let locations: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM asset_location l JOIN media_asset a ON a.id = l.asset_id \
         WHERE a.public_id = $1",
    )
    .bind(sqlx::types::Uuid::parse_str(&asset).expect("uuid"))
    .fetch_one(&harness.db.pool)
    .await
    .expect("locations");
    assert_eq!(locations, 1, "quarantine retains bytes/locations");
    let (status, _) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/storage/assets/{asset}/release-quarantine"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/api/v1/tracks/{track}/stream"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn scheduled_move_payload_runs_through_the_durable_handler() {
    use melodee_api::job_handlers::MoveHandler;
    use melodee_api::jobs_runtime;
    use melodee_api::store::operations;
    use melodee_domain::jobs::JobKind;

    let harness = Harness::create("scheduled-move", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_storage",
        "test-bootstrap",
    )
    .await
    .expect("storage capability");
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_jobs",
        "test-bootstrap",
    )
    .await
    .expect("jobs capability");
    let (asset,): (sqlx::types::Uuid,) = sqlx::query_as(
        "SELECT a.public_id FROM media_asset a \
         JOIN track t ON t.preferred_asset_id = a.id WHERE t.public_id = $1",
    )
    .bind(harness.track_ids[0].as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("asset");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX);
    let payload = json!({
        "action": "move",
        "asset": asset.to_string(),
        "target": harness.second_volume.public_id().to_hyphenated(),
        "targetOwnerEpoch": harness.second_volume.owner_epoch(),
    })
    .to_string();
    let (status, scheduled) = harness
        .json(
            "POST",
            "/api/v1/admin/job-schedules",
            Some(&harness.token_a),
            Some(json!({
                "kind": "publish",
                "intervalMs": 86_400_000_u64,
                "nextRunAtMillis": now.saturating_sub(1_000),
                "payload": payload,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{scheduled}");
    let count =
        operations::enqueue_due_schedules(&harness.db.pool, Timestamp::from_millis(now), 10)
            .await
            .expect("enqueue due");
    assert_eq!(count, 1);
    let outcome = jobs_runtime::run_once_kind(
        &harness.db.pool,
        "scheduled-move-worker",
        &MoveHandler::new(),
        Timestamp::from_millis(now),
        30_000,
        JobKind::Publish,
    )
    .await
    .expect("run")
    .expect("claimed");
    assert_eq!(outcome.state, "succeeded", "{outcome:?}");
    let volume: i64 = sqlx::query_scalar(
        "SELECT l.volume_id FROM asset_location l \
         JOIN media_asset a ON a.id = l.asset_id \
         WHERE a.public_id = $1 AND l.state = 'verified'",
    )
    .bind(asset)
    .fetch_one(&harness.db.pool)
    .await
    .expect("location");
    assert_eq!(volume, harness.second_volume_id);

    harness.cleanup().await;
}

#[tokio::test]
async fn queued_quarantine_and_release_jobs_change_asset_playability() {
    use melodee_api::job_handlers::MoveHandler;
    use melodee_api::jobs_runtime;
    use melodee_domain::jobs::{JobId, JobKind};

    let harness = Harness::create("quarantine-job", 1, 1).await;
    let (asset,): (sqlx::types::Uuid,) = sqlx::query_as(
        "SELECT a.public_id FROM media_asset a \
         JOIN track t ON t.preferred_asset_id = a.id WHERE t.public_id = $1",
    )
    .bind(harness.track_ids[0].as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("asset");
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    for (action, expected) in [
        ("quarantine", "quarantined"),
        ("release-quarantine", "available"),
    ] {
        let payload = json!({ "action": action, "asset": asset.to_string() }).to_string();
        melodee_api::store::jobs::enqueue_with_argument(
            &harness.db.pool,
            JobId::generate(),
            JobKind::Publish,
            0,
            &[],
            now,
            &payload,
        )
        .await
        .expect("enqueue");
        let report = jobs_runtime::run_once_kind(
            &harness.db.pool,
            "quarantine-worker",
            &MoveHandler::new(),
            now,
            30_000,
            JobKind::Publish,
        )
        .await
        .expect("run")
        .expect("claimed");
        assert_eq!(report.state, "succeeded", "{report:?}");
        let state: String =
            sqlx::query_scalar("SELECT lifecycle_state FROM media_asset WHERE public_id = $1")
                .bind(asset)
                .fetch_one(&harness.db.pool)
                .await
                .expect("state");
        assert_eq!(state, expected);
    }
    harness.cleanup().await;
}

#[tokio::test]
async fn probe_job_verifies_digest_and_quarantines_corrupt_bytes() {
    use melodee_api::job_handlers::ProbeHandler;
    use melodee_api::jobs_runtime;
    use melodee_domain::jobs::{JobId, JobKind};

    let harness = Harness::create("probe-integrity", 1, 1).await;
    let (asset, relative): (sqlx::types::Uuid, String) = sqlx::query_as(
        "SELECT a.public_id, l.relative_path FROM media_asset a \
         JOIN track t ON t.preferred_asset_id = a.id \
         JOIN asset_location l ON l.asset_id = a.id \
         WHERE t.public_id = $1 ORDER BY l.generation DESC LIMIT 1",
    )
    .bind(harness.track_ids[0].as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("asset");
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let payload = json!({ "action": "verify", "asset": asset.to_string() }).to_string();
    melodee_api::store::jobs::enqueue_with_argument(
        &harness.db.pool,
        JobId::generate(),
        JobKind::Probe,
        0,
        &[],
        now,
        &payload,
    )
    .await
    .expect("enqueue");
    let report = jobs_runtime::run_once_kind(
        &harness.db.pool,
        "probe-worker",
        &ProbeHandler::new(),
        now,
        30_000,
        JobKind::Probe,
    )
    .await
    .expect("run")
    .expect("claimed");
    assert_eq!(report.state, "succeeded", "{report:?}");

    let path = harness
        .space
        .volume
        .object_path(&relative)
        .expect("object path");
    std::fs::write(&path, b"corrupted bytes").expect("corrupt");
    melodee_api::store::jobs::enqueue_with_argument(
        &harness.db.pool,
        JobId::generate(),
        JobKind::Probe,
        0,
        &[],
        now,
        &payload,
    )
    .await
    .expect("enqueue");
    let report = jobs_runtime::run_once_kind(
        &harness.db.pool,
        "probe-worker",
        &ProbeHandler::new(),
        now,
        30_000,
        JobKind::Probe,
    )
    .await
    .expect("run")
    .expect("claimed");
    assert_ne!(report.state, "succeeded", "{report:?}");
    let state: String =
        sqlx::query_scalar("SELECT lifecycle_state FROM media_asset WHERE public_id = $1")
            .bind(asset)
            .fetch_one(&harness.db.pool)
            .await
            .expect("state");
    assert_eq!(state, "quarantined");

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn c6_admin_and_reporting_responses_validate_against_published_schemas() {
    use melodee_api::store::operations;

    let harness = Harness::create("c6-contract", 1, 1).await;
    for capability in [
        "admin_reports",
        "admin_jobs",
        "admin_storage",
        "admin_catalog",
    ] {
        operations::grant_capability(
            &harness.db.pool,
            harness.account_a,
            capability,
            "test-bootstrap",
        )
        .await
        .expect("capability");
    }
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    for (path, schema_path) in [
        (
            "/api/v1/admin/reports/catalog",
            "/api/v1/admin/reports/catalog",
        ),
        (
            "/api/v1/admin/reports/releases/missing-artwork",
            "/api/v1/admin/reports/releases/missing-artwork",
        ),
        (
            "/api/v1/admin/reports/artists/missing-artwork",
            "/api/v1/admin/reports/artists/missing-artwork",
        ),
        (
            "/api/v1/admin/reports/storage",
            "/api/v1/admin/reports/storage",
        ),
        (
            "/api/v1/admin/reports/quality",
            "/api/v1/admin/reports/quality",
        ),
        ("/api/v1/admin/reports/jobs", "/api/v1/admin/reports/jobs"),
        (
            "/api/v1/admin/reports/providers",
            "/api/v1/admin/reports/providers",
        ),
        (
            "/api/v1/admin/reports/snapshots",
            "/api/v1/admin/reports/snapshots",
        ),
        ("/api/v1/admin/configuration", "/api/v1/admin/configuration"),
        ("/api/v1/admin/doctor", "/api/v1/admin/doctor"),
        ("/api/v1/admin/job-controls", "/api/v1/admin/job-controls"),
        ("/api/v1/admin/job-schedules", "/api/v1/admin/job-schedules"),
        (
            "/api/v1/admin/storage/volumes",
            "/api/v1/admin/storage/volumes",
        ),
    ] {
        let concrete = path.replace("{track_id}", &harness.track_ids[0].to_hyphenated().clone());
        let (status, body) = harness
            .json("GET", &concrete, Some(&harness.token_a), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{path}");
        validate_against_published(&document, schema_path, "get", 200, &body)
            .unwrap_or_else(|errors| panic!("{path} schema failed: {errors:?}\n{body}"));
        assert_public_identifiers(&body);
    }
    let (status, corrections) = harness
        .json(
            "GET",
            "/api/v1/admin/corrections/export",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{corrections}");
    let (status, import_report) = harness
        .json(
            "POST",
            "/api/v1/admin/corrections/import?dryRun=true",
            Some(&harness.token_a),
            Some(corrections),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{import_report}");
    validate_against_published(
        &document,
        "/api/v1/admin/corrections/import",
        "post",
        200,
        &import_report,
    )
    .unwrap_or_else(|errors| {
        panic!("correction import schema failed: {errors:?}\n{import_report}")
    });
    assert_eq!(import_report["dryRun"], true);
    let from = Timestamp::from_millis(1_700_000_000_000);
    let (status, ingestion) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/ingestion?fromMillis=1700000000000&toMillis=1700086400000&timezone=UTC",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{ingestion}");
    validate_against_published(
        &document,
        "/api/v1/admin/reports/ingestion",
        "get",
        200,
        &ingestion,
    )
    .unwrap_or_else(|errors| panic!("ingestion schema failed: {errors:?}\n{ingestion}"));

    let job = melodee_domain::jobs::JobId::generate();
    melodee_api::store::jobs::enqueue(
        &harness.db.pool,
        job,
        melodee_domain::jobs::JobKind::Cleanup,
        0,
        &[],
        Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_millis()
                .try_into()
                .unwrap_or(u64::MAX),
        ),
    )
    .await
    .expect("job");
    let (status, snapshot) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/jobs/{}", job.public_id().to_hyphenated()),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{snapshot}");
    validate_against_published(
        &document,
        "/api/v1/admin/jobs/{job_id}",
        "get",
        200,
        &snapshot,
    )
    .unwrap_or_else(|errors| panic!("job schema failed: {errors:?}\n{snapshot}"));
    let _ = from;

    harness.cleanup().await;
}

#[tokio::test]
async fn reconcile_job_runs_bounded_legacy_rows_without_catalog_writes() {
    use melodee_api::job_handlers::ReconcileHandler;
    use melodee_api::jobs_runtime;
    use melodee_domain::jobs::{JobId, JobKind};

    let harness = Harness::create("reconcile-job", 1, 1).await;
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM track")
        .fetch_one(&harness.db.pool)
        .await
        .expect("tracks");
    let payload = json!({
        "action": "reconcile",
        "rows": [{
            "legacyId": "legacy-job-1",
            "title": "Api Song 1",
            "albumId": null,
            "fileName": null,
            "durationMs": 1000,
            "externalIds": {},
            "deferredFields": [],
            "unknownFields": []
        }],
    })
    .to_string();
    melodee_api::store::jobs::enqueue_with_argument(
        &harness.db.pool,
        JobId::generate(),
        JobKind::Reconcile,
        0,
        &[],
        now,
        &payload,
    )
    .await
    .expect("enqueue");
    let report = jobs_runtime::run_once_kind(
        &harness.db.pool,
        "reconcile-worker",
        &ReconcileHandler::new(),
        now,
        30_000,
        JobKind::Reconcile,
    )
    .await
    .expect("run")
    .expect("claimed");
    assert_eq!(report.state, "succeeded", "{report:?}");
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM track")
        .fetch_one(&harness.db.pool)
        .await
        .expect("tracks");
    assert_eq!(after, before, "reconcile jobs must not write Catalog rows");
    let audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM operations_audit WHERE action = 'legacy.reconcile_job'",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("audit");
    assert_eq!(audit, 1);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn ingest_job_discovers_and_publishes_a_staged_release_end_to_end() {
    use melodee_api::job_handlers::IngestHandler;
    use melodee_api::jobs_runtime;
    use melodee_domain::jobs::{JobId, JobKind};
    use std::process::Command;

    let harness = Harness::create("ingest-job", 1, 1).await;
    let release_root = harness.space.root.join("inbound/release-one");
    std::fs::create_dir_all(&release_root).expect("staging");
    let audio = release_root.join("01.mp3");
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
            "libmp3lame",
            "-b:a",
            "192k",
            "-metadata",
            "title=Inbound Song",
            "-metadata",
            "artist=Inbound Artist",
            "-metadata",
            "album_artist=Inbound Artist",
            "-metadata",
            "album=Inbound Album",
            "-metadata",
            "date=2024",
            "-metadata",
            "track=1",
        ])
        .arg(&audio)
        .status()
        .expect("ffmpeg");
    assert!(status.success(), "ffmpeg metadata fixture");
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let payload = json!({
        "action": "ingest",
        "volume": harness.space.volume.public_id().to_hyphenated(),
        "sourcePath": "release-one",
        "generation": 1,
        "currentYear": 2026,
        "mainArtistKind": "group",
        "creditKind": "group",
    })
    .to_string();
    melodee_api::store::jobs::enqueue_with_argument(
        &harness.db.pool,
        JobId::generate(),
        JobKind::Ingest,
        0,
        &[],
        now,
        &payload,
    )
    .await
    .expect("enqueue");
    let report = jobs_runtime::run_once_kind(
        &harness.db.pool,
        "ingest-worker",
        &IngestHandler::new(),
        now,
        120_000,
        JobKind::Ingest,
    )
    .await
    .expect("run")
    .expect("claimed");
    assert_eq!(report.state, "succeeded", "{report:?}");
    let (release, track): (sqlx::types::Uuid, sqlx::types::Uuid) = sqlx::query_as(
        "SELECT r.public_id, t.public_id FROM release r \
         JOIN release_membership m ON m.release_id = r.id \
         JOIN track t ON t.id = m.track_id WHERE r.title = 'Inbound Album' LIMIT 1",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("published release/track");
    assert!(!release.is_nil());
    let (status, body) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["title"], "Inbound Song");
    let (status, _, bytes) = harness
        .call(
            "GET",
            &format!("/api/v1/tracks/{track}/stream"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!bytes.is_empty(), "published audio must stream");

    let (releases_before, tracks_before, assets_before): (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM release), (SELECT count(*) FROM track),                 (SELECT count(*) FROM media_asset)",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("counts");
    // Replaying the same inbound discovery is idempotent: it resolves the same
    // identities and reuses the exact bytes rather than duplicating rows.
    melodee_api::store::jobs::enqueue_with_argument(
        &harness.db.pool,
        JobId::generate(),
        JobKind::Ingest,
        0,
        &[],
        now,
        &payload,
    )
    .await
    .expect("replay enqueue");
    let replay = jobs_runtime::run_once_kind(
        &harness.db.pool,
        "ingest-worker",
        &IngestHandler::new(),
        now,
        120_000,
        JobKind::Ingest,
    )
    .await
    .expect("replay run")
    .expect("claimed");
    assert_eq!(replay.state, "succeeded", "{replay:?}");
    let (releases_after, tracks_after, assets_after): (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM release), (SELECT count(*) FROM track),                 (SELECT count(*) FROM media_asset)",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("counts");
    assert_eq!(
        (releases_after, tracks_after, assets_after),
        (releases_before, tracks_before, assets_before)
    );

    harness.cleanup().await;
}

#[tokio::test]
async fn normalize_job_converts_staged_wav_to_the_accepted_mp3_profile() {
    use melodee_api::job_handlers::NormalizeHandler;
    use melodee_api::jobs_runtime;
    use melodee_domain::jobs::{JobId, JobKind};
    use std::process::Command;

    let harness = Harness::create("normalize-job", 1, 1).await;
    let inbound = harness.space.root.join("inbound");
    std::fs::create_dir_all(&inbound).expect("inbound");
    let source = inbound.join("source.wav");
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=330:duration=1:sample_rate=44100",
            "-ac",
            "2",
        ])
        .arg(&source)
        .status()
        .expect("ffmpeg");
    assert!(status.success(), "ffmpeg wav fixture");
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let payload = json!({
        "action": "normalize",
        "volume": harness.space.volume.public_id().to_hyphenated(),
        "sourcePath": "source.wav",
        "outputPath": "normalized/source.mp3",
    })
    .to_string();
    std::fs::create_dir_all(inbound.join("normalized")).expect("output dir");
    melodee_api::store::jobs::enqueue_with_argument(
        &harness.db.pool,
        JobId::generate(),
        JobKind::Normalize,
        0,
        &[],
        now,
        &payload,
    )
    .await
    .expect("enqueue");
    let report = jobs_runtime::run_once_kind(
        &harness.db.pool,
        "normalize-worker",
        &NormalizeHandler::new(),
        now,
        60_000,
        JobKind::Normalize,
    )
    .await
    .expect("run")
    .expect("claimed");
    assert_eq!(report.state, "succeeded", "{report:?}");
    let facts = melodee_api::media::inspect(&inbound.join("normalized/source.mp3"))
        .expect("normalized facts");
    assert!(facts.is_mp3());
    assert!(facts.matches_target_profile());

    harness.cleanup().await;
}

#[tokio::test]
async fn admin_fixture_matrix_covers_failed_retry_and_asset_lock_lifecycle() {
    use melodee_api::store::{jobs as jobs_store, operations};
    use melodee_domain::jobs::{JobId, JobKind};

    let harness = Harness::create("admin-fixtures", 1, 1).await;
    for capability in ["admin_jobs", "admin_catalog"] {
        operations::grant_capability(
            &harness.db.pool,
            harness.account_a,
            capability,
            "test-bootstrap",
        )
        .await
        .expect("capability");
    }
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let job = JobId::generate();
    jobs_store::enqueue(&harness.db.pool, job, JobKind::Cleanup, 0, &[], now)
        .await
        .expect("job");
    sqlx::query(
        "UPDATE job SET state = 'failed', failure_class = 'permanent', \
                reason_code = 'fixture.failed' WHERE public_id = $1",
    )
    .bind(job.public_id().as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("fail job");
    let job_id = job.public_id().to_hyphenated();
    let (status, retried) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/jobs/{job_id}/retry"),
            Some(&harness.token_a),
            Some(json!({ "reason": "retry failed fixture" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{retried}");
    assert_eq!(retried["state"], "queued");
    let (status, error) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/jobs/{job_id}/retry"),
            Some(&harness.token_a),
            Some(json!({ "reason": "already queued" })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{error}");
    assert_eq!(error["error"]["code"], "invalid_state");

    let track = harness.track_ids[0].to_hyphenated();
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/tracks/{track}/asset-lock"),
            Some(&harness.token_a),
            Some(json!({ "reason": "protect preferred media" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, locks) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/tracks/{track}/locks"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(locks["assetLocked"], true);
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/admin/tracks/{track}/asset-lock"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, locks) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/tracks/{track}/locks"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(locks["assetLocked"], false);

    harness.cleanup().await;
}

#[tokio::test]
async fn move_job_refuses_unavailable_target_without_partial_state() {
    use melodee_api::job_handlers::MoveHandler;
    use melodee_api::jobs_runtime;
    use melodee_domain::jobs::{JobId, JobKind};

    let harness = Harness::create("move-unavailable", 1, 1).await;
    for capability in ["admin_storage", "admin_jobs"] {
        melodee_api::store::operations::grant_capability(
            &harness.db.pool,
            harness.account_a,
            capability,
            "test-bootstrap",
        )
        .await
        .expect("capability");
    }
    let (asset,): (sqlx::types::Uuid,) = sqlx::query_as(
        "SELECT a.public_id FROM media_asset a \
         JOIN track t ON t.preferred_asset_id = a.id WHERE t.public_id = $1",
    )
    .bind(harness.track_ids[0].as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("asset");
    sqlx::query("UPDATE storage_volume SET status = 'locked' WHERE id = $1")
        .bind(harness.second_volume_id)
        .execute(&harness.db.pool)
        .await
        .expect("lock target");
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let payload = json!({
        "action": "move",
        "asset": asset.to_string(),
        "target": harness.second_volume.public_id().to_hyphenated(),
        "targetOwnerEpoch": harness.second_volume.owner_epoch(),
    })
    .to_string();
    let job = JobId::generate();
    melodee_api::store::jobs::enqueue_with_argument(
        &harness.db.pool,
        job,
        JobKind::Publish,
        0,
        &[],
        now,
        &payload,
    )
    .await
    .expect("enqueue");
    let first = jobs_runtime::run_once_kind(
        &harness.db.pool,
        "move-worker",
        &MoveHandler::new(),
        now,
        30_000,
        JobKind::Publish,
    )
    .await
    .expect("run")
    .expect("claimed");
    assert_ne!(first.state, "succeeded", "{first:?}");
    harness.cleanup().await;
}

#[tokio::test]
async fn readiness_reports_database_and_writable_storage() {
    let harness = Harness::create("readiness", 1, 1).await;
    let (status, body) = harness.json("GET", "/readyz", None, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "ready");
    assert_eq!(body["checks"]["database"], "ok");
    assert_eq!(body["checks"]["storage"], "ok");
    harness.cleanup().await;
}

#[tokio::test]
async fn job_inventory_filters_paginates_and_preserves_operational_fields() {
    use melodee_api::store::operations;

    let harness = Harness::create("job-inventory", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_jobs",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let (status, queued) = harness
        .json(
            "POST",
            "/api/v1/admin/jobs/ingest",
            Some(&harness.token_a),
            Some(json!({
                "volume": harness.space.volume.public_id().to_hyphenated(),
                "sourcePath": "inventory-release",
                "generation": 1,
                "currentYear": 2026,
                "mainArtistKind": "group",
                "creditKind": "group",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{queued}");
    let job_id = queued["jobId"].as_str().expect("job id").to_owned();
    let (status, list) = harness
        .json(
            "GET",
            "/api/v1/admin/jobs?limit=1&state=queued&kind=ingest&active=true",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{list}");
    let items = list["items"].as_array().expect("items");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], job_id);
    assert_eq!(items[0]["kind"], "ingest");
    assert_eq!(items[0]["state"], "queued");
    assert_eq!(items[0]["retryEligible"], false);
    assert_eq!(items[0]["cancelEligible"], true);
    assert_eq!(
        items[0]["storageVolumeId"],
        harness.space.volume.public_id().to_hyphenated()
    );
    assert!(items[0]["correlationId"].is_string());
    assert!(items[0]["createdAtMs"].as_i64().is_some());
    assert_eq!(items[0]["processedItems"], serde_json::Value::Null);
    assert!(list["nextCursor"].is_string());

    let (status, error) = harness
        .json(
            "GET",
            "/api/v1/admin/jobs?state=not-a-state",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_job_state");

    let (status, error) = harness
        .json(
            "GET",
            "/api/v1/admin/jobs?fromMillis=20&toMillis=10",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_range");

    let (status, error) = harness
        .json("GET", "/api/v1/admin/jobs", Some(&harness.token_b), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(error["error"]["code"], "forbidden");

    harness.cleanup().await;
}

#[tokio::test]
async fn storage_asset_inventory_is_safe_filterable_and_consistent() {
    use melodee_api::store::operations;

    let harness = Harness::create("asset-inventory", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_storage",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let volume = harness.space.volume.public_id().to_hyphenated();
    let track = harness.track_ids[0].to_hyphenated();
    let (status, inventory) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/storage/assets?limit=10&volume={volume}&preferred=true&availability=available"
            ),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{inventory}");
    let items = inventory["items"].as_array().expect("items");
    assert_eq!(items.len(), 1);
    let asset = &items[0];
    assert_eq!(asset["trackId"], track);
    assert_eq!(asset["storageVolumeId"], volume);
    assert_eq!(asset["preferred"], true);
    assert_eq!(asset["quarantined"], false);
    assert_eq!(asset["available"], true);
    assert_eq!(asset["locationState"], "verified");
    assert_eq!(asset["mediaFormat"], "mp3");
    assert!(
        asset["relativePath"]
            .as_str()
            .is_some_and(|path| path.starts_with("objects/"))
    );
    assert!(asset.get("mountPath").is_none());
    assert!(asset.get("mount_path").is_none());

    let (status, filtered) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/storage/assets?track={track}&integrity=verified"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(filtered["items"].as_array().expect("filtered").len(), 1);

    let (status, error) = harness
        .json(
            "GET",
            "/api/v1/admin/storage/assets?availability=broken",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_availability");

    let (status, error) = harness
        .json(
            "GET",
            "/api/v1/admin/storage/assets",
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(error["error"]["code"], "forbidden");

    harness.cleanup().await;
}

#[tokio::test]
async fn refresh_rotates_credentials_detects_replay_and_honors_account_disablement() {
    let harness = Harness::create("auth-refresh", 1, 1).await;
    let (status, refreshed) = harness
        .json(
            "POST",
            "/api/v1/auth/refresh",
            None,
            Some(json!({ "refreshToken": harness.token_a })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{refreshed}");
    let replacement = refreshed["accessToken"]
        .as_str()
        .expect("replacement")
        .to_owned();
    assert_ne!(replacement, harness.token_a);
    assert!(refreshed["expiresAtMillis"].as_u64().is_some());
    let (status, capabilities) = harness
        .json("GET", "/api/v1/capabilities", Some(&replacement), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{capabilities}");

    // The consumed credential is replay evidence; the whole family is revoked.
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/auth/refresh",
            None,
            Some(json!({ "refreshToken": harness.token_a })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error["error"]["code"], "unauthenticated");
    let (status, _) = harness
        .json("GET", "/api/v1/capabilities", Some(&replacement), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // A disabled account cannot refresh into a new credential.
    let disabled = Harness::create("auth-refresh-disabled", 1, 1).await;
    sqlx::query("UPDATE account SET status = 'disabled' WHERE public_id = $1")
        .bind(disabled.account_a.as_uuid())
        .execute(&disabled.db.pool)
        .await
        .expect("disable");
    let (status, error) = disabled
        .json(
            "POST",
            "/api/v1/auth/refresh",
            None,
            Some(json!({ "refreshToken": disabled.token_a })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error["error"]["code"], "unauthenticated");
    disabled.cleanup().await;
    harness.cleanup().await;
}

#[tokio::test]
async fn session_refresh_never_restores_step_up_freshness() {
    use melodee_api::auth::AccountId;
    use melodee_api::auth::durable;

    let harness = Harness::create("auth-step-up-refresh", 1, 1).await;
    sqlx::query(
        "UPDATE auth_session_family f SET created_at = now() - interval '10 minutes' \
         FROM auth_session s \
         WHERE s.family_id = f.id AND s.account_id = (SELECT id FROM account WHERE public_id = $1)",
    )
    .bind(harness.account_a.as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("age authentication");
    let (status, refreshed) = harness
        .json(
            "POST",
            "/api/v1/auth/refresh",
            None,
            Some(json!({ "refreshToken": harness.token_a })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{refreshed}");
    let replacement = refreshed["accessToken"]
        .as_str()
        .expect("replacement")
        .to_owned();
    // The refreshed interactive credential works across both capability reads and passkey starts.
    let (status, _) = harness
        .json("GET", "/api/v1/capabilities", Some(&replacement), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, start_res) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/register/start",
            Some(&replacement),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{start_res}");

    // A genuine new authentication opens a fresh step-up window.
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let fresh = durable::issue(
        &harness.db.pool,
        AccountId::from_public(harness.account_a),
        "test",
        now,
        3_600_000,
        86_400_000,
    )
    .await
    .expect("fresh authentication");
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/passkeys/register/start",
            Some(fresh.token.expose()),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    harness.cleanup().await;
}

#[tokio::test]
async fn refresh_recovers_after_access_expiry_and_restores_ranged_playback() {
    let harness = Harness::create("auth-refresh-expiry", 1, 1).await;
    sqlx::query(
        "UPDATE auth_session SET rotate_at = issued_at \
         WHERE account_id = (SELECT id FROM account WHERE public_id = $1) AND state = 'active'",
    )
    .bind(harness.account_a.as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("expire access");
    let (status, _) = harness
        .json("GET", "/api/v1/capabilities", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, refreshed) = harness
        .json(
            "POST",
            "/api/v1/auth/refresh",
            None,
            Some(json!({ "refreshToken": harness.token_a })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{refreshed}");
    let replacement = refreshed["accessToken"].as_str().expect("token");
    let track = harness.track_ids[0].to_hyphenated();
    let (status, headers, _body) = harness
        .call(
            "GET",
            &format!("/api/v1/tracks/{track}/stream"),
            Some(replacement),
            None,
            &[("range", "bytes=0-1023")],
        )
        .await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(headers["accept-ranges"], "bytes");
    harness.cleanup().await;
}

#[tokio::test]
async fn concurrent_refresh_has_one_winner_and_replay_revokes_the_family() {
    let harness = Harness::create("auth-refresh-concurrent", 1, 1).await;
    let body = json!({ "refreshToken": harness.token_a });
    let (left, right) = tokio::join!(
        harness.json("POST", "/api/v1/auth/refresh", None, Some(body.clone())),
        harness.json("POST", "/api/v1/auth/refresh", None, Some(body))
    );
    let statuses = [left.0, right.0];
    assert_eq!(
        statuses
            .iter()
            .filter(|status| **status == StatusCode::OK)
            .count(),
        1,
        "{statuses:?}"
    );
    assert_eq!(
        statuses
            .iter()
            .filter(|status| **status == StatusCode::UNAUTHORIZED)
            .count(),
        1,
        "{statuses:?}"
    );
    let winner = if left.0 == StatusCode::OK {
        left.1["accessToken"].as_str().expect("left token")
    } else {
        right.1["accessToken"].as_str().expect("right token")
    };
    let (status, _) = harness
        .json("GET", "/api/v1/capabilities", Some(winner), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end delivery/retry fixture
async fn telegram_notifications_are_bounded_retried_and_deduplicated() {
    use axum::Json;
    use axum::routing::post;
    use melodee_api::notify;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn now_ms() -> Timestamp {
        Timestamp::from_millis(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_millis()
                .try_into()
                .unwrap_or(u64::MAX),
        )
    }

    let harness = Harness::create("notify", 1, 1).await;
    let fail_once = std::sync::Arc::new(AtomicBool::new(false));
    let captured = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let flag = std::sync::Arc::clone(&fail_once);
    let capture = std::sync::Arc::clone(&captured);
    let app = axum::Router::new().route(
        "/botTEST/sendMessage",
        post(move |Json(body): Json<serde_json::Value>| {
            let flag = std::sync::Arc::clone(&flag);
            let capture = std::sync::Arc::clone(&capture);
            async move {
                capture
                    .lock()
                    .expect("capture")
                    .push(body["text"].as_str().unwrap_or_default().to_owned());
                if flag.load(Ordering::Relaxed) {
                    return (
                        StatusCode::TOO_MANY_REQUESTS,
                        Json(json!({"ok": false, "error_code": 429})),
                    );
                }
                (StatusCode::OK, Json(json!({"ok": true})))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener");
    let address = listener.local_addr().expect("address");
    tokio::spawn(async move { axum::serve(listener, app).await.expect("serve") });
    let config = notify::TelegramConfig::from_parts(
        "TEST",
        "chat",
        &format!("http://127.0.0.1:{}", address.port()),
    )
    .expect("config");
    assert!(
        notify::enqueue(
            &harness.db.pool,
            "job.failure",
            "warning",
            "job 1 failed",
            Some("notify-1")
        )
        .await
        .expect("enqueue")
    );
    assert!(
        !notify::enqueue(
            &harness.db.pool,
            "job.failure",
            "warning",
            "job 1 failed",
            Some("notify-1")
        )
        .await
        .expect("duplicate")
    );
    let now = now_ms();
    assert_eq!(
        notify::deliver_due(&harness.db.pool, &config, now)
            .await
            .expect("deliver"),
        1
    );
    let state: String =
        sqlx::query_scalar("SELECT state FROM notification_delivery WHERE dedupe_key = 'notify-1'")
            .fetch_one(&harness.db.pool)
            .await
            .expect("state");
    assert_eq!(state, "sent");
    assert_eq!(captured.lock().expect("capture").len(), 1);

    fail_once.store(true, Ordering::Relaxed);
    notify::enqueue(
        &harness.db.pool,
        "provider.circuit_open",
        "critical",
        "provider circuit opened",
        Some("notify-2"),
    )
    .await
    .expect("enqueue retry");
    assert_eq!(
        notify::deliver_due(
            &harness.db.pool,
            &config,
            Timestamp::from_millis(now_ms().as_millis() + 1_000),
        )
        .await
        .expect("failed delivery"),
        0
    );
    let (state, attempts): (String, i32) = sqlx::query_as(
        "SELECT state, attempts FROM notification_delivery WHERE dedupe_key = 'notify-2'",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("retry row");
    assert_eq!(state, "queued");
    assert_eq!(attempts, 1);
    fail_once.store(false, Ordering::Relaxed);
    melodee_api::store::operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_jobs",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    let (status, notifications) = harness
        .json(
            "GET",
            "/api/v1/admin/notifications?limit=10",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{notifications}");
    assert_eq!(notifications.as_array().expect("notifications").len(), 2);
    let later = Timestamp::from_millis(now_ms().as_millis() + 10_000);
    assert_eq!(
        notify::deliver_due(&harness.db.pool, &config, later)
            .await
            .expect("retry delivery"),
        1
    );
    let state: String =
        sqlx::query_scalar("SELECT state FROM notification_delivery WHERE dedupe_key = 'notify-2'")
            .fetch_one(&harness.db.pool)
            .await
            .expect("state");
    assert_eq!(state, "sent");
    notify::enqueue(
        &harness.db.pool,
        "test",
        "info",
        "suppressed informational event",
        Some("notify-3"),
    )
    .await
    .expect("enqueue filtered");
    let critical = config.with_minimum_severity("critical");
    let _ = notify::deliver_due(
        &harness.db.pool,
        &critical,
        Timestamp::from_millis(now_ms().as_millis() + 20_000),
    )
    .await
    .expect("filtered delivery");
    let state: String =
        sqlx::query_scalar("SELECT state FROM notification_delivery WHERE dedupe_key = 'notify-3'")
            .fetch_one(&harness.db.pool)
            .await
            .expect("filtered state");
    assert_eq!(state, "suppressed");
    harness.cleanup().await;
}

#[tokio::test]
async fn inbound_browse_is_bounded_relative_and_capability_gated() {
    use melodee_api::store::operations;

    let harness = Harness::create("inbound-browse", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_storage",
        "test-bootstrap",
    )
    .await
    .expect("capability");
    // The single inbound root is the sibling of the volume mount
    // (`<root>/inbound` next to `<root>/library`); the library root itself
    // (objects, staging) is never browsable.
    let inbound = harness.space.root.join("inbound");
    std::fs::create_dir_all(&inbound).expect("inbound");
    std::fs::write(inbound.join("inbound-test.mp3"), b"bytes").expect("file");
    std::fs::write(harness.space.root.join("objects-hidden.mp3"), b"bytes").expect("hidden");
    std::fs::create_dir(inbound.join("inbound-dir")).expect("dir");
    let volume = harness.space.volume.public_id().to_hyphenated();
    let (status, entries) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/storage/inbound?volume={volume}&limit=10"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{entries}");
    let entries = entries.as_array().expect("entries");
    assert!(
        entries
            .iter()
            .any(|entry| entry["name"] == "inbound-test.mp3")
    );
    assert!(entries.iter().any(|entry| entry["name"] == "inbound-dir"));
    assert!(
        !entries
            .iter()
            .any(|entry| entry["name"] == "objects-hidden.mp3"),
        "the volume root is not an inbound view"
    );
    // Browsing a directory relative to the inbound root returns its own contract
    // path, not a doubled `inbound/inbound` prefix.
    let (status, nested) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/storage/inbound?volume={volume}&path=inbound-dir"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{nested}");
    let (status, error) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/storage/inbound?volume={volume}&path=../"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_path");
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/storage/inbound?volume={volume}"),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one inbound diagnostic fixture with multi-path reviews
async fn inbound_review_diagnostics_are_normalized_bounded_and_watcher_aware() {
    use melodee_api::store::operations;
    use melodee_api::store::reporting as reporting_store;
    use melodee_api::store::review as review_store;

    let harness = Harness::create("inbound-reviews", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_storage",
        "test-bootstrap",
    )
    .await
    .expect("storage capability");
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("catalog capability");
    operations::grant_capability(
        &harness.db.pool,
        harness.account_b,
        "admin_storage",
        "test-bootstrap",
    )
    .await
    .expect("storage-only capability");
    let inbound = harness.space.root.join("inbound");
    std::fs::create_dir_all(inbound.join("Release One/Extras")).expect("release dirs");
    std::fs::create_dir_all(inbound.join("Other Release")).expect("other dir");
    std::fs::write(inbound.join("Release One/01.flac"), b"one").expect("file");
    std::fs::write(inbound.join("Other Release/track.flac"), b"two").expect("file");
    let volume = harness.space.volume.public_id().to_hyphenated();
    let absolute_file = format!("{}/Release One/01.flac", inbound.display());
    let records = [
        (
            "Release One",
            "Release One",
            "source.incomplete",
            vec!["release_year"],
        ),
        (
            "track 1: Release One",
            absolute_file.as_str(),
            "required_field_missing",
            vec!["track_title"],
        ),
        (
            "Release One / 02.flac",
            "Release One/Extras/02.flac",
            "required_field_missing",
            vec!["track_title", "track_number"],
        ),
        (
            "Other Release",
            "Other Release",
            "source.incomplete",
            vec!["main_artist"],
        ),
        (
            "legacy absolute",
            "/media/inbound/Release One/Legacy.flac",
            "required_field_missing",
            vec!["track_title"],
        ),
        (
            "outside",
            "/outside/other.flac",
            "source.incomplete",
            vec!["release_year"],
        ),
    ];
    for (subject, source_path, reason_code, missing) in records {
        let operation = OperationId::generate();
        reporting_store::create_operation(
            &harness.db.pool,
            &reporting_store::NewOperation {
                operation,
                kind: "ingest",
                source_namespace: "api-test",
                generation: SourceGeneration::first(),
                discovered_at: Timestamp::from_millis(1_700_000_000_000),
            },
        )
        .await
        .expect("operation");
        review_store::record_review(
            &harness.db.pool,
            &review_store::NewReview {
                operation,
                generation: SourceGeneration::first(),
                subject,
                source_path: Some(source_path),
                reason_code,
                missing_fields: &missing,
            },
        )
        .await
        .expect("review");
    }
    // Watcher schedule, latest scan job/audit and exact-path ingest state.
    let watcher_public = PublicId::<kind::Job>::generate();
    let watcher_id: i64 = sqlx::query_scalar(
        "INSERT INTO job_schedule \
         (public_id, kind, interval_ms, next_run_at, payload_json, updated_by) \
         VALUES ($1, 'auto_ingest', 60000, now(), $2, 'test') RETURNING id",
    )
    .bind(watcher_public.as_uuid())
    .bind(
        json!({
            "action": "autoIngest",
            "volume": volume,
            "dropDirectory": "complete",
        })
        .to_string(),
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("watcher schedule");
    let scan_public = PublicId::<kind::Job>::generate();
    let scan_id: i64 = sqlx::query_scalar(
        "INSERT INTO job (public_id, kind, state, failure_class, reason_code, created_at, updated_at) \
         VALUES ($1, 'auto_ingest', 'succeeded', NULL, NULL, now(), now()) RETURNING id",
    )
    .bind(scan_public.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("scan job");
    sqlx::query(
        "INSERT INTO job_schedule_occurrence (schedule_id, occurrence_at, job_id) \
         VALUES ($1, now(), $2)",
    )
    .bind(watcher_id)
    .bind(scan_id)
    .execute(&harness.db.pool)
    .await
    .expect("scan occurrence");
    sqlx::query(
        "INSERT INTO operations_audit (actor, action, target, detail) \
         VALUES ('system', 'ingest.auto.scan', $1, $2)",
    )
    .bind(watcher_public.to_hyphenated())
    .bind(
        "volume=test dropDirectory=complete candidates=3 enqueued=1 deferred=1 skipped=1 \
         removed=0 consumeFailed=0 emptyDirsRemoved=2 rootAudioFilesIgnored=1",
    )
    .execute(&harness.db.pool)
    .await
    .expect("scan audit");
    let ingest_public = PublicId::<kind::Job>::generate();
    let ingest_id: i64 = sqlx::query_scalar(
        "INSERT INTO job (public_id, kind, state, failure_class, reason_code, created_at, updated_at) \
         VALUES ($1, 'ingest', 'failed', 'permanent', 'source.incomplete', now(), now()) RETURNING id",
    )
    .bind(ingest_public.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("ingest job");
    let signature = "a".repeat(64);
    sqlx::query(
        "INSERT INTO auto_ingest_album_state \
         (schedule_id, source_path, signature, seen_signature, last_job_id) \
         VALUES ($1, 'Release One', $2, $2, $3)",
    )
    .bind(watcher_id)
    .bind(&signature)
    .bind(ingest_id)
    .execute(&harness.db.pool)
    .await
    .expect("album state");

    let (status, summary) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/storage/inbound/reviews?volume={volume}&path=Release%20One&reviewLimit=2"
            ),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{summary}");
    assert_eq!(summary["path"], "Release One");
    assert_eq!(summary["kind"], "directory");
    assert_eq!(
        summary["openReviewCount"], 4,
        "relative, absolute and descendant reviews are attributed to the directory"
    );
    assert_eq!(summary["directOpenReviewCount"], 1);
    assert_eq!(summary["reviewsTruncated"], true);
    assert_eq!(summary["reviews"].as_array().expect("reviews").len(), 2);
    let reasons = summary["reasonCounts"].as_array().expect("reasons");
    let incomplete = reasons
        .iter()
        .find(|reason| reason["reasonCode"] == "source.incomplete")
        .expect("source.incomplete");
    assert_eq!(incomplete["count"], 1);
    assert_eq!(incomplete["missingFields"][0], "release_year");
    let entries = summary["entries"].as_array().expect("entries");
    let extras = entries
        .iter()
        .find(|entry| entry["name"] == "Extras")
        .expect("Extras");
    assert_eq!(extras["openReviewCount"], 1);
    assert_eq!(extras["directOpenReviewCount"], 0);
    let file = entries
        .iter()
        .find(|entry| entry["name"] == "01.flac")
        .expect("file");
    assert_eq!(file["openReviewCount"], 1);
    assert_eq!(file["directOpenReviewCount"], 1);
    assert_eq!(summary["ingestState"]["sourcePath"], "Release One");
    assert_eq!(summary["ingestState"]["lastJobState"], "failed");
    assert_eq!(summary["ingestState"]["reasonCode"], "source.incomplete");
    assert_eq!(summary["ingestState"]["unchangedSinceLastAttempt"], true);
    assert_eq!(summary["latestScan"]["dropDirectory"], "complete");
    assert_eq!(summary["latestScan"]["state"], "succeeded");
    assert_eq!(summary["latestScan"]["candidates"], 3);
    assert_eq!(summary["latestScan"]["rootAudioFilesIgnored"], 1);

    let (status, file_summary) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/storage/inbound/reviews?volume={volume}&path=Release%20One/01.flac"
            ),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{file_summary}");
    assert_eq!(file_summary["kind"], "file");
    assert_eq!(file_summary["openReviewCount"], 1);
    assert_eq!(file_summary["directOpenReviewCount"], 1);

    let (status, error) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/storage/inbound/reviews?volume={volume}&path=../"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_path");

    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/storage/inbound/reviews?volume={volume}"),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "admin_storage without admin_catalog cannot read diagnostics"
    );
    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn inbound_operator_actions_retry_ignore_metadata_and_are_capability_gated() {
    use melodee_api::store::operations;
    let harness = Harness::create("inbound-actions", 1, 1).await;
    for capability in ["admin_storage", "admin_catalog"] {
        operations::grant_capability(
            &harness.db.pool,
            harness.account_a,
            capability,
            "test-bootstrap",
        )
        .await
        .expect("capability");
    }
    operations::grant_capability(
        &harness.db.pool,
        harness.account_b,
        "admin_storage",
        "test-bootstrap",
    )
    .await
    .expect("storage-only capability");
    let inbound = harness.space.root.join("inbound");
    let release = inbound.join("incoming/Release One");
    std::fs::create_dir_all(&release).expect("release dir");
    std::fs::write(release.join("01.flac"), b"fixture").expect("audio");
    let volume = harness.space.volume.public_id().to_hyphenated();
    sqlx::query(
        "INSERT INTO job_schedule \
         (public_id, kind, interval_ms, next_run_at, payload_json, updated_by) \
         VALUES ($1, 'auto_ingest', 60000, now(), $2, 'test')",
    )
    .bind(PublicId::<kind::Job>::generate().as_uuid())
    .bind(
        json!({
            "action": "autoIngest",
            "volume": volume,
            "dropDirectory": "incoming",
        })
        .to_string(),
    )
    .execute(&harness.db.pool)
    .await
    .expect("watcher schedule");

    // Capability gating: admin_storage alone is insufficient.
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/admin/storage/inbound/actions",
            Some(&harness.token_b),
            Some(json!({"volume": volume, "path": "incoming/Release One", "action": "retry"})),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // Traversal is rejected.
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/admin/storage/inbound/actions",
            Some(&harness.token_a),
            Some(json!({"volume": volume, "path": "incoming/../escape", "action": "retry"})),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");

    let (status, retried) = harness
        .json(
            "POST",
            "/api/v1/admin/storage/inbound/actions",
            Some(&harness.token_a),
            Some(json!({"volume": volume, "path": "incoming/Release One", "action": "retry"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{retried}");
    assert_eq!(retried["action"], "retry");
    assert_eq!(retried["path"], "incoming/Release One");
    assert!(retried["jobId"].as_str().is_some());
    assert_eq!(retried["ignored"], false);

    let (status, ignored) = harness
        .json(
            "POST",
            "/api/v1/admin/storage/inbound/actions",
            Some(&harness.token_a),
            Some(json!({
                "volume": volume,
                "path": "incoming/Release One",
                "action": "ignore",
                "reason": "needs retag"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{ignored}");
    assert_eq!(ignored["ignored"], true);
    let (_, summary) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/storage/inbound/reviews?volume={volume}&path=incoming%2FRelease%20One"
            ),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(summary["ingestState"]["ignored"], true);
    assert_eq!(summary["ingestState"]["ignoreReason"], "needs retag");

    let (status, metadata) = harness
        .json(
            "POST",
            "/api/v1/admin/storage/inbound/actions",
            Some(&harness.token_a),
            Some(json!({
                "volume": volume,
                "path": "incoming/Release One",
                "action": "metadata",
                "metadata": {
                    "title": "Release One",
                    "artist": "Artist One",
                    "year": 2026,
                    "tracks": [{"file": "01.flac", "number": 1, "title": "Track One"}]
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{metadata}");
    assert_eq!(metadata["action"], "metadata");
    assert!(metadata["jobId"].as_str().is_some());
    let override_text = std::fs::read_to_string(release.join("melodee-metadata.json"))
        .expect("metadata override sidecar");
    let override_json: Value = serde_json::from_str(&override_text).expect("override json");
    assert_eq!(override_json["title"], "Release One");
    assert_eq!(override_json["tracks"][0]["number"], 1);

    let (status, unignored) = harness
        .json(
            "POST",
            "/api/v1/admin/storage/inbound/actions",
            Some(&harness.token_a),
            Some(json!({"volume": volume, "path": "incoming/Release One", "action": "unignore"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{unignored}");
    assert_eq!(unignored["ignored"], false);
    harness.cleanup().await;
}

async fn compatibility_credential(harness: &Harness, protocol: &str) -> String {
    let (status, created) = harness
        .json(
            "POST",
            "/api/v1/auth/compatibility-credentials",
            Some(&harness.token_a),
            Some(json!({ "protocol": protocol, "label": "scale fixture" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    created["secret"]
        .as_str()
        .expect("compatibility credential secret")
        .to_owned()
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn compatibility_artist_enumeration_and_identity_lookup_are_complete() {
    let harness = Harness::create("compat-scale", 1, 1).await;
    let subsonic = compatibility_credential(&harness, "subsonic").await;
    let jellyfin = compatibility_credential(&harness, "jellyfin").await;
    let auth = format!("apiKey={subsonic}&f=json");

    // Seed well beyond the former 2,000-row listing cap. Inserted names sort
    // after the fixture Artist so the newest rows occupy the highest ranks.
    sqlx::query(
        "INSERT INTO artist (public_id, kind, display_name, name_key) \
         SELECT gen_random_uuid(), 'group', 'Zeta Artist ' || lpad(n::text, 4, '0'), \
                'zeta artist ' || lpad(n::text, 4, '0') \
         FROM generate_series(1, 2050) AS n",
    )
    .execute(&harness.db.pool)
    .await
    .expect("seed Artists");
    let expected_ids: Vec<String> = sqlx::query_scalar(
        "SELECT public_id::text FROM artist \
         WHERE retired_at IS NULL AND kind <> 'system' ORDER BY name_key, id",
    )
    .fetch_all(&harness.db.pool)
    .await
    .expect("expected Artist order");
    assert!(
        expected_ids.len() > 2000,
        "fixture must exceed the former 2000-row cap: {}",
        expected_ids.len()
    );

    let (_, artists) = harness
        .call_json(&format!("/rest/getArtists.view?c=test&v=1.16.1&{auth}"))
        .await;
    let indexes = artists["subsonic-response"]["artists"]["index"]
        .as_array()
        .expect("index groups");
    assert_ne!(indexes.len(), 0);
    let mut flattened = Vec::new();
    for index in indexes {
        assert!(
            index["name"].as_str().is_some_and(|name| !name.is_empty()),
            "every index group has a name: {index}"
        );
        for artist in index["artist"].as_array().expect("group artists") {
            flattened.push(artist["id"].as_str().expect("artist id").to_owned());
        }
    }
    assert_eq!(
        flattened.len(),
        expected_ids.len(),
        "getArtists must enumerate every intended Artist exactly once"
    );
    assert_eq!(
        flattened, expected_ids,
        "enumeration order must follow name_key"
    );
    let unique: std::collections::HashSet<&String> = flattened.iter().collect();
    assert_eq!(unique.len(), flattened.len(), "no Artist may be repeated");

    // getIndexes is the sibling OpenSubsonic enumeration operation and must
    // expose the same complete, ordered set with index metadata.
    let (_, indexes_response) = harness
        .call_json(&format!("/rest/getIndexes.view?c=test&v=1.16.1&{auth}"))
        .await;
    let indexes_body = &indexes_response["subsonic-response"]["indexes"];
    assert_eq!(
        indexes_body["ignoredArticles"], "The El La Los Las Le Les",
        "{indexes_response}"
    );
    assert!(indexes_body["lastModified"].as_i64().unwrap_or(0) > 0);
    let mut indexes_flattened = Vec::new();
    for index in indexes_body["index"].as_array().expect("index groups") {
        for artist in index["artist"].as_array().expect("group artists") {
            indexes_flattened.push(artist["id"].as_str().expect("artist id").to_owned());
        }
    }
    assert_eq!(indexes_flattened, expected_ids);

    // A Release beyond rank 500 resolves by canonical id, and an Artist beyond
    // the old listing caps resolves through the direct public-id index.
    let late_artist: i64 =
        sqlx::query_scalar("SELECT id FROM artist WHERE display_name = 'Zeta Artist 2050'")
            .fetch_one(&harness.db.pool)
            .await
            .expect("late Artist");
    sqlx::query(
        "INSERT INTO release (public_id, title, title_key, release_kind, classification, \
                              main_artist_id, original_year) \
         SELECT gen_random_uuid(), 'Rank Release ' || lpad(n::text, 4, '0'), \
                'rank release ' || lpad(n::text, 4, '0'), 'real', 'studio', $1, 2020 \
         FROM generate_series(1, 600) AS n",
    )
    .bind(late_artist)
    .execute(&harness.db.pool)
    .await
    .expect("seed late Releases");
    let target_release: String = sqlx::query_scalar(
        "SELECT public_id::text FROM release WHERE main_artist_id = $1 \
         ORDER BY title_key, id OFFSET 549 LIMIT 1",
    )
    .bind(late_artist)
    .fetch_one(&harness.db.pool)
    .await
    .expect("rank-550 Release");
    let target_release_id = sqlx::types::Uuid::parse_str(&target_release).expect("uuid");
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/Items/{}", target_release_id.simple()),
            Some(&jellyfin),
            None,
            &[],
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "an album beyond rank 500 must resolve"
    );
    let (status, _, item) = harness
        .call(
            "GET",
            &format!("/Items/{}", target_release_id.simple()),
            Some(&jellyfin),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let item: Value = serde_json::from_slice(&item).expect("album item");
    assert_eq!(item["Type"], "MusicAlbum");
    assert_eq!(item["Name"], "Rank Release 0550");

    let late_artist_public: String = sqlx::query_scalar(
        "SELECT public_id::text FROM artist WHERE display_name = 'Zeta Artist 2050'",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("late Artist public id");
    let late_artist_uuid = sqlx::types::Uuid::parse_str(&late_artist_public).expect("uuid");
    let (status, _, artist_item) = harness
        .call(
            "GET",
            &format!("/Items/{}", late_artist_uuid.simple()),
            Some(&jellyfin),
            None,
            &[],
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "an Artist beyond rank 500 must resolve"
    );
    let artist_item: Value = serde_json::from_slice(&artist_item).expect("artist item");
    assert_eq!(artist_item["Type"], "MusicArtist");
    assert_eq!(artist_item["Name"], "Zeta Artist 2050");

    // Protocol enumeration for that Artist is complete too: no 500-album cap.
    let (_, artist_detail) = harness
        .call_json(&format!(
            "/rest/getArtist.view?c=test&v=1.16.1&id={late_artist_public}&{auth}"
        ))
        .await;
    assert_eq!(
        artist_detail["subsonic-response"]["artist"]["album"]
            .as_array()
            .expect("albums")
            .len(),
        600,
        "getArtist must not truncate a large album list"
    );
    let (_, album_detail) = harness
        .call_json(&format!(
            "/rest/getAlbum.view?c=test&v=1.16.1&id={target_release}&{auth}"
        ))
        .await;
    assert_eq!(
        album_detail["subsonic-response"]["album"]["id"],
        target_release
    );

    // Unknown and retired ids are honest protocol misses, not truncation.
    let unknown = PublicId::<kind::Track>::generate().as_uuid();
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/Items/{}", unknown.simple()),
            Some(&jellyfin),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, unknown_album) = harness
        .call_json(&format!(
            "/rest/getAlbum.view?c=test&v=1.16.1&id={}&{auth}",
            unknown.hyphenated()
        ))
        .await;
    assert_eq!(unknown_album["subsonic-response"]["status"], "failed");
    assert_eq!(unknown_album["subsonic-response"]["error"]["code"], 70);
    sqlx::query("UPDATE release SET retired_at = now() WHERE public_id = $1")
        .bind(target_release_id)
        .execute(&harness.db.pool)
        .await
        .expect("retire target Release");
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/Items/{}", target_release_id.simple()),
            Some(&jellyfin),
            None,
            &[],
        )
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a retired Release is not an item"
    );
    // No credential is not the same as an unknown item.
    let (status, _, _) = harness
        .call(
            "GET",
            &format!("/Items/{}", target_release_id.simple()),
            None,
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    harness.cleanup().await;
}

async fn database_transaction_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar(
        "SELECT COALESCE(sum(xact_commit + xact_rollback), 0)::bigint \
         FROM pg_stat_database WHERE datname = current_database()",
    )
    .fetch_one(pool)
    .await
    .expect("database transaction counters")
}

/// Flush per-backend pending statistics so a `pg_stat_database` delta covers
/// exactly the measured request. PostgreSQL defers stats updates per backend;
/// without this, setup work can be reported during the request (or request work
/// after the after-snapshot), making the assertion timing-dependent.
async fn flush_database_statistics(pool: &PgPool) {
    let mut connections = Vec::with_capacity(TEST_POOL_MAX_CONNECTIONS as usize);
    for _ in 0..TEST_POOL_MAX_CONNECTIONS {
        connections.push(pool.acquire().await.expect("statistics flush connection"));
    }
    for mut connection in connections {
        sqlx::query("SELECT pg_stat_force_next_flush()")
            .execute(&mut *connection)
            .await
            .expect("force database statistics flush");
    }
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn jellyfin_playlist_detail_batches_reads_and_preserves_repeated_occurrences() {
    let harness = Harness::create("jellyfin-batch", 1, 3).await;
    let jellyfin = compatibility_credential(&harness, "jellyfin").await;
    let auth = [("x-emby-token", jellyfin.as_str())];
    let (status, _, body) = harness
        .call(
            "POST",
            "/Playlists",
            None,
            Some(json!({ "Name": "Batch Set" })),
            &auth,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let playlist: Value = serde_json::from_slice(&body).expect("playlist");
    let playlist_id = playlist["Id"].as_str().expect("playlist id").to_owned();

    // Deliberately repeated, interleaved Tracks: every occurrence is distinct.
    let track32: Vec<String> = harness
        .track_ids
        .iter()
        .map(|id| id.as_uuid().simple().to_string())
        .collect();
    let pattern = [0usize, 1, 0, 2, 1, 2];
    let expected: Vec<String> = (0..120)
        .map(|index| track32[pattern[index % pattern.len()]].clone())
        .collect();
    let joined = expected.join(",");
    let (status, _, _) = harness
        .call(
            "POST",
            &format!("/Playlists/{playlist_id}/Items?ids={joined}"),
            None,
            None,
            &auth,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    flush_database_statistics(&harness.db.pool).await;
    let before = database_transaction_count(&harness.db.pool).await;
    let (status, _, body) = harness
        .call(
            "GET",
            &format!("/Playlists/{playlist_id}"),
            None,
            None,
            &auth,
        )
        .await;
    flush_database_statistics(&harness.db.pool).await;
    let after = database_transaction_count(&harness.db.pool).await;
    assert_eq!(status, StatusCode::OK);
    let detail: Value = serde_json::from_slice(&body).expect("playlist detail");
    let items = detail["Items"].as_array().expect("items");
    assert_eq!(items.len(), 120, "every occurrence must be present");
    let actual: Vec<&str> = items
        .iter()
        .map(|item| item["Id"].as_str().expect("item id"))
        .collect();
    assert_eq!(
        actual, expected,
        "playlist order and repeats must be preserved"
    );
    let repeated = expected.iter().filter(|id| **id == expected[0]).count();
    assert!(repeated > 1);
    assert_eq!(
        items
            .iter()
            .filter(|item| item["Id"] == expected[0].as_str())
            .count(),
        repeated
    );
    // The batched statement count is constant, not one read per occurrence.
    // (The former N+1 path needed two statements per entry.) The measured delta
    // includes forced statistics-flush transactions while the full suite runs
    // concurrently, so leave margin for those flushes while staying clearly
    // below the 120-entry N+1 floor.
    let used = after - before;
    assert!(
        used < 90,
        "120-entry playlist detail used {used} transactions; expected a bounded batch"
    );

    // Retiring an entry's Track omits that occurrence while preserving the
    // order of the remaining repeated occurrences.
    let retired_track = harness.track_ids[1].as_uuid();
    sqlx::query("UPDATE track SET retired_at = now() WHERE public_id = $1")
        .bind(retired_track)
        .execute(&harness.db.pool)
        .await
        .expect("retire Track");
    let (status, _, body) = harness
        .call(
            "GET",
            &format!("/Playlists/{playlist_id}"),
            None,
            None,
            &auth,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let detail: Value = serde_json::from_slice(&body).expect("playlist detail");
    let retired32 = retired_track.simple().to_string();
    let remaining: Vec<&str> = detail["Items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["Id"].as_str().expect("item id"))
        .collect();
    let expected_remaining: Vec<&str> = expected
        .iter()
        .filter(|id| **id != retired32)
        .map(String::as_str)
        .collect();
    assert_eq!(remaining, expected_remaining);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn private_playlist_artwork_requires_owner_or_explicit_share() {
    use melodee_api::store::operations;

    let harness = Harness::create("playlist-artwork-privacy", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("capability");
    let (status, created) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            Some(&harness.token_a),
            Some(json!({ "title": "Private Art", "kind": "static" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let playlist = created["id"].as_str().expect("playlist").to_owned();
    assert_eq!(created["visibility"], "private");

    let cover_path = std::env::temp_dir().join(format!(
        "melodee-artwork-privacy-{}-{}.png",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    let generated = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=purple:s=400x400:d=1,drawbox=x=0:y=0:w=200:h=200:color=gray:t=fill",
        ])
        .args(["-frames:v", "1"])
        .arg(&cover_path)
        .status()
        .expect("ffmpeg");
    assert!(generated.success());
    let cover = std::fs::read(&cover_path).expect("cover");
    let _ = std::fs::remove_file(&cover_path);
    let (status, _, body) = harness
        .call_raw(
            "POST",
            &format!("/api/v1/admin/artworks/playlist/{playlist}"),
            Some(&harness.token_a),
            "image/png",
            cover,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&body)
    );
    let (_, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{playlist}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    let artwork_url = detail["artworkUrl"]
        .as_str()
        .expect("artwork url")
        .to_owned();

    // Unknown and unrelated callers cannot retrieve a private playlist image.
    for token in [None, Some(harness.token_b.as_str())] {
        let (status, headers, _) = harness.call("GET", &artwork_url, token, None, &[]).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{artwork_url}");
        assert!(headers.get("cache-control").is_none());
    }
    // The owner gets a non-shared-cacheable response.
    let (status, headers, _) = harness
        .call("GET", &artwork_url, Some(&harness.token_a), None, &[])
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["cache-control"], "private, no-store");

    // A published playlist is readable by anyone. Its artworkUrl is the
    // revisioned variant route, which keeps immutable caching; the privacy
    // boundary (anonymous read allowed only while published) is what this
    // asserts.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/playlists/{playlist}"),
            Some(&harness.token_a),
            Some(json!({ "revision": 1, "visibility": "public" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, headers, _) = harness.call("GET", &artwork_url, None, None, &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers["cache-control"]
            .to_str()
            .unwrap_or("")
            .contains("public")
    );

    // Returning to private removes anonymous access again.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/playlists/{playlist}"),
            Some(&harness.token_a),
            Some(json!({ "revision": 2, "visibility": "private" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = harness.call("GET", &artwork_url, None, None, &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Creating a share does not make the global artwork route anonymous. The
    // route has no share-token input, so possession of the share URL is not
    // proof and the caller receives 404.
    let (status, share) = harness
        .json(
            "POST",
            "/api/v1/shares",
            Some(&harness.token_a),
            Some(json!({
                "targetKind": "playlist",
                "targetId": playlist,
                "expiresInDays": 1,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{share}");
    let share_id = share["id"].as_str().expect("share id").to_owned();
    let (status, headers, _) = harness.call("GET", &artwork_url, None, None, &[]).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "an active share alone must not authorize the global artwork route"
    );
    assert!(headers.get("cache-control").is_none());
    let (status, _, _) = harness
        .call("GET", &artwork_url, Some(&harness.token_b), None, &[])
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // The owner still reads it privately; conditional requests keep the same
    // non-shared cache policy and ETag.
    let (status, owner_headers, _) = harness
        .call("GET", &artwork_url, Some(&harness.token_a), None, &[])
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(owner_headers["cache-control"], "private, no-store");
    let etag = owner_headers
        .get("etag")
        .and_then(|value| value.to_str().ok())
        .expect("etag")
        .to_owned();
    let (status, conditional_headers, _) = harness
        .call(
            "GET",
            &artwork_url,
            Some(&harness.token_a),
            None,
            &[("if-none-match", etag.as_str())],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert_eq!(
        conditional_headers["cache-control"], "private, no-store",
        "a private conditional response must not become shared-cacheable"
    );
    assert_eq!(conditional_headers["etag"], etag);
    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("/api/v1/shares/{share_id}"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = harness.call("GET", &artwork_url, None, None, &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn compatibility_search_normalizes_case_unicode_and_escapes_literals() {
    let harness = Harness::create("compat-search", 1, 1).await;
    let subsonic = compatibility_credential(&harness, "subsonic").await;
    let jellyfin = compatibility_credential(&harness, "jellyfin").await;
    let auth = format!("apiKey={subsonic}&f=json");

    let bjork: sqlx::types::Uuid = sqlx::query_scalar(
        "INSERT INTO artist (public_id, kind, display_name, name_key)          VALUES (gen_random_uuid(), 'person', 'Björk', 'björk') RETURNING public_id",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("Björk Artist");
    let bjork_db: i64 = sqlx::query_scalar("SELECT id FROM artist WHERE public_id = $1")
        .bind(bjork)
        .fetch_one(&harness.db.pool)
        .await
        .expect("Björk key");
    let percent_artist: sqlx::types::Uuid = sqlx::query_scalar(
        "INSERT INTO artist (public_id, kind, display_name, name_key)          VALUES (gen_random_uuid(), 'group', '100% Pure Artist', '100% pure artist')          RETURNING public_id",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("percent Artist");
    let release: sqlx::types::Uuid = sqlx::query_scalar(
        "INSERT INTO release (public_id, title, title_key, release_kind, classification,                               main_artist_id, original_year)          VALUES (gen_random_uuid(), '100% Pure', '100% pure', 'real', 'studio', $1, 2024)          RETURNING public_id",
    )
    .bind(bjork_db)
    .fetch_one(&harness.db.pool)
    .await
    .expect("percent Release");
    let release_db: i64 = sqlx::query_scalar("SELECT id FROM release WHERE public_id = $1")
        .bind(release)
        .fetch_one(&harness.db.pool)
        .await
        .expect("release key");
    let cafe: sqlx::types::Uuid = sqlx::query_scalar(
        "INSERT INTO track (public_id, title, title_key)          VALUES (gen_random_uuid(), 'Café del Mar', 'café del mar') RETURNING public_id",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("Café Track");
    let underscore: sqlx::types::Uuid = sqlx::query_scalar(
        "INSERT INTO track (public_id, title, title_key)          VALUES (gen_random_uuid(), 'Under_score', 'under_score') RETURNING public_id",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("underscore Track");
    for (position, track) in [(1_i16, cafe), (2_i16, underscore)] {
        let track_db: i64 = sqlx::query_scalar("SELECT id FROM track WHERE public_id = $1")
            .bind(track)
            .fetch_one(&harness.db.pool)
            .await
            .expect("track key");
        sqlx::query(
            "INSERT INTO release_membership (public_id, release_id, track_id, position)              VALUES (gen_random_uuid(), $1, $2, $3)",
        )
        .bind(release_db)
        .bind(track_db)
        .bind(position)
        .execute(&harness.db.pool)
        .await
        .expect("membership");
    }

    let search = |query: &str| {
        let harness = &harness;
        let auth = auth.clone();
        let query = urlencoding(query);
        async move {
            harness
                .call_json(&format!(
                    "/rest/search3.view?c=test&v=1.16.1&query={query}&{auth}"
                ))
                .await
                .1
        }
    };
    // Case folding: an uppercase query must find the mixed-case display value.
    let upper = search("BJÖRK").await;
    assert!(
        upper["subsonic-response"]["searchResult3"]["artist"]
            .as_array()
            .expect("artists")
            .iter()
            .any(|artist| artist["id"] == sqlx::types::Uuid::to_string(&bjork).as_str()),
        "{upper}"
    );
    // Unicode text is normalized, not transliterated away.
    let unicode = search("Café").await;
    assert!(
        unicode["subsonic-response"]["searchResult3"]["song"]
            .as_array()
            .expect("songs")
            .iter()
            .any(|song| song["id"] == sqlx::types::Uuid::to_string(&cafe).as_str()),
        "{unicode}"
    );
    // A literal percent sign is matched literally, not as a wildcard.
    let percent = search("100%").await;
    assert_eq!(
        percent["subsonic-response"]["searchResult3"]["album"]
            .as_array()
            .expect("albums")
            .len(),
        1,
        "{percent}"
    );
    assert_eq!(
        percent["subsonic-response"]["searchResult3"]["album"][0]["id"],
        sqlx::types::Uuid::to_string(&release)
    );
    assert_eq!(
        percent["subsonic-response"]["searchResult3"]["artist"]
            .as_array()
            .expect("artists")
            .len(),
        1,
        "a percent term must not match every Artist: {percent}"
    );
    // A literal underscore is matched literally as well.
    let underscore_result = search("Under_score").await;
    let songs = underscore_result["subsonic-response"]["searchResult3"]["song"]
        .as_array()
        .expect("songs");
    assert!(
        songs
            .iter()
            .any(|song| song["id"] == sqlx::types::Uuid::to_string(&underscore).as_str()),
        "{underscore_result}"
    );
    assert!(
        !songs
            .iter()
            .any(|song| song["id"] == sqlx::types::Uuid::to_string(&cafe).as_str()),
        "an underscore must not act as a single-character wildcard: {underscore_result}"
    );

    // The Jellyfin adapter shares the normalized predicate.
    let (status, _, body) = harness
        .call(
            "GET",
            &format!(
                "/Items?searchTerm={}&includeItemTypes=MusicArtist",
                urlencoding("BJÖRK")
            ),
            Some(&jellyfin),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let items: Value = serde_json::from_slice(&body).expect("jellyfin items");
    assert_eq!(
        items["Items"][0]["Id"],
        bjork.simple().to_string(),
        "{items}"
    );
    let _ = percent_artist;

    harness.cleanup().await;
}

// ------------------------------------------------------------------------- //
// PROD-01 — supported account provisioning through one-time invitations
// ------------------------------------------------------------------------- //

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn account_invitations_provision_one_time_enrollment_and_are_capability_gated() {
    let harness = Harness::create("invite", 1, 1).await;
    let token = harness.token_a.as_str();

    // Without the capability the provisioning surface is denied.
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/admin/accounts/invitations",
            Some(token),
            Some(json!({ "displayName": "Listener One", "capabilities": [] })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    melodee_api::store::operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_accounts",
        "test-bootstrap",
    )
    .await
    .expect("capability");

    let (status, created) = harness
        .json(
            "POST",
            "/api/v1/admin/accounts/invitations",
            Some(token),
            Some(json!({ "displayName": "Listener One", "capabilities": [] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let invitation_id = created["id"].as_str().expect("invitation id").to_owned();
    let account_id = created["accountId"]
        .as_str()
        .expect("account id")
        .to_owned();
    let enrollment = created["enrollmentToken"]
        .as_str()
        .expect("one-time token")
        .to_owned();
    assert_eq!(enrollment.len(), 64, "opaque high-entropy token");
    assert_eq!(created["status"], "pending");
    assert_eq!(created["capabilities"], json!([]));
    assert_eq!(
        created["enrollmentPath"],
        format!(
            "/auth/invite?token={}",
            created["enrollmentToken"].as_str().expect("token")
        )
    );
    assert!(
        !created.to_string().contains("password"),
        "provisioning never returns a password"
    );

    // Duplicate provisioning leaves one account and returns a conflict.
    let (status, duplicate) = harness
        .json(
            "POST",
            "/api/v1/admin/accounts/invitations",
            Some(token),
            Some(json!({ "displayName": " listener one ", "capabilities": [] })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{duplicate}");
    assert_eq!(duplicate["error"]["code"], "account_exists");
    let accounts_with_name: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM account WHERE lower(display_name) = 'listener one'",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("duplicate count");
    assert_eq!(accounts_with_name, 1, "no duplicate account rows");

    // The pending invitation is listed without its secret.
    let (status, listed) = harness
        .json(
            "GET",
            "/api/v1/admin/accounts/invitations",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed["items"][0]["id"], invitation_id);
    assert_eq!(listed["items"][0]["status"], "pending");
    assert!(
        !listed.to_string().contains(&enrollment),
        "listing never re-exposes the one-time token"
    );

    // One-time acceptance returns an ordinary interactive session.
    let (status, accepted) = harness
        .json(
            "POST",
            "/api/v1/auth/invitations/accept",
            None,
            Some(json!({ "token": enrollment })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{accepted}");
    let listener_token = accepted["token"].as_str().expect("native token").to_owned();
    assert_eq!(accepted["accountId"], account_id);

    // A consumed token is rejected for a second acceptance.
    let (status, replay) = harness
        .json(
            "POST",
            "/api/v1/auth/invitations/accept",
            None,
            Some(json!({ "token": enrollment })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{replay}");

    // A listener may browse and play permitted catalog state but cannot use
    // administrative routes until a privilege is explicitly granted.
    let (status, _) = harness
        .json("GET", "/api/v1/tracks", Some(&listener_token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, principal) = harness
        .json("GET", "/api/v1/auth/principal", Some(&listener_token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(principal["accountId"], account_id);
    assert_eq!(principal["capabilities"], json!([]));
    let (status, _) = harness
        .json("GET", "/api/v1/admin/reviews", Some(&listener_token), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Grant then revoke an explicit capability and prove the effective authority
    // follows the server state.
    let (status, _, _) = harness
        .call(
            "PUT",
            &format!("/api/v1/admin/accounts/{account_id}/capabilities/admin_catalog"),
            Some(token),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, principal) = harness
        .json("GET", "/api/v1/auth/principal", Some(&listener_token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(principal["capabilities"], json!(["admin_catalog"]));
    let (status, _) = harness
        .json("GET", "/api/v1/admin/reviews", Some(&listener_token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("/api/v1/admin/accounts/{account_id}/capabilities/admin_catalog"),
            Some(token),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = harness
        .json("GET", "/api/v1/admin/reviews", Some(&listener_token), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Expired invitation: accepted nowhere, consistent account state.
    let (status, expired) = harness
        .json(
            "POST",
            "/api/v1/admin/accounts/invitations",
            Some(token),
            Some(json!({
                "displayName": "Expired Listener",
                "capabilities": [],
                "expiresInHours": 1
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{expired}");
    let expired_token = expired["enrollmentToken"]
        .as_str()
        .expect("token")
        .to_owned();
    let expired_id = expired["id"].as_str().expect("id").to_owned();
    sqlx::query(
        "UPDATE account_invitation SET expires_at = now() - interval '1 minute' \
                 WHERE public_id = $1",
    )
    .bind(sqlx::types::Uuid::parse_str(&expired_id).expect("uuid"))
    .execute(&harness.db.pool)
    .await
    .expect("expire invitation");
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/invitations/accept",
            None,
            Some(json!({ "token": expired_token })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Cancelled invitation: the token is dead and the never-onboarded account is
    // disabled, never left signable.
    let (status, cancelled) = harness
        .json(
            "POST",
            "/api/v1/admin/accounts/invitations",
            Some(token),
            Some(json!({ "displayName": "Cancelled Listener", "capabilities": [] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{cancelled}");
    let cancelled_token = cancelled["enrollmentToken"]
        .as_str()
        .expect("token")
        .to_owned();
    let cancelled_id = cancelled["id"].as_str().expect("id").to_owned();
    let cancelled_account = cancelled["accountId"].as_str().expect("account").to_owned();
    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("/api/v1/admin/accounts/invitations/{cancelled_id}"),
            Some(token),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/invitations/accept",
            None,
            Some(json!({ "token": cancelled_token })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, cancelled_account_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/accounts/{cancelled_account}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cancelled_account_detail["status"], "disabled");
    // A second cancellation does not change state again.
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/admin/accounts/invitations/{cancelled_id}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    harness.cleanup().await;
}

// ------------------------------------------------------------------------- //
// PROD-01 — a provisioned-but-never-enrolled account receives a new invite
// ------------------------------------------------------------------------- //

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn invitation_reissue_targets_the_existing_never_enrolled_account() {
    let harness = Harness::create("reinvite", 1, 1).await;
    let token = harness.token_a.as_str();
    melodee_api::store::operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_accounts",
        "test-bootstrap",
    )
    .await
    .expect("capability");

    // Provision an account the recipient has never signed in to, with listener
    // state already imported into it and one non-administrative grant.
    let (status, created) = harness
        .json(
            "POST",
            "/api/v1/admin/accounts/invitations",
            Some(token),
            Some(json!({
                "displayName": "Angie Imported",
                "capabilities": ["admin_reports"]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let account_id = created["accountId"]
        .as_str()
        .expect("account id")
        .to_owned();
    let account_uuid = sqlx::types::Uuid::parse_str(&account_id).expect("account uuid");
    let first_token = created["enrollmentToken"]
        .as_str()
        .expect("first token")
        .to_owned();
    let first_invitation = created["id"].as_str().expect("invitation id").to_owned();

    // An unknown account is a not-found, not a silent provision.
    let (status, unknown) = harness
        .json(
            "POST",
            &format!(
                "/api/v1/admin/accounts/{}/invitations",
                PublicId::<kind::Account>::generate().as_uuid()
            ),
            Some(token),
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{unknown}");

    // An out-of-range lifetime is refused before any token is minted.
    let (status, invalid) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/accounts/{account_id}/invitations"),
            Some(token),
            Some(json!({ "expiresInHours": 721 })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{invalid}");

    // Re-issuing keeps the same account and supersedes the pending invitation.
    let (status, reissued) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/accounts/{account_id}/invitations"),
            Some(token),
            Some(json!({ "expiresInHours": 24 })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{reissued}");
    assert_eq!(reissued["accountId"], account_id);
    assert_eq!(reissued["displayName"], "Angie Imported");
    assert_eq!(reissued["status"], "pending");
    assert_eq!(reissued["signInReady"], false);
    assert_eq!(reissued["capabilities"], json!(["admin_reports"]));
    let second_token = reissued["enrollmentToken"]
        .as_str()
        .expect("second token")
        .to_owned();
    assert_ne!(second_token, first_token, "a replacement secret is issued");
    assert_eq!(
        reissued["enrollmentPath"],
        format!("/auth/invite?token={second_token}")
    );

    // Exactly one live token exists for the account; the superseded one is dead.
    let (live,): (i64,) = sqlx::query_as(
        "SELECT count(*)::bigint FROM account_invitation i JOIN account a ON a.id = i.account_id \
         WHERE a.public_id = $1 AND i.consumed_at IS NULL AND i.cancelled_at IS NULL",
    )
    .bind(account_uuid)
    .fetch_one(&harness.db.pool)
    .await
    .expect("live invitations");
    assert_eq!(live, 1, "one live invitation at a time");
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/invitations/accept",
            None,
            Some(json!({ "token": first_token })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "superseded token is dead");
    let (status, superseded_row) = harness
        .json(
            "GET",
            "/api/v1/admin/accounts/invitations",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{superseded_row}");
    let rows = superseded_row["items"].as_array().expect("items");
    let old = rows
        .iter()
        .find(|row| row["id"] == first_invitation.as_str())
        .expect("superseded invitation row");
    assert_eq!(old["status"], "cancelled");
    // The listing never re-exposes a secret, including the replacement one.
    assert!(!superseded_row.to_string().contains(&second_token));

    // The replacement token signs the same account in and keeps its grants.
    let (status, accepted) = harness
        .json(
            "POST",
            "/api/v1/auth/invitations/accept",
            None,
            Some(json!({ "token": second_token })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{accepted}");
    assert_eq!(accepted["accountId"], account_id);
    let listener = accepted["token"].as_str().expect("native token").to_owned();
    let (status, principal) = harness
        .json("GET", "/api/v1/auth/principal", Some(&listener), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(principal["accountId"], account_id);
    assert_eq!(principal["capabilities"], json!(["admin_reports"]));

    // Accepting an invitation is not enrollment: a recipient who loses the
    // session before adding a passkey or verified contact can still be reissued.
    let (status, again) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/accounts/{account_id}/invitations"),
            Some(token),
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{again}");
    let third_token = again["enrollmentToken"].as_str().expect("token").to_owned();
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/invitations/accept",
            None,
            Some(json!({ "token": third_token })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // A verified sign-in path makes the account ineligible: an invitation must
    // never act as an administrative way into an enrolled account.
    sqlx::query(
        "INSERT INTO auth_contact (public_id, account_id, kind, address, verified_at, created_at) \
         SELECT $1, a.id, 'email', 'angie@example.test', now(), now() \
         FROM account a WHERE a.public_id = $2",
    )
    .bind(PublicId::<kind::Account>::generate().as_uuid())
    .bind(account_uuid)
    .execute(&harness.db.pool)
    .await
    .expect("verified contact");
    let (status, enrolled) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/accounts/{account_id}/invitations"),
            Some(token),
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{enrolled}");
    assert_eq!(enrolled["error"]["code"], "sign_in_path_exists");

    // A disabled account is refused as well.
    sqlx::query("UPDATE account SET status = 'disabled' WHERE public_id = $1")
        .bind(account_uuid)
        .execute(&harness.db.pool)
        .await
        .expect("disable account");
    let (status, disabled) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/accounts/{account_id}/invitations"),
            Some(token),
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{disabled}");
    assert_eq!(disabled["error"]["code"], "account_not_active");

    // Every reissue is audit-recorded against the existing account.
    let (audited,): (i64,) = sqlx::query_as(
        "SELECT count(*)::bigint FROM operations_audit \
         WHERE action = 'account.invitation_reissue' AND target = $1",
    )
    .bind(&account_id)
    .fetch_one(&harness.db.pool)
    .await
    .expect("audit count");
    assert_eq!(audited, 2, "each successful reissue is audited once");

    harness.cleanup().await;
}

// ------------------------------------------------------------------------- //
// PROD-02/PROD-03 — canonical edits, cold Artist detail, Track relationships
// ------------------------------------------------------------------------- //

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn canonical_edits_handle_revisions_locks_and_preserve_listener_state() {
    let harness = Harness::create("canonical", 1, 3).await;
    let token = harness.token_a.as_str();
    melodee_api::store::operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("capability");

    let track_id = harness.track_ids[0].to_hyphenated();
    let track_uri = format!("/api/v1/tracks/{track_id}");
    let (status, detail) = harness.json("GET", &track_uri, Some(token), None).await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["title"], "Api Song 1");
    assert_eq!(detail["revision"], 1);
    assert_eq!(detail["credits"].as_array().expect("credits").len(), 1);
    assert_eq!(detail["credits"][0]["role"], "primary_artist");
    assert_eq!(detail["credits"][0]["artistName"], "Api Artist");
    assert_eq!(
        detail["memberships"].as_array().expect("memberships").len(),
        1
    );
    assert_eq!(
        detail["memberships"][0]["releaseId"],
        harness.release_id.to_hyphenated()
    );
    assert_eq!(detail["memberships"][0]["position"], 1);
    assert_eq!(detail["membershipTotal"], 1);
    assert_eq!(detail["membershipsTruncated"], false);
    let artist_id = detail["credits"][0]["artistId"]
        .as_str()
        .expect("artist id")
        .to_owned();

    // Favorite and membership are the listener/canonical state that must survive.
    let (status, _, _) = harness
        .call(
            "PUT",
            &format!("{track_uri}/favorite"),
            Some(token),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // Canonical Track title correction with optimistic revision.
    let (status, edited) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/tracks/{track_id}"),
            Some(token),
            Some(json!({ "revision": 1, "title": "Corrected Song" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert_eq!(edited["revision"], 2);
    let (status, detail) = harness.json("GET", &track_uri, Some(token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["title"], "Corrected Song");
    assert_eq!(detail["revision"], 2);
    assert_eq!(detail["favorite"], true, "listener state survives an edit");
    assert_eq!(
        detail["memberships"].as_array().expect("memberships").len(),
        1
    );
    assert_eq!(detail["preferredAsset"]["playable"], true);

    // A stale revision is a conflict and does not overwrite the newer value.
    let (status, conflict) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/tracks/{track_id}"),
            Some(token),
            Some(json!({ "revision": 1, "title": "Stale Overwrite" })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{conflict}");
    assert_eq!(conflict["error"]["code"], "revision_conflict");
    let (_, detail) = harness.json("GET", &track_uri, Some(token), None).await;
    assert_eq!(detail["title"], "Corrected Song");

    // Search reads the persisted normalized key, so the corrected title is found.
    let (status, found) = harness
        .json("GET", "/api/v1/search?q=Corrected", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["tracks"].as_array().expect("tracks").len(), 1);
    assert_eq!(found["tracks"][0]["id"], track_id);

    // An editorial title lock rejects a different title but allows a no-op.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/tracks/{track_id}/locks/title"),
            Some(token),
            Some(json!({ "value": "Corrected Song", "reason": "canonical title confirmed" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, locked) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/tracks/{track_id}"),
            Some(token),
            Some(json!({ "revision": 2, "title": "Locked Out" })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{locked}");
    assert_eq!(locked["error"]["code"], "lock_conflict");
    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("/api/v1/admin/tracks/{track_id}/locks/title"),
            Some(token),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // Replace the structured credits under the current revision.
    let (status, credits_edited) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/tracks/{track_id}/credits"),
            Some(token),
            Some(json!({
                "revision": 2,
                "credits": [
                    {
                        "artistId": artist_id,
                        "role": "primary_artist",
                        "position": 1,
                        "billingText": "Api Artist"
                    },
                    {
                        "artistId": artist_id,
                        "role": "composer",
                        "position": 1
                    }
                ]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{credits_edited}");
    assert_eq!(credits_edited["revision"], 3);
    let (_, detail) = harness.json("GET", &track_uri, Some(token), None).await;
    assert_eq!(detail["credits"].as_array().expect("credits").len(), 2);
    assert_eq!(detail["revision"], 3);

    // Artist cold detail loads identity, Releases and participation.
    let (status, artist) = harness
        .json(
            "GET",
            &format!("/api/v1/artists/{artist_id}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{artist}");
    assert_eq!(artist["name"], "Api Artist");
    assert_eq!(artist["kind"], "group");
    assert_eq!(artist["revision"], 1);
    assert_eq!(artist["releaseCount"], 1);
    assert_eq!(artist["trackCreditCount"], 4);
    assert_eq!(
        artist["releases"]["items"][0]["id"],
        harness.release_id.to_hyphenated()
    );
    assert_eq!(artist["releases"]["items"][0]["title"], "Api Album");
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/artists/{}", PublicId::<kind::Artist>::generate()),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Artist display-name edit under optimistic revision.
    let (status, artist_edited) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/artists/{artist_id}"),
            Some(token),
            Some(json!({ "revision": 1, "displayName": "Corrected Artist" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{artist_edited}");
    assert_eq!(artist_edited["revision"], 2);
    let (_, artist) = harness
        .json(
            "GET",
            &format!("/api/v1/artists/{artist_id}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(artist["name"], "Corrected Artist");
    assert_eq!(artist["revision"], 2);

    // Release title/year/main Artist correction keeps memberships intact.
    let release_id = harness.release_id.to_hyphenated();
    let (status, release) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{release_id}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(release["revision"], 1);
    let (status, release_edited) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/releases/{release_id}"),
            Some(token),
            Some(json!({
                "revision": 1,
                "title": "Corrected Album",
                "originalYear": 1999,
                "classification": "live"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{release_edited}");
    assert_eq!(release_edited["revision"], 2);
    let (_, release) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{release_id}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(release["title"], "Corrected Album");
    assert_eq!(release["originalYear"], 1999);
    assert_eq!(release["classification"], "live");
    assert_eq!(release["revision"], 2);
    assert_eq!(release["tracks"].as_array().expect("memberships").len(), 3);
    assert_eq!(release["mainArtist"]["name"], "Corrected Artist");
    let (status, stale) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/releases/{release_id}"),
            Some(token),
            Some(json!({ "revision": 1, "title": "Stale Album" })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(stale["error"]["code"], "revision_conflict");

    // A locked original year outranks later re-ingestion evidence until the lock
    // is released.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/releases/{release_id}/locks/original_year"),
            Some(token),
            Some(json!({ "value": "1999", "reason": "original year confirmed" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let artist = PublicId::<kind::Artist>::parse(&artist_id).expect("artist id");
    let artist_key = melodee_api::store::catalog::artist_key(&harness.db.pool, artist)
        .await
        .expect("artist key")
        .expect("artist exists");
    let reingest = |year: u16| {
        let input = melodee_api::store::catalog::NewRelease {
            title: "Corrected Album",
            kind: ReleaseKind::Real,
            classification: ReleaseClassification::Studio,
            main_artist_id: artist_key,
            year: ReleaseYear::year_only(year, 2026).expect("year"),
        };
        let pool = harness.db.pool.clone();
        async move {
            melodee_api::store::catalog::resolve_or_create_release(&pool, &input)
                .await
                .expect("re-ingest resolution");
        }
    };
    reingest(1980).await;
    let (_, release) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{release_id}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(
        release["originalYear"], 1999,
        "an editorial lock suppresses the ingest year update"
    );
    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("/api/v1/admin/releases/{release_id}/locks/original_year"),
            Some(token),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    reingest(1980).await;
    let (_, release) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{release_id}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(
        release["originalYear"], 1980,
        "after release the earlier evidence is applied"
    );

    harness.cleanup().await;
}

// ------------------------------------------------------------------------- //
// PROD-04/PROD-05 — full-catalog Track filters and search continuation
// ------------------------------------------------------------------------- //

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn track_filters_sort_and_search_continuation_cover_the_full_catalog() {
    let harness = Harness::create("browse-full", 1, 55).await;
    let token = harness.token_a.as_str();

    // A Track outside the first page is found by a full-catalog title filter.
    let (status, filtered) = harness
        .json(
            "GET",
            "/api/v1/tracks?q=Song%2055&limit=25",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{filtered}");
    assert_eq!(filtered["items"].as_array().expect("items").len(), 1);
    assert_eq!(filtered["items"][0]["title"], "Api Song 55");

    // Artist, Release and year filters apply to the whole catalog.
    for uri in [
        "/api/v1/tracks?artist=Api%20Artist&limit=100",
        "/api/v1/tracks?release=Api%20Album&limit=100",
        "/api/v1/tracks?year=2024&limit=100",
    ] {
        let (status, page) = harness.json("GET", uri, Some(token), None).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {page}");
        assert_eq!(page["items"].as_array().expect("items").len(), 55, "{uri}");
        assert!(page.get("nextCursor").is_none(), "{uri}");
    }

    // Keyset pagination is deterministic with no duplicates or omissions.
    let mut seen = std::collections::BTreeSet::new();
    let mut cursor: Option<String> = None;
    let mut pages = 0;
    loop {
        let uri = match cursor.as_deref() {
            Some(cursor) => format!(
                "/api/v1/tracks?q=Api%20Song&limit=7&sort=title&direction=asc&cursor={cursor}"
            ),
            None => "/api/v1/tracks?q=Api%20Song&limit=7&sort=title&direction=asc".to_owned(),
        };
        let (status, page) = harness.json("GET", &uri, Some(token), None).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {page}");
        for item in page["items"].as_array().expect("items") {
            assert!(
                seen.insert(item["id"].as_str().expect("id").to_owned()),
                "duplicate Track across pages"
            );
        }
        pages += 1;
        assert!(pages < 20, "pagination did not terminate");
        match page["nextCursor"].as_str() {
            Some(next) => cursor = Some(next.to_owned()),
            None => break,
        }
    }
    assert_eq!(seen.len(), 55);
    assert_eq!(pages, 8, "55 rows at 7 per page");

    // Descending year/title sort is stable and bounded too.
    let (status, page) = harness
        .json(
            "GET",
            "/api/v1/tracks?limit=10&sort=year&direction=desc",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["items"].as_array().expect("items").len(), 10);

    // Invalid inputs and stale cursors are rejected, never silently applied.
    let (status, _) = harness
        .json("GET", "/api/v1/tracks?sort=random", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/tracks?direction=sideways",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = harness
        .json("GET", "/api/v1/tracks?cursor=not-base64", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, first) = harness
        .json("GET", "/api/v1/tracks?q=Song&limit=5", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let cursor = first["nextCursor"].as_str().expect("cursor").to_owned();
    let (status, stale) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks?q=Song%2055&limit=5&cursor={cursor}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{stale}");
    assert_eq!(stale["error"]["code"], "invalid_cursor");

    // Native search continues beyond its first cap with an opaque cursor.
    let mut seen_tracks = std::collections::BTreeSet::new();
    let mut search_cursor: Option<String> = None;
    let mut search_pages = 0;
    loop {
        let uri = match search_cursor.as_deref() {
            Some(cursor) => format!("/api/v1/search?q=Api&type=tracks&limit=10&cursor={cursor}"),
            None => "/api/v1/search?q=Api&type=tracks&limit=10".to_owned(),
        };
        let (status, page) = harness.json("GET", &uri, Some(token), None).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {page}");
        for item in page["tracks"].as_array().expect("tracks") {
            assert!(
                seen_tracks.insert(item["id"].as_str().expect("id").to_owned()),
                "duplicate Track across search pages"
            );
        }
        search_pages += 1;
        assert!(search_pages < 20, "search pagination did not terminate");
        match page["nextCursors"]["tracks"].as_str() {
            Some(next) => search_cursor = Some(next.to_owned()),
            None => break,
        }
    }
    assert_eq!(seen_tracks.len(), 55);
    assert_eq!(search_pages, 6, "55 rows at 10 per page");

    // The initial combined page reports one continuation per type.
    let (status, combined) = harness
        .json("GET", "/api/v1/search?q=Api&limit=5", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(combined["artists"].as_array().expect("artists").len(), 1);
    assert_eq!(combined["releases"].as_array().expect("releases").len(), 1);
    assert_eq!(combined["tracks"].as_array().expect("tracks").len(), 5);
    assert!(combined["nextCursors"]["tracks"].is_string());
    // Artists/Releases fit in one page, so no continuation is invented for them.
    assert!(combined["nextCursors"].get("artists").is_none());
    assert!(combined["nextCursors"].get("releases").is_none());

    // Malformed, mismatched and wrong-type cursors are 400, never unbounded.
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/search?q=Api&type=tracks&cursor=broken",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/search?q=Api&type=all&cursor={cursor}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/search?q=Different&type=tracks&cursor={cursor}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn artist_and_release_lists_sort_with_timestamps_and_stable_continuation() {
    let harness = Harness::create("catalog-sort", 1, 2).await;
    let token = harness.token_a.as_str();

    // Normalize fixture timestamps, then add Artists with known creation times.
    sqlx::query(
        "UPDATE artist SET created_at = TIMESTAMPTZ '2020-01-01 00:00:00+00' + id * interval '1 minute', \
                updated_at = TIMESTAMPTZ '2020-01-01 00:00:00+00' + id * interval '1 minute'",
    )
    .execute(&harness.db.pool)
    .await
    .expect("normalize Artist timestamps");
    sqlx::query(
        "INSERT INTO artist (public_id, kind, display_name, name_key, created_at, updated_at) VALUES \
         (gen_random_uuid(), 'person', 'Zebra Artist', 'zebra artist', \
          TIMESTAMPTZ '2021-01-01 00:00:00+00', TIMESTAMPTZ '2021-01-02 00:00:00+00'), \
         (gen_random_uuid(), 'person', 'Alpha Artist', 'alpha artist', \
          TIMESTAMPTZ '2022-01-01 00:00:00+00', TIMESTAMPTZ '2022-01-02 00:00:00+00'), \
         (gen_random_uuid(), 'group', 'Mid Artist', 'mid artist', \
          TIMESTAMPTZ '2023-01-01 00:00:00+00', TIMESTAMPTZ '2023-01-02 00:00:00+00')",
    )
    .execute(&harness.db.pool)
    .await
    .expect("seed sorted Artists");

    let (status, first) = harness
        .json(
            "GET",
            "/api/v1/artists?sort=created&direction=desc&limit=2",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let items = first["items"].as_array().expect("items");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["name"], "Mid Artist");
    assert_eq!(items[1]["name"], "Alpha Artist");
    assert_eq!(
        items[0]["createdAtMillis"].as_i64(),
        Some(1_672_531_200_000)
    );
    assert_eq!(
        items[0]["updatedAtMillis"].as_i64(),
        Some(1_672_617_600_000)
    );
    let artist_cursor = first["nextCursor"].as_str().expect("cursor").to_owned();

    let (status, second) = harness
        .json(
            "GET",
            &format!("/api/v1/artists?sort=created&direction=desc&limit=2&cursor={artist_cursor}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{second}");
    assert_eq!(second["items"][0]["name"], "Zebra Artist");

    let (status, by_name) = harness
        .json(
            "GET",
            "/api/v1/artists?sort=artist&direction=asc&limit=100",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{by_name}");
    let names: Vec<&str> = by_name["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["name"].as_str().expect("name"))
        .collect();
    assert_eq!(
        names,
        vec![
            "Alpha Artist",
            "Api Artist",
            "Mid Artist",
            "Various Artists",
            "Zebra Artist"
        ]
    );

    let (status, _) = harness
        .json("GET", "/api/v1/artists?sort=random", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = harness
        .json("GET", "/api/v1/artists?direction=desc", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, mismatch) = harness
        .json(
            "GET",
            &format!("/api/v1/artists?sort=artist&direction=desc&limit=2&cursor={artist_cursor}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{mismatch}");
    assert_eq!(mismatch["error"]["code"], "invalid_cursor");

    // A legacy public-id cursor is upgraded under the requested sort.
    let mid_artist_id: String =
        sqlx::query_scalar("SELECT public_id::text FROM artist WHERE display_name = 'Mid Artist'")
            .fetch_one(&harness.db.pool)
            .await
            .expect("Mid Artist id");
    let (status, legacy) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/artists?sort=created&direction=desc&limit=100&cursor={mid_artist_id}"
            ),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{legacy}");
    assert_eq!(legacy["items"][0]["name"], "Alpha Artist");

    // Releases have distinct title, Artist, year and timestamp orders.
    sqlx::query(
        "UPDATE release SET created_at = TIMESTAMPTZ '2020-01-01 00:00:00+00', \
                updated_at = TIMESTAMPTZ '2020-01-01 00:00:00+00'",
    )
    .execute(&harness.db.pool)
    .await
    .expect("normalize Release timestamps");
    sqlx::query(
        "INSERT INTO release (public_id, title, title_key, release_kind, classification, \
                              main_artist_id, original_year, created_at, updated_at) \
         SELECT gen_random_uuid(), data.title, data.title_key, 'real', 'studio', \
                (SELECT id FROM artist WHERE display_name = data.artist), \
                data.year::smallint, data.created_at, data.updated_at \
         FROM (VALUES \
           ('Alpha Album', 'alpha album', 'Zebra Artist', 2005, \
            TIMESTAMPTZ '2021-01-01 00:00:00+00', TIMESTAMPTZ '2023-01-01 00:00:00+00'), \
           ('Zulu Album', 'zulu album', 'Alpha Artist', 2023, \
            TIMESTAMPTZ '2022-01-01 00:00:00+00', TIMESTAMPTZ '2022-01-01 00:00:00+00'), \
           ('Beta Album', 'beta album', 'Mid Artist', 2010, \
            TIMESTAMPTZ '2023-01-01 00:00:00+00', TIMESTAMPTZ '2021-01-01 00:00:00+00') \
         ) AS data(title, title_key, artist, year, created_at, updated_at)",
    )
    .execute(&harness.db.pool)
    .await
    .expect("seed sorted Releases");

    let (status, updated) = harness
        .json(
            "GET",
            "/api/v1/releases?sort=updated&direction=desc&limit=100",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    let titles: Vec<&str> = updated["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["title"].as_str().expect("title"))
        .collect();
    assert_eq!(
        titles,
        vec!["Alpha Album", "Zulu Album", "Beta Album", "Api Album"]
    );
    assert_eq!(
        updated["items"][0]["createdAtMillis"].as_i64(),
        Some(1_609_459_200_000)
    );
    assert_eq!(
        updated["items"][0]["updatedAtMillis"].as_i64(),
        Some(1_672_531_200_000)
    );

    let (status, first_page) = harness
        .json(
            "GET",
            "/api/v1/releases?sort=updated&direction=desc&limit=2",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{first_page}");
    let release_cursor = first_page["nextCursor"]
        .as_str()
        .expect("cursor")
        .to_owned();
    let (status, second_page) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/releases?sort=updated&direction=desc&limit=2&cursor={release_cursor}"
            ),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{second_page}");
    assert_eq!(second_page["items"][0]["title"], "Beta Album");
    assert_eq!(second_page["items"][1]["title"], "Api Album");
    assert!(second_page.get("nextCursor").is_none());

    for (query, expected) in [
        (
            "sort=created&direction=desc",
            vec!["Beta Album", "Zulu Album", "Alpha Album", "Api Album"],
        ),
        (
            "sort=mainArtist&direction=asc",
            vec!["Zulu Album", "Api Album", "Beta Album", "Alpha Album"],
        ),
        (
            "sort=release&direction=asc",
            vec!["Alpha Album", "Api Album", "Beta Album", "Zulu Album"],
        ),
        (
            "sort=originalYear&direction=asc",
            vec!["Alpha Album", "Beta Album", "Zulu Album", "Api Album"],
        ),
    ] {
        let uri = format!("/api/v1/releases?{query}&limit=100");
        let (status, page) = harness.json("GET", &uri, Some(token), None).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {page}");
        let titles: Vec<&str> = page["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|item| item["title"].as_str().expect("title"))
            .collect();
        assert_eq!(titles, expected, "{uri}");
    }

    let (status, mismatch) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/releases?sort=release&direction=desc&limit=2&cursor={release_cursor}"
            ),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{mismatch}");
    assert_eq!(mismatch["error"]["code"], "invalid_cursor");

    harness.cleanup().await;
}

// ------------------------------------------------------------------------- //
// PROD-06 — asset detail, merge journal and owner-artwork inspection
// ------------------------------------------------------------------------- //

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn asset_merge_and_owner_artwork_reads_are_authorized_and_bounded() {
    let harness = Harness::create("prod06", 1, 3).await;
    let token = harness.token_a.as_str();
    for capability in ["admin_catalog", "admin_storage"] {
        melodee_api::store::operations::grant_capability(
            &harness.db.pool,
            harness.account_a,
            capability,
            "test-bootstrap",
        )
        .await
        .expect("capability");
    }

    // Single-asset read from a cold link.
    let track_uri = format!("/api/v1/tracks/{}", harness.track_ids[0].to_hyphenated());
    let (status, track) = harness.json("GET", &track_uri, Some(token), None).await;
    assert_eq!(status, StatusCode::OK);
    let asset_id = track["preferredAsset"]["id"]
        .as_str()
        .expect("asset id")
        .to_owned();
    let (status, asset) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/storage/assets/{asset_id}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{asset}");
    assert_eq!(asset["id"], asset_id);
    assert_eq!(asset["trackId"], harness.track_ids[0].to_hyphenated());
    assert_eq!(asset["mediaFormat"], "mp3");
    let relative = asset["relativePath"].as_str().expect("relative path");
    assert!(
        !relative.starts_with('/'),
        "absolute paths are never returned"
    );
    let (status, _) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/storage/assets/{}",
                PublicId::<kind::MediaAsset>::generate()
            ),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // An account without the capability cannot read the asset.
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/storage/assets/{asset_id}"),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Merge journal after a synthetic merge.
    let source = harness.track_ids[1].to_hyphenated();
    let target = harness.track_ids[0].to_hyphenated();
    let (status, merged) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/tracks/{source}/merge"),
            Some(token),
            Some(json!({ "targetTrackId": target, "reason": "same recording" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{merged}");
    let merge_id = merged["mergeId"].as_str().expect("merge id").to_owned();
    let (status, journal) = harness
        .json("GET", "/api/v1/admin/merges?limit=10", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{journal}");
    let entry = journal["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["id"] == merge_id)
        .expect("recorded merge");
    assert_eq!(entry["fromTrackId"], source);
    assert_eq!(entry["toTrackId"], target);
    assert_eq!(entry["actor"], harness.account_a.to_hyphenated());
    assert_eq!(entry["reversible"], true);
    assert_eq!(entry["reversalWindowDays"], 30);
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/merges/{merge_id}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["id"], merge_id);
    assert_ne!(
        detail["referencesByKind"].as_array().expect("kinds").len(),
        0
    );
    assert!(detail["droppedCreditRows"].is_array());
    // The journal does not claim a reversed merge is reversible again.
    let (status, _, _) = harness
        .call(
            "POST",
            &format!("/api/v1/admin/merges/{merge_id}/split"),
            Some(token),
            Some(json!({ "reason": "wrong merge" })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/merges/{merge_id}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(detail["reversedAtMillis"].is_number());
    assert_eq!(detail["reversible"], false);
    let (status, _) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/merges/{}",
                PublicId::<kind::Merge>::generate()
            ),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Owner-artwork inventory/detail distinguishes the original from derivatives
    // and never crosses to an unrelated owner.
    let artwork_public = PublicId::<kind::Artwork>::generate();
    let digest = "a".repeat(64);
    sqlx::query(
        "INSERT INTO artwork (public_id, owner_kind, owner_public_id, revision, source_kind, \
             content_digest, width, height, media_type, storage_volume_id, relative_path, \
             byte_size) \
         VALUES ($1, 'release', $2, 1, 'upload', $3, 500, 500, 'image/jpeg', $4, \
             'artwork/release/prod06.jpg', 4321)",
    )
    .bind(artwork_public.as_uuid())
    .bind(harness.release_id.as_uuid())
    .bind(&digest)
    .bind(harness.space.volume_id)
    .execute(&harness.db.pool)
    .await
    .expect("artwork fixture");
    sqlx::query(
        "INSERT INTO artwork_provenance \
         (artwork_id, provider, entity_kind, external_id, provider_image_id, \
          source_reference, attribution, decision_evidence, policy_version, match_confidence) \
         SELECT id, 'cover_art_archive', 'release', 'fixture-mbid', 'front-1', 'provider', \
                'Cover Art Archive', 'fixture evidence', 'artwork-policy-v1', 'verified' \
         FROM artwork WHERE public_id = $1",
    )
    .bind(artwork_public.as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("provenance fixture");
    sqlx::query(
        "INSERT INTO artwork_identity_resolution \
         (owner_kind, owner_public_id, metadata_fingerprint, provider, status, \
          release_mbid, evidence, expires_at) \
         VALUES ('release', $1, 'fixture-fingerprint', 'musicbrainz', 'proposed', \
                 '55555555-5555-5555-5555-555555555555', 'fixture evidence', \
                 now() + interval '1 hour')",
    )
    .bind(harness.release_id.as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("identity evidence fixture");
    let (status, identity) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/artworks/release/{}/identity",
                harness.release_id.to_hyphenated()
            ),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{identity}");
    assert_eq!(identity["resolution"]["provider"], "musicbrainz");
    assert_eq!(identity["resolution"]["status"], "proposed");
    assert_eq!(
        identity["resolution"]["releaseMbid"],
        "55555555-5555-5555-5555-555555555555"
    );
    assert!(identity["resolution"]["expiresAtMillis"].is_number());
    let (status, _) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/artworks/release/{}/identity",
                harness.release_id.to_hyphenated()
            ),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, inventory) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/artworks?ownerKind=release&ownerId={}",
                harness.release_id.to_hyphenated()
            ),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{inventory}");
    assert_eq!(inventory["items"].as_array().expect("items").len(), 1);
    let (status, primary_role) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/artworks?ownerKind=release&ownerId={}&role=primary",
                harness.release_id.to_hyphenated()
            ),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{primary_role}");
    assert_eq!(
        primary_role["items"]
            .as_array()
            .expect("primary role")
            .len(),
        1
    );
    let (status, additional_role) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/artworks?ownerKind=release&ownerId={}&role=additional",
                harness.release_id.to_hyphenated()
            ),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{additional_role}");
    assert_eq!(
        additional_role["items"]
            .as_array()
            .expect("additional role")
            .len(),
        0
    );
    let (status, invalid_role) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/artworks?ownerKind=release&ownerId={}&role=banana",
                harness.release_id.to_hyphenated()
            ),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{invalid_role}");
    let item = &inventory["items"][0];
    assert_eq!(item["id"], artwork_public.to_hyphenated());
    assert_eq!(item["ownerKind"], "release");
    assert_eq!(item["original"], true);
    assert_eq!(item["current"], true);
    assert_eq!(item["derivativeCount"], 0);
    assert_eq!(item["sourceKind"], "upload");
    let (status, current) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/artworks?ownerKind=release&ownerId={}&current=primary&limit=1",
                harness.release_id.to_hyphenated()
            ),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{current}");
    assert_eq!(current["items"].as_array().expect("current items").len(), 1);
    assert_eq!(current["items"][0]["id"], artwork_public.to_hyphenated());
    assert_eq!(current["items"][0]["revision"], 1);
    assert!(
        !item["relativePath"]
            .as_str()
            .expect("path")
            .starts_with('/')
    );
    let (status, artwork) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/artworks/{}", artwork_public.to_hyphenated()),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{artwork}");
    assert_eq!(artwork["id"], artwork_public.to_hyphenated());
    assert_eq!(artwork["derivatives"], json!([]));
    // An unrelated owner sees nothing.
    let (status, unrelated) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/artworks?ownerKind=release&ownerId={}",
                PublicId::<kind::Release>::generate()
            ),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(unrelated["items"].as_array().expect("items").len(), 0);
    // Unauthorized accounts and unknown ids disclose nothing.
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/artworks/{}", artwork_public.to_hyphenated()),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/artworks/{}",
                PublicId::<kind::Artwork>::generate()
            ),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/admin/artworks?ownerKind=banana",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    harness.cleanup().await;
}

// ------------------------------------------------------------------------- //
// PROD-01..07 — new administration responses match the published schemas
// ------------------------------------------------------------------------- //

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn prod_administration_responses_validate_against_published_schemas() {
    let harness = Harness::create("prod-schemas", 1, 2).await;
    let token = harness.token_a.as_str();
    for capability in ["admin_catalog", "admin_storage", "admin_accounts"] {
        melodee_api::store::operations::grant_capability(
            &harness.db.pool,
            harness.account_a,
            capability,
            "test-bootstrap",
        )
        .await
        .expect("capability");
    }
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    let track = harness.track_ids[0].to_hyphenated();
    let release = harness.release_id.to_hyphenated();

    // Resolve the credited Artist from the Track detail.
    let (status, detail) = harness
        .json("GET", &format!("/api/v1/tracks/{track}"), Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let artist_id = detail["credits"][0]["artistId"]
        .as_str()
        .expect("artist id")
        .to_owned();
    let validate = |path: &str, method: &str, status: u16, body: &Value| {
        validate_against_published(&document, path, method, status, body)
            .unwrap_or_else(|errors| panic!("{method} {path} {status}: {errors:?}\n{body}"));
    };

    let (status, body) = harness
        .json(
            "GET",
            &format!("/api/v1/artists/{artist_id}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    validate("/api/v1/artists/{artist_id}", "get", 200, &body);
    assert_eq!(body["releases"]["items"][0]["id"], release);

    let (status, body) = harness
        .json("GET", "/api/v1/admin/editing/vocabulary", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    validate("/api/v1/admin/editing/vocabulary", "get", 200, &body);

    let (status, body) = harness
        .json(
            "POST",
            "/api/v1/admin/accounts/invitations",
            Some(token),
            Some(json!({ "displayName": "Schema Listener", "capabilities": ["admin_reports"] })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    validate("/api/v1/admin/accounts/invitations", "post", 201, &body);
    let invited_account = body["accountId"]
        .as_str()
        .expect("invited account id")
        .to_owned();
    let (status, body) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/accounts/{invited_account}/invitations"),
            Some(token),
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    validate(
        "/api/v1/admin/accounts/{account_id}/invitations",
        "post",
        201,
        &body,
    );
    let (status, body) = harness
        .json(
            "GET",
            "/api/v1/admin/accounts/invitations",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    validate("/api/v1/admin/accounts/invitations", "get", 200, &body);

    // Asset detail.
    let asset = detail["preferredAsset"]["id"]
        .as_str()
        .expect("asset id")
        .to_owned();
    let (status, body) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/storage/assets/{asset}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    validate("/api/v1/admin/storage/assets/{asset_id}", "get", 200, &body);

    // Merge journal list and detail.
    let (status, merged) = harness
        .json(
            "POST",
            &format!(
                "/api/v1/admin/tracks/{}/merge",
                harness.track_ids[1].to_hyphenated()
            ),
            Some(token),
            Some(json!({ "targetTrackId": track, "reason": "schema check" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{merged}");
    let merge = merged["mergeId"].as_str().expect("merge id").to_owned();
    let (status, body) = harness
        .json("GET", "/api/v1/admin/merges?limit=5", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    validate("/api/v1/admin/merges", "get", 200, &body);
    let (status, body) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/merges/{merge}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    validate("/api/v1/admin/merges/{merge_id}", "get", 200, &body);

    // Owner-artwork inventory and detail.
    let artwork = PublicId::<kind::Artwork>::generate();
    sqlx::query(
        "INSERT INTO artwork (public_id, owner_kind, owner_public_id, revision, source_kind, \
             content_digest, width, height, media_type, storage_volume_id, relative_path, \
             byte_size) \
         VALUES ($1, 'release', $2, 1, 'upload', $3, 400, 400, 'image/jpeg', $4, \
             'artwork/release/schema.jpg', 2048)",
    )
    .bind(artwork.as_uuid())
    .bind(harness.release_id.as_uuid())
    .bind("b".repeat(64))
    .bind(harness.space.volume_id)
    .execute(&harness.db.pool)
    .await
    .expect("artwork fixture");
    let (status, body) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/artworks?ownerKind=release&ownerId={release}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    validate("/api/v1/admin/artworks", "get", 200, &body);
    let (status, body) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/artworks/{}", artwork.to_hyphenated()),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    validate("/api/v1/admin/artworks/{artwork_id}", "get", 200, &body);

    // PROD-07: documented request/response bodies for the contract-blocked actions.
    let (status, body) = harness
        .json(
            "POST",
            "/api/v1/admin/artworks/prune",
            Some(token),
            Some(json!({ "keepRevisions": 2 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    validate("/api/v1/admin/artworks/prune", "post", 200, &body);
    let (status, body) = harness
        .json(
            "POST",
            "/api/v1/admin/artworks/prune-cache",
            Some(token),
            Some(json!({ "maxBytes": 0 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    validate("/api/v1/admin/artworks/prune-cache", "post", 200, &body);
    let (status, body) = harness
        .json(
            "POST",
            "/api/v1/admin/quality/reassess?limit=10",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    validate("/api/v1/admin/quality/reassess", "post", 200, &body);
    let (status, exported) = harness
        .json("GET", "/api/v1/admin/corrections/export", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = harness
        .json(
            "POST",
            "/api/v1/admin/corrections/import?dryRun=true",
            Some(token),
            Some(exported),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    validate("/api/v1/admin/corrections/import", "post", 200, &body);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn contact_retirement_is_owner_only_recent_and_last_path_safe() {
    use futures_util::future::ready;
    use melodee_api::auth::AccountId;
    use melodee_api::auth::magic_link;
    use melodee_api::store::operations;
    use std::sync::{Arc, Mutex};

    let captured: Arc<Mutex<Vec<(String, String, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&captured);
    let delivery: melodee_api::auth::magic_link::MagicLinkDelivery =
        Arc::new(move |email, token, purpose, _expires| {
            sink.lock()
                .expect("sink")
                .push((email, token, purpose.as_str().to_owned()));
            Box::pin(ready(Ok(())))
        });
    let harness = Harness::create_with_delivery("retirement", 1, 1, Some(delivery)).await;
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    let account_a = AccountId::from_public(harness.account_a);
    let first = magic_link::add_contact(
        &harness.db.pool,
        account_a,
        "retire-first@example.test",
        true,
        now,
    )
    .await
    .expect("first contact");
    let second = magic_link::add_contact(
        &harness.db.pool,
        account_a,
        "retire-second@example.test",
        true,
        now,
    )
    .await
    .expect("second contact");

    // Another account's contact is indistinguishable from an unknown id.
    let (status, error) = harness
        .json(
            "DELETE",
            &format!("/api/v1/auth/contacts/{}", first.to_hyphenated()),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{error}");

    // A pending sign-in link exists before retirement.
    let (_, _) = harness
        .json(
            "POST",
            "/api/v1/auth/magic-links",
            None,
            Some(json!({ "email": "retire-first@example.test" })),
        )
        .await;
    for _ in 0..300 {
        if captured
            .lock()
            .expect("sink")
            .iter()
            .any(|(_, _, purpose)| purpose == "sign_in")
        {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let pending = captured
        .lock()
        .expect("sink")
        .iter()
        .find(|(_, _, purpose)| purpose == "sign_in")
        .expect("pending sign-in link")
        .1
        .clone();

    // Owner retirement succeeds while another verified contact remains.
    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("/api/v1/auth/contacts/{}", first.to_hyphenated()),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, contacts) = harness
        .json("GET", "/api/v1/auth/contacts", Some(&harness.token_a), None)
        .await;
    let contacts = contacts.as_array().expect("contacts");
    assert_eq!(contacts.len(), 1);
    assert_eq!(contacts[0]["id"], second.to_hyphenated());

    // The pending link stops working, and no new link is delivered for a
    // retired contact.
    let (status, error) = harness
        .json(
            "POST",
            "/api/v1/auth/magic-links/confirm",
            None,
            Some(json!({ "token": pending })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{error}");
    let delivered_before = captured.lock().expect("sink").len();
    let (status, accepted) = harness
        .json(
            "POST",
            "/api/v1/auth/magic-links",
            None,
            Some(json!({ "email": "retire-first@example.test" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(accepted, json!({ "status": "accepted" }));
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    assert_eq!(
        captured.lock().expect("sink").len(),
        delivered_before,
        "a retired contact must receive no new sign-in link"
    );

    // The last usable path is refused, preserving a way back in.
    let (status, error) = harness
        .json(
            "DELETE",
            &format!("/api/v1/auth/contacts/{}", second.to_hyphenated()),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{error}");
    assert_eq!(error["error"]["code"], "last_usable_path");

    // Two simultaneous retirements cannot strand the account: exactly one wins.
    let third = magic_link::add_contact(
        &harness.db.pool,
        account_a,
        "retire-third@example.test",
        true,
        now,
    )
    .await
    .expect("third contact");
    let second_uri = format!("/api/v1/auth/contacts/{}", second.to_hyphenated());
    let third_uri = format!("/api/v1/auth/contacts/{}", third.to_hyphenated());
    let (left, right) = tokio::join!(
        harness.json("DELETE", &second_uri, Some(&harness.token_a), None),
        harness.json("DELETE", &third_uri, Some(&harness.token_a), None),
    );
    let mut statuses = [left.0, right.0];
    statuses.sort();
    assert_eq!(
        statuses,
        [StatusCode::NO_CONTENT, StatusCode::CONFLICT],
        "exactly one concurrent retirement may succeed"
    );
    let (_, contacts) = harness
        .json("GET", "/api/v1/auth/contacts", Some(&harness.token_a), None)
        .await;
    assert_eq!(
        contacts.as_array().expect("contacts").len(),
        1,
        "one usable path must remain after concurrent retirement"
    );

    // Per ADR-0110, an aged interactive session is not blocked by 5-minute step-up
    // (though retiring an account's last usable contact path is still refused).
    let other_contact = magic_link::add_contact(
        &harness.db.pool,
        AccountId::from_public(harness.account_b),
        "retire-other@example.test",
        true,
        now,
    )
    .await
    .expect("account b contact");
    sqlx::query(
        "UPDATE auth_session_family f \
         SET created_at = now() - interval '10 minutes', reauthenticated_at = NULL \
         FROM auth_session s JOIN account a ON a.id = s.account_id \
         WHERE s.family_id = f.id AND a.public_id = $1",
    )
    .bind(harness.account_b.as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("age account b session");
    let (status, res) = harness
        .json(
            "DELETE",
            &format!("/api/v1/auth/contacts/{}", other_contact.to_hyphenated()),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_ne!(status, StatusCode::FORBIDDEN, "{res}");
    assert_ne!(res["error"]["code"], "reauthentication_required");

    // A disabled account cannot retire contacts at all.
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_accounts",
        "test",
    )
    .await
    .expect("admin capability");
    let (status, disabled) = harness
        .json(
            "PUT",
            &format!(
                "/api/v1/admin/accounts/{}/status",
                harness.account_b.to_hyphenated()
            ),
            Some(&harness.token_a),
            Some(json!({ "status": "disabled" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{disabled}");
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/auth/contacts/{}", other_contact.to_hyphenated()),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn mail_diagnostics_are_operator_gated_redacted_and_clear_on_success() {
    use futures_util::future::ready;
    use melodee_api::auth::AccountId;
    use melodee_api::auth::magic_link;
    use melodee_api::store::operations;
    use std::sync::atomic::{AtomicUsize, Ordering};

    // The first delivery fails with a detail that contains a recipient address
    // and a token; the second succeeds. Neither may reach the diagnostics read.
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&calls);
    let delivery: melodee_api::auth::magic_link::MagicLinkDelivery =
        Arc::new(move |_email, _token, _purpose, _expires| {
            let attempt = counter.fetch_add(1, Ordering::SeqCst);
            Box::pin(ready(if attempt == 0 {
                Err("connection refused; rcpt listener@example.test; token=SECRET-TOKEN".to_owned())
            } else {
                Ok(())
            }))
        });
    let harness = Harness::create_with_delivery("mail-diagnostics", 1, 1, Some(delivery)).await;
    let now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    magic_link::add_contact(
        &harness.db.pool,
        AccountId::from_public(harness.account_a),
        "diagnostics@example.test",
        true,
        now,
    )
    .await
    .expect("contact");

    // Without the admin_accounts capability the read is forbidden.
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/admin/auth/mail-diagnostics",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_accounts",
        "test",
    )
    .await
    .expect("admin capability");

    // Public request bodies stay generic even when delivery fails.
    let (status, public_body) = harness
        .json(
            "POST",
            "/api/v1/auth/magic-links",
            None,
            Some(json!({ "email": "diagnostics@example.test" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(public_body, json!({ "status": "accepted" }));
    let (status, unknown_body) = harness
        .json(
            "POST",
            "/api/v1/auth/recovery",
            None,
            Some(json!({ "email": "absent@example.test" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(unknown_body, json!({ "status": "accepted" }));

    let mut degraded = Value::Null;
    for _ in 0..300 {
        let (status, body) = harness
            .json(
                "GET",
                "/api/v1/admin/auth/mail-diagnostics",
                Some(&harness.token_a),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        if body["degraded"] == true {
            degraded = body;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(degraded["state"], "degraded");
    assert_eq!(degraded["degraded"], true);
    assert_eq!(degraded["stale"], false);
    assert_eq!(degraded["configured"], true);
    assert_eq!(degraded["lastFailureReason"], "mail.refused");
    assert_eq!(degraded["lastFailureOperation"], "sign_in");
    let serialized = degraded.to_string();
    assert!(!serialized.contains("listener@example.test"));
    assert!(!serialized.contains("SECRET-TOKEN"));
    assert!(!serialized.contains("http"));
    assert!(!serialized.contains("diagnostics@example.test"));

    // A successful delivery clears the degraded state while retaining the last
    // failure timestamp for context.
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/magic-links",
            None,
            Some(json!({ "email": "diagnostics@example.test" })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let mut healthy = Value::Null;
    for _ in 0..300 {
        let (status, body) = harness
            .json(
                "GET",
                "/api/v1/admin/auth/mail-diagnostics",
                Some(&harness.token_a),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        if body["state"] == "healthy" {
            healthy = body;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(healthy["state"], "healthy");
    assert_eq!(healthy["degraded"], false);
    assert!(healthy["lastSuccessAtMillis"].as_i64().is_some());
    assert_eq!(healthy["lastFailureReason"], "mail.refused");

    // An old unresolved failure is identifiable as stale.
    sqlx::query(
        "UPDATE auth_mail_delivery_state \
         SET last_failure_at = now() - interval '2 hours', \
             last_success_at = now() - interval '3 hours'",
    )
    .execute(&harness.db.pool)
    .await
    .expect("age delivery state");
    let (status, stale) = harness
        .json(
            "GET",
            "/api/v1/admin/auth/mail-diagnostics",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{stale}");
    assert_eq!(stale["degraded"], true);
    assert_eq!(stale["stale"], true);

    // Account/authentication diagnostics are interactive-only: no automation
    // scope delegates the admin_accounts capability, even for a privileged
    // account that also holds admin_jobs.
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_jobs", "test")
        .await
        .expect("job capability");
    let (status, issued) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "diagnostics",
                "purpose": "test",
                "expiresAtMillis": now.as_millis() + 3_600_000,
                "scopes": ["operations.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{issued}");
    let (status, error) = harness
        .json(
            "GET",
            "/api/v1/admin/auth/mail-diagnostics",
            issued["token"].as_str(),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{error}");
    assert_eq!(error["error"]["code"], "forbidden");

    harness.cleanup().await;
}

#[tokio::test]
async fn legacy_10x_requests_remain_wire_compatible() {
    use melodee_api::store::operations;

    let harness = Harness::create("legacy-compat", 1, 2).await;
    // Legacy device approval body: only the user code. The stored grant remains
    // the reviewed consent and the approval must not be rejected with 422.
    let (status, started) = harness
        .json(
            "POST",
            "/api/v1/auth/device/code",
            None,
            Some(json!({ "clientId": "melodee-cli", "scopes": ["catalog.read"] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{started}");
    let user_code = started["userCode"].as_str().expect("user code");
    let device_code = started["deviceCode"].as_str().expect("device code");
    let (status, approved) = harness
        .json(
            "POST",
            "/api/v1/auth/device/approve",
            Some(&harness.token_a),
            Some(json!({ "userCode": user_code })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{approved}");
    assert_eq!(approved["scopes"], json!(["catalog.read"]));
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/auth/device/token",
            None,
            Some(json!({ "clientId": "melodee-cli", "deviceCode": device_code })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // Legacy bare-UUID Track cursor is upgraded instead of returning 400.
    let (status, first_page) = harness
        .json(
            "GET",
            "/api/v1/tracks?limit=1",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{first_page}");
    let first_id = first_page["items"][0]["id"]
        .as_str()
        .expect("first track")
        .to_owned();
    let (status, second_page) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks?limit=1&cursor={first_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{second_page}");
    let second_id = second_page["items"][0]["id"]
        .as_str()
        .expect("second track");
    assert_ne!(second_id, first_id, "legacy cursor advances the page");

    // A legacy prune request with no body uses the documented default rather
    // than returning 415/422.
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant");
    let (status, _, body) = harness
        .call(
            "POST",
            "/api/v1/admin/artworks/prune",
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let result: Value = serde_json::from_slice(&body).expect("prune result");
    assert_eq!(result["keepRevisions"], json!(2));

    harness.cleanup().await;
}

#[tokio::test]
async fn published_contract_documents_search_and_session_shapes() {
    let document: Value =
        serde_json::from_str(include_str!("../openapi/v1/openapi.json")).expect("openapi");
    let parameters = document["paths"]["/api/v1/search"]["get"]["parameters"]
        .as_array()
        .expect("search parameters");
    let names: Vec<&str> = parameters
        .iter()
        .filter_map(|parameter| parameter["name"].as_str())
        .collect();
    for expected in ["q", "type", "cursor", "limit"] {
        assert!(
            names.contains(&expected),
            "search parameter {expected} missing"
        );
    }
    let limit = parameters
        .iter()
        .find(|parameter| parameter["name"] == "limit")
        .expect("limit parameter");
    assert_eq!(limit["schema"]["type"], "integer");
    // The runtime always serializes the continuation structure, so it remains a
    // required response guarantee rather than an optional additive field.
    let search_required = document["components"]["schemas"]["Search"]["required"]
        .as_array()
        .expect("search required");
    assert!(search_required.iter().any(|value| value == "nextCursors"));
    // Track detail always returns credits, memberships, truncation and revision.
    let track_detail_required =
        document["components"]["schemas"]["TrackDetail"]["allOf"][1]["required"]
            .as_array()
            .expect("TrackDetail required");
    for field in [
        "credits",
        "genres",
        "membershipTotal",
        "memberships",
        "membershipsTruncated",
        "revision",
    ] {
        assert!(
            track_detail_required.iter().any(|value| value == field),
            "TrackDetail required field {field} missing"
        );
    }
    // The session list response is no longer schema-less.
    let sessions_schema = &document["paths"]["/api/v1/auth/sessions"]["get"]["responses"]["200"]["content"]
        ["application/json"]["schema"];
    assert_eq!(sessions_schema["type"], "array");
    assert_eq!(
        sessions_schema["items"]["$ref"],
        "#/components/schemas/SessionDto"
    );
    // Legacy request bodies are optional again.
    for path in [
        "/api/v1/admin/artworks/prune",
        "/api/v1/admin/artworks/prune-cache",
        "/api/v1/auth/device/approve",
    ] {
        assert_eq!(
            document["paths"][path]["post"]["requestBody"]["required"],
            json!(false),
            "{path} request body must be optional"
        );
    }
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn dynamic_playlist_definition_evaluation_and_export_http_contract() {
    let harness = Harness::create("dynamic_playlist", 1, 1).await;
    let token_a = harness.token_a.as_str();
    let token_b = harness.token_b.as_str();
    let track = &harness.track_ids[0];
    let (status, _, _) = harness
        .call(
            "PUT",
            &format!("/api/v1/tracks/{}/favorite", track.to_hyphenated()),
            Some(token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let body = json!({
        "title": "HTTP favorites",
        "description": "synthetic contract",
        "visibility": "public",
        "mqlVersion": "mql/1",
        "mqlQuery": "preference.favorite = true",
        "resultPolicy": {"order": "title_asc", "maxTracks": 10}
    });
    let (status, headers, bytes) = harness
        .call(
            "POST",
            "/api/v1/playlists/definitions",
            Some(token_a),
            Some(body),
            &[("idempotency-key", "http-create-1")],
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    let created: Value = serde_json::from_slice(&bytes).expect("created");
    let id = created["playlistId"].as_str().expect("id").to_owned();
    assert_eq!(created["revision"], 1);
    assert_eq!(created["replayed"], false);
    assert!(
        headers
            .get("cache-control")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.contains("no-store")),
        "definition responses are private and no-store"
    );
    // An identical replay returns the recorded identity, not a second definition.
    let (status, _replay) = harness
        .json(
            "POST",
            "/api/v1/playlists/definitions",
            Some(token_a),
            Some(json!({
                "title": "HTTP favorites",
                "description": "synthetic contract",
                "visibility": "public",
                "mqlVersion": "mql/1",
                "mqlQuery": "preference.favorite = true",
                "resultPolicy": {"order": "title_asc", "maxTracks": 10}
            })),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "missing Idempotency-Key is rejected"
    );
    let (status, _, replay_bytes) = harness
        .call(
            "POST",
            "/api/v1/playlists/definitions",
            Some(token_a),
            Some(json!({
                "title": "HTTP favorites",
                "description": "synthetic contract",
                "visibility": "public",
                "mqlVersion": "mql/1",
                "mqlQuery": "preference.favorite = true",
                "resultPolicy": {"order": "title_asc", "maxTracks": 10}
            })),
            &[("idempotency-key", "http-create-1")],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let replay: Value = serde_json::from_slice(&replay_bytes).expect("replay");
    assert_eq!(replay["playlistId"], id);
    assert_eq!(replay["replayed"], true);
    // Owner metadata exposes edit authority; another reader is read-only.
    let (status, owner) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{id}/metadata"),
            Some(token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(owner["permissions"]["canEdit"], true);
    let (status, stranger) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{id}/metadata"),
            Some(token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(stranger["permissions"]["canEdit"], false);
    assert_eq!(stranger["permissions"]["canCopy"], true);
    // Anonymous and non-catalog administration are denied.
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{id}/metadata"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/admin/dynamic-playlists",
            Some(token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // Evaluation membership is the requesting listener's, not the creator's.
    let evaluation_body = json!({"revision": 1, "mode": "explicit", "pageSize": 25});
    let (status, headers, bytes) = harness
        .call(
            "POST",
            &format!("/api/v1/playlists/{id}/evaluations"),
            Some(token_a),
            Some(evaluation_body.clone()),
            &[],
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    assert_eq!(
        headers
            .get("cache-control")
            .and_then(|value| value.to_str().ok()),
        Some("private, no-store")
    );
    let page: Value = serde_json::from_slice(&bytes).expect("page");
    assert_eq!(page["resultCount"], 1);
    assert_eq!(page["items"].as_array().expect("items").len(), 1);
    let evaluation_id = page["evaluationId"]
        .as_str()
        .expect("evaluation")
        .to_owned();
    let (status, _other_page) = harness
        .json(
            "GET",
            &format!("/api/v1/playlist-evaluations/{evaluation_id}"),
            Some(token_b),
            None,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "another account cannot read the session"
    );
    let (status, snapshot) = harness
        .json(
            "GET",
            &format!("/api/v1/playlist-evaluations/{evaluation_id}/snapshot"),
            Some(token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(snapshot["schema"], "melodee-playlist-snapshot/1");
    assert_eq!(snapshot["entries"].as_array().expect("entries").len(), 1);
    // B has no favorite, so its evaluation is a valid empty result.
    let (status, b_page) = harness
        .json(
            "POST",
            &format!("/api/v1/playlists/{id}/evaluations"),
            Some(token_b),
            Some(evaluation_body),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(b_page["resultCount"], 0);
    assert_eq!(b_page["items"].as_array().expect("items").len(), 0);
    // Definition export is portable and distinguishes the snapshot.
    let (status, document) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{id}/definition"),
            Some(token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(document["schema"], "melodee-dynamic-playlist/1");
    assert_eq!(document["mqlQuery"], "preference.favorite = true");
    assert_eq!(document["resultPolicy"]["maxTracks"], 10);
    // The personal compatibility update accepts an explicit policy under the
    // same revision guard, so personal definitions can leave the legacy path.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/playlists/{id}"),
            Some(token_a),
            Some(json!({
                "revision": 1,
                "resultPolicy": {"order": "title_desc", "maxTracks": 5}
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, metadata) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{id}/metadata"),
            Some(token_a),
            None,
        )
        .await;
    assert_eq!(metadata["resultPolicy"]["order"], "title_desc");
    assert_eq!(metadata["resultPolicy"]["maxTracks"], 5);
    assert_eq!(metadata["revision"], 2);
    // Consent is current-account only and starts opted out.
    let (status, sharing) = harness
        .json(
            "GET",
            "/api/v1/listener/community-sharing",
            Some(token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(sharing["shareRatingsWithCommunity"], false);
    assert_eq!(sharing["revision"], 0);
    let (status, updated) = harness
        .json(
            "PUT",
            "/api/v1/listener/community-sharing",
            Some(token_a),
            Some(json!({"shareRatingsWithCommunity": true, "revision": 0})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["shareRatingsWithCommunity"], true);
    assert_eq!(updated["revision"], 1);
    let (status, _) = harness
        .json(
            "PUT",
            "/api/v1/listener/community-sharing",
            Some(token_a),
            Some(json!({"shareRatingsWithCommunity": false, "revision": 0})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one fixture exercises ordering, validation, policy and sampling
async fn random_tracks_returns_bounded_distinct_playable_eligible_tracks() {
    use std::collections::HashSet;

    use melodee_api::store::listener::{self as listener_store, ListenerPreference};

    let harness = Harness::create("random-tracks", 1, 5).await;
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    let token_a = harness.token_a.as_str();
    let token_b = harness.token_b.as_str();

    // Every parameter violation uses the stable Error envelope.
    for uri in [
        "/api/v1/tracks/random?limit=0",
        "/api/v1/tracks/random?limit=101",
        "/api/v1/tracks/random?limit=not-a-number",
        "/api/v1/tracks/random?fromYear=1876",
        "/api/v1/tracks/random?toYear=2201",
        "/api/v1/tracks/random?fromYear=not-a-year",
        "/api/v1/tracks/random?fromYear=2020&toYear=2010",
        "/api/v1/tracks/random?excludeDisliked=maybe",
        "/api/v1/tracks/random?genre=Melodee%20Scrapecore",
    ] {
        let (status, error) = harness.json("GET", uri, Some(token_a), None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}: {error}");
        assert!(
            error["error"]["code"].is_string(),
            "{uri} did not return the stable Error envelope: {error}"
        );
    }

    // The literal `random` segment reaches the static route, not `{track_id}`.
    let (status, page) = harness
        .json("GET", "/api/v1/tracks/random?limit=50", Some(token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    validate_against_published(&document, "/api/v1/tracks/random", "get", 200, &page)
        .unwrap_or_else(|errors| panic!("random tracks schema: {errors:?}"));
    assert_eq!(page["items"].as_array().expect("items").len(), 5);
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{}", harness.track_ids[0].to_hyphenated()),
            Some(token_a),
            None,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the parameterized detail route still works"
    );

    // The response is account-scoped and must never be cached by a shared cache.
    let (status, headers, bytes) = harness
        .call("GET", "/api/v1/tracks/random", Some(token_a), None, &[])
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get("cache-control")
            .and_then(|value| value.to_str().ok()),
        Some("no-store")
    );
    assert!(!bytes.is_empty(), "random selection must have a JSON body");
    let item_ids = |page: &Value| -> Vec<String> {
        page["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|item| item["id"].as_str().expect("id").to_owned())
            .collect()
    };
    let as_set = |ids: &[String]| -> HashSet<String> { ids.iter().cloned().collect() };

    let pool = &harness.db.pool;
    let mut raw_ids = Vec::with_capacity(harness.track_ids.len());
    for public in &harness.track_ids {
        let id: i64 = sqlx::query_scalar("SELECT id FROM track WHERE public_id = $1")
            .bind(public.as_uuid())
            .fetch_one(pool)
            .await
            .expect("track key");
        raw_ids.push(id);
    }
    let release_key: i64 = sqlx::query_scalar("SELECT id FROM release WHERE public_id = $1")
        .bind(harness.release_id.as_uuid())
        .fetch_one(pool)
        .await
        .expect("release key");
    let main_artist: i64 = sqlx::query_scalar("SELECT main_artist_id FROM release WHERE id = $1")
        .bind(release_key)
        .fetch_one(pool)
        .await
        .expect("main artist");
    // Tracks 1-4 share the 1999 Release; track 5 moves to a 2020 Release so the
    // year filters can distinguish them without timestamp ambiguity.
    sqlx::query("UPDATE release SET original_year = 1999 WHERE id = $1")
        .bind(release_key)
        .execute(pool)
        .await
        .expect("first release year");
    let second_release: i64 = sqlx::query_scalar(
        "INSERT INTO release \
         (public_id, title, title_key, release_kind, classification, main_artist_id, \
          original_year, year_precision) \
         VALUES ($1, 'Random Second Release', 'random second release', 'real', 'studio', $2, 2020, 'year') \
         RETURNING id",
    )
    .bind(PublicId::<kind::Release>::generate().as_uuid())
    .bind(main_artist)
    .fetch_one(pool)
    .await
    .expect("second release");
    sqlx::query("DELETE FROM release_membership WHERE track_id = $1")
        .bind(raw_ids[4])
        .execute(pool)
        .await
        .expect("remove first membership");
    sqlx::query(
        "INSERT INTO release_membership \
         (public_id, release_id, track_id, disc_number, position, is_addition) \
         VALUES ($1, $2, $3, 1, 1, false)",
    )
    .bind(PublicId::<kind::Membership>::generate().as_uuid())
    .bind(second_release)
    .bind(raw_ids[4])
    .execute(pool)
    .await
    .expect("second membership");

    // A preferred asset is required, so this Track is never eligible.
    let assetless = PublicId::<kind::Track>::generate();
    sqlx::query(
        "INSERT INTO track (public_id, title, title_key) VALUES ($1, 'Assetless', 'assetless')",
    )
    .bind(assetless.as_uuid())
    .execute(pool)
    .await
    .expect("assetless track");
    listener_store::set_track_genres(pool, assetless.as_uuid(), &["Rock".to_owned()], "test")
        .await
        .expect("assetless genre");

    // Track 1 is disliked; track 2 carries an excluded genre; tracks 3 and 4
    // carry the filter genre. Track 5 has no genre and stays eligible.
    listener_store::set_track_genres(
        pool,
        harness.track_ids[0].as_uuid(),
        &["Rock".to_owned()],
        "test",
    )
    .await
    .expect("genre 1");
    listener_store::set_track_genres(
        pool,
        harness.track_ids[1].as_uuid(),
        &["Christmas".to_owned()],
        "test",
    )
    .await
    .expect("genre 2");
    listener_store::set_track_genres(
        pool,
        harness.track_ids[2].as_uuid(),
        &["Rock".to_owned()],
        "test",
    )
    .await
    .expect("genre 3");
    let christmas: sqlx::types::Uuid =
        sqlx::query_scalar("SELECT public_id FROM genre WHERE name_key = 'christmas'")
            .fetch_one(pool)
            .await
            .expect("christmas genre");
    listener_store::set_preferences(
        pool,
        harness.account_a.as_uuid(),
        &ListenerPreference {
            autoplay_enabled: true,
            prefer_lossless: false,
            scrobble_enabled: true,
            excluded_genres: vec![PublicId::<kind::Genre>::from_uuid(christmas)],
        },
    )
    .await
    .expect("preferences");
    let (status, _) = harness
        .json(
            "PUT",
            &format!(
                "/api/v1/tracks/{}/dislike",
                harness.track_ids[0].to_hyphenated()
            ),
            Some(token_a),
            Some(json!({ "dislike": true })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let favorite_track = harness.track_ids[2].to_hyphenated();
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{favorite_track}/favorite"),
            Some(token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // Default policy: playable, no excluded genre, no caller dislike.
    let (status, page) = harness
        .json("GET", "/api/v1/tracks/random?limit=50", Some(token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let default_ids = item_ids(&page);
    let default_set = as_set(&default_ids);
    assert_eq!(
        default_ids.len(),
        default_set.len(),
        "duplicate Track in one page"
    );
    assert_eq!(
        default_set,
        as_set(&[
            harness.track_ids[2].to_hyphenated(),
            harness.track_ids[3].to_hyphenated(),
            harness.track_ids[4].to_hyphenated(),
        ]),
        "default eligibility: {page}"
    );
    let favorite_item = page["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["id"] == favorite_track)
        .expect("favorite Track is eligible");
    assert_eq!(favorite_item["favorite"], true);
    let (_, other_page) = harness
        .json("GET", "/api/v1/tracks/random?limit=50", Some(token_b), None)
        .await;
    let other_item = other_page["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["id"] == favorite_track)
        .expect("other account sees its own eligible set");
    assert_eq!(other_item["favorite"], false, "favorite is caller-scoped");

    // excludeDisliked=false restores the disliked Track but never the excluded
    // genre or the assetless Track.
    let (_, page) = harness
        .json(
            "GET",
            "/api/v1/tracks/random?limit=50&excludeDisliked=false",
            Some(token_a),
            None,
        )
        .await;
    let restored = as_set(&item_ids(&page));
    assert!(restored.contains(&harness.track_ids[0].to_hyphenated()));
    assert!(!restored.contains(&harness.track_ids[1].to_hyphenated()));
    assert!(!restored.contains(&assetless.to_hyphenated()));

    // Exact canonical genre filtering.
    let (_, page) = harness
        .json(
            "GET",
            "/api/v1/tracks/random?limit=50&genre=Rock",
            Some(token_a),
            None,
        )
        .await;
    assert_eq!(
        as_set(&item_ids(&page)),
        as_set(&[harness.track_ids[2].to_hyphenated()])
    );
    let (_, page) = harness
        .json(
            "GET",
            "/api/v1/tracks/random?limit=50&genre=Rock&excludeDisliked=false",
            Some(token_a),
            None,
        )
        .await;
    assert_eq!(
        as_set(&item_ids(&page)),
        as_set(&[
            harness.track_ids[0].to_hyphenated(),
            harness.track_ids[2].to_hyphenated(),
        ])
    );
    // An excluded genre is still ineligible when it is the requested genre.
    let (status, page) = harness
        .json(
            "GET",
            "/api/v1/tracks/random?limit=50&genre=Christmas",
            Some(token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(item_ids(&page).is_empty(), "{page}");
    // A known canonical genre with no matches is an empty page, not a 400.
    let (status, page) = harness
        .json(
            "GET",
            "/api/v1/tracks/random?limit=50&genre=Polka",
            Some(token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(item_ids(&page).is_empty(), "{page}");

    // Release original-year range, inclusive.
    let (_, page) = harness
        .json(
            "GET",
            "/api/v1/tracks/random?limit=50&fromYear=2010",
            Some(token_a),
            None,
        )
        .await;
    assert_eq!(
        as_set(&item_ids(&page)),
        as_set(&[harness.track_ids[4].to_hyphenated()])
    );
    let (_, page) = harness
        .json(
            "GET",
            "/api/v1/tracks/random?limit=50&toYear=2000",
            Some(token_a),
            None,
        )
        .await;
    assert_eq!(
        as_set(&item_ids(&page)),
        as_set(&[
            harness.track_ids[2].to_hyphenated(),
            harness.track_ids[3].to_hyphenated(),
        ])
    );
    let (status, page) = harness
        .json(
            "GET",
            "/api/v1/tracks/random?limit=50&fromYear=2010&toYear=2015",
            Some(token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(item_ids(&page).is_empty(), "{page}");

    // limit is a hard bound, and one page never repeats a Track.
    for _ in 0..20 {
        let (status, page) = harness
            .json("GET", "/api/v1/tracks/random?limit=2", Some(token_a), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        let ids = item_ids(&page);
        assert!(ids.len() <= 2, "{page}");
        assert_eq!(ids.len(), as_set(&ids).len(), "duplicate Track: {page}");
    }

    // Repeated calls vary. Assert set properties, not an exact sequence.
    let mut observed = HashSet::new();
    for _ in 0..40 {
        let (status, page) = harness
            .json("GET", "/api/v1/tracks/random?limit=1", Some(token_a), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        let ids = item_ids(&page);
        assert_eq!(ids.len(), 1, "{page}");
        observed.insert(ids[0].clone());
    }
    assert!(
        observed.len() > 1,
        "random selection did not vary across repeated calls: {observed:?}"
    );

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn admin_track_editor_edits_all_metadata_and_writes_id3_tags() {
    use melodee_api::store::operations;

    let harness = Harness::create("track-editor", 1, 1).await;
    let track = harness.track_ids[0].to_hyphenated();
    let track_uri = format!("/api/v1/tracks/{track}");
    let tags_uri = format!("/api/v1/admin/tracks/{track}/tags");
    let write_uri = format!("/api/v1/admin/tracks/{track}/tags/write");

    // Capability gating applies before any projection or write.
    let (status, error) = harness
        .json("GET", &tags_uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{error}");
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-bootstrap",
    )
    .await
    .expect("capability");

    let (status, detail) = harness
        .json("GET", &track_uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    let membership_id = detail["memberships"][0]["id"]
        .as_str()
        .expect("membership id")
        .to_owned();
    let release_id = detail["memberships"][0]["releaseId"]
        .as_str()
        .expect("release id")
        .to_owned();
    assert_eq!(detail["memberships"][0]["releaseYear"], 2024);
    assert_eq!(detail["memberships"][0]["releaseRevision"], 1);
    assert_eq!(
        detail["memberships"][0]["releaseMainArtistName"],
        "Api Artist"
    );

    // A new field-lock scope protects the sort title.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/tracks/{track}/locks/sort_title"),
            Some(&harness.token_a),
            Some(json!({ "value": "Locked Sort", "reason": "editorial sort confirmed" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, locked) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/tracks/{track}"),
            Some(&harness.token_a),
            Some(json!({ "revision": 1, "sortTitle": "Another Sort" })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{locked}");
    assert_eq!(locked["error"]["code"], "lock_conflict");
    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("/api/v1/admin/tracks/{track}/locks/sort_title"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // The projection before the edit is derived from canonical state.
    let tags_uri_with_membership = format!("{tags_uri}?membershipId={membership_id}");
    let (status, before) = harness
        .json(
            "GET",
            &tags_uri_with_membership,
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{before}");
    assert_eq!(before["tags"]["title"], "Api Song 1");
    assert_eq!(before["tags"]["album"], "Api Album");
    assert_eq!(before["tags"]["year"], 2024);
    assert_eq!(before["tags"]["trackNumber"], 1);
    assert_eq!(before["tags"]["discNumber"], 1);
    assert_eq!(before["tags"]["artist"], "Api Artist");
    assert_eq!(before["tags"]["albumArtist"], "Api Artist");
    assert!(before["asset"]["id"].is_string(), "{before}");

    // A stale Track revision writes nothing.
    let (status, conflict) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/tracks/{track}"),
            Some(&harness.token_a),
            Some(json!({ "revision": 9, "title": "Stale" })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{conflict}");
    assert_eq!(conflict["error"]["code"], "revision_conflict");

    // One aggregate save covers Track fields, Release context and placement.
    let (status, edited) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/tracks/{track}"),
            Some(&harness.token_a),
            Some(json!({
                "revision": 1,
                "title": "Corrected Song",
                "sortTitle": "Song, Corrected",
                "comment": "Editorial note",
                "bpm": 128,
                "membership": {
                    "id": membership_id,
                    "discNumber": 2,
                    "position": 3,
                    "displayTitle": "Corrected Display",
                    "isAddition": true
                },
                "release": {
                    "id": release_id,
                    "revision": 1,
                    "title": "Corrected Album",
                    "originalYear": 1999,
                    "classification": "live"
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert_eq!(edited["revision"], 2);
    assert_eq!(edited["releaseRevision"], 2);

    let (status, detail) = harness
        .json("GET", &track_uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["title"], "Corrected Song");
    assert_eq!(detail["sortTitle"], "Song, Corrected");
    assert_eq!(detail["comment"], "Editorial note");
    assert_eq!(detail["bpm"], 128);
    assert_eq!(detail["revision"], 2);
    assert_eq!(detail["memberships"][0]["discNumber"], 2);
    assert_eq!(detail["memberships"][0]["position"], 3);
    assert_eq!(
        detail["memberships"][0]["displayTitle"],
        "Corrected Display"
    );
    assert_eq!(detail["memberships"][0]["isAddition"], true);
    assert_eq!(detail["memberships"][0]["releaseYear"], 1999);
    assert_eq!(detail["memberships"][0]["releaseRevision"], 2);
    assert_eq!(detail["memberships"][0]["releaseTitle"], "Corrected Album");

    // A stale Release revision aborts the whole aggregate save, including the
    // Track fields in the same request.
    let (status, conflict) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/tracks/{track}"),
            Some(&harness.token_a),
            Some(json!({
                "revision": 2,
                "title": "Must Not Persist",
                "release": {
                    "id": release_id,
                    "revision": 1,
                    "originalYear": 2001
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{conflict}");
    assert_eq!(conflict["error"]["code"], "revision_conflict");
    let (status, unchanged) = harness
        .json("GET", &track_uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{unchanged}");
    assert_eq!(unchanged["title"], "Corrected Song");
    assert_eq!(unchanged["revision"], 2);
    assert_eq!(unchanged["memberships"][0]["releaseYear"], 1999);

    // The projection now reflects every edited owner.
    let (status, projected) = harness
        .json(
            "GET",
            &tags_uri_with_membership,
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{projected}");
    assert_eq!(projected["tags"]["title"], "Corrected Song");
    assert_eq!(projected["tags"]["sortTitle"], "Song, Corrected");
    assert_eq!(projected["tags"]["comment"], "Editorial note");
    assert_eq!(projected["tags"]["bpm"], 128);
    assert_eq!(projected["tags"]["album"], "Corrected Album");
    assert_eq!(projected["tags"]["year"], 1999);
    assert_eq!(projected["tags"]["trackNumber"], 3);
    assert_eq!(projected["tags"]["discNumber"], 2);

    // A stale revision cannot write tags.
    let (status, conflict) = harness
        .json(
            "POST",
            &write_uri,
            Some(&harness.token_a),
            Some(json!({ "revision": 1, "membershipId": membership_id })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{conflict}");
    assert_eq!(conflict["error"]["code"], "revision_conflict");

    let before_assets: i64 = sqlx::query_scalar("SELECT count(*) FROM media_asset")
        .fetch_one(&harness.db.pool)
        .await
        .expect("asset count");
    let (status, written) = harness
        .json(
            "POST",
            &write_uri,
            Some(&harness.token_a),
            Some(json!({ "revision": 2, "membershipId": membership_id })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{written}");
    assert_eq!(written["status"], "written");
    assert_eq!(written["revision"], 2);
    assert_eq!(written["tags"]["title"], "Corrected Song");
    let previous_asset = written["previousAssetId"]
        .as_str()
        .expect("previous asset")
        .to_owned();
    let new_asset = written["assetId"].as_str().expect("asset").to_owned();
    assert_ne!(previous_asset, new_asset);

    // A new immutable asset exists and the previous asset is retained.
    let after_assets: i64 = sqlx::query_scalar("SELECT count(*) FROM media_asset")
        .fetch_one(&harness.db.pool)
        .await
        .expect("asset count");
    assert_eq!(after_assets, before_assets + 1);
    let previous_exists: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM media_asset WHERE public_id = $1)")
            .bind(previous_asset.parse::<sqlx::types::Uuid>().expect("uuid"))
            .fetch_one(&harness.db.pool)
            .await
            .expect("previous asset");
    assert!(previous_exists, "the previous asset must remain registered");

    let (location, digest): (String, String) = sqlx::query_as(
        "SELECT l.relative_path, a.content_digest FROM media_asset a \
         JOIN asset_location l ON l.asset_id = a.id AND l.state IN ('published', 'verified') \
         WHERE a.public_id = $1 ORDER BY l.generation DESC LIMIT 1",
    )
    .bind(new_asset.parse::<sqlx::types::Uuid>().expect("uuid"))
    .fetch_one(&harness.db.pool)
    .await
    .expect("new asset location");
    assert!(
        location.contains(&digest),
        "the content-addressed object path must carry its digest"
    );
    let bytes = harness
        .space
        .volume
        .read_object(&location)
        .expect("read tagged object");

    let temp = std::env::temp_dir().join(format!(
        "melodee-track-editor-{}-{}.mp3",
        std::process::id(),
        new_asset
    ));
    std::fs::write(&temp, &bytes).expect("write tagged fixture");
    let tags = melodee_api::media::tags::probe(&temp).expect("probe tagged media");
    let _ = std::fs::remove_file(&temp);
    assert_eq!(tags.title.as_deref(), Some("Corrected Song"));
    assert_eq!(tags.sort_title.as_deref(), Some("Song, Corrected"));
    assert_eq!(tags.comment.as_deref(), Some("Editorial note"));
    assert_eq!(tags.bpm, Some(128));
    assert_eq!(tags.album.as_deref(), Some("Corrected Album"));
    assert_eq!(tags.album_artist.as_deref(), Some("Api Artist"));
    assert_eq!(tags.artist.as_deref(), Some("Api Artist"));
    assert_eq!(tags.year, Some(1999));
    assert_eq!(tags.track_number, Some(3));
    assert_eq!(tags.disc_number, Some(2));

    // An active asset lock refuses a tag write that would change preferred media.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/tracks/{track}/asset-lock"),
            Some(&harness.token_a),
            Some(json!({ "reason": "accepted physical asset is protected" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, locked) = harness
        .json(
            "POST",
            &write_uri,
            Some(&harness.token_a),
            Some(json!({ "revision": 2, "membershipId": membership_id })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{locked}");
    assert_eq!(locked["error"]["code"], "lock_conflict");
    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("/api/v1/admin/tracks/{track}/asset-lock"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // The database correction survived and is reflected in the public detail.
    let (status, detail) = harness
        .json("GET", &track_uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["title"], "Corrected Song");
    assert_eq!(detail["revision"], 2);
    assert_eq!(detail["favorite"], false);
    assert_eq!(
        detail["preferredAsset"]["id"].as_str(),
        Some(new_asset.as_str())
    );

    harness.cleanup().await;
}

#[tokio::test]
async fn admin_catalog_deletion_of_a_track_removes_dependents_and_is_capability_gated() {
    use melodee_api::store::operations;

    let harness = Harness::create("admin-delete-track", 1, 1).await;
    let track = harness.track_ids[0].to_hyphenated();
    let uri = format!("/api/v1/admin/tracks/{track}");

    // No capability: forbidden before any row is touched.
    let (status, error) = harness
        .json("DELETE", &uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{error}");
    assert_eq!(harness.count("track").await, 1);

    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("capability");
    let (status, report) = harness
        .json("DELETE", &uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["tracksDeleted"], 1, "{report}");
    assert_eq!(report["membershipsDeleted"], 1, "{report}");
    assert_eq!(report["assetsDeleted"], 1, "{report}");
    assert_eq!(harness.count("track").await, 0);
    assert_eq!(harness.count("media_asset").await, 0);
    assert_eq!(harness.count("release_membership").await, 0);

    // The public detail path is gone, and a second delete is an explicit 404.
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{track}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = harness
        .json("DELETE", &uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    harness.cleanup().await;
}

#[tokio::test]
async fn administrative_deletion_cannot_remove_the_reserved_system_artist() {
    use melodee_api::store::operations;

    let harness = Harness::create("admin-delete-system-artist", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("capability");
    let system_artist: String = sqlx::query_scalar(
        "SELECT public_id::text FROM artist WHERE system_key = 'various_artists'",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("system artist");
    let (status, error) = harness
        .json(
            "DELETE",
            &format!("/api/v1/admin/artists/{system_artist}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{error}");
    assert_eq!(error["error"]["code"], "reserved_artist");
    assert_eq!(harness.count("artist").await, 2);

    harness.cleanup().await;
}

#[tokio::test]
async fn admin_catalog_artist_deletion_requires_the_release_cascade_then_deletes() {
    use melodee_api::store::operations;

    let harness = Harness::create("admin-delete-artist", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("capability");
    let release = harness.release_id.to_hyphenated();
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{release}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    let artist = detail["mainArtist"]["id"]
        .as_str()
        .expect("artist id")
        .to_owned();
    let uri = format!("/api/v1/admin/artists/{artist}");
    let artists_before = harness.count("artist").await;

    // A Release still names the Artist as main Artist; without the explicit
    // cascade the deletion is refused and nothing changes.
    let (status, error) = harness
        .json("DELETE", &uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{error}");
    assert_eq!(error["error"]["code"], "artist_has_releases");
    assert_eq!(harness.count("artist").await, artists_before);
    assert_eq!(harness.count("release").await, 1);

    let (status, report) = harness
        .json(
            "DELETE",
            &format!("{uri}?deleteReleases=true"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["releasesDeleted"], 1, "{report}");
    // The Artist option deletes Releases only; the Track stays canonical.
    assert_eq!(report["tracksDeleted"], 0, "{report}");
    assert_eq!(harness.count("artist").await, artists_before - 1);
    assert_eq!(harness.count("release").await, 0);
    assert_eq!(harness.count("track").await, 1);

    harness.cleanup().await;
}

#[tokio::test]
async fn admin_catalog_release_deletion_can_take_its_exclusive_tracks() {
    use melodee_api::store::operations;

    let harness = Harness::create("admin-delete-release", 1, 2).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("capability");
    let release = harness.release_id.to_hyphenated();
    let (status, report) = harness
        .json(
            "DELETE",
            &format!("/api/v1/admin/releases/{release}?deleteTracks=true"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["releasesDeleted"], 1, "{report}");
    assert_eq!(report["tracksDeleted"], 2, "{report}");
    assert_eq!(report["membershipsDeleted"], 2, "{report}");
    assert_eq!(harness.count("release").await, 0);
    assert_eq!(harness.count("track").await, 0);

    harness.cleanup().await;
}

#[tokio::test]
async fn administrative_account_profile_and_avatar_lifecycle() {
    use melodee_api::store::operations;

    let harness = Harness::create("admin-account-avatar", 1, 1).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_accounts",
        "test",
    )
    .await
    .expect("capability");
    let account_a = harness.account_a.to_hyphenated();
    let account_b = harness.account_b.to_hyphenated();

    let (status, renamed) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/accounts/{account_b}"),
            Some(&harness.token_a),
            Some(json!({ "displayName": "Renamed Tester B" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{renamed}");
    assert_eq!(renamed["displayName"], "Renamed Tester B");
    assert_eq!(renamed["avatarRevision"], Value::Null, "{renamed}");

    // The active-account duplicate rule still applies to edits.
    let (status, self_account) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/accounts/{account_a}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{self_account}");
    let own_name = self_account["displayName"]
        .as_str()
        .expect("display name")
        .to_owned();
    let (status, error) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/accounts/{account_b}"),
            Some(&harness.token_a),
            Some(json!({ "displayName": own_name })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{error}");
    assert_eq!(error["error"]["code"], "display_name_taken");

    // Upload, read and delete a real JPEG avatar.
    let bytes = std::fs::read("assets/artwork/artist.jpg").expect("avatar fixture");
    let avatar_uri = format!("/api/v1/admin/accounts/{account_b}/avatar");
    let (status, _, body) = harness
        .call_raw(
            "POST",
            &avatar_uri,
            Some(&harness.token_a),
            "image/jpeg",
            bytes,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&body)
    );
    let uploaded: Value = serde_json::from_slice(&body).expect("avatar json");
    assert_eq!(uploaded["revision"], 1, "{uploaded}");

    let (status, headers, body) = harness
        .call("GET", &avatar_uri, Some(&harness.token_a), None, &[])
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "image/jpeg");
    assert_ne!(body.len(), 0, "avatar body must not be empty");

    let (status, _, body) = harness
        .call("DELETE", &avatar_uri, Some(&harness.token_a), None, &[])
        .await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "{}",
        String::from_utf8_lossy(&body)
    );
    let (status, _) = harness
        .json("GET", &avatar_uri, Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end Android context surface
async fn track_context_capabilities_and_portable_references_are_additive() {
    let harness = Harness::create("android-context", 40, 2).await;
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    let first = harness.track_ids[0].to_hyphenated();
    let second = harness.track_ids[1].to_hyphenated();
    let release = harness.release_id.to_hyphenated();

    // Every Track list response carries the representative context.
    let (status, tracks) = harness
        .json(
            "GET",
            "/api/v1/tracks?limit=10",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{tracks}");
    validate_against_published(&document, "/api/v1/tracks", "get", 200, &tracks)
        .unwrap_or_else(|errors| panic!("tracks schema: {errors:?}"));
    for item in tracks["items"].as_array().expect("items") {
        assert_eq!(item["artistName"], "Api Artist", "{item}");
        assert!(item["artistId"].as_str().is_some(), "{item}");
        assert_eq!(item["releaseId"], release, "{item}");
        assert_eq!(item["releaseTitle"], "Api Album", "{item}");
        assert_eq!(item["releaseYear"], 2024, "{item}");
    }

    // Search, detail, MQL and random share the same projection.
    let (status, searched) = harness
        .json(
            "GET",
            "/api/v1/search?q=Api&type=tracks",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{searched}");
    assert_eq!(searched["tracks"][0]["releaseId"], release);
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/{first}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["artistName"], "Api Artist");
    assert_eq!(detail["releaseId"], release);
    let (status, executed) = harness
        .json(
            "POST",
            "/api/v1/mql/execute",
            Some(&harness.token_a),
            Some(json!({ "query": "track.title contains 'Api'", "limit": 5 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{executed}");
    for item in executed["items"].as_array().expect("items") {
        assert_eq!(item["artistName"], "Api Artist", "{item}");
        assert_eq!(item["releaseId"], release, "{item}");
    }
    let (status, random) = harness
        .json(
            "GET",
            "/api/v1/tracks/random?limit=10",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{random}");
    for item in random["items"].as_array().expect("items") {
        assert_eq!(item["artistName"], "Api Artist", "{item}");
        assert_eq!(item["releaseId"], release, "{item}");
    }

    // Favorite and recently played lists carry the same context.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{first}/favorite"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, favorites) = harness
        .json("GET", "/api/v1/favorites", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{favorites}");
    assert_eq!(favorites["items"][0]["releaseId"], release);
    assert_eq!(favorites["items"][0]["releaseTitle"], "Api Album");
    let (status, play) = harness
        .json(
            "POST",
            "/api/v1/plays",
            Some(&harness.token_a),
            Some(json!({
                "eventId": "android-context-play",
                "trackId": first,
                "playedMs": 30_000,
                "completion": "completed",
                "occurredAtMillis": 1_768_446_000_000_i64,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{play}");
    let (status, recent) = harness
        .json(
            "GET",
            "/api/v1/history/recent",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{recent}");
    assert_eq!(recent["items"][0]["releaseId"], release);
    assert_eq!(recent["items"][0]["artistName"], "Api Artist");

    // Static playlist entries and dynamic evaluated items both carry context.
    let (status, playlist) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            Some(&harness.token_a),
            Some(json!({ "title": "Android Context", "kind": "static" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{playlist}");
    let playlist = playlist["id"].as_str().expect("playlist").to_owned();
    let (status, _) = harness
        .json(
            "POST",
            &format!("/api/v1/playlists/{playlist}/entries"),
            Some(&harness.token_a),
            Some(json!({ "revision": 1, "trackId": second })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{playlist}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["entries"][0]["releaseId"], release);
    assert_eq!(detail["entries"][0]["releaseTitle"], "Api Album");
    let (status, dynamic) = harness
        .json(
            "POST",
            "/api/v1/playlists",
            Some(&harness.token_a),
            Some(json!({
                "title": "Android Dynamic",
                "kind": "dynamic",
                "mqlQuery": "artist.name = 'Api Artist'",
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{dynamic}");
    let dynamic = dynamic["id"].as_str().expect("dynamic").to_owned();
    let (status, evaluated) = harness
        .json(
            "GET",
            &format!("/api/v1/playlists/{dynamic}?limit=5"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{evaluated}");
    for item in evaluated["evaluated"]["items"].as_array().expect("items") {
        assert_eq!(item["releaseId"], release, "{item}");
        assert_eq!(item["artistName"], "Api Artist", "{item}");
    }

    // Portable favorite, rating and dislike references carry the same ids/year.
    for (method, uri, body) in [
        ("PUT", format!("/api/v1/tracks/{first}/favorite"), None),
        (
            "PUT",
            format!("/api/v1/tracks/{second}/rating"),
            Some(json!({ "rating": 5 })),
        ),
        ("PUT", format!("/api/v1/tracks/{first}/dislike"), None),
    ] {
        let (status, _) = harness
            .json(method, &uri, Some(&harness.token_a), body)
            .await;
        assert!(status.is_success(), "{method} {uri}: {status}");
    }
    let (status, exported) = harness
        .json(
            "GET",
            "/api/v1/user-state/export",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{exported}");
    let reference = &exported["document"]["favorites"][0]["track"];
    assert_eq!(reference["releaseId"], release, "{reference}");
    assert_eq!(reference["releaseYear"], 2024, "{reference}");
    assert!(reference["artistId"].as_str().is_some(), "{reference}");
    let reference = &exported["document"]["ratings"][0]["track"];
    assert_eq!(reference["releaseId"], release, "{reference}");
    assert!(reference["artistId"].as_str().is_some(), "{reference}");
    let reference = &exported["document"]["dislikes"][0]["track"];
    assert_eq!(reference["releaseId"], release, "{reference}");

    // Capability discovery advertises the additive surface and keeps serverVersion.
    let (status, capabilities) = harness
        .json("GET", "/api/v1/capabilities", Some(&harness.token_a), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{capabilities}");
    for flag in [
        "trackContext",
        "mixFilters",
        "communityRatings",
        "favoritesReleases",
        "accountAvatar",
        "playlistListCounts",
        "seededRandomPaging",
        "nativePlaybackPresence",
    ] {
        assert_eq!(capabilities[flag], true, "{flag}: {capabilities}");
    }
    assert_eq!(capabilities["serverVersion"], "test");

    // Principal reports the avatar revision (null until an avatar exists).
    let (status, principal) = harness
        .json(
            "GET",
            "/api/v1/auth/principal",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{principal}");
    assert_eq!(principal["avatarRevision"], Value::Null);

    harness.cleanup().await;
}

async fn random_mix_page(harness: &Harness, query: &str) -> (StatusCode, Value) {
    let uri = format!("/api/v1/tracks/random?limit=50{query}");
    harness
        .json("GET", &uri, Some(&harness.token_a), None)
        .await
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one explicit filter/privacy matrix
async fn random_mix_filters_respect_listener_state_and_community_consent() {
    use melodee_api::store::community_sharing;

    let harness = Harness::create("android-mix", 1, 4).await;
    let first = harness.track_ids[0].to_hyphenated();
    let second = harness.track_ids[1].to_hyphenated();
    let third = harness.track_ids[2].to_hyphenated();
    let release = harness.release_id.to_hyphenated();

    let ids = |page: &Value| -> Vec<String> {
        page["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|item| item["id"].as_str().expect("id").to_owned())
            .collect()
    };
    // Every parameter violation uses the stable Error envelope.
    for query in [
        "&favoriteOnly=maybe",
        "&minRating=0",
        "&minRating=6",
        "&minRating=not-a-number",
        "&ratingSource=all",
        "&minCommunityRatingCount=0",
        "&minCommunityRatingCount=1001",
        "&excludeDislikedReleases=maybe",
        "&excludeDislikedArtists=maybe",
    ] {
        let (status, error) = random_mix_page(&harness, query).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{query}: {error}");
        assert!(
            error["error"]["code"].is_string(),
            "{query} did not return the stable Error envelope: {error}"
        );
    }

    // favoriteOnly returns only the caller's favorites.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{first}/favorite"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, page) = random_mix_page(&harness, "&favoriteOnly=true").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(ids(&page), vec![first.clone()], "{page}");
    let (status, page) = random_mix_page(&harness, "&favoriteOnly=false").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids(&page).len(), 4, "{page}");

    // minRating is inclusive and uses the caller's own rating by default.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{second}/rating"),
            Some(&harness.token_a),
            Some(json!({ "rating": 5 })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, page) = random_mix_page(&harness, "&minRating=5").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(ids(&page), vec![second.clone()], "{page}");
    let (status, page) = random_mix_page(&harness, "&minRating=4").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(ids(&page), vec![second.clone()], "{page}");

    // Community ratings never include an account that has not opted in, and the
    // requester's own rating does not leak into the community aggregate.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{third}/rating"),
            Some(&harness.token_b),
            Some(json!({ "rating": 5 })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, page) = random_mix_page(&harness, "&minRating=5&ratingSource=community").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        ids(&page).is_empty(),
        "opted-out ratings must not contribute: {page}"
    );
    community_sharing::set(
        &harness.db.pool,
        harness.account_b.as_uuid(),
        true,
        0,
        Timestamp::from_millis(1_700_000_000_000),
    )
    .await
    .expect("community opt-in");
    let (status, page) = random_mix_page(&harness, "&minRating=5&ratingSource=community").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(ids(&page), vec![third.clone()], "{page}");
    let (status, page) = random_mix_page(
        &harness,
        "&minRating=5&ratingSource=community&minCommunityRatingCount=2",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        ids(&page).is_empty(),
        "the minimum contributing count must be enforced: {page}"
    );

    // A disliked containing Release excludes every Track on it, and disabling
    // only that exclusion restores them without weakening the others.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/releases/{release}/dislike"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, page) = random_mix_page(&harness, "").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        ids(&page).is_empty(),
        "a disliked containing Release must exclude its Tracks: {page}"
    );
    let (status, page) = random_mix_page(&harness, "&excludeDislikedReleases=false").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(ids(&page).len(), 4, "{page}");

    // A disliked credited Artist excludes the Track for every containing Release.
    let artist: sqlx::types::Uuid = sqlx::query_scalar(
        "SELECT ar.public_id FROM release r JOIN artist ar ON ar.id = r.main_artist_id \
         WHERE r.public_id = $1",
    )
    .bind(harness.release_id.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("artist public id");
    let artist = artist.to_string();
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/artists/{artist}/dislike"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, page) = random_mix_page(&harness, "&excludeDislikedReleases=false").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        ids(&page).is_empty(),
        "a disliked credited Artist must exclude the Track: {page}"
    );
    let (status, page) = random_mix_page(
        &harness,
        "&excludeDislikedReleases=false&excludeDislikedArtists=false",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(ids(&page).len(), 4, "{page}");

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end artwork/avatar surface
async fn favorite_releases_self_avatar_and_track_artwork_fallback() {
    use melodee_api::store::operations;

    let harness = Harness::create("android-avatar", 1, 2).await;
    operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_accounts",
        "test",
    )
    .await
    .expect("admin_accounts");
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("admin_catalog");
    let release = harness.release_id.to_hyphenated();
    let track = harness.track_ids[0].to_hyphenated();

    // Favorite Release listing is available and uses the Release summary shape.
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/releases/{release}/favorite"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, page) = harness
        .json(
            "GET",
            "/api/v1/favorites/releases",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["items"][0]["id"], release);
    assert_eq!(page["items"][0]["title"], "Api Album");
    assert_eq!(page["items"][0]["mainArtist"]["name"], "Api Artist");
    assert!(page["nextCursor"].is_null());
    let (status, other) = harness
        .json(
            "GET",
            "/api/v1/favorites/releases",
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        other["items"].as_array().expect("items").is_empty(),
        "favorites are account scoped"
    );

    // A Track with no own artwork serves the placeholder, then the Release cover
    // once the representative Release has artwork.
    let (status, headers, placeholder) = harness
        .call(
            "GET",
            &format!("/api/v1/artworks/track/{track}"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "image/jpeg");
    assert_ne!(placeholder, Vec::<u8>::new());
    let artwork_path = std::env::temp_dir().join(format!(
        "melodee-api-artwork-{}-{}.jpg",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos())
    ));
    let generated = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=orange:s=400x400:d=1,drawbox=x=0:y=0:w=200:h=200:color=gray:t=fill",
            "-frames:v",
            "1",
            artwork_path.to_string_lossy().as_ref(),
        ])
        .status()
        .expect("ffmpeg available");
    assert!(generated.success(), "generate artwork fixture");
    let bytes = std::fs::read(&artwork_path).expect("artwork fixture");
    let _ = std::fs::remove_file(&artwork_path);
    let (status, _, body) = harness
        .call_raw(
            "POST",
            &format!("/api/v1/admin/artworks/release/{release}"),
            Some(&harness.token_a),
            "image/jpeg",
            bytes,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&body)
    );
    let (status, _, release_cover) = harness
        .call(
            "GET",
            &format!("/api/v1/artworks/release/{release}"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, headers, track_cover) = harness
        .call(
            "GET",
            &format!("/api/v1/artworks/track/{track}"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "image/jpeg");
    assert_eq!(
        track_cover, release_cover,
        "track artwork must fall back to the representative Release cover"
    );
    assert_ne!(track_cover, placeholder);

    // The self avatar is absent until uploaded, then readable with a private
    // cache policy and ETag by the same account and by a listener.read device
    // credential. Another account cannot read it.
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/profile/avatar",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let bytes = std::fs::read("assets/artwork/artist.jpg").expect("avatar fixture");
    let (status, _, body) = harness
        .call_raw(
            "POST",
            &format!(
                "/api/v1/admin/accounts/{}/avatar",
                harness.account_a.to_hyphenated()
            ),
            Some(&harness.token_a),
            "image/jpeg",
            bytes,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&body)
    );
    let (status, headers, avatar) = harness
        .call(
            "GET",
            "/api/v1/profile/avatar",
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "image/jpeg");
    assert_eq!(headers["cache-control"], "private, max-age=60");
    assert_ne!(avatar, Vec::<u8>::new());
    let etag = headers["etag"].to_str().expect("etag").to_owned();
    let (status, _, _) = harness
        .call(
            "GET",
            "/api/v1/profile/avatar",
            Some(&harness.token_a),
            None,
            &[("if-none-match", &etag)],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/profile/avatar",
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "another account has no avatar"
    );
    let now_ms = u64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis(),
    )
    .unwrap_or(u64::MAX);
    let (status, listener_token) = harness
        .json(
            "POST",
            "/api/v1/auth/automation-tokens",
            Some(&harness.token_a),
            Some(json!({
                "name": "avatar-reader",
                "purpose": "read the account avatar",
                "expiresAtMillis": now_ms + 3_600_000,
                "scopes": ["listener.read"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{listener_token}");
    let listener_token = listener_token["token"].as_str().expect("token").to_owned();
    let (status, headers, device_avatar) = harness
        .call(
            "GET",
            "/api/v1/profile/avatar",
            Some(&listener_token),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["cache-control"], "private, max-age=60");
    assert_eq!(device_avatar, avatar);
    let (status, principal) = harness
        .json(
            "GET",
            "/api/v1/auth/principal",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(principal["avatarRevision"], 1);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one end-to-end lifecycle test
async fn release_aliases_are_admin_managed_and_contribute_to_native_search() {
    let harness = Harness::create("release-aliases", 1, 2).await;
    melodee_api::store::operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test",
    )
    .await
    .expect("grant capability");
    let token = harness.token_a.as_str();
    let release = harness.release_id.to_hyphenated();
    let aliases = format!("/api/v1/admin/releases/{release}/aliases");

    let (status, created) = harness
        .json(
            "POST",
            &aliases,
            Some(token),
            Some(json!({ "name": "Old Release Alias", "scope": "editorial" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let alias_id = created["id"].as_str().expect("alias id").to_owned();
    assert_eq!(created["name"], "Old Release Alias");
    assert_eq!(created["scope"], "editorial");

    let (status, duplicate) = harness
        .json(
            "POST",
            &aliases,
            Some(token),
            Some(json!({ "name": "old release alias", "scope": "editorial" })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(duplicate["error"]["code"], "alias_already_exists");

    let (status, found) = harness
        .json(
            "GET",
            "/api/v1/search?q=Old%20Release%20Alias",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["counts"]["releases"], 1);
    assert_eq!(found["releases"].as_array().expect("releases").len(), 1);
    assert_eq!(found["releases"][0]["id"], release);

    let (status, filtered) = harness
        .json(
            "GET",
            "/api/v1/search?q=Old%20Release%20Alias&type=tracks",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(filtered["tracks"].as_array().expect("tracks").len(), 0);
    assert_eq!(filtered["counts"]["tracks"], 0);
    assert_eq!(filtered["counts"]["releases"], 1);

    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/releases/{release}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        detail["aliases"]
            .as_array()
            .expect("aliases")
            .iter()
            .any(|alias| alias["name"] == "Old Release Alias")
    );

    let (status, page) = harness
        .json("GET", &format!("{aliases}?limit=1"), Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["items"].as_array().expect("items").len(), 1);

    let (status, _) = harness
        .json(
            "POST",
            &aliases,
            Some(token),
            Some(json!({ "name": "Hidden Api", "scope": "provider.synthetic" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, hidden_search) = harness
        .json("GET", "/api/v1/search?q=Hidden", Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(hidden_search["counts"]["releases"], 0);

    let (status, updated) = harness
        .json(
            "PATCH",
            &format!("{aliases}/{alias_id}"),
            Some(token),
            Some(json!({ "name": "New Release Alias", "scope": "historical" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["name"], "New Release Alias");
    let (_, old_search) = harness
        .json(
            "GET",
            "/api/v1/search?q=Old%20Release%20Alias",
            Some(token),
            None,
        )
        .await;
    assert_eq!(old_search["counts"]["releases"], 0);
    let (_, new_search) = harness
        .json(
            "GET",
            "/api/v1/search?q=New%20Release%20Alias",
            Some(token),
            None,
        )
        .await;
    assert_eq!(new_search["counts"]["releases"], 1);

    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("{aliases}/{alias_id}"),
            Some(token),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("{aliases}/{alias_id}"),
            Some(token),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, after_delete) = harness
        .json(
            "GET",
            "/api/v1/search?q=New%20Release%20Alias",
            Some(token),
            None,
        )
        .await;
    assert_eq!(after_delete["counts"]["releases"], 0);

    let (status, denied) = harness
        .json("GET", &aliases, Some(&harness.token_b), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(denied["error"]["code"], "forbidden");
    let (_, visible_hidden) = harness
        .json("GET", "/api/v1/search?q=Hidden", Some(token), None)
        .await;
    assert_eq!(visible_hidden["counts"]["releases"], 0);

    // A Release merge transfers unique aliases and drops scoped duplicates.
    let source = PublicId::<kind::Release>::generate();
    sqlx::query(
        "INSERT INTO release (public_id, title, title_key, release_kind, classification, \
                              main_artist_id, original_year) \
         SELECT $1, 'Alias Merge Source', 'alias merge source', 'real', 'studio', \
                r.main_artist_id, 2020 FROM release r WHERE r.public_id = $2",
    )
    .bind(source.as_uuid())
    .bind(harness.release_id.as_uuid())
    .execute(&harness.db.pool)
    .await
    .expect("source Release");
    let source_aliases = format!("/api/v1/admin/releases/{}/aliases", source.to_hyphenated());
    for (name, scope) in [
        ("Moved Release Alias", "editorial"),
        ("Unique Release Alias", "editorial"),
    ] {
        let (status, _) = harness
            .json(
                "POST",
                &source_aliases,
                Some(token),
                Some(json!({ "name": name, "scope": scope })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }
    let (status, _) = harness
        .json(
            "POST",
            &aliases,
            Some(token),
            Some(json!({ "name": "Moved Release Alias", "scope": "editorial" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, preview) = harness
        .json(
            "POST",
            &format!(
                "/api/v1/admin/releases/{}/merge/preview",
                source.to_hyphenated()
            ),
            Some(token),
            Some(json!({ "targetReleaseId": release })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let fingerprint = preview["previewFingerprint"]
        .as_str()
        .expect("merge fingerprint")
        .to_owned();
    let (status, merged) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/releases/{}/merge", source.to_hyphenated()),
            Some(token),
            Some(json!({
                "targetReleaseId": release,
                "reason": "alias transfer test",
                "previewFingerprint": fingerprint,
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(merged["targetReleaseId"], release);
    let (_, target_aliases) = harness.json("GET", &aliases, Some(token), None).await;
    let names: Vec<&str> = target_aliases["items"]
        .as_array()
        .expect("target aliases")
        .iter()
        .filter_map(|alias| alias["name"].as_str())
        .collect();
    assert_eq!(
        names
            .iter()
            .filter(|name| **name == "Moved Release Alias")
            .count(),
        1
    );
    assert!(names.contains(&"Unique Release Alias"));
    let source_left: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM release_alias a JOIN release r ON r.id = a.release_id \
         WHERE r.public_id = $1",
    )
    .bind(source.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("source aliases");
    assert_eq!(source_left, 0);
    let (status, merged_search) = harness
        .json(
            "GET",
            "/api/v1/search?q=Unique%20Release%20Alias",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(merged_search["counts"]["releases"], 1);
    assert_eq!(merged_search["releases"][0]["id"], release);

    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("/api/v1/admin/releases/{release}?delete_tracks=true"),
            Some(token),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let aliases_left: i64 = sqlx::query_scalar("SELECT count(*) FROM release_alias")
        .fetch_one(&harness.db.pool)
        .await
        .expect("release aliases");
    assert_eq!(aliases_left, 0, "hard delete must remove owned aliases");

    harness.cleanup().await;
}

#[tokio::test]
async fn artist_aliases_can_be_listed_updated_and_deleted() {
    let harness = Harness::create("artist-aliases-crud", 1, 1).await;
    melodee_api::store::operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test",
    )
    .await
    .expect("grant capability");
    let token = harness.token_a.as_str();
    let artist_uuid: sqlx::types::Uuid = sqlx::query_scalar(
        "SELECT a.public_id FROM artist a JOIN release r ON r.main_artist_id = a.id \
         WHERE r.public_id = $1",
    )
    .bind(harness.release_id.as_uuid())
    .fetch_one(&harness.db.pool)
    .await
    .expect("artist public_id");
    let artist = artist_uuid.hyphenated().to_string();
    let aliases = format!("/api/v1/admin/artists/{artist}/aliases");

    let (status, _) = harness
        .json(
            "POST",
            &aliases,
            Some(token),
            Some(json!({ "name": "Old Artist Alias", "scope": "editorial" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, page) = harness
        .json("GET", &format!("{aliases}?limit=10"), Some(token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let items = page["items"].as_array().expect("items");
    assert_eq!(items.len(), 1);
    let alias_id = items[0]["id"].as_str().expect("alias id").to_owned();
    assert_eq!(items[0]["name"], "Old Artist Alias");
    assert_eq!(items[0]["scope"], "editorial");

    let (status, _) = harness
        .json(
            "POST",
            &aliases,
            Some(token),
            Some(json!({ "name": "Another Alias", "scope": "curation" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, conflict) = harness
        .json(
            "PATCH",
            &format!("{aliases}/{alias_id}"),
            Some(token),
            Some(json!({ "name": "another alias", "scope": "curation" })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(conflict["error"]["code"], "alias_already_exists");

    let (status, updated) = harness
        .json(
            "PATCH",
            &format!("{aliases}/{alias_id}"),
            Some(token),
            Some(json!({ "name": "Renamed Artist Alias", "scope": "curation" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["id"], alias_id);
    assert_eq!(updated["name"], "Renamed Artist Alias");
    assert_eq!(updated["scope"], "curation");

    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("{aliases}/{alias_id}"),
            Some(token),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _, _) = harness
        .call(
            "DELETE",
            &format!("{aliases}/{alias_id}"),
            Some(token),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, after_delete) = harness.json("GET", &aliases, Some(token), None).await;
    assert_eq!(status, StatusCode::OK);
    let remaining = after_delete["items"].as_array().expect("items");
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0]["name"], "Another Alias");

    let (status, denied) = harness
        .json("GET", &aliases, Some(&harness.token_b), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(denied["error"]["code"], "forbidden");

    harness.cleanup().await;
}

#[tokio::test]
async fn search_reports_totals_beyond_the_page_size() {
    let harness = Harness::create("search-totals", 1, 1).await;
    sqlx::query(
        "INSERT INTO track (public_id, title, title_key) \
         SELECT gen_random_uuid(), 'Bulk Match ' || value, 'bulk match ' || value \
         FROM generate_series(1, 55) AS value",
    )
    .execute(&harness.db.pool)
    .await
    .expect("bulk Tracks");
    let token = harness.token_a.as_str();
    let (status, first) = harness
        .json(
            "GET",
            "/api/v1/search?q=Bulk%20Match&type=tracks&limit=50",
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first["tracks"].as_array().expect("tracks").len(), 50);
    assert_eq!(first["counts"]["tracks"], 55);
    let cursor = first["nextCursors"]["tracks"]
        .as_str()
        .expect("Track continuation");
    let (status, second) = harness
        .json(
            "GET",
            &format!("/api/v1/search?q=Bulk%20Match&type=tracks&limit=50&cursor={cursor}"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second["tracks"].as_array().expect("tracks").len(), 5);
    assert_eq!(second["counts"]["tracks"], 55);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
async fn artwork_review_search_runs_in_worker_and_polls_transient_candidates() {
    use axum::extract::Query;
    use axum::http::header;
    use axum::routing::get;
    use melodee_api::artwork_providers::{ArtworkRemoteSettings, ProviderMode, ProviderSecret};
    use melodee_api::job_handlers::ArtworkSearchHandler;
    use melodee_domain::jobs::{JobId, JobKind, ResourceClass};
    use std::collections::HashMap;

    let harness = Harness::create("review-worker", 1, 1).await;
    melodee_api::store::operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-review-worker",
    )
    .await
    .expect("capability");
    let source = std::env::temp_dir().join(format!(
        "melodee-review-image-{}-{}.png",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    let generated = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=purple:s=900x900:d=1,drawbox=x=0:y=0:w=450:h=450:color=gray:t=fill",
        ])
        .args(["-frames:v", "1"])
        .arg(&source)
        .status()
        .expect("ffmpeg");
    assert!(generated.success(), "generate review fixture");
    let image = Arc::new(std::fs::read(&source).expect("image"));
    let _ = std::fs::remove_file(&source);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener");
    let address = listener.local_addr().expect("address");
    let image_route = image.clone();
    let app = axum::Router::new()
        .route(
            "/images/search",
            get(
                move |Query(_query): Query<HashMap<String, String>>| async move {
                    axum::Json(json!({
                        "results": [{
                            "title": "Review candidate",
                            "url": "https://example.invalid/page",
                            "source": "fixture",
                            "properties": {
                                "url": format!("http://127.0.0.1:{}/image.png", address.port())
                            }
                        }]
                    }))
                },
            ),
        )
        .route(
            "/image.png",
            get(move || {
                let image = image_route.clone();
                async move {
                    (
                        [(header::CONTENT_TYPE, "image/png")],
                        image.as_ref().clone(),
                    )
                }
            }),
        );
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let mut settings = ArtworkRemoteSettings {
        providers: vec![("brave".to_owned(), ProviderMode::ReviewRequired)],
        brave_key: Some(ProviderSecret::new("fixture-key")),
        brave_daily_requests: 10,
        allowed_hosts: vec!["127.0.0.1".to_owned()],
        ..ArtworkRemoteSettings::default()
    };
    settings.base_urls.insert(
        "brave".to_owned(),
        format!("http://127.0.0.1:{}/images/search", address.port()),
    );
    let job = JobId::generate();
    let request_id = job.public_id().to_hyphenated();
    let payload = json!({
        "review": true,
        "ownerKind": "release",
        "ownerId": harness.release_id.as_uuid().hyphenated().to_string(),
        "purpose": "front",
    })
    .to_string();
    let worker_now = Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX),
    );
    melodee_api::store::jobs::enqueue_with_argument(
        &harness.db.pool,
        job,
        JobKind::ArtworkSearch,
        0,
        &[ResourceClass::Network],
        worker_now,
        &payload,
    )
    .await
    .expect("enqueue review job");
    let report = melodee_api::jobs_runtime::run_once(
        &harness.db.pool,
        "review-worker",
        &ArtworkSearchHandler::with_settings(settings),
        worker_now,
        30_000,
    )
    .await
    .expect("runner")
    .expect("review job claimed");
    assert_eq!(report.state, "succeeded", "{report:?}");
    let (status, polled) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/artwork-alternatives/{request_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{polled}");
    assert_eq!(polled["status"], "completed");
    assert_eq!(polled["items"].as_array().expect("items").len(), 1);
    let candidate_id = polled["items"][0]["id"].as_str().expect("candidate id");
    let (status, headers, _) = harness
        .call(
            "GET",
            &format!("/api/v1/admin/artwork-alternatives/{candidate_id}/preview"),
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("image/jpeg")
    );
    let (status, _) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/artwork-alternatives/{request_id}"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    harness.cleanup().await;
}

#[tokio::test]
async fn artwork_search_submission_replay_with_idempotency_key_creates_one_batch() {
    let harness = Harness::create("artwork-idempotent", 1, 1).await;
    melodee_api::store::operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-artwork-idempotent",
    )
    .await
    .expect("capability");
    let body = json!({
        "scope": "targets",
        "purpose": "front",
        "targets": [{
            "ownerKind": "release",
            "ownerId": harness.release_id.to_hyphenated(),
            "intent": "fill"
        }]
    });
    let mut batch_ids = Vec::new();
    for _ in 0..2 {
        let (status, _, bytes) = harness
            .call(
                "POST",
                "/api/v1/admin/artwork-searches",
                Some(&harness.token_a),
                Some(body.clone()),
                &[("idempotency-key", "replay-fixture")],
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        let value: Value = serde_json::from_slice(&bytes).expect("batch json");
        batch_ids.push(value["id"].as_str().expect("batch id").to_owned());
    }
    assert_eq!(batch_ids[0], batch_ids[1]);
    let jobs: (i64,) = sqlx::query_as(
        "SELECT count(*) FROM job j JOIN job_argument a ON a.job_id = j.id \
         WHERE j.kind = 'artwork_search' AND a.payload_json LIKE $1",
    )
    .bind(format!("%{}%", batch_ids[0]))
    .fetch_one(&harness.db.pool)
    .await
    .expect("jobs");
    assert_eq!(jobs.0, 1, "a replay must not enqueue a second job");
    let batches: (i64,) =
        sqlx::query_as("SELECT count(*) FROM artwork_search_batch WHERE requested_by = $1")
            .bind(format!("account:{}", harness.account_a.to_hyphenated()))
            .fetch_one(&harness.db.pool)
            .await
            .expect("batches");
    assert_eq!(batches.0, 1, "a replay must not create a second batch");
    sqlx::query("UPDATE job SET state = 'cancelled' WHERE kind = 'artwork_search'")
        .execute(&harness.db.pool)
        .await
        .expect("cancel job");
    let (status, _, bytes) = harness
        .call(
            "POST",
            "/api/v1/admin/artwork-searches",
            Some(&harness.token_a),
            Some(body.clone()),
            &[("idempotency-key", "replay-fixture")],
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let replay: Value = serde_json::from_slice(&bytes).expect("replay batch json");
    assert_eq!(
        replay["id"].as_str(),
        Some(batch_ids[0].as_str()),
        "replay must return the same durable batch"
    );
    assert_eq!(replay["enumerationComplete"], true);
    assert_eq!(replay["lookupsComplete"], false);
    assert_eq!(replay["ownerCounts"][0]["ownerKind"], "release");
    assert_eq!(replay["ownerCounts"][0]["scanned"], 1);
    assert_eq!(replay["ownerCounts"][0]["admitted"], 1);
    assert_eq!(replay["ownerCounts"][0]["remaining"], 1);
    assert_eq!(replay["providerCounts"][0]["provider"], "local");
    assert_eq!(replay["providerCounts"][0]["total"], 1);
    let active_jobs: (i64, i32) = sqlx::query_as(
        "SELECT count(*), COALESCE(max(j.priority), 0)::integer FROM job j \
         JOIN job_argument a ON a.job_id = j.id \
         WHERE j.kind = 'artwork_search' AND j.state IN ('queued', 'running') \
           AND a.payload_json LIKE $1",
    )
    .bind(format!("%{}%", batch_ids[0]))
    .fetch_one(&harness.db.pool)
    .await
    .expect("active replay job");
    assert_eq!(
        active_jobs.0, 1,
        "replay must re-enqueue a missing active job for the durable batch"
    );
    assert_eq!(
        active_jobs.1, 10,
        "interactive artwork work must carry the interactive priority"
    );
    harness.cleanup().await;
}

#[tokio::test]
async fn review_alternative_rejects_owner_purpose_mismatch() {
    let harness = Harness::create("review-pair", 1, 1).await;
    melodee_api::store::operations::grant_capability(
        &harness.db.pool,
        harness.account_a,
        "admin_catalog",
        "test-review-pair",
    )
    .await
    .expect("capability");
    let (status, _, bytes) = harness
        .call(
            "POST",
            "/api/v1/admin/artwork-alternatives",
            Some(&harness.token_a),
            Some(json!({
                "ownerKind": "release",
                "ownerId": harness.release_id.to_hyphenated(),
                "purpose": "artist_logo"
            })),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        text.contains("do not match"),
        "unexpected validation response: {text}"
    );
    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // one explicit seeded-order/cursor binding matrix
async fn seeded_random_tracks_are_deterministic_filter_bound_and_pageable() {
    let harness = Harness::create("seeded-random", 1, 5).await;
    let item_ids = |page: &Value| -> Vec<String> {
        page["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|item| item["id"].as_str().expect("track id").to_owned())
            .collect()
    };

    // The default mode stays one-shot and returns no cursor.
    let (status, unseeded) = harness
        .json(
            "GET",
            "/api/v1/tracks/random?limit=2",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{unseeded}");
    assert_eq!(item_ids(&unseeded).len(), 2);
    assert!(unseeded.get("nextCursor").is_none(), "{unseeded}");

    // The same seed repeats the same first page.
    let seed = "alpha-seed-1";
    let (status, first) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/random?limit=2&seed={seed}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let (status, repeated) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/random?limit=2&seed={seed}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{repeated}");
    assert_eq!(item_ids(&first), item_ids(&repeated));
    let cursor_one = first["nextCursor"]
        .as_str()
        .expect("first seeded cursor")
        .to_owned();

    // Keyset continuations cover the remaining sequence without duplicates.
    let (status, second) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/random?limit=2&seed={seed}&cursor={cursor_one}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{second}");
    assert_eq!(item_ids(&second).len(), 2, "{second}");
    let cursor_two = second["nextCursor"]
        .as_str()
        .expect("second seeded cursor")
        .to_owned();
    let (status, third) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/random?limit=2&seed={seed}&cursor={cursor_two}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{third}");
    assert_eq!(item_ids(&third).len(), 1, "{third}");
    assert!(third.get("nextCursor").is_none(), "{third}");
    let mut combined = item_ids(&first);
    combined.extend(item_ids(&second));
    combined.extend(item_ids(&third));
    assert_eq!(combined.len(), 5);
    let unique: std::collections::HashSet<&str> = combined.iter().map(String::as_str).collect();
    assert_eq!(unique.len(), 5);

    // A single full-page request yields the same deterministic seed order.
    let (status, full) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/random?limit=5&seed={seed}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{full}");
    assert_eq!(item_ids(&full), combined);
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");
    validate_against_published(&document, "/api/v1/tracks/random", "get", 200, &full)
        .expect("published seeded schema");

    // Seeded mode applies the same listener-state filters.
    let first_track = harness.track_ids[0].to_hyphenated();
    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/tracks/{first_track}/favorite"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, filtered) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/random?limit=5&seed={seed}&favoriteOnly=true"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{filtered}");
    assert_eq!(item_ids(&filtered), vec![first_track]);

    // A cursor is bound to the requesting account, seed and normalized filters.
    for (token, uri) in [
        (
            harness.token_a.as_str(),
            format!(
                "/api/v1/tracks/random?limit=2&seed={seed}&excludeDisliked=false&cursor={cursor_one}"
            ),
        ),
        (
            harness.token_a.as_str(),
            format!("/api/v1/tracks/random?limit=2&seed=beta-seed&cursor={cursor_one}"),
        ),
        (
            harness.token_b.as_str(),
            format!("/api/v1/tracks/random?limit=2&seed={seed}&cursor={cursor_one}"),
        ),
        (
            harness.token_a.as_str(),
            format!("/api/v1/tracks/random?limit=2&cursor={cursor_one}"),
        ),
    ] {
        let (status, error) = harness.json("GET", &uri, Some(token), None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}: {error}");
        assert_eq!(error["error"]["code"], "invalid_cursor", "{uri}: {error}");
    }
    let (status, error) = harness
        .json(
            "GET",
            "/api/v1/tracks/random?seed=",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["error"]["code"], "invalid_seed");
    assert_eq!(harness.count("listening_event").await, 0);
    harness.cleanup().await;
}

async fn ingest_random_fixture_release(
    harness: &Harness,
    workspace: &WorkDir,
    freq: &mut u32,
    tag: &str,
    release_title: &str,
    main_artist: &str,
    items: &[(&str, &str)],
) -> Vec<String> {
    let now = Timestamp::from_millis(1_700_000_000_000);
    let tracks: Vec<TrackInput> = items
        .iter()
        .enumerate()
        .map(|(idx, (title, credit_artist))| {
            *freq += 11;
            let position = u16::try_from(idx + 1).expect("position");
            let source = harness
                .space
                .mp3(&format!("{tag}-{position}.mp3"), *freq, 1);
            TrackInput {
                source,
                source_identity: None,
                title: (*title).to_owned(),
                disc: DiscNumber::single(),
                position: TrackNumber::new(position).expect("position"),
                credits: vec![CreditLine {
                    billing: (*credit_artist).to_owned(),
                    role: CreditRole::PrimaryArtist,
                    kind: ArtistKind::Group,
                }],
                is_addition: false,
                display_title: None,
                source_edition: None,
                segment: None,
            }
        })
        .collect();
    let input = ReleaseInput {
        operation: OperationId::generate(),
        generation: SourceGeneration::first(),
        source_namespace: "api-suite".to_owned(),
        title: release_title.to_owned(),
        kind: ReleaseKind::Real,
        classification: if main_artist == "Various Artists" {
            ReleaseClassification::Compilation
        } else {
            ReleaseClassification::Studio
        },
        main_artist: MainArtistInput::Billing {
            name: main_artist.to_owned(),
            kind: ArtistKind::Group,
        },
        year: ReleaseYear::year_only(2024, 2026).expect("year"),
        source_root: tracks
            .first()
            .expect("track")
            .source
            .parent()
            .expect("source parent")
            .to_path_buf(),
        tracks,
    };
    let report = pipeline::ingest_release(
        &harness.db.pool,
        &harness.space.volume,
        harness.space.volume_id,
        harness.space.volume.owner_epoch(),
        &input,
        workspace,
        now,
    )
    .await
    .expect("ingest fixture release");
    report
        .tracks
        .iter()
        .filter_map(|t| t.track.as_ref().map(|tr| tr.public_id.to_hyphenated()))
        .collect()
}

fn assert_declumped_items(items: &[Value], label: &str) {
    let mut prev_artist: Option<&str> = None;
    let mut prev_release: Option<&str> = None;
    for (idx, item) in items.iter().enumerate() {
        let artist_id = item["artistId"].as_str();
        let release_id = item["releaseId"].as_str();
        if let (Some(prev), Some(curr)) = (prev_artist, artist_id) {
            assert_ne!(
                prev, curr,
                "{label}: adjacent same artist at index {idx}: {item}"
            );
        }
        if let (Some(prev), Some(curr)) = (prev_release, release_id) {
            assert_ne!(
                prev, curr,
                "{label}: adjacent same release at index {idx}: {item}"
            );
        }
        prev_artist = artist_id;
        prev_release = release_id;
    }
}

async fn seed_repeated_song_variants(
    harness: &Harness,
    workspace: &WorkDir,
    freq: &mut u32,
) -> (Vec<String>, String) {
    let mut repeated_ids = Vec::new();
    for (idx, (rel, temp_title, final_title)) in [
        ("Studio", "Repeated Anthem", "Repeated Anthem"),
        ("Greatest Hits", "Repeated Anthem Temp 1", "Repeated Anthem"),
        (
            "2011 Remaster",
            "Repeated Anthem Temp 2",
            "Repeated Anthem (2011 Remaster)",
        ),
        (
            "Box Set",
            "Repeated Anthem Temp 3",
            "Repeated Anthem [Remastered]",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let ids = ingest_random_fixture_release(
            harness,
            workspace,
            freq,
            &format!("dedup-{idx}"),
            rel,
            "Dedup Artist",
            &[(temp_title, "Dedup Artist")],
        )
        .await;
        assert_eq!(ids.len(), 1);
        if temp_title != final_title {
            let final_key = melodee_domain::text::search_key(final_title).expect("title_key");
            let id_uuid = sqlx::types::Uuid::parse_str(&ids[0]).expect("uuid");
            sqlx::query("UPDATE track SET title = $1, title_key = $2 WHERE public_id = $3")
                .bind(final_title)
                .bind(final_key.as_str())
                .bind(id_uuid)
                .execute(&harness.db.pool)
                .await
                .expect("update repeated track title");
        }
        repeated_ids.extend(ids);
    }
    assert_eq!(
        repeated_ids
            .iter()
            .cloned()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        4,
        "fixture must create 4 distinct track rows for the repeated song"
    );
    let live_ids = ingest_random_fixture_release(
        harness,
        workspace,
        freq,
        "dedup-live",
        "Live Album",
        "Dedup Artist",
        &[("Repeated Anthem (Live)", "Dedup Artist")],
    )
    .await;
    assert_eq!(live_ids.len(), 1);
    (repeated_ids, live_ids.into_iter().next().expect("live id"))
}

async fn seed_random_declump_catalog(
    harness: &Harness,
    workspace: &WorkDir,
) -> (Vec<String>, String) {
    let mut freq = 520_u32;
    let (repeated_ids, live_id) = seed_repeated_song_variants(harness, workspace, &mut freq).await;

    for a in 1..=4 {
        let artist = format!("Mix Artist {a}");
        for r in 1..=2 {
            let rel = format!("Mix Release {a}-{r}");
            let (t1, t2, t3) = (
                format!("Mix Track {a}-{r}-1"),
                format!("Mix Track {a}-{r}-2"),
                format!("Mix Track {a}-{r}-3"),
            );
            let ids = ingest_random_fixture_release(
                harness,
                workspace,
                &mut freq,
                &format!("a{a}-r{r}"),
                &rel,
                &artist,
                &[(&t1, &artist), (&t2, &artist), (&t3, &artist)],
            )
            .await;
            assert_eq!(ids.len(), 3);
        }
    }

    let va_ids = ingest_random_fixture_release(
        harness,
        workspace,
        &mut freq,
        "va-comp",
        "VA Compilation",
        "Various Artists",
        &[
            ("VA Track 1", "VA Artist 1"),
            ("VA Track 2", "VA Artist 2"),
            ("VA Track 3", "VA Artist 3"),
            ("VA Track 4", "VA Artist 4"),
            ("VA Track 5", "VA Artist 5"),
            ("VA Track 6", "VA Artist 6"),
        ],
    )
    .await;
    assert_eq!(va_ids.len(), 6);
    (repeated_ids, live_id)
}

#[tokio::test]
async fn random_tracks_declump_artists_releases_and_deduplicate_songs() {
    let harness = Harness::create("random-declump", 1, 1).await;
    let workspace = WorkDir::create("random-declump-extra").expect("workspace");
    let (repeated_ids, live_id) = seed_random_declump_catalog(&harness, &workspace).await;

    let seed = "declump-seed-1";
    let mut paged_items: Vec<Value> = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let uri = match &cursor {
            Some(c) => format!("/api/v1/tracks/random?limit=5&seed={seed}&cursor={c}"),
            None => format!("/api/v1/tracks/random?limit=5&seed={seed}"),
        };
        let (status, page) = harness
            .json("GET", &uri, Some(&harness.token_a), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        paged_items.extend(page["items"].as_array().expect("items").iter().cloned());
        cursor = page
            .get("nextCursor")
            .and_then(|v| v.as_str())
            .map(str::to_owned);
        if cursor.is_none() {
            break;
        }
    }

    let (status, full_page) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/random?limit=50&seed={seed}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{full_page}");
    let paged_ids: Vec<&str> = paged_items
        .iter()
        .map(|i| i["id"].as_str().expect("id"))
        .collect();
    let full_ids: Vec<&str> = full_page["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|i| i["id"].as_str().expect("id"))
        .collect();
    assert_eq!(paged_ids, full_ids);
    assert_eq!(paged_ids.len(), 33, "expected 33 deduplicated tracks");
    assert_eq!(
        paged_ids
            .iter()
            .copied()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        33
    );

    let repeated_set: std::collections::HashSet<&str> =
        repeated_ids.iter().map(String::as_str).collect();
    assert_eq!(
        paged_ids
            .iter()
            .filter(|id| repeated_set.contains(**id))
            .count(),
        1,
        "Repeated Anthem must appear exactly once per session"
    );
    assert!(paged_ids.contains(&live_id.as_str()));
    assert_declumped_items(&paged_items, "seeded");

    let (status, unseeded) = harness
        .json(
            "GET",
            "/api/v1/tracks/random?limit=40",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{unseeded}");
    let unseeded_items = unseeded["items"].as_array().expect("items");
    assert_ne!(unseeded_items.len(), 0);
    let unseeded_repeated = unseeded_items
        .iter()
        .filter(|item| repeated_set.contains(item["id"].as_str().expect("id")))
        .count();
    assert!(unseeded_repeated <= 1);
    assert_declumped_items(unseeded_items, "unseeded");

    harness.cleanup().await;
}

#[tokio::test]
async fn seeded_random_tracks_continue_cleanly_past_100_items() {
    let harness = Harness::create("random-over-100", 1, 5).await;
    let workspace = WorkDir::create("random-over-100-extra").expect("workspace");
    let mut freq = 700_u32;

    for a in 0..5 {
        let artist = if a == 0 {
            "Api Artist".to_owned()
        } else {
            format!("Scale Artist {a}")
        };
        let start_rel = if a == 0 { 2 } else { 1 };
        for r in start_rel..=5 {
            let titles: Vec<String> = (1..=5)
                .map(|p| format!("Scale Track {a}-{r}-{p}"))
                .collect();
            let items: Vec<(&str, &str)> = titles
                .iter()
                .map(|title| (title.as_str(), artist.as_str()))
                .collect();
            let ids = ingest_random_fixture_release(
                &harness,
                &workspace,
                &mut freq,
                &format!("s-{a}-{r}"),
                &format!("Scale Release {a}-{r}"),
                &artist,
                &items,
            )
            .await;
            assert_eq!(ids.len(), 5);
        }
    }

    let seed = "over-100-seed";
    let (status, page1) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/random?limit=100&seed={seed}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page1}");
    let items1 = page1["items"].as_array().expect("items1");
    assert_eq!(items1.len(), 100);
    let cursor = page1["nextCursor"].as_str().expect("nextCursor");

    let (status, page2) = harness
        .json(
            "GET",
            &format!("/api/v1/tracks/random?limit=100&seed={seed}&cursor={cursor}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page2}");
    let items2 = page2["items"].as_array().expect("items2");
    assert_eq!(items2.len(), 25);
    assert!(page2.get("nextCursor").is_none(), "{page2}");

    let mut all_items = Vec::with_capacity(125);
    all_items.extend(items1.iter().cloned());
    all_items.extend(items2.iter().cloned());
    let unique_ids: std::collections::HashSet<&str> = all_items
        .iter()
        .map(|item| item["id"].as_str().expect("id"))
        .collect();
    assert_eq!(unique_ids.len(), 125);
    assert_declumped_items(&all_items, "over-100");

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn curation_admin_source_import_curation_and_missing_report_work_end_to_end() {
    use melodee_api::store::operations;

    let harness = Harness::create("curation-admin", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");
    let refresh_schedule =
        melodee_domain::public_id::PublicId::<melodee_domain::public_id::kind::Job>::generate()
            .as_uuid();
    sqlx::query(
        "INSERT INTO job_schedule (public_id, kind, interval_ms, next_run_at, updated_by)          VALUES ($1, 'curation_refresh_check', 3600000, now(), 'test')",
    )
    .bind(refresh_schedule)
    .execute(&harness.db.pool)
    .await
    .expect("insert refresh schedule");
    let (status, source) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-sources",
            Some(&harness.token_a),
            Some(json!({
                "sourceKey": "test-source",
                "displayName": "Test Source",
                "provenanceKind": "editorial",
                "trustedMaxDeltaPct": 10,
                "refreshScheduleId": refresh_schedule.to_string()
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{source}");
    assert_eq!(source["sourceKey"], "test-source");
    assert_eq!(source["refreshScheduleId"], refresh_schedule.to_string());
    let (status, import) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "paste",
                "text": "| Rank | Artist | Release | Year |\n| --- | --- | --- | --- |\n| 1 | North Window | Paper Satellites | 1980 |\n| 2 | The Intervals | Signal Fires | 1980 |\n",
                "metadata": {
                    "sourceKey": "test-source",
                    "sourceName": "Test Source",
                    "curationKey": "test-list",
                    "editionKey": "initial",
                    "title": "Test List",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{import}");
    let import_id = import["id"].as_str().expect("import id");
    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    assert_eq!(applied["unchanged"], false);
    let curation_id = applied["curationId"].as_str().expect("curation id");
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{curation_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["title"], "Test List");
    assert_eq!(detail["entryCount"], 2);
    let (status, page) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{curation_id}/entries?rankLte=10"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["entries"].as_array().expect("entries").len(), 2);
    assert_eq!(page["counts"]["missing"], 2);
    let (status, missing) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/curation-missing?minCurations=1",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{missing}");
    assert_eq!(missing["total"], 2);
    let all_missing = missing["rows"].as_array().expect("missing rows").clone();
    let (status, first_page) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/curation-missing?minCurations=1&limit=1",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{first_page}");
    assert_eq!(first_page["total"], 2);
    let first_rows = first_page["rows"].as_array().expect("first page");
    assert_eq!(first_rows.len(), 1);
    assert_eq!(first_rows[0], all_missing[0]);
    let (status, second_page) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/curation-missing?minCurations=1&limit=1&offset=1",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{second_page}");
    assert_eq!(second_page["total"], 2);
    let second_rows = second_page["rows"].as_array().expect("second page");
    assert_eq!(second_rows.len(), 1);
    assert_eq!(second_rows[0], all_missing[1]);
    let (status, response, body) = harness
        .call(
            "GET",
            "/api/v1/admin/reports/curation-missing?minCurations=1&format=csv&limit=1",
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let text = String::from_utf8(body).expect("csv");
    assert!(
        text.starts_with("Artist,Release,Year,CurationCount\n"),
        "{text}"
    );
    assert!(text.contains("North Window"), "{text}");
    assert!(text.contains("Paper Satellites"), "{text}");
    let _ = response;

    let (status, acclaim) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/acclaim?limit=10",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{acclaim}");
    assert_eq!(acclaim["total"], 2);
    assert_eq!(acclaim["scoreScope"], "global");
    let first = &acclaim["items"][0];
    assert_eq!(first["artist"], "North Window");
    assert_eq!(first["score"], "100.000000");
    let reference_id = first["referenceId"].as_str().expect("acclaim reference");
    let (status, selected) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/reports/acclaim?scoreScope=selected&curationId={curation_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{selected}");
    assert_eq!(selected["items"][0]["score"], "100.000000");
    assert_eq!(selected["items"].as_array().expect("selected").len(), 2);
    let (status, explanation) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/reports/acclaim/{reference_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{explanation}");
    assert_eq!(
        explanation["contributions"]
            .as_array()
            .expect("contributions")
            .len(),
        1
    );
    let (status, cards) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curation-references/{reference_id}/curations"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{cards}");
    assert_eq!(cards["total"], 1);
    assert_eq!(cards["items"][0]["curationId"], curation_id);
    let (status, overview) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/curations/overview",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{overview}");
    assert_eq!(overview["activeCurations"], 1);
    assert_eq!(overview["outstanding"], 2);
    assert_eq!(overview["completedCurations"], 0);
    let (status, completion) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/curations/completion",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{completion}");
    assert_eq!(completion.as_array().expect("completion").len(), 1);
    let (status, appearance) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/curations/appearances",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{appearance}");
    assert_eq!(appearance.as_array().expect("appearance").len(), 2);
    let (status, missing_artists) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/curations/missing-artists",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{missing_artists}");
    assert_eq!(
        missing_artists.as_array().expect("missing artists").len(),
        2
    );
    for path in [
        "/api/v1/admin/reports/curations/by-artist",
        "/api/v1/admin/reports/curations/decade-genre",
        "/api/v1/admin/reports/curations/overlap",
        "/api/v1/admin/reports/curations/sources",
        "/api/v1/admin/reports/curations/progress",
    ] {
        let (status, value) = harness
            .json("GET", path, Some(&harness.token_a), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{path}: {value}");
    }
    let (status, plan) = harness
        .json(
            "POST",
            "/api/v1/admin/reports/curations/acquisition-plan",
            Some(&harness.token_a),
            Some(json!({"budget": 2, "strategy": "highest-acclaim"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{plan}");
    assert_eq!(plan["requirementsSatisfied"], 2);
    assert_eq!(plan["listsCompleted"], 1);
    let (status, view) = harness
        .json(
            "POST",
            "/api/v1/admin/reports/curations/views",
            Some(&harness.token_a),
            Some(json!({
                "name": "top missing",
                "surface": "curation-acclaim",
                "definition": {"limit": 10}
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{view}");
    let view_id = view["id"].as_str().expect("view id");
    let (status, views) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/curations/views",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{views}");
    assert_eq!(views.as_array().expect("views").len(), 1);
    let (status, _) = harness
        .json(
            "DELETE",
            &format!("/api/v1/admin/reports/curations/views/{view_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    for path in [
        "/api/v1/admin/curations/reconcile",
        "/api/v1/admin/curations/recalculate",
    ] {
        let (status, preview) = harness
            .json(
                "POST",
                path,
                Some(&harness.token_a),
                Some(json!({"preview": true})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{path}: {preview}");
        assert_eq!(preview["preview"], true);
    }
    harness.cleanup().await;
}

#[tokio::test]
async fn curation_admin_reads_allow_admin_reports_but_writes_require_admin_catalog() {
    use melodee_api::store::operations;

    let harness = Harness::create("curation-auth", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_b, "admin_reports", "test")
        .await
        .expect("grant admin_reports");
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/admin/curations",
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/curation-missing",
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-sources",
            Some(&harness.token_b),
            Some(json!({
                "sourceKey": "read-only",
                "displayName": "Read Only",
                "provenanceKind": "editorial"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_b),
            Some(json!({"inputKind": "paste", "text": "x"})),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn curation_xlsx_upload_is_parsed_in_memory_and_published() {
    use base64::Engine as _;
    use melodee_api::store::operations;

    let harness = Harness::create("curation-xlsx", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let sheet = workbook.add_worksheet();
    for (column, value) in ["Rank", "Artist", "Release", "Year"].iter().enumerate() {
        sheet
            .write_string(0, u16::try_from(column).expect("column"), *value)
            .expect("header");
    }
    sheet.write_number(1, 0, 1.0).expect("rank");
    sheet.write_string(1, 1, "North Window").expect("artist");
    sheet
        .write_string(1, 2, "Paper Satellites")
        .expect("release");
    sheet.write_number(1, 3, 1980.0).expect("year");
    sheet.write_number(2, 0, 2.0).expect("rank");
    sheet.write_string(2, 1, "The Intervals").expect("artist");
    sheet.write_string(2, 2, "Signal Fires").expect("release");
    sheet.write_number(2, 3, 1980.0).expect("year");
    let bytes = workbook.save_to_buffer().expect("xlsx bytes");
    let (status, import) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "xlsx",
                "fileName": "test.xlsx",
                "fileBase64": base64::engine::general_purpose::STANDARD.encode(bytes),
                "metadata": {
                    "sourceKey": "xlsx-source",
                    "sourceName": "XLSX Source",
                    "curationKey": "xlsx-list",
                    "editionKey": "initial",
                    "title": "XLSX List",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{import}");
    let import_id = import["id"].as_str().expect("import id");
    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    let curation_id = applied["curationId"].as_str().expect("curation id");
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{curation_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["entryCount"], 2);
    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn curation_example_review_csv_and_chronological_html_import_via_http() {
    use melodee_api::store::operations;

    let harness = Harness::create("curation-examples", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");

    let (status, csv_import) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "csv",
                "fileName": "review.csv",
                "text": include_str!("../../design/curations/examples/review.csv"),
                "metadata": {
                    "sourceKey": "examples",
                    "sourceName": "Example Fixtures",
                    "curationKey": "review-csv",
                    "editionKey": "initial",
                    "title": "Review CSV",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{csv_import}");
    let csv_import_id = csv_import["id"].as_str().expect("csv import id");
    let (status, csv_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curation-imports/{csv_import_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{csv_detail}");
    assert!(
        csv_detail["metadata"].get("extensions").is_none(),
        "{csv_detail}"
    );
    let csv_rows = csv_detail["rows"].as_array().expect("csv rows");
    assert_eq!(csv_rows.len(), 3, "{csv_detail}");
    assert_eq!(csv_rows[0]["printedArtist"], "North Window");
    assert_eq!(csv_rows[2]["printedRelease"], "Blue, Again");
    let csv_codes: Vec<&str> = csv_detail["diagnostics"]
        .as_array()
        .expect("csv diagnostics")
        .iter()
        .filter_map(|item| item["code"].as_str())
        .collect();
    assert!(csv_codes.contains(&"missing_artist"), "{csv_codes:?}");
    assert!(csv_codes.contains(&"duplicate_position"), "{csv_codes:?}");
    assert!(csv_codes.contains(&"invalid_rank"), "{csv_codes:?}");

    let (status, html_import) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "html",
                "fileName": "chronological.html",
                "text": include_str!("../../design/curations/examples/chronological.html"),
                "metadata": {
                    "sourceKey": "examples",
                    "sourceName": "Example Fixtures",
                    "curationKey": "chronological-html",
                    "editionKey": "initial",
                    "title": "Albums through time",
                    "classification": "editorial",
                    "ordering": "chronological",
                    "scoringSuggested": false,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{html_import}");
    let html_import_id = html_import["id"].as_str().expect("html import id");
    let (status, html_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curation-imports/{html_import_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{html_detail}");
    assert!(
        html_detail["metadata"].get("extensions").is_none(),
        "{html_detail}"
    );
    let html_rows = html_detail["rows"].as_array().expect("html rows");
    assert_eq!(html_rows.len(), 2, "{html_detail}");
    assert_eq!(html_rows[0]["printedArtist"], "The Beatles");
    assert_eq!(html_rows[0]["printedRelease"], "The White Album");
    assert_eq!(html_rows[0]["printedYear"], 1968);
    assert_eq!(html_rows[0]["tier"], "Top 1000");
    assert_eq!(html_rows[1]["printedArtist"], "September Grid");
    assert_eq!(html_rows[1]["printedRelease"], "Pale Sunset");
    assert_eq!(html_rows[1]["printedYear"], 1979);

    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{html_import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    let curation_id = applied["curationId"].as_str().expect("curation id");
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{curation_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["entryCount"], 2);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn curation_endpoints_match_openapi_response_schemas() {
    use melodee_api::store::operations;

    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");

    let harness = Harness::create("curation-contract", 1, 1).await;
    for capability in ["admin_catalog", "admin_reports"] {
        operations::grant_capability(&harness.db.pool, harness.account_a, capability, "test")
            .await
            .expect("grant capability");
    }

    let mut failures: Vec<String> = Vec::new();
    let mut check = |path: &str, method: &str, status: StatusCode, body: &Value| {
        if status != StatusCode::OK {
            failures.push(format!("{method} {path} returned {status}: {body}"));
            return;
        }
        if let Err(errors) = validate_against_published(&document, path, method, 200, body) {
            failures.push(format!(
                "{method} {path} 200 schema errors: {errors:?}\n{body}"
            ));
        }
    };

    let paste_payload = |curation_key: &str| {
        json!({
            "inputKind": "paste",
            "text": "Rank|Artist|Release|Year\n1|North Window|Paper Satellites|1980\n2|The Intervals|Signal Fires|1980\n",
            "metadata": {
                "sourceKey": "contract-source",
                "sourceName": "Contract Source",
                "curationKey": curation_key,
                "editionKey": "initial",
                "title": "Contract Curation",
                "classification": "editorial",
                "ordering": "ranked",
                "scoringSuggested": true,
                "tags": [],
                "exclusions": []
            }
        })
    };

    let (status, created) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(paste_payload("contract-curation-1")),
        )
        .await;
    check("/api/v1/admin/curation-imports", "post", status, &created);
    let import_id = created["id"].as_str().expect("import id").to_owned();

    let (status, list) = harness
        .json(
            "GET",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            None,
        )
        .await;
    check("/api/v1/admin/curation-imports", "get", status, &list);

    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curation-imports/{import_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    check(
        "/api/v1/admin/curation-imports/{import_id}",
        "get",
        status,
        &detail,
    );

    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    check(
        "/api/v1/admin/curation-imports/{import_id}/apply",
        "post",
        status,
        &applied,
    );
    let curation_id = applied["curationId"]
        .as_str()
        .expect("curation id")
        .to_owned();

    let (status, created_two) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(paste_payload("contract-curation-2")),
        )
        .await;
    check(
        "/api/v1/admin/curation-imports",
        "post",
        status,
        &created_two,
    );
    let cancel_id = created_two["id"].as_str().expect("cancel id").to_owned();

    let (status, cancelled) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{cancel_id}/cancel"),
            Some(&harness.token_a),
            None,
        )
        .await;
    check(
        "/api/v1/admin/curation-imports/{import_id}/cancel",
        "post",
        status,
        &cancelled,
    );

    let (status, curations) = harness
        .json(
            "GET",
            "/api/v1/admin/curations",
            Some(&harness.token_a),
            None,
        )
        .await;
    check("/api/v1/admin/curations", "get", status, &curations);

    let (status, curation_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{curation_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    check(
        "/api/v1/admin/curations/{curation_id}",
        "get",
        status,
        &curation_detail,
    );

    let (status, entries) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{curation_id}/entries"),
            Some(&harness.token_a),
            None,
        )
        .await;
    check(
        "/api/v1/admin/curations/{curation_id}/entries",
        "get",
        status,
        &entries,
    );

    let (status, editions) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{curation_id}/editions"),
            Some(&harness.token_a),
            None,
        )
        .await;
    check(
        "/api/v1/admin/curations/{curation_id}/editions",
        "get",
        status,
        &editions,
    );

    for path in [
        "/api/v1/admin/curation-sources",
        "/api/v1/admin/curation-policies",
        "/api/v1/admin/reports/acclaim",
        "/api/v1/admin/reports/curation-missing",
        "/api/v1/admin/reports/curations/overview",
        "/api/v1/admin/reports/curations/progress",
        "/api/v1/admin/reports/curations/views",
    ] {
        let (status, body) = harness
            .json("GET", path, Some(&harness.token_a), None)
            .await;
        check(path, "get", status, &body);
    }

    harness.cleanup().await;
    assert!(
        failures.is_empty(),
        "Curation OpenAPI schema mismatches:\n{}",
        failures.join("\n---\n")
    );
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn curation_custom_artwork_upload_and_owner_delivery() {
    use melodee_api::store::operations;

    let document: Value = serde_json::from_str(
        &std::fs::read_to_string("openapi/v1/openapi.json").expect("artifact"),
    )
    .expect("artifact JSON");

    let harness = Harness::create("curation-artwork", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");

    let (status, created) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "paste",
                "text": "Rank|Artist|Release|Year\n1|North Window|Paper Satellites|1980\n",
                "metadata": {
                    "sourceKey": "artwork-source",
                    "sourceName": "Artwork Source",
                    "curationKey": "artwork-curation",
                    "editionKey": "initial",
                    "title": "Artwork Curation",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let import_id = created["id"].as_str().expect("import id");
    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    let curation_id = applied["curationId"].as_str().expect("curation id");

    let source = std::env::temp_dir().join(format!(
        "melodee-curation-artwork-{}-{}.png",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    let generated = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=600x600:d=1",
            "-frames:v",
            "1",
        ])
        .arg(&source)
        .status()
        .expect("ffmpeg");
    assert!(generated.success());
    let image = std::fs::read(&source).expect("source");
    let _ = std::fs::remove_file(&source);

    let (status, _, upload_bytes) = harness
        .call_raw(
            "POST",
            &format!("/api/v1/admin/artworks/curation/{curation_id}"),
            Some(&harness.token_a),
            "image/png",
            image,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&upload_bytes)
    );
    let uploaded: Value = serde_json::from_slice(&upload_bytes).expect("upload json");
    validate_against_published(
        &document,
        "/api/v1/admin/artworks/{owner_kind}/{owner_id}",
        "post",
        201,
        &uploaded,
    )
    .expect("curation upload schema");

    let (status, inventory) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/artworks?ownerKind=curation&ownerId={curation_id}&current=primary"
            ),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{inventory}");
    validate_against_published(&document, "/api/v1/admin/artworks", "get", 200, &inventory)
        .expect("curation inventory schema");
    let items = inventory["items"].as_array().expect("items");
    assert_eq!(items.len(), 1, "{inventory}");
    assert_eq!(items[0]["ownerKind"], "curation");
    assert_eq!(items[0]["ownerId"], curation_id);
    assert_eq!(items[0]["current"], true);

    let (status, headers, delivered) = harness
        .call_raw(
            "GET",
            &format!("/api/v1/artworks/curation/{curation_id}"),
            None,
            "application/json",
            Vec::new(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("image/jpeg")
    );
    assert_eq!(&delivered[..2], &[0xFF, 0xD8]);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn curation_json_import_without_outer_metadata_and_invalid_metadata_validation() {
    use melodee_api::store::operations;

    let harness = Harness::create("curation-json-meta", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");

    let (status, bad_ordering) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "csv",
                "text": "Rank,Artist,Release,Year\n1,Opeth,Blackwater Park,2001\n",
                "metadata": {
                    "sourceKey": "bad-source",
                    "sourceName": "Bad Source",
                    "curationKey": "bad-curation",
                    "editionKey": "initial",
                    "title": "Bad Ordering",
                    "classification": "editorial",
                    "ordering": "bogus",
                    "scoringSuggested": false,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad_ordering}");

    let (status, bad_class) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "csv",
                "text": "Rank,Artist,Release,Year\n1,Opeth,Blackwater Park,2001\n",
                "metadata": {
                    "sourceKey": "bad-source",
                    "sourceName": "Bad Source",
                    "curationKey": "bad-curation",
                    "editionKey": "initial",
                    "title": "Bad Class",
                    "classification": "bogus",
                    "ordering": "ranked",
                    "scoringSuggested": false,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad_class}");

    let (status, bad_key) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "csv",
                "text": "Rank,Artist,Release,Year\n1,Opeth,Blackwater Park,2001\n",
                "metadata": {
                    "sourceKey": "bad-source",
                    "sourceName": "Bad Source",
                    "curationKey": "Bad Key!",
                    "editionKey": "initial",
                    "title": "Bad Key",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": false,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad_key}");

    let portable = json!({
        "formatVersion": 1,
        "sourceKey": "prog-archives",
        "sourceName": "Prog Archives",
        "curationKey": "top-prog-albums",
        "editionKey": "2026",
        "title": "Top Prog Albums (All)",
        "classification": "community",
        "ordering": "ranked",
        "scoringSuggested": true,
        "tags": ["prog"],
        "exclusions": [],
        "entries": [
            {
                "position": 1,
                "rank": 1,
                "artist": "Dream Theater",
                "release": "Scenes from a Memory",
                "year": 1999,
                "tier": null,
                "raw": "1,Dream Theater,Scenes from a Memory,1999",
                "musicbrainzReleaseGroupId": null,
                "musicbrainzReleaseId": null,
                "musicbrainzArtistId": null
            }
        ]
    });
    let (status, created) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "json",
                "text": portable.to_string()
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let import_id = created["id"].as_str().expect("import id");
    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    let curation_id = applied["curationId"].as_str().expect("curation id");

    let source = std::env::temp_dir().join(format!(
        "melodee-curation-artwork-{}-{}.webp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    let generated = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=green:s=600x600:d=1",
            "-frames:v",
            "1",
        ])
        .arg(&source)
        .status()
        .expect("ffmpeg");
    assert!(generated.success());
    let webp_image = std::fs::read(&source).expect("webp source");
    let _ = std::fs::remove_file(&source);

    let (status, _, upload_bytes) = harness
        .call_raw(
            "POST",
            &format!("/api/v1/admin/artworks/curation/{curation_id}"),
            Some(&harness.token_a),
            "image/webp",
            webp_image,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&upload_bytes)
    );

    let (status, headers, delivered) = harness
        .call_raw(
            "GET",
            &format!("/api/v1/artworks/curation/{curation_id}"),
            None,
            "application/json",
            Vec::new(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("image/jpeg")
    );
    assert_eq!(&delivered[..2], &[0xFF, 0xD8]);

    harness.cleanup().await;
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
    let artist_public = PublicId::<kind::Artist>::generate().as_uuid();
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
    let release_public = PublicId::<kind::Release>::generate().as_uuid();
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
    let track_public = PublicId::<kind::Track>::generate().as_uuid();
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
    .bind(PublicId::<kind::Membership>::generate().as_uuid())
    .bind(release_id)
    .bind(track_id)
    .execute(pool)
    .await
    .expect("insert available membership");
    release_public
}

async fn merge_curation_reference_title(
    harness: &Harness,
    token: &str,
    source_title: &str,
    target_title: &str,
) -> Option<String> {
    let target_rows = sqlx::query(
        "SELECT public_id::text AS public_id, revision FROM curation_reference \
         WHERE title = $1 AND retired_at IS NULL ORDER BY id",
    )
    .bind(target_title)
    .fetch_all(&harness.db.pool)
    .await
    .expect("target references");
    let first = target_rows.first()?;
    let target_public: String = first.get("public_id");
    let target_revision: i64 = first.get("revision");
    for extra in target_rows.iter().skip(1) {
        let source_public: String = extra.get("public_id");
        let source_revision: i64 = extra.get("revision");
        let (status, body) = harness
            .json(
                "POST",
                &format!("/api/v1/admin/curation-references/{source_public}/merge"),
                Some(token),
                Some(json!({
                    "targetReferenceId": target_public,
                    "sourceRevision": source_revision,
                    "targetRevision": target_revision,
                    "reason": "Fixture identity"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let source_rows = sqlx::query(
        "SELECT public_id::text AS public_id, revision FROM curation_reference \
         WHERE title = $1 AND retired_at IS NULL ORDER BY id",
    )
    .bind(source_title)
    .fetch_all(&harness.db.pool)
    .await
    .expect("source references");
    for source in &source_rows {
        let source_public: String = source.get("public_id");
        let source_revision: i64 = source.get("revision");
        let target_revision: i64 = sqlx::query_scalar(
            "SELECT revision FROM curation_reference WHERE public_id = $1::uuid",
        )
        .bind(&target_public)
        .fetch_one(&harness.db.pool)
        .await
        .expect("target revision");
        let (status, body) = harness
            .json(
                "POST",
                &format!("/api/v1/admin/curation-references/{source_public}/merge"),
                Some(token),
                Some(json!({
                    "targetReferenceId": target_public,
                    "sourceRevision": source_revision,
                    "targetRevision": target_revision,
                    "reason": "Fixture identity"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let _ = source_revision;
    }
    Some(target_public)
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn curation_examples_match_expected_reports_and_wanted_cards() {
    use melodee_api::store::operations;

    let harness = Harness::create("curation-fixtures", 1, 3).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");

    let beatles_release =
        insert_available_curation_release(&harness.db.pool, "The Beatles", "The Beatles", 1968)
            .await;
    for (artist, title, year) in [
        ("September Grid", "Pale Sunset", 1979),
        ("Copper Lake", "Silent Roads", 1980),
        ("Aster Vale", "Northbound", 1980),
        ("Palm Theory", "Equal Light", 1978),
        ("Little Comet", "Short Waves", 1980),
    ] {
        insert_available_curation_release(&harness.db.pool, artist, title, year).await;
    }

    let fixtures = [
        (
            "sales-1980",
            include_str!("../../design/curations/examples/sales-1980.melodee-curation.json"),
        ),
        (
            "editors",
            include_str!("../../design/curations/examples/editors.melodee-curation.json"),
        ),
        (
            "readers",
            include_str!("../../design/curations/examples/readers.melodee-curation.json"),
        ),
        (
            "chronology",
            include_str!("../../design/curations/examples/chronology.melodee-curation.json"),
        ),
    ];
    let mut curation_ids = HashMap::new();
    for (name, fixture) in fixtures {
        let document: Value = serde_json::from_str(fixture).expect("fixture JSON");
        let metadata = json!({
            "sourceKey": document["sourceKey"],
            "sourceName": document["sourceName"],
            "curationKey": document["curationKey"],
            "editionKey": document["editionKey"],
            "title": document["title"],
            "classification": document["classification"],
            "ordering": document["ordering"],
            "scoringSuggested": document["scoringSuggested"],
            "period": document.get("period").cloned().unwrap_or(Value::Null),
            "tags": document.get("tags").cloned().unwrap_or_else(|| json!([])),
            "exclusions": document.get("exclusions").cloned().unwrap_or_else(|| json!([])),
        });
        let (status, created) = harness
            .json(
                "POST",
                "/api/v1/admin/curation-imports",
                Some(&harness.token_a),
                Some(json!({
                    "inputKind": "json",
                    "fileName": format!("{name}.melodee-curation.json"),
                    "text": fixture,
                    "metadata": metadata
                })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{name}: {created}");
        let import_id = created["id"].as_str().expect("import id");
        let (status, applied) = harness
            .json(
                "POST",
                &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
                Some(&harness.token_a),
                Some(json!({"expectedRevision": created["revision"]})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{name}: {applied}");
        curation_ids.insert(
            name,
            applied["curationId"]
                .as_str()
                .expect("curation id")
                .to_owned(),
        );
    }

    // The fixture's deliberate alternate claims are reviewed decisions, never
    // unconditional string merges.
    let beatles_reference = merge_curation_reference_title(
        &harness,
        &harness.token_a,
        "The White Album",
        "The Beatles",
    )
    .await
    .expect("Beatles target");
    let paper_reference = merge_curation_reference_title(
        &harness,
        &harness.token_a,
        "Paper Satellites (Remastered)",
        "Paper Satellites",
    )
    .await
    .expect("Paper Satellites target");

    let (status, _) = harness
        .json(
            "PUT",
            &format!("/api/v1/admin/curation-references/{paper_reference}/preference"),
            Some(&harness.token_a),
            Some(json!({
                "preference": "wanted",
                "reason": "Fixture acquisition target",
                "expectedRevision": 0
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, overview) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/curations/overview",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{overview}");
    assert_eq!(overview["activeCurations"], 4);
    assert_eq!(overview["distinctReleases"], 10);
    assert_eq!(overview["fullySatisfied"], 6);
    assert_eq!(overview["outstanding"], 4);
    assert_eq!(overview["completedCurations"], 1);
    assert_eq!(overview["wanted"], 1);

    let (status, _, bytes) = harness
        .call(
            "GET",
            "/api/v1/admin/reports/curation-missing?minCurations=1&format=csv",
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        String::from_utf8(bytes).expect("missing CSV"),
        include_str!("../../design/curations/examples/expected-missing.csv"),
    );
    let (status, missing) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/curation-missing?minCurations=2",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{missing}");
    assert_eq!(missing["total"], 3);
    assert_eq!(missing["rows"][0]["curationCount"], 3);
    assert_eq!(missing["rows"][0]["occurrences"], 3);
    assert_eq!(
        missing["rows"][0]["editionIds"]
            .as_array()
            .expect("editions")
            .len(),
        3
    );
    assert_eq!(missing["rows"][0]["release"], "Paper Satellites");

    let (status, acclaim) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/acclaim?limit=10",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{acclaim}");
    assert_eq!(acclaim["total"], 10);
    let expected = include_str!("../../design/curations/examples/expected-acclaim.csv");
    let mut reader = Reader::from_reader(expected.as_bytes());
    let mut expected_rows = Vec::new();
    for record in reader.records() {
        let record = record.expect("expected acclaim record");
        expected_rows.push(record);
    }
    let items = acclaim["items"].as_array().expect("acclaim items");
    assert_eq!(items.len(), expected_rows.len());
    for (item, expected) in items.iter().zip(expected_rows.iter()) {
        assert_eq!(
            item["rank"],
            expected
                .get(0)
                .expect("expected rank")
                .parse::<i64>()
                .expect("rank")
        );
        assert_eq!(item["title"], expected.get(2).expect("expected title"));
        assert_eq!(item["score"], expected.get(6).expect("expected score"));
        assert_eq!(
            item["displayScore"],
            expected.get(7).expect("expected display")
        );
    }
    let beatles = items
        .iter()
        .find(|item| item["title"] == "The Beatles")
        .expect("Beatles acclaim");
    assert_eq!(beatles["rank"], 1);
    assert_eq!(beatles["score"], "300.000000");
    assert_eq!(beatles["firstPlaces"], 3);

    let editors = curation_ids["editors"].clone();
    let readers = curation_ids["readers"].clone();
    let (status, selected) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/reports/acclaim?scoreScope=selected&curationId={editors}&curationId={readers}&limit=10"
            ),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{selected}");
    let selected_beatles = selected["items"]
        .as_array()
        .expect("selected items")
        .iter()
        .find(|item| item["title"] == "The Beatles")
        .expect("selected Beatles");
    assert_eq!(selected_beatles["score"], "200.000000");
    let (status, filtered) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/reports/acclaim?scoreScope=global&curationId={editors}&curationId={readers}&limit=10"
            ),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{filtered}");
    let filtered_beatles = filtered["items"]
        .as_array()
        .expect("filtered items")
        .iter()
        .find(|item| item["title"] == "The Beatles")
        .expect("filtered Beatles");
    assert_eq!(filtered_beatles["score"], "300.000000");

    let (status, missing_acclaim) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/acclaim?missing=true&limit=10",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{missing_acclaim}");
    assert_eq!(missing_acclaim["items"][0]["title"], "Paper Satellites");

    let sales = curation_ids["sales-1980"].clone();
    let (status, missing_page) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{sales}/entries?rankLte=10&tab=missing&sort=score"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{missing_page}");
    assert_eq!(missing_page["counts"]["all"], 10);
    assert_eq!(missing_page["counts"]["inLibrary"], 6);
    assert_eq!(missing_page["counts"]["missing"], 4);
    assert_eq!(missing_page["counts"]["wanted"], 1);
    assert_eq!(
        missing_page["entries"]
            .as_array()
            .expect("missing entries")
            .len(),
        4
    );
    let (status, in_library_page) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{sales}/entries?rankLte=10&tab=inLibrary"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{in_library_page}");
    assert_eq!(
        in_library_page["entries"]
            .as_array()
            .expect("in library entries")
            .len(),
        6
    );
    assert!(
        in_library_page["entries"]
            .as_array()
            .expect("in library entries")
            .iter()
            .all(|entry| entry["status"] == "in_library"),
        "{in_library_page}"
    );
    let (status, search_page) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{sales}/entries?rankLte=10&q=Paper&sort=position"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{search_page}");
    assert_eq!(search_page["entries"].as_array().expect("search").len(), 1);
    assert_eq!(search_page["entries"][0]["release"], "Paper Satellites");
    assert_eq!(search_page["entries"][0]["rank"], 2);

    let (status, overlap) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/curations/overlap",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{overlap}");
    let pair = overlap
        .as_array()
        .expect("overlap")
        .iter()
        .find(|row| {
            (row["leftId"] == sales.as_str() && row["rightId"] == curation_ids["readers"].as_str())
                || (row["rightId"] == sales.as_str()
                    && row["leftId"] == curation_ids["readers"].as_str())
        })
        .expect("sales/readers overlap");
    assert_eq!(pair["intersection"], 3);
    assert_eq!(pair["union"], 10);

    let (status, cards) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/releases/{beatles_release}/curations"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{cards}");
    assert_eq!(cards["total"], 4);
    let beatles_reference = cards["items"][0]["referenceId"]
        .as_str()
        .unwrap_or(&beatles_reference);
    let (status, explanation) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/reports/acclaim/{beatles_reference}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{explanation}");
    assert_eq!(explanation["curationCount"], 4);
    assert_eq!(explanation["scoringCount"], 3);
    assert_eq!(explanation["firstPlaces"], 3);
    assert_eq!(explanation["score"], "300.000000");
    assert_eq!(
        explanation["contributions"]
            .as_array()
            .expect("contributions")
            .len(),
        4
    );

    harness.cleanup().await;
}

#[allow(clippy::too_many_lines)] // intentionally one explicit seed transaction for the scale workload
async fn seed_curation_scale(harness: &Harness) {
    let mut conn = harness
        .db
        .pool
        .acquire()
        .await
        .expect("scale seed connection");
    let statements = [
        "INSERT INTO artist (public_id, kind, display_name, name_key) \
         SELECT gen_random_uuid(), 'group', 'Scale Artist ' || g, 'scale-artist-' || g \
         FROM generate_series(1, 50000) g",
        "CREATE TEMP TABLE scale_artists AS \
         SELECT id, row_number() OVER (ORDER BY id) AS n FROM artist",
        "INSERT INTO release (public_id, title, title_key, release_kind, classification, \
                              main_artist_id, original_year, year_precision) \
         SELECT gen_random_uuid(), 'Scale Release ' || g, 'scale-release-' || g, 'real', \
                'studio', a.id, 1980, 'year' \
         FROM generate_series(1, 100000) g \
         JOIN scale_artists a ON a.n = ((g - 1) % 50000) + 1",
        "CREATE TEMP TABLE scale_releases AS \
         SELECT id, row_number() OVER (ORDER BY id) AS n FROM release \
         WHERE title LIKE 'Scale Release %'",
        "INSERT INTO track (public_id, title, title_key) \
         SELECT gen_random_uuid(), 'Scale Track ' || g, 'scale-track-' || g \
         FROM generate_series(1, 550000) g",
        "CREATE TEMP TABLE scale_tracks AS \
         SELECT id, row_number() OVER (ORDER BY id) AS n FROM track \
         WHERE title LIKE 'Scale Track %'",
        "INSERT INTO release_membership (public_id, release_id, track_id, disc_number, position) \
         SELECT gen_random_uuid(), r.id, t.id, 1, ((g - 1) / 100000) + 1 \
         FROM generate_series(1, 550000) g \
         JOIN scale_releases r ON r.n = ((g - 1) % 100000) + 1 \
         JOIN scale_tracks t ON t.n = g",
        "INSERT INTO curation_source (public_id, source_key, display_name, provenance_kind, weight_scaled) \
         SELECT gen_random_uuid(), 'scale-source-' || g, 'Scale Source ' || g, 'editorial', 10000 \
         FROM generate_series(1, 10) g",
        "CREATE TEMP TABLE scale_sources AS \
         SELECT id, row_number() OVER (ORDER BY id) AS n FROM curation_source",
        "INSERT INTO curation (public_id, source_id, curation_key, title, classification, ordering, \
                               state, scoring_enabled, weight_scaled) \
         SELECT gen_random_uuid(), s.id, 'scale-curation-' || g, 'Scale Curation ' || g, \
                'editorial', 'ranked', 'active', true, 10000 \
         FROM generate_series(1, 1000) g \
         JOIN scale_sources s ON s.n = ((g - 1) % 10) + 1",
        "CREATE TEMP TABLE scale_curations AS \
         SELECT id, row_number() OVER (ORDER BY id) AS n FROM curation",
        "INSERT INTO curation_edition (public_id, curation_id, edition_key, content_digest, \
                                       parser_version, entry_count, target_count, published_by) \
         SELECT gen_random_uuid(), c.id, 'scale-edition', 'scale-digest-' || g, 'scale', 500, 500, 'scale' \
         FROM generate_series(1, 1000) g JOIN scale_curations c ON c.n = g",
        "UPDATE curation SET active_edition_id = e.id \
         FROM curation_edition e WHERE e.curation_id = curation.id",
        "CREATE TEMP TABLE scale_editions AS \
         SELECT e.id AS edition_id, e.curation_id, row_number() OVER (ORDER BY e.id) AS n \
         FROM curation_edition e",
        "INSERT INTO curation_reference (public_id, preferred_artist, artist_key, title, title_key, \
                                         canonical_title_key, original_year) \
         SELECT gen_random_uuid(), 'Scale Artist ' || g, 'scale-artist-' || g, \
                'Scale Release ' || g, 'scale-release-' || g, 'scale-release-' || g, 1980 \
         FROM generate_series(0, 99999) g",
        "CREATE TEMP TABLE scale_references AS \
         SELECT id, row_number() OVER (ORDER BY id) - 1 AS n FROM curation_reference",
        "INSERT INTO curation_entry (public_id, edition_id, position, published_rank, \
                                     printed_artist, printed_release, printed_year, raw_excerpt) \
         SELECT gen_random_uuid(), e.edition_id, p, p, 'Scale Artist ' || p, \
                'Scale Release ' || p, 1980, 'Scale evidence ' || p \
         FROM scale_editions e CROSS JOIN generate_series(1, 500) p",
        "CREATE TEMP TABLE scale_entries AS \
         SELECT en.id AS entry_id, en.edition_id, en.position, e.curation_id, e.n AS curation_n \
         FROM curation_entry en JOIN scale_editions e ON e.edition_id = en.edition_id",
        "INSERT INTO curation_entry_target (entry_id, subposition, reference_id, review_state) \
         SELECT se.entry_id, 1, sr.id, 'confirmed' \
         FROM scale_entries se JOIN scale_references sr \
           ON sr.n = CASE WHEN se.position = 1 AND se.curation_n <= 37 THEN 0 \
                          ELSE (((se.curation_n - 1) * 500 + se.position) % 99999) + 1 END",
        "INSERT INTO curation_collection_observation (curation_id, edition_id, reference_id, state) \
         SELECT se.curation_id, se.edition_id, t.reference_id, \
                CASE WHEN (se.entry_id % 10) < 8 THEN 'in_library' ELSE 'missing' END \
         FROM scale_entries se JOIN curation_entry_target t ON t.entry_id = se.entry_id",
        "INSERT INTO curation_missing_summary \
           (reference_id, curation_id, edition_id, occurrences, best_rank) \
         SELECT o.reference_id, o.curation_id, o.edition_id, COUNT(*)::bigint, \
                (SELECT MIN(e.published_rank) FROM curation_entry e \
                 JOIN curation_entry_target t ON t.entry_id = e.id \
                 WHERE e.edition_id = o.edition_id AND t.reference_id = o.reference_id \
                   AND e.excluded_reason IS NULL \
                   AND t.review_state IN ('confirmed', 'auto_linked')) \
         FROM curation_collection_observation o \
         WHERE o.state = 'missing' \
         GROUP BY o.reference_id, o.curation_id, o.edition_id",
        "INSERT INTO curation_score_generation (public_id, status, profile_version, input_version) \
         VALUES (gen_random_uuid(), 'active', 'scale', 'scale')",
        "INSERT INTO curation_contribution (generation_id, curation_id, reference_id, entry_id, \
                                            eligible_rank, edition_target_count, source_id, \
                                            curation_weight_scaled, source_weight_scaled, score_micros, \
                                            inclusion_state) \
         SELECT g.id, se.curation_id, t.reference_id, se.entry_id, se.position, 500, c.source_id, \
                10000, 10000, 1000000, 'scored' \
         FROM scale_entries se \
         JOIN curation_entry_target t ON t.entry_id = se.entry_id \
         JOIN curation c ON c.id = se.curation_id \
         CROSS JOIN curation_score_generation g WHERE g.status = 'active'",
        "INSERT INTO curation_global_summary (generation_id, reference_id, score_micros, rank, \
                                              curation_count, scoring_count, publisher_count, \
                                              first_places, top_ten_count, best_rank) \
         SELECT generation_id, reference_id, sum(score_micros), \
                row_number() OVER (ORDER BY sum(score_micros) DESC, reference_id), \
                count(*), count(*), 1, 0, 0, min(eligible_rank) \
         FROM curation_contribution GROUP BY generation_id, reference_id",
    ];
    for statement in statements {
        sqlx::query(AssertSqlSafe(statement))
            .execute(&mut *conn)
            .await
            .expect(statement);
    }
    sqlx::query(
        "INSERT INTO curation_catalog_link (reference_id, release_id, last_release_public_id, link_origin) \
         SELECT r.id, rel.id, rel.public_id, 'automatic' \
         FROM curation_reference r JOIN scale_references sr ON sr.id = r.id \
         JOIN release rel ON rel.public_id = $1 WHERE sr.n = 0",
    )
    .bind(harness.release_id.as_uuid())
    .execute(&mut *conn)
    .await
    .expect("scale catalog link");
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)] // sample counts are tiny and both the fraction and index are validated test inputs
fn percentile(mut samples: Vec<f64>, fraction: f64) -> f64 {
    samples.sort_by(|left, right| left.partial_cmp(right).expect("finite latency"));
    let index = ((samples.len() - 1) as f64 * fraction).round() as usize;
    samples[index]
}

async fn measure_requests(
    harness: &Harness,
    label: &str,
    path: &str,
    samples: usize,
) -> (f64, f64) {
    let mut timings = Vec::with_capacity(samples);
    for _ in 0..samples {
        let started = std::time::Instant::now();
        let (status, body) = harness
            .json("GET", path, Some(&harness.token_a), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{label}: {body}");
        timings.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    let p50 = percentile(timings.clone(), 0.50);
    let p95 = percentile(timings, 0.95);
    println!("scale {label} samples={samples} p50_ms={p50:.3} p95_ms={p95:.3}");
    (p50, p95)
}

#[tokio::test]
#[ignore = "T20 synthetic scale qualification; run explicitly"]
#[allow(clippy::too_many_lines)]
async fn curation_scale_qualification() {
    use melodee_api::job_handlers::{AutoIngestHandler, LibraryHandlers};
    use melodee_api::store::auto_ingest;
    use melodee_api::store::operations;
    use melodee_domain::jobs::JobKind;

    let harness = Harness::create("curation-scale", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");
    seed_curation_scale(&harness).await;

    let _ = measure_requests(
        &harness,
        "acclaim-global",
        "/api/v1/admin/reports/acclaim?limit=50",
        100,
    )
    .await;
    let _ = measure_requests(
        &harness,
        "missing",
        "/api/v1/admin/reports/curation-missing?format=json&limit=50",
        100,
    )
    .await;
    let first_curation: String =
        sqlx::query_scalar("SELECT public_id::text FROM curation ORDER BY id LIMIT 1")
            .fetch_one(&harness.db.pool)
            .await
            .expect("first scale curation");
    let _ = measure_requests(
        &harness,
        "curation-detail",
        &format!("/api/v1/admin/curations/{first_curation}"),
        100,
    )
    .await;
    let _ = measure_requests(
        &harness,
        "cards-37",
        &format!(
            "/api/v1/admin/releases/{}/curations?limit=1000",
            harness.release_id
        ),
        100,
    )
    .await;
    let selected_curations: Vec<String> =
        sqlx::query_scalar("SELECT public_id::text FROM curation ORDER BY id LIMIT 20")
            .fetch_all(&harness.db.pool)
            .await
            .expect("selected scale curations");
    let mut selected_path = "/api/v1/admin/reports/acclaim?scoreScope=selected&limit=50".to_owned();
    for curation in &selected_curations {
        selected_path.push_str("&curationId=");
        selected_path.push_str(curation);
    }
    let _ = measure_requests(&harness, "selected-20", &selected_path, 100).await;

    for (label, sql) in [
        (
            "acclaim-global",
            "EXPLAIN (ANALYZE, BUFFERS) SELECT r.public_id::text, gs.score_micros, gs.rank \
             FROM curation_global_summary gs JOIN curation_reference r ON r.id = gs.reference_id \
             WHERE gs.generation_id = (SELECT id FROM curation_score_generation WHERE status = 'active') \
             ORDER BY gs.rank ASC NULLS LAST, gs.score_micros DESC, \
                      gs.curation_count DESC, gs.best_rank ASC NULLS LAST, r.public_id LIMIT 50",
        ),
        (
            "missing",
            "EXPLAIN (ANALYZE, BUFFERS) SELECT r.public_id, m.curation_count, m.best_rank \
             FROM (SELECT p.reference_id, sum(p.occurrences)::bigint AS occurrences, \
                          count(DISTINCT p.curation_id)::bigint AS curation_count, \
                          min(p.best_rank) AS best_rank \
                   FROM curation_missing_summary p \
                   JOIN curation c ON c.id = p.curation_id \
                    AND c.active_edition_id = p.edition_id AND c.state = 'active' \
                   GROUP BY p.reference_id) m \
             JOIN curation_reference r ON r.id = m.reference_id \
             ORDER BY m.curation_count DESC, r.preferred_artist, r.title, r.public_id LIMIT 50",
        ),
        (
            "selected-20",
            "EXPLAIN (ANALYZE, BUFFERS) WITH agg AS ( \
                SELECT cc.reference_id, sum(cc.score_micros)::bigint AS score_micros, count(*) AS curation_count \
                FROM curation_contribution cc WHERE cc.generation_id = (SELECT id FROM curation_score_generation WHERE status = 'active') \
                  AND cc.curation_id IN (SELECT id FROM curation ORDER BY id LIMIT 20) \
                GROUP BY cc.reference_id HAVING sum(cc.score_micros) > 0) \
             SELECT reference_id, score_micros, curation_count FROM agg ORDER BY score_micros DESC LIMIT 50",
        ),
    ] {
        let rows = sqlx::query(AssertSqlSafe(sql))
            .fetch_all(&harness.db.pool)
            .await
            .expect(label);
        let lines: Vec<String> = rows
            .iter()
            .map(|row| row.get::<String, _>("QUERY PLAN"))
            .collect();
        println!("scale plan {label}:\n{}", lines.join("\n"));
    }

    let base = std::env::var("MELODEE_TEST_DATABASE_URL").expect("test database URL");
    let (base_without_query, base_query) = base
        .split_once('?')
        .map_or((base.as_str(), ""), |(path, query)| (path, query));
    let base_without_name = base_without_query
        .rsplit_once('/')
        .map_or(base_without_query, |(prefix, _)| prefix);
    let with_database = |database: &str| {
        if base_query.is_empty() {
            format!("{base_without_name}/{database}")
        } else {
            format!("{base_without_name}/{database}?{base_query}")
        }
    };
    let dump_path = std::env::temp_dir().join(format!(
        "melodee-curation-scale-{}.dump",
        std::process::id()
    ));
    let dump_database = harness.db.name.clone();
    let dump_url = with_database(&dump_database);
    let dump_status = Command::new("pg_dump")
        .args(["--format=custom", "--file"])
        .arg(&dump_path)
        .arg(&dump_url)
        .status()
        .expect("pg_dump");
    assert!(dump_status.success(), "pg_dump failed");
    let restore_database = format!(
        "melodee_scale_{}",
        PublicId::<kind::StorageVolume>::generate().to_hyphenated()
    );
    sqlx::query(AssertSqlSafe(format!(
        "CREATE DATABASE \"{restore_database}\""
    )))
    .execute(&harness.db.admin)
    .await
    .expect("create restore database");
    let restore_url = with_database(&restore_database);
    let restore_status = Command::new("pg_restore")
        .args(["--no-owner", "--dbname"])
        .arg(&restore_url)
        .arg(&dump_path)
        .status()
        .expect("pg_restore");
    assert!(restore_status.success(), "pg_restore failed");
    let restore_pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&restore_url)
        .await
        .expect("restore connection");
    let restored_tracks: i64 =
        sqlx::query_scalar("SELECT count(*)::bigint FROM track WHERE title LIKE 'Scale Track %'")
            .fetch_one(&restore_pool)
            .await
            .expect("restored track count");
    assert_eq!(
        restored_tracks, 550_000,
        "restore preserves synthetic Tracks"
    );
    restore_pool.close().await;
    let _ = std::fs::remove_file(&dump_path);
    let _ = sqlx::query(AssertSqlSafe(format!(
        "DROP DATABASE \"{restore_database}\" WITH (FORCE)"
    )))
    .execute(&harness.db.admin)
    .await;

    // Derived-data rebuild: regenerate the active score generation and confirm the
    // maintained missing aggregate is still present/consistent.
    let before: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint FROM curation_global_summary gs \
         JOIN curation_score_generation g ON g.id = gs.generation_id WHERE g.status = 'active'",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("summary before rebuild");
    melodee_api::store::curation_collection::reconcile(&harness.db.pool, "scale-rebuild")
        .await
        .expect("rebuild collection state");
    melodee_api::store::curations::rebuild_scores(&harness.db.pool, "scale-rebuild")
        .await
        .expect("rebuild scores");
    let after: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint FROM curation_global_summary gs \
         JOIN curation_score_generation g ON g.id = gs.generation_id WHERE g.status = 'active'",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("summary after rebuild");
    assert_eq!(before, after, "rebuild preserves the summary population");
    let missing_summary: i64 =
        sqlx::query_scalar("SELECT count(*)::bigint FROM curation_missing_summary")
            .fetch_one(&harness.db.pool)
            .await
            .expect("missing summary after rebuild");
    assert!(
        missing_summary > 0,
        "maintained missing summary survives rebuild"
    );

    // Background ingest burst alongside the scaled read workload. Drop tagged
    // synthetic audio into the watcher's inbound tree, run the auto-ingest job
    // and poll the global Acclaim page while it runs.
    let burst_at = Timestamp::from_millis(1_700_000_120_000);
    auto_ingest::ensure_volume_watchers(&harness.db.pool, burst_at)
        .await
        .expect("seed burst watcher");
    let burst_dir = harness.space.root.join("inbound/incoming/Scale Burst");
    for position in 1..=12_u32 {
        let title = format!("Burst Track {position}");
        let track = format!("{position}/12");
        Space::tagged_mp3(
            &burst_dir,
            &format!("{position:02} - {title}.mp3"),
            300 + position,
            &[
                ("title", title.as_str()),
                ("artist", "Scale Burst Artist"),
                ("album", "Scale Burst Album"),
                ("album_artist", "Scale Burst Artist"),
                ("track", track.as_str()),
                ("date", "1980"),
            ],
        );
    }
    let volume = harness.space.volume.public_id().to_hyphenated();
    let scan_payload = serde_json::json!({
        "action": "autoIngest",
        "volume": &volume,
    })
    .to_string();
    let run_scan = async {
        let mut last = None;
        for at in [burst_at, Timestamp::from_millis(1_700_000_180_000)] {
            let job = melodee_domain::jobs::JobId::generate();
            melodee_api::store::jobs::enqueue_with_argument(
                &harness.db.pool,
                job,
                JobKind::AutoIngest,
                0,
                &[],
                at,
                &scan_payload,
            )
            .await
            .expect("enqueue burst scan");
            let internal: i64 = sqlx::query_scalar("SELECT id FROM job WHERE public_id = $1")
                .bind(job.public_id().as_uuid())
                .fetch_one(&harness.db.pool)
                .await
                .expect("burst job id");
            let schedule_id: i64 = sqlx::query_scalar(
                "SELECT s.id FROM job_schedule s WHERE s.kind = 'auto_ingest' \
                 AND position(concat('\"', $1, '\"') in coalesce(s.payload_json, '')) > 0 \
                 LIMIT 1",
            )
            .bind(&volume)
            .fetch_one(&harness.db.pool)
            .await
            .expect("burst watcher schedule");
            sqlx::query(
                "INSERT INTO job_schedule_occurrence (schedule_id, occurrence_at, job_id) \
                 VALUES ($1, now(), $2)",
            )
            .bind(schedule_id)
            .bind(internal)
            .execute(&harness.db.pool)
            .await
            .expect("burst occurrence");
            let outcome = melodee_api::jobs_runtime::run_once_kind(
                &harness.db.pool,
                "watcher-worker",
                &AutoIngestHandler::new(),
                at,
                60_000,
                JobKind::AutoIngest,
            )
            .await
            .expect("burst scan run")
            .expect("burst scan claimed");
            assert_eq!(outcome.state, "succeeded", "{outcome:?}");
            last = Some(outcome);
        }
        let run_at = Timestamp::from_millis(
            u64::try_from(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .expect("clock")
                    .as_millis(),
            )
            .expect("millis"),
        );
        let ingest = melodee_api::jobs_runtime::run_once_kind(
            &harness.db.pool,
            "ingest-worker",
            &LibraryHandlers::new(),
            run_at,
            120_000,
            JobKind::Ingest,
        )
        .await
        .expect("burst ingest run")
        .expect("burst ingest claimed");
        assert_eq!(ingest.state, "succeeded", "{ingest:?}");
        let reconcile = melodee_api::jobs_runtime::run_once_kind(
            &harness.db.pool,
            "curation-worker",
            &LibraryHandlers::new(),
            run_at,
            60_000,
            JobKind::CurationReconcile,
        )
        .await
        .expect("burst reconcile run");
        if let Some(reconcile) = reconcile {
            assert_eq!(reconcile.state, "succeeded", "{reconcile:?}");
        }
        last.expect("burst scans ran")
    };
    let (scan, _) = tokio::join!(
        run_scan,
        measure_requests(
            &harness,
            "acclaim-global-during-ingest",
            "/api/v1/admin/reports/acclaim?limit=50",
            20,
        )
    );
    assert_eq!(scan.state, "succeeded", "{scan:?}");
    let burst_tracks: i64 =
        sqlx::query_scalar("SELECT count(*)::bigint FROM track WHERE title LIKE 'Burst Track %'")
            .fetch_one(&harness.db.pool)
            .await
            .expect("burst tracks");
    assert_eq!(burst_tracks, 12, "burst ingest created its tracks");
    let scale_tracks: i64 =
        sqlx::query_scalar("SELECT count(*)::bigint FROM track WHERE title LIKE 'Scale Track%'")
            .fetch_one(&harness.db.pool)
            .await
            .expect("scale tracks");
    assert_eq!(
        scale_tracks, 550_000,
        "ingest does not disturb scaled media"
    );
    let pending: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint FROM job WHERE kind = 'auto_ingest' AND state IN ('queued', 'running')",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("pending ingest jobs");
    assert_eq!(pending, 0, "burst ingest leaves no unbounded queued work");

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines, clippy::format_push_string)] // one explicit 100-target fixture through import, preference and report; Markdown rows are built textually
async fn curation_completion_excludes_ignored_references_and_labels_zero_eligible() {
    use melodee_api::store::curation_collection::set_preference;
    use melodee_api::store::operations;

    let harness = Harness::create("curation-completion-adjust", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");
    let (status, source) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-sources",
            Some(&harness.token_a),
            Some(json!({
                "sourceKey": "t14-source",
                "displayName": "T14 Source",
                "provenanceKind": "editorial",
                "trustedMaxDeltaPct": 10
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{source}");

    for index in 0..87 {
        insert_available_curation_release(
            &harness.db.pool,
            &format!("T14 Artist {index}"),
            &format!("T14 Release {index}"),
            1980,
        )
        .await;
    }
    let mut markdown =
        String::from("| Rank | Artist | Release | Year |\n| --- | --- | --- | --- |\n");
    for index in 0..100 {
        markdown.push_str(&format!(
            "| {} | T14 Artist {index} | T14 Release {index} | 1980 |\n",
            index + 1
        ));
    }
    let (status, import) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "paste",
                "text": markdown,
                "metadata": {
                    "sourceKey": "t14-source",
                    "sourceName": "T14 Source",
                    "curationKey": "t14-completion",
                    "editionKey": "initial",
                    "title": "T14 Completion",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{import}");
    let import_id = import["id"].as_str().expect("import id");
    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    let curation_id = applied["curationId"].as_str().expect("curation id");

    let ignored_references: Vec<sqlx::types::Uuid> = sqlx::query_scalar(
        "SELECT r.public_id FROM curation_reference r \
         JOIN curation_entry_target t ON t.reference_id = r.id \
         JOIN curation_entry e ON e.id = t.entry_id \
         JOIN curation_edition ed ON ed.id = e.edition_id \
         JOIN curation c ON c.id = ed.curation_id \
         WHERE c.public_id = $1 AND r.title = ANY($2) \
         ORDER BY r.title",
    )
    .bind(sqlx::types::Uuid::parse_str(curation_id).expect("curation uuid"))
    .bind(
        (87..97)
            .map(|index| format!("T14 Release {index}"))
            .collect::<Vec<_>>(),
    )
    .fetch_all(&harness.db.pool)
    .await
    .expect("ignored references");
    assert_eq!(ignored_references.len(), 10);
    for reference in ignored_references {
        set_preference(
            &harness.db.pool,
            reference,
            "ignored",
            Some("T14 ignored gap"),
            0,
            "test-admin",
        )
        .await
        .expect("ignore reference");
    }

    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{curation_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["targetCount"], 100);
    assert_eq!(detail["inLibrary"], 87);
    assert_eq!(detail["ignored"], 10);
    let (status, completion) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/curations/completion",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{completion}");
    let rows = completion.as_array().expect("completion");
    let row = rows
        .iter()
        .find(|row| row["title"] == "T14 Completion")
        .expect("T14 completion row");
    assert_eq!(row["targets"], 100);
    assert_eq!(row["inLibrary"], 87);
    assert_eq!(row["ignored"], 10);
    assert_eq!(row["actualPercent"], 87.0);
    assert_eq!(row["adjustedPercent"], 96.7);

    let (status, import) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "paste",
                "text": "| Rank | Artist | Release | Year |\n| --- | --- | --- | --- |\n| 1 | T14 Zero Artist | T14 Zero Release | 1980 |\n",
                "metadata": {
                    "sourceKey": "t14-source",
                    "sourceName": "T14 Source",
                    "curationKey": "t14-zero",
                    "editionKey": "initial",
                    "title": "T14 Zero Eligible",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{import}");
    let import_id = import["id"].as_str().expect("zero import id");
    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    let zero_curation_id = applied["curationId"].as_str().expect("zero curation id");
    let zero_reference: sqlx::types::Uuid = sqlx::query_scalar(
        "SELECT r.public_id FROM curation_reference r \
         JOIN curation_entry_target t ON t.reference_id = r.id \
         JOIN curation_entry e ON e.id = t.entry_id \
         JOIN curation_edition ed ON ed.id = e.edition_id \
         JOIN curation c ON c.id = ed.curation_id \
         WHERE c.public_id = $1",
    )
    .bind(sqlx::types::Uuid::parse_str(zero_curation_id).expect("zero curation uuid"))
    .fetch_one(&harness.db.pool)
    .await
    .expect("zero reference");
    set_preference(
        &harness.db.pool,
        zero_reference,
        "ignored",
        Some("T14 zero eligible"),
        0,
        "test-admin",
    )
    .await
    .expect("ignore zero reference");
    let (status, completion) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/curations/completion",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{completion}");
    let zero_row = completion
        .as_array()
        .expect("completion")
        .iter()
        .find(|row| row["title"] == "T14 Zero Eligible")
        .expect("zero completion row");
    assert_eq!(zero_row["targets"], 1);
    assert_eq!(zero_row["ignored"], 1);
    assert_eq!(zero_row["actualPercent"], 0.0);
    assert!(zero_row["adjustedPercent"].is_null());

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit 37-membership Release card expansion fixture
async fn release_curation_cards_expand_from_nine_to_thirty_seven_without_duplicates() {
    use melodee_api::store::operations;

    let harness = Harness::create("curation-cards-37", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");
    let release =
        insert_available_curation_release(&harness.db.pool, "The Beatles", "The Beatles", 1968)
            .await;
    let (status, source) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-sources",
            Some(&harness.token_a),
            Some(json!({
                "sourceKey": "t11-source",
                "displayName": "T11 Source",
                "provenanceKind": "editorial",
                "trustedMaxDeltaPct": 10
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{source}");

    for index in 0..37 {
        let (status, import) = harness
            .json(
                "POST",
                "/api/v1/admin/curation-imports",
                Some(&harness.token_a),
                Some(json!({
                    "inputKind": "paste",
                    "text": "| Rank | Artist | Release | Year |\n| --- | --- | --- | --- |\n| 1 | The Beatles | The Beatles | 1968 |\n",
                    "metadata": {
                        "sourceKey": "t11-source",
                        "sourceName": "T11 Source",
                        "curationKey": format!("t11-list-{index}"),
                        "editionKey": "initial",
                        "title": format!("T11 Curation {index}"),
                        "classification": "editorial",
                        "ordering": "ranked",
                        "scoringSuggested": true,
                        "tags": [],
                        "exclusions": []
                    }
                })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{import}");
        let import_id = import["id"].as_str().expect("import id");
        let (status, applied) = harness
            .json(
                "POST",
                &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
                Some(&harness.token_a),
                Some(json!({"expectedRevision": 1})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{applied}");
    }

    let (status, first_nine) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/releases/{release}/curations"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{first_nine}");
    assert_eq!(first_nine["total"], 37);
    assert_eq!(
        first_nine["items"].as_array().expect("first cards").len(),
        9
    );
    assert_eq!(first_nine["hasMore"], true);
    let (status, all) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/releases/{release}/curations?limit=1000"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{all}");
    assert_eq!(all["total"], 37);
    let cards = all["items"].as_array().expect("all cards");
    assert_eq!(cards.len(), 37);
    let mut ids: Vec<&str> = cards
        .iter()
        .map(|card| card["curationId"].as_str().expect("curation id"))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 37, "one card per active Curation");
    assert!(
        cards
            .iter()
            .all(|card| card["rank"] == 1 && card["releaseId"] == release.to_string()),
        "the ranked source remains attached to the canonical Release"
    );

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // fixture imports plus the explicit tie Curation and boundary assertions
async fn acclaim_boundary_ties_include_the_tied_tenth_and_eleventh_scores() {
    use melodee_api::store::operations;

    let harness = Harness::create("curation-acclaim-tie", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");
    let fixtures = [
        (
            "sales-1980",
            include_str!("../../design/curations/examples/sales-1980.melodee-curation.json"),
        ),
        (
            "editors",
            include_str!("../../design/curations/examples/editors.melodee-curation.json"),
        ),
        (
            "readers",
            include_str!("../../design/curations/examples/readers.melodee-curation.json"),
        ),
        (
            "chronology",
            include_str!("../../design/curations/examples/chronology.melodee-curation.json"),
        ),
    ];
    for (name, fixture) in fixtures {
        let document: Value = serde_json::from_str(fixture).expect("fixture JSON");
        let metadata = json!({
            "sourceKey": document["sourceKey"],
            "sourceName": document["sourceName"],
            "curationKey": document["curationKey"],
            "editionKey": document["editionKey"],
            "title": document["title"],
            "classification": document["classification"],
            "ordering": document["ordering"],
            "scoringSuggested": document["scoringSuggested"],
            "period": document.get("period").cloned().unwrap_or(Value::Null),
            "tags": document.get("tags").cloned().unwrap_or_else(|| json!([])),
            "exclusions": document.get("exclusions").cloned().unwrap_or_else(|| json!([])),
        });
        let (status, created) = harness
            .json(
                "POST",
                "/api/v1/admin/curation-imports",
                Some(&harness.token_a),
                Some(json!({
                    "inputKind": "json",
                    "fileName": format!("{name}.melodee-curation.json"),
                    "text": fixture,
                    "metadata": metadata
                })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{created}");
        let import_id = created["id"].as_str().expect("import id");
        let (status, applied) = harness
            .json(
                "POST",
                &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
                Some(&harness.token_a),
                Some(json!({"expectedRevision": 1})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{applied}");
    }
    merge_curation_reference_title(&harness, &harness.token_a, "The White Album", "The Beatles")
        .await
        .expect("Beatles target");
    merge_curation_reference_title(
        &harness,
        &harness.token_a,
        "Paper Satellites (Remastered)",
        "Paper Satellites",
    )
    .await
    .expect("Paper Satellites target");

    let (status, tie_import) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "paste",
                "text": "| Rank | Artist | Release | Year |\n| --- | --- | --- | --- |\n| 10 | Tie Artist | Tie Release | 1980 |\n",
                "metadata": {
                    "sourceKey": "tie-source",
                    "sourceName": "Tie Source",
                    "curationKey": "tie-list",
                    "editionKey": "initial",
                    "title": "Tie List",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{tie_import}");
    let tie_import_id = tie_import["id"].as_str().expect("tie import id");
    let (status, tie_applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{tie_import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{tie_applied}");
    let tie_curation = tie_applied["curationId"].as_str().expect("tie curation id");
    let (status, tie_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{tie_curation}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{tie_detail}");
    assert_eq!(tie_detail["weight"], "1.0000");

    let (status, limited) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/acclaim?limit=10",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{limited}");
    assert_eq!(limited["total"], 11);
    assert_eq!(
        limited["items"].as_array().expect("limited items").len(),
        10
    );
    let (status, tied) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/acclaim?limit=10&includeBoundaryTies=true",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{tied}");
    assert_eq!(tied["total"], 11);
    assert_eq!(tied["cohortSize"], 11);
    let items = tied["items"].as_array().expect("tied items");
    assert_eq!(items.len(), 11);
    let tenth = &items[9];
    let eleventh = &items[10];
    assert_eq!(tenth["score"], "38.460499");
    assert_eq!(eleventh["score"], "38.460499");
    assert_eq!(tenth["rank"], 10);
    assert_eq!(eleventh["rank"], 10);
    assert_eq!(tenth["title"], "Lumière");
    assert_eq!(eleventh["title"], "Tie Release");

    harness.cleanup().await;
}

#[tokio::test]
async fn curation_missing_csv_neutralizes_formula_cells() {
    use melodee_api::store::operations;

    let harness = Harness::create("curation-csv-formula", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");
    let (status, source) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-sources",
            Some(&harness.token_a),
            Some(json!({
                "sourceKey": "formula-source",
                "displayName": "Formula Source",
                "provenanceKind": "editorial",
                "trustedMaxDeltaPct": 10
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{source}");
    let (status, import) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "paste",
                "text": "| Rank | Artist | Release | Year |\n| --- | --- | --- | --- |\n| 1 | =1+1 | +SUM(A1:A2) | 1980 |\n",
                "metadata": {
                    "sourceKey": "formula-source",
                    "sourceName": "Formula Source",
                    "curationKey": "formula-list",
                    "editionKey": "initial",
                    "title": "Formula List",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{import}");
    let import_id = import["id"].as_str().expect("import id");
    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");

    let (status, headers, body) = harness
        .call(
            "GET",
            "/api/v1/admin/reports/curation-missing?minCurations=1&format=csv",
            Some(&harness.token_a),
            None,
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get("content-type")
            .and_then(|value| value.to_str().ok()),
        Some("text/csv; charset=utf-8")
    );
    let csv = String::from_utf8(body).expect("csv body");
    assert!(
        csv.contains("'=1+1"),
        "formula Artist must be neutralized: {csv}"
    );
    assert!(
        csv.contains("'+SUM(A1:A2)"),
        "formula Release must be neutralized: {csv}"
    );

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines, clippy::format_push_string)] // explicit two-edition fixture and cross-edition page assertions
async fn curation_entries_and_export_stay_on_the_requested_edition_after_activation() {
    use melodee_api::store::operations;

    let harness = Harness::create("curation-edition-paging", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");
    let (status, source) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-sources",
            Some(&harness.token_a),
            Some(json!({
                "sourceKey": "t16-source",
                "displayName": "T16 Source",
                "provenanceKind": "editorial",
                "trustedMaxDeltaPct": 10
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{source}");

    let mut first_edition = None;
    for (edition, rows) in [("one", 3), ("two", 4)] {
        let mut text =
            String::from("| Rank | Artist | Release | Year |\n| --- | --- | --- | --- |\n");
        for index in 0..rows {
            text.push_str(&format!(
                "| {} | T16 Artist | T16 Release {index} | 1980 |\n",
                index + 1
            ));
        }
        let (status, import) = harness
            .json(
                "POST",
                "/api/v1/admin/curation-imports",
                Some(&harness.token_a),
                Some(json!({
                    "inputKind": "paste",
                    "text": text,
                    "metadata": {
                        "sourceKey": "t16-source",
                        "sourceName": "T16 Source",
                        "curationKey": "t16-list",
                        "editionKey": edition,
                        "title": "T16 List",
                        "classification": "editorial",
                        "ordering": "ranked",
                        "scoringSuggested": true,
                        "tags": [],
                        "exclusions": []
                    }
                })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{import}");
        let import_id = import["id"].as_str().expect("import id");
        let (status, applied) = harness
            .json(
                "POST",
                &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
                Some(&harness.token_a),
                Some(json!({"expectedRevision": 1})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{applied}");
        if first_edition.is_none() {
            first_edition = Some(
                applied["editionId"]
                    .as_str()
                    .expect("first edition")
                    .to_owned(),
            );
        }
    }
    let first_edition = first_edition.expect("first edition");
    let curation_id = sqlx::query_scalar::<_, String>(
        "SELECT public_id::text FROM curation WHERE curation_key = 't16-list'",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("curation id");

    let (status, first_page) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/curations/{curation_id}/entries?editionId={first_edition}&limit=2&offset=0"
            ),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{first_page}");
    assert_eq!(first_page["editionId"], first_edition);
    assert_eq!(first_page["total"], 3);
    assert_eq!(
        first_page["entries"].as_array().expect("first page").len(),
        2
    );
    let (status, second_page) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/curations/{curation_id}/entries?editionId={first_edition}&limit=2&offset=2"
            ),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{second_page}");
    assert_eq!(second_page["editionId"], first_edition);
    assert_eq!(
        second_page["entries"]
            .as_array()
            .expect("second page")
            .len(),
        1
    );
    let (status, active_page) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{curation_id}/entries?limit=2"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{active_page}");
    assert_ne!(active_page["editionId"], first_edition);
    assert_eq!(active_page["total"], 4);
    let (status, exported) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{curation_id}/export"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{exported}");
    assert_eq!(exported["editionKey"], "two");
    assert_eq!(
        exported["entries"]
            .as_array()
            .expect("exported entries")
            .len(),
        4
    );

    let (status, unknown) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/curations/{curation_id}/entries?editionId={}",
                melodee_domain::public_id::PublicId::<
                    melodee_domain::public_id::kind::CurationEdition,
                >::generate()
                .as_uuid()
            ),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{unknown}");
    let (status, denied_page) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/curations/{curation_id}/entries?editionId={first_edition}&limit=2"
            ),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied_page}");
    let (status, denied_export) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{curation_id}/export"),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied_export}");
    melodee_api::store::operations::grant_capability(
        &harness.db.pool,
        harness.account_b,
        "admin_reports",
        "test",
    )
    .await
    .expect("grant admin_reports");
    let (status, rerun_page) = harness
        .json(
            "GET",
            &format!(
                "/api/v1/admin/curations/{curation_id}/entries?editionId={first_edition}&limit=2&offset=0"
            ),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rerun_page}");
    assert_eq!(rerun_page, first_page);
    let (status, rerun_export) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{curation_id}/export"),
            Some(&harness.token_b),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rerun_export}");
    assert_eq!(rerun_export, exported);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit edit, stale retry and URL-import cancellation fixture
async fn curation_parallel_edits_cancel_and_retry_conflict_cleanly() {
    use melodee_api::store::operations;

    let harness = Harness::create("curation-t19", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");
    let (status, source) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-sources",
            Some(&harness.token_a),
            Some(json!({
                "sourceKey": "t19-source",
                "displayName": "T19 Source",
                "provenanceKind": "editorial",
                "trustedMaxDeltaPct": 10
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{source}");
    let (status, import) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "paste",
                "text": "| Rank | Artist | Release | Year |\n| --- | --- | --- | --- |\n| 1 | T19 Artist | T19 Release | 1980 |\n",
                "metadata": {
                    "sourceKey": "t19-source",
                    "sourceName": "T19 Source",
                    "curationKey": "t19-list",
                    "editionKey": "initial",
                    "title": "T19 List",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{import}");
    let import_id = import["id"].as_str().expect("import id");
    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    let curation_id = applied["curationId"].as_str().expect("curation id");
    let first_edition = applied["editionId"]
        .as_str()
        .expect("first edition")
        .to_owned();
    let (status, current) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{curation_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{current}");
    let revision = current["revision"].as_i64().expect("curation revision");

    let (status, first_edit) = harness
        .json(
            "PATCH",
            &format!("/api/v1/admin/curations/{curation_id}"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": revision, "title": "T19 edited", "weight": ""})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{first_edit}");
    let (status, stale_edit) = harness
        .json(
            "PATCH",
            &format!("/api/v1/admin/curations/{curation_id}"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": revision, "title": "T19 stale edit"})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{stale_edit}");
    let title: String = sqlx::query_scalar("SELECT title FROM curation WHERE public_id = $1")
        .bind(sqlx::types::Uuid::parse_str(curation_id).expect("curation uuid"))
        .fetch_one(&harness.db.pool)
        .await
        .expect("title");
    assert_eq!(title, "T19 edited");

    let (status, url_import) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "url",
                "url": "https://example.com/t19-list",
                "metadata": {
                    "sourceKey": "t19-source",
                    "sourceName": "T19 Source",
                    "curationKey": "t19-url",
                    "editionKey": "initial",
                    "title": "T19 URL",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{url_import}");
    let url_import_id = url_import["id"].as_str().expect("url import id");
    let (status, cancelled) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{url_import_id}/cancel"),
            Some(&harness.token_a),
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{cancelled}");
    let import_status: String =
        sqlx::query_scalar("SELECT status FROM curation_import_run WHERE public_id = $1")
            .bind(sqlx::types::Uuid::parse_str(url_import_id).expect("import uuid"))
            .fetch_one(&harness.db.pool)
            .await
            .expect("import status");
    assert_eq!(import_status, "cancelled");

    // A second edition arrives and becomes active; then activate the older one.
    let (status, second_import) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "paste",
                "text": "| Rank | Artist | Release | Year |\n| --- | --- | --- | --- |\n| 1 | T19 Artist | T19 Release | 1980 |\n| 2 | T19 Artist | T19 Second | 1981 |\n",
                "metadata": {
                    "sourceKey": "t19-source",
                    "sourceName": "T19 Source",
                    "curationKey": "t19-list",
                    "editionKey": "second",
                    "title": "T19 List",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{second_import}");
    let second_import_id = second_import["id"].as_str().expect("second import id");
    let (status, second_applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{second_import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{second_applied}");
    let second_edition = second_applied["editionId"]
        .as_str()
        .expect("second edition")
        .to_owned();
    let (status, before_activation) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{curation_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{before_activation}");
    assert_eq!(before_activation["activeEditionId"], second_edition);
    let activation_revision = before_activation["revision"]
        .as_i64()
        .expect("activation revision");
    let (status, activation) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curations/{curation_id}/editions/{first_edition}/activate"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": activation_revision})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{activation}");
    let generations_after_activation: i64 =
        sqlx::query_scalar("SELECT count(*)::bigint FROM curation_score_generation")
            .fetch_one(&harness.db.pool)
            .await
            .expect("generation count");
    let (status, replay) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curations/{curation_id}/editions/{first_edition}/activate"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": activation_revision})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{replay}");
    let generations_after_replay: i64 =
        sqlx::query_scalar("SELECT count(*)::bigint FROM curation_score_generation")
            .fetch_one(&harness.db.pool)
            .await
            .expect("generation count after replay");
    assert_eq!(
        generations_after_activation, generations_after_replay,
        "lost-reply replay does not activate twice"
    );
    let (status, after_replay) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{curation_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{after_replay}");
    assert_eq!(after_replay["activeEditionId"], first_edition);

    // A failed score rebuild must leave the prior active generation usable.
    let previous_generation: sqlx::types::Uuid = sqlx::query_scalar(
        "SELECT public_id FROM curation_score_generation \
         WHERE status = 'active' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("prior generation");
    sqlx::query(
        "CREATE OR REPLACE FUNCTION test_fail_curation_generation() RETURNS trigger AS $$ \
         BEGIN RAISE EXCEPTION 'injected curation build failure'; END; $$ LANGUAGE plpgsql",
    )
    .execute(&harness.db.pool)
    .await
    .expect("failure function");
    sqlx::query(
        "CREATE TRIGGER test_fail_curation_generation BEFORE INSERT ON curation_score_generation \
         FOR EACH ROW EXECUTE FUNCTION test_fail_curation_generation()",
    )
    .execute(&harness.db.pool)
    .await
    .expect("failure trigger");
    let failed =
        melodee_api::store::curations::rebuild_scores(&harness.db.pool, "t19-build-failure").await;
    assert!(failed.is_err(), "injected build failure surfaces");
    sqlx::query("DROP TRIGGER test_fail_curation_generation ON curation_score_generation")
        .execute(&harness.db.pool)
        .await
        .expect("drop trigger");
    let surviving_generation: sqlx::types::Uuid = sqlx::query_scalar(
        "SELECT public_id FROM curation_score_generation \
         WHERE status = 'active' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("surviving generation");
    assert_eq!(
        surviving_generation, previous_generation,
        "prior generation survives a failed rebuild"
    );
    let active_generations: i64 = sqlx::query_scalar(
        "SELECT count(*)::bigint FROM curation_score_generation WHERE status = 'active'",
    )
    .fetch_one(&harness.db.pool)
    .await
    .expect("active generations");
    assert_eq!(active_generations, 1);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // two alias candidates through detail, reject and confirm
async fn curation_candidates_require_confirmation_and_rejections_survive() {
    use melodee_api::store::operations;
    use melodee_domain::text::search_key;

    let harness = Harness::create("curation-candidates", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");
    let (status, source) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-sources",
            Some(&harness.token_a),
            Some(json!({
                "sourceKey": "candidate-source",
                "displayName": "Candidate Source",
                "provenanceKind": "editorial",
                "trustedMaxDeltaPct": 10
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{source}");
    let candidate_alias_key = search_key("Candidate Artist").expect("alias key");
    for title in ["Candidate Release", "Candidate Release 2"] {
        let release =
            insert_available_curation_release(&harness.db.pool, "Canonical Artist", title, 1980)
                .await;
        sqlx::query(
            "INSERT INTO artist_alias (artist_id, name, name_key, scope) \
             SELECT a.id, 'Candidate Artist', $2, 'test' \
             FROM release r JOIN artist a ON a.id = r.main_artist_id WHERE r.public_id = $1",
        )
        .bind(release)
        .bind(candidate_alias_key.as_str())
        .execute(&harness.db.pool)
        .await
        .expect("candidate alias");
    }
    let (status, import) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "paste",
                "text": "| Rank | Artist | Release | Year |\n| --- | --- | --- | --- |\n| 1 | Candidate Artist | Candidate Release | 1981 |\n| 2 | Candidate Artist | Candidate Release 2 | 1981 |\n",
                "metadata": {
                    "sourceKey": "candidate-source",
                    "sourceName": "Candidate Source",
                    "curationKey": "candidate-list",
                    "editionKey": "initial",
                    "title": "Candidate List",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{import}");
    let import_id = import["id"].as_str().expect("import id");
    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    let curation_id = applied["curationId"].as_str().expect("curation id");
    let references: Vec<(String, sqlx::types::Uuid)> = sqlx::query_as(
        "SELECT r.title, r.public_id FROM curation_reference r \
         JOIN curation_entry_target t ON t.reference_id = r.id \
         JOIN curation_entry e ON e.id = t.entry_id \
         JOIN curation_edition ed ON ed.id = e.edition_id \
         JOIN curation c ON c.id = ed.curation_id WHERE c.public_id = $1 ORDER BY r.title",
    )
    .bind(sqlx::types::Uuid::parse_str(curation_id).expect("curation uuid"))
    .fetch_all(&harness.db.pool)
    .await
    .expect("references");
    assert_eq!(references.len(), 2);
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curation-references/{}", references[0].1),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    let candidates = detail["candidates"].as_array().expect("candidates");
    assert_eq!(candidates.len(), 1);
    let candidate_id = candidates[0]["releaseId"].as_str().expect("candidate id");
    assert_eq!(candidates[0]["title"], "Candidate Release");
    assert_eq!(candidates[0]["reason"], "artist_alias");

    let (status, rejected) = harness
        .json(
            "POST",
            &format!(
                "/api/v1/admin/curation-references/{}/reject-candidate",
                references[0].1
            ),
            Some(&harness.token_a),
            Some(json!({"candidateId": candidate_id, "reason": "wrong edition"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rejected}");
    let (status, after_reject) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curation-references/{}", references[0].1),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{after_reject}");
    assert_eq!(
        after_reject["candidates"]
            .as_array()
            .expect("candidates")
            .len(),
        0
    );
    let rejected_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM curation_rejected_candidate WHERE candidate_key = $1",
    )
    .bind(candidate_id)
    .fetch_one(&harness.db.pool)
    .await
    .expect("rejection");
    assert_eq!(rejected_count, 1);

    let (status, second_detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curation-references/{}", references[1].1),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{second_detail}");
    let second_candidate = second_detail["candidates"]
        .as_array()
        .expect("second candidates")[0]["releaseId"]
        .as_str()
        .expect("second candidate id")
        .to_owned();
    let (status, confirmed) = harness
        .json(
            "POST",
            &format!(
                "/api/v1/admin/curation-references/{}/confirm-candidate",
                references[1].1
            ),
            Some(&harness.token_a),
            Some(json!({"candidateId": second_candidate})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{confirmed}");
    let (status, linked) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curation-references/{}", references[1].1),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{linked}");
    assert!(linked["releaseId"].is_string());

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // release-alias and artist-relationship candidates in one fixture
async fn curation_candidate_reasons_cover_release_alias_and_artist_relationship() {
    use melodee_api::store::operations;
    use melodee_domain::public_id::{PublicId, kind};
    use melodee_domain::text::search_key;

    let harness = Harness::create("curation-candidate-reasons", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");
    let (status, source) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-sources",
            Some(&harness.token_a),
            Some(json!({
                "sourceKey": "reason-source",
                "displayName": "Reason Source",
                "provenanceKind": "editorial",
                "trustedMaxDeltaPct": 10
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{source}");

    let alias_release = insert_available_curation_release(
        &harness.db.pool,
        "Canonical Artist",
        "Canonical Release",
        1980,
    )
    .await;
    let alias_key = search_key("Alternate Release").expect("alias key");
    sqlx::query(
        "INSERT INTO release_alias (public_id, release_id, name, name_key, scope) \
         SELECT $2, r.id, 'Alternate Release', $3, 'test' FROM release r WHERE r.public_id = $1",
    )
    .bind(alias_release)
    .bind(PublicId::<kind::Release>::generate().as_uuid())
    .bind(alias_key.as_str())
    .execute(&harness.db.pool)
    .await
    .expect("release alias");

    let family_release = insert_available_curation_release(
        &harness.db.pool,
        "Family Artist",
        "Family Release",
        1980,
    )
    .await;
    let band_member = PublicId::<kind::Artist>::generate().as_uuid();
    let band_member_key = search_key("Band Member").expect("member key");
    let band_member_id: i64 = sqlx::query_scalar(
        "INSERT INTO artist (public_id, kind, display_name, name_key) \
         VALUES ($1, 'person', 'Band Member', $2) RETURNING id",
    )
    .bind(band_member)
    .bind(band_member_key.as_str())
    .fetch_one(&harness.db.pool)
    .await
    .expect("band member artist");
    let family_artist_id: i64 =
        sqlx::query_scalar("SELECT main_artist_id FROM release WHERE public_id = $1")
            .bind(family_release)
            .fetch_one(&harness.db.pool)
            .await
            .expect("family artist id");
    sqlx::query(
        "INSERT INTO artist_relationship \
         (public_id, source_artist_id, target_artist_id, relationship_type, verification_status) \
         VALUES ($1, $2, $3, 'member_of', 'verified')",
    )
    .bind(PublicId::<kind::ArtistRelationship>::generate().as_uuid())
    .bind(band_member_id)
    .bind(family_artist_id)
    .execute(&harness.db.pool)
    .await
    .expect("artist relationship");

    let (status, import) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "paste",
                "text": "| Rank | Artist | Release | Year |\n| --- | --- | --- | --- |\n| 1 | Canonical Artist | Alternate Release | 1981 |\n| 2 | Band Member | Family Release | 1980 |\n",
                "metadata": {
                    "sourceKey": "reason-source",
                    "sourceName": "Reason Source",
                    "curationKey": "reason-list",
                    "editionKey": "initial",
                    "title": "Reason List",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{import}");
    let import_id = import["id"].as_str().expect("import id");
    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    let curation_id = applied["curationId"].as_str().expect("curation id");
    let references: Vec<(String, sqlx::types::Uuid)> = sqlx::query_as(
        "SELECT r.title, r.public_id FROM curation_reference r \
         JOIN curation_entry_target t ON t.reference_id = r.id \
         JOIN curation_entry e ON e.id = t.entry_id \
         JOIN curation_edition ed ON ed.id = e.edition_id \
         JOIN curation c ON c.id = ed.curation_id WHERE c.public_id = $1 ORDER BY r.title",
    )
    .bind(sqlx::types::Uuid::parse_str(curation_id).expect("curation uuid"))
    .fetch_all(&harness.db.pool)
    .await
    .expect("references");
    let mut reasons = Vec::new();
    for (_, reference) in references {
        let (status, detail) = harness
            .json(
                "GET",
                &format!("/api/v1/admin/curation-references/{reference}"),
                Some(&harness.token_a),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{detail}");
        assert!(
            detail["releaseId"].is_null(),
            "discovery-only candidates must not auto-link"
        );
        for candidate in detail["candidates"].as_array().expect("candidates") {
            reasons.push(candidate["reason"].as_str().expect("reason").to_owned());
        }
    }
    reasons.sort();
    assert_eq!(reasons, ["artist_relationship", "release_alias"]);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // two equal-title releases through import, auto-match and candidate review
async fn curation_ambiguous_equal_title_releases_do_not_auto_link() {
    use melodee_api::store::operations;

    let harness = Harness::create("curation-ambiguous-title", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");
    let (status, source) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-sources",
            Some(&harness.token_a),
            Some(json!({
                "sourceKey": "ambiguous-source",
                "displayName": "Ambiguous Source",
                "provenanceKind": "editorial",
                "trustedMaxDeltaPct": 10
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{source}");
    insert_available_curation_release(
        &harness.db.pool,
        "Ambiguous Artist",
        "Ambiguous Release",
        1980,
    )
    .await;
    insert_available_curation_release(
        &harness.db.pool,
        "Ambiguous Artist",
        "Ambiguous Release",
        1980,
    )
    .await;
    let (status, import) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "paste",
                "text": "| Rank | Artist | Release | Year |\n| --- | --- | --- | --- |\n| 1 | Ambiguous Artist | Ambiguous Release | 1980 |\n",
                "metadata": {
                    "sourceKey": "ambiguous-source",
                    "sourceName": "Ambiguous Source",
                    "curationKey": "ambiguous-list",
                    "editionKey": "initial",
                    "title": "Ambiguous List",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{import}");
    let import_id = import["id"].as_str().expect("import id");
    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    let curation_id = applied["curationId"].as_str().expect("curation id");
    let reference: sqlx::types::Uuid = sqlx::query_scalar(
        "SELECT r.public_id FROM curation_reference r \
         JOIN curation_entry_target t ON t.reference_id = r.id \
         JOIN curation_entry e ON e.id = t.entry_id \
         JOIN curation_edition ed ON ed.id = e.edition_id \
         JOIN curation c ON c.id = ed.curation_id WHERE c.public_id = $1",
    )
    .bind(sqlx::types::Uuid::parse_str(curation_id).expect("curation uuid"))
    .fetch_one(&harness.db.pool)
    .await
    .expect("reference");
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curation-references/{reference}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert!(
        detail["releaseId"].is_null(),
        "equal-title ambiguity must not auto-link"
    );
    assert_eq!(
        detail["candidates"].as_array().expect("candidates").len(),
        2,
        "both ambiguous Releases must remain reviewable"
    );

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // studio and live equal-title releases through import and candidate review
async fn curation_live_edition_ambiguity_does_not_auto_link() {
    use melodee_api::store::operations;

    let harness = Harness::create("curation-live-ambiguity", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");
    let (status, source) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-sources",
            Some(&harness.token_a),
            Some(json!({
                "sourceKey": "live-source",
                "displayName": "Live Source",
                "provenanceKind": "editorial",
                "trustedMaxDeltaPct": 10
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{source}");
    let studio = insert_available_curation_release(
        &harness.db.pool,
        "Live Ambiguity Artist",
        "Live Ambiguity Release",
        1980,
    )
    .await;
    let live = insert_available_curation_release(
        &harness.db.pool,
        "Live Ambiguity Artist",
        "Live Ambiguity Release",
        1980,
    )
    .await;
    sqlx::query(
        "UPDATE release SET classification = 'live', \
         main_artist_id = (SELECT main_artist_id FROM release WHERE public_id = $1) \
         WHERE public_id = $2",
    )
    .bind(studio)
    .bind(live)
    .execute(&harness.db.pool)
    .await
    .expect("mark live edition");
    let (status, import) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "paste",
                "text": "| Rank | Artist | Release | Year |\n| --- | --- | --- | --- |\n| 1 | Live Ambiguity Artist | Live Ambiguity Release | 1980 |\n",
                "metadata": {
                    "sourceKey": "live-source",
                    "sourceName": "Live Source",
                    "curationKey": "live-list",
                    "editionKey": "initial",
                    "title": "Live List",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{import}");
    let import_id = import["id"].as_str().expect("import id");
    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    let curation_id = applied["curationId"].as_str().expect("curation id");
    let reference: sqlx::types::Uuid = sqlx::query_scalar(
        "SELECT r.public_id FROM curation_reference r \
         JOIN curation_entry_target t ON t.reference_id = r.id \
         JOIN curation_entry e ON e.id = t.entry_id \
         JOIN curation_edition ed ON ed.id = e.edition_id \
         JOIN curation c ON c.id = ed.curation_id WHERE c.public_id = $1",
    )
    .bind(sqlx::types::Uuid::parse_str(curation_id).expect("curation uuid"))
    .fetch_one(&harness.db.pool)
    .await
    .expect("reference");
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curation-references/{reference}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert!(
        detail["releaseId"].is_null(),
        "studio and live releases of the same title/year must not auto-link"
    );
    assert_eq!(
        detail["candidates"].as_array().expect("candidates").len(),
        2
    );

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // two releases sharing one conflicting MusicBrainz release group
async fn curation_conflicting_release_group_ids_do_not_auto_link() {
    use melodee_api::store::operations;

    let harness = Harness::create("curation-group-conflict", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");
    let (status, source) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-sources",
            Some(&harness.token_a),
            Some(json!({
                "sourceKey": "group-source",
                "displayName": "Group Source",
                "provenanceKind": "editorial",
                "trustedMaxDeltaPct": 10
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{source}");
    let group =
        sqlx::types::Uuid::parse_str("8a8a0000-0000-4000-8000-000000000001").expect("group uuid");
    insert_available_curation_release(&harness.db.pool, "Group Artist", "Group Release 1", 1980)
        .await;
    let (status, import) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "json",
                "fileName": "group-list.melodee-curation.json",
                "text": json!({
                    "formatVersion": 1,
                    "sourceKey": "group-source",
                    "sourceName": "Group Source",
                    "curationKey": "group-list",
                    "editionKey": "initial",
                    "title": "Group List",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "entries": [{
                        "position": 1,
                        "rank": 1,
                        "artist": "Group Artist",
                        "release": "Group Release 1",
                        "year": 1980,
                        "tier": null,
                        "raw": "1. Group Artist - Group Release 1",
                        "musicbrainzReleaseGroupId": group.to_string()
                    }]
                }).to_string(),
                "metadata": {
                    "sourceKey": "group-source",
                    "sourceName": "Group Source",
                    "curationKey": "group-list",
                    "editionKey": "initial",
                    "title": "Group List",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{import}");
    let import_id = import["id"].as_str().expect("import id");
    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    let curation_id = applied["curationId"].as_str().expect("curation id");
    let reference: sqlx::types::Uuid = sqlx::query_scalar(
        "SELECT r.public_id FROM curation_reference r \
         JOIN curation_entry_target t ON t.reference_id = r.id \
         JOIN curation_entry e ON e.id = t.entry_id \
         JOIN curation_edition ed ON ed.id = e.edition_id \
         JOIN curation c ON c.id = ed.curation_id WHERE c.public_id = $1",
    )
    .bind(sqlx::types::Uuid::parse_str(curation_id).expect("curation uuid"))
    .fetch_one(&harness.db.pool)
    .await
    .expect("reference");
    sqlx::query("UPDATE curation_reference SET mb_release_group_id = $2 WHERE public_id = $1")
        .bind(reference)
        .bind(group)
        .execute(&harness.db.pool)
        .await
        .expect("reference group");
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curation-references/{reference}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert!(
        detail["releaseId"].is_null(),
        "a conflicting release-group identifier must prevent auto-link"
    );

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // regional-alias auto-link through import and review
async fn curation_regional_release_alias_auto_links_when_unambiguous() {
    use melodee_api::store::operations;
    use melodee_domain::public_id::{PublicId, kind};
    use melodee_domain::text::search_key;

    let harness = Harness::create("curation-regional-alias", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");
    let (status, source) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-sources",
            Some(&harness.token_a),
            Some(json!({
                "sourceKey": "regional-source",
                "displayName": "Regional Source",
                "provenanceKind": "editorial",
                "trustedMaxDeltaPct": 10
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{source}");
    let release = insert_available_curation_release(
        &harness.db.pool,
        "Regional Artist",
        "Original Regional Release",
        1980,
    )
    .await;
    sqlx::query(
        "INSERT INTO release_alias (public_id, release_id, name, name_key, scope) \
         SELECT $2, r.id, 'Regional Edition Title', $3, 'regional' FROM release r WHERE r.public_id = $1",
    )
    .bind(release)
    .bind(PublicId::<kind::Release>::generate().as_uuid())
    .bind(search_key("Regional Edition Title").expect("regional key").as_str())
    .execute(&harness.db.pool)
    .await
    .expect("regional alias");
    let (status, import) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "paste",
                "text": "| Rank | Artist | Release | Year |\n| --- | --- | --- | --- |\n| 1 | Regional Artist | Regional Edition Title | 1980 |\n",
                "metadata": {
                    "sourceKey": "regional-source",
                    "sourceName": "Regional Source",
                    "curationKey": "regional-list",
                    "editionKey": "initial",
                    "title": "Regional List",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{import}");
    let import_id = import["id"].as_str().expect("import id");
    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    let curation_id = applied["curationId"].as_str().expect("curation id");
    let reference: sqlx::types::Uuid = sqlx::query_scalar(
        "SELECT r.public_id FROM curation_reference r \
         JOIN curation_entry_target t ON t.reference_id = r.id \
         JOIN curation_entry e ON e.id = t.entry_id \
         JOIN curation_edition ed ON ed.id = e.edition_id \
         JOIN curation c ON c.id = ed.curation_id WHERE c.public_id = $1",
    )
    .bind(sqlx::types::Uuid::parse_str(curation_id).expect("curation uuid"))
    .fetch_one(&harness.db.pool)
    .await
    .expect("reference");
    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curation-references/{reference}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["releaseId"], release.to_string());
    let candidates = detail["candidates"].as_array().expect("candidates");
    assert_eq!(candidates.len(), 0);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines, clippy::format_push_string)] // explicit seven-status completion fixture
async fn curation_completion_reports_unavailable_unresolved_and_ambiguous() {
    use melodee_api::store::curation_collection::set_preference;
    use melodee_api::store::operations;

    let harness = Harness::create("curation-completion-status", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");
    let (status, source) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-sources",
            Some(&harness.token_a),
            Some(json!({
                "sourceKey": "t14-status-source",
                "displayName": "T14 Status Source",
                "provenanceKind": "editorial",
                "trustedMaxDeltaPct": 10
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{source}");
    let mut markdown =
        String::from("| Rank | Artist | Release | Year |\n| --- | --- | --- | --- |\n");
    for index in 0..7 {
        markdown.push_str(&format!(
            "| {} | T14 Status Artist {index} | T14 Status Release {index} | 1980 |\n",
            index + 1
        ));
    }
    let (status, import) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-imports",
            Some(&harness.token_a),
            Some(json!({
                "inputKind": "paste",
                "text": markdown,
                "metadata": {
                    "sourceKey": "t14-status-source",
                    "sourceName": "T14 Status Source",
                    "curationKey": "t14-status-completion",
                    "editionKey": "initial",
                    "title": "T14 Status Completion",
                    "classification": "editorial",
                    "ordering": "ranked",
                    "scoringSuggested": true,
                    "tags": [],
                    "exclusions": []
                }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{import}");
    let import_id = import["id"].as_str().expect("import id");
    let (status, applied) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    let curation_id = applied["curationId"].as_str().expect("curation id");
    let references: Vec<(i64, sqlx::types::Uuid, String)> = sqlx::query_as(
        "SELECT r.id, r.public_id, r.title FROM curation_reference r \
         JOIN curation_entry_target t ON t.reference_id = r.id \
         JOIN curation_entry e ON e.id = t.entry_id \
         JOIN curation_edition ed ON ed.id = e.edition_id \
         JOIN curation c ON c.id = ed.curation_id \
         WHERE c.public_id = $1 ORDER BY r.title",
    )
    .bind(sqlx::types::Uuid::parse_str(curation_id).expect("curation uuid"))
    .fetch_all(&harness.db.pool)
    .await
    .expect("references");
    assert_eq!(references.len(), 7);
    for (index, state) in [
        "in_library",
        "partial",
        "unavailable",
        "unresolved",
        "ambiguous",
    ]
    .into_iter()
    .enumerate()
    {
        sqlx::query(
            "UPDATE curation_collection_observation SET state = $1 WHERE reference_id = $2",
        )
        .bind(state)
        .bind(references[index].0)
        .execute(&harness.db.pool)
        .await
        .expect("observation state");
    }
    set_preference(
        &harness.db.pool,
        references[6].1,
        "ignored",
        Some("T14 status ignored"),
        0,
        "test-admin",
    )
    .await
    .expect("ignore status reference");

    let (status, detail) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{curation_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["targetCount"], 7);
    assert_eq!(detail["inLibrary"], 1);
    assert_eq!(detail["partial"], 1);
    assert_eq!(detail["missing"], 2);
    assert_eq!(detail["unavailable"], 1);
    assert_eq!(detail["unresolved"], 1);
    assert_eq!(detail["ambiguous"], 1);
    assert_eq!(detail["ignored"], 1);

    let (status, completion) = harness
        .json(
            "GET",
            "/api/v1/admin/reports/curations/completion",
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{completion}");
    let row = completion
        .as_array()
        .expect("completion rows")
        .iter()
        .find(|row| row["id"] == curation_id)
        .expect("completion row");
    assert_eq!(row["targets"], 7);
    assert_eq!(row["inLibrary"], 1);
    assert_eq!(row["partial"], 1);
    assert_eq!(row["missing"], 2);
    assert_eq!(row["unavailable"], 1);
    assert_eq!(row["unresolved"], 1);
    assert_eq!(row["ambiguous"], 1);
    assert_eq!(row["ignored"], 1);
    assert_eq!(row["actualPercent"], 14.3);
    assert_eq!(row["adjustedPercent"], 33.3);

    harness.cleanup().await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // explicit 0/1/9/10 membership and variant matrix
async fn curation_cards_cover_zero_one_nine_ten_and_membership_variants() {
    use melodee_api::store::operations;

    async fn membership_cards(
        harness: &Harness,
        release: &sqlx::types::Uuid,
        include_historical: bool,
    ) -> serde_json::Value {
        let path = if include_historical {
            format!("/api/v1/admin/releases/{release}/curations?limit=1000&includeHistorical=true")
        } else {
            format!("/api/v1/admin/releases/{release}/curations?limit=1000")
        };
        let (status, body) = harness
            .json("GET", &path, Some(&harness.token_a), None)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }

    let harness = Harness::create("curation-cards-matrix", 1, 1).await;
    operations::grant_capability(&harness.db.pool, harness.account_a, "admin_catalog", "test")
        .await
        .expect("grant admin_catalog");

    let release =
        insert_available_curation_release(&harness.db.pool, "The Beatles", "The Beatles", 1968)
            .await;
    let (status, _) = harness
        .json(
            "POST",
            "/api/v1/admin/curation-sources",
            Some(&harness.token_a),
            Some(json!({
                "sourceKey": "t11-matrix-source",
                "displayName": "T11 Matrix Source",
                "provenanceKind": "editorial",
                "trustedMaxDeltaPct": 10
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let empty = membership_cards(&harness, &release, false).await;
    assert_eq!(empty["total"], 0);
    assert_eq!(empty["items"].as_array().expect("empty cards").len(), 0);
    assert_eq!(empty["hasMore"], false);

    let mut curation_ids = Vec::new();
    for index in 0..10 {
        let (status, import) = harness
            .json(
                "POST",
                "/api/v1/admin/curation-imports",
                Some(&harness.token_a),
                Some(json!({
                    "inputKind": "paste",
                    "text": "| Rank | Artist | Release | Year |\n| --- | --- | --- | --- |\n| 1 | The Beatles | The Beatles | 1968 |\n",
                    "metadata": {
                        "sourceKey": "t11-matrix-source",
                        "sourceName": "T11 Matrix Source",
                        "curationKey": format!("t11-matrix-{index}"),
                        "editionKey": "initial",
                        "title": format!("T11 Matrix {index}"),
                        "classification": "editorial",
                        "ordering": "ranked",
                        "scoringSuggested": true,
                        "tags": [],
                        "exclusions": []
                    }
                })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{import}");
        let import_id = import["id"].as_str().expect("import id");
        let (status, applied) = harness
            .json(
                "POST",
                &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
                Some(&harness.token_a),
                Some(json!({"expectedRevision": 1})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{applied}");
        curation_ids.push(
            applied["curationId"]
                .as_str()
                .expect("curation id")
                .to_owned(),
        );
        let cards = membership_cards(&harness, &release, false).await;
        let expected_total = index + 1;
        assert_eq!(cards["total"], expected_total);
        let items = cards["items"].as_array().expect("cards");
        assert_eq!(items.len(), usize::try_from(expected_total).expect("len"));
        assert_eq!(cards["hasMore"], false);
    }
    let (status, ten_first_page) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/releases/{release}/curations"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{ten_first_page}");
    assert_eq!(ten_first_page["total"], 10);
    assert_eq!(
        ten_first_page["items"]
            .as_array()
            .expect("first nine")
            .len(),
        9
    );
    assert_eq!(ten_first_page["hasMore"], true);

    let specials = [
        (
            "t11-tiered",
            true,
            "chronological",
            json!([{
                "position": 1,
                "rank": null,
                "artist": "The Beatles",
                "release": "The Beatles",
                "year": 1968,
                "tier": "Top 1000",
                "raw": "1. The Beatles - The Beatles"
            }]),
        ),
        (
            "t11-tracking",
            false,
            "ranked",
            json!([{
                "position": 1,
                "rank": 1,
                "artist": "The Beatles",
                "release": "The Beatles",
                "year": 1968,
                "tier": null,
                "raw": "1. The Beatles - The Beatles"
            }]),
        ),
    ];
    let mut special_ids = Vec::new();
    for (key, scoring, ordering, entries) in specials {
        let document = json!({
            "formatVersion": 1,
            "sourceKey": "t11-matrix-source",
            "sourceName": "T11 Matrix Source",
            "curationKey": key,
            "editionKey": "initial",
            "title": key,
            "classification": "editorial",
            "ordering": ordering,
            "scoringSuggested": scoring,
            "entries": entries
        });
        let (status, import) = harness
            .json(
                "POST",
                "/api/v1/admin/curation-imports",
                Some(&harness.token_a),
                Some(json!({
                    "inputKind": "json",
                    "fileName": format!("{key}.melodee-curation.json"),
                    "text": document.to_string(),
                    "metadata": {
                        "sourceKey": "t11-matrix-source",
                        "sourceName": "T11 Matrix Source",
                        "curationKey": key,
                        "editionKey": "initial",
                        "title": key,
                        "classification": "editorial",
                        "ordering": ordering,
                        "scoringSuggested": scoring,
                        "tags": [],
                        "exclusions": []
                    }
                })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{import}");
        let import_id = import["id"].as_str().expect("special import id");
        let (_, import_detail) = harness
            .json(
                "GET",
                &format!("/api/v1/admin/curation-imports/{import_id}"),
                Some(&harness.token_a),
                None,
            )
            .await;
        let (status, applied) = harness
            .json(
                "POST",
                &format!("/api/v1/admin/curation-imports/{import_id}/apply"),
                Some(&harness.token_a),
                Some(json!({"expectedRevision": 1})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{import_detail} {applied}");
        special_ids.push((
            key,
            applied["curationId"]
                .as_str()
                .expect("special curation id")
                .to_owned(),
        ));
    }

    let all = membership_cards(&harness, &release, false).await;
    assert_eq!(all["total"], 12);
    let cards = all["items"].as_array().expect("all cards");
    assert_eq!(cards.len(), 12);
    assert_eq!(
        cards.iter().filter(|card| card["rank"] == 1).count(),
        11,
        "tied first-place base memberships plus the tracking-only rank stay separate cards"
    );
    let mut unique: Vec<&str> = cards
        .iter()
        .map(|card| card["curationId"].as_str().expect("curation id"))
        .collect();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), 12, "one card per Curation");
    for (key, curation_id) in &special_ids {
        let matches: Vec<&serde_json::Value> = cards
            .iter()
            .filter(|card| card["curationId"] == curation_id.as_str())
            .collect();
        assert_eq!(matches.len(), 1, "{key} has one card");
        match *key {
            "t11-tiered" => {
                assert!(matches[0]["rank"].is_null());
                assert_eq!(matches[0]["tier"], "Top 1000");
                assert_eq!(matches[0]["historical"], false);
            }
            "t11-tracking" => {
                assert_eq!(matches[0]["scoreMicros"], "0");
                assert_eq!(matches[0]["rank"], 1);
                assert_eq!(matches[0]["historical"], false);
            }
            other => panic!("unexpected special curation {other}"),
        }
    }

    // Archive the tracking-only Curation: it leaves the default page but is still
    // available through the explicit historical option with the historical label.
    let tracking_id = &special_ids
        .iter()
        .find(|(key, _)| *key == "t11-tracking")
        .expect("tracking id")
        .1;
    let (status, tracking) = harness
        .json(
            "GET",
            &format!("/api/v1/admin/curations/{tracking_id}"),
            Some(&harness.token_a),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{tracking}");
    let (status, archived) = harness
        .json(
            "POST",
            &format!("/api/v1/admin/curations/{tracking_id}/archive"),
            Some(&harness.token_a),
            Some(json!({"expectedRevision": tracking["revision"]})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{archived}");
    let active = membership_cards(&harness, &release, false).await;
    assert_eq!(active["total"], 11);
    assert!(
        active["items"]
            .as_array()
            .expect("active cards")
            .iter()
            .all(|card| card["historical"] == false)
    );
    let historical = membership_cards(&harness, &release, true).await;
    assert_eq!(historical["total"], 12);
    let archived_card = historical["items"]
        .as_array()
        .expect("historical cards")
        .iter()
        .find(|card| card["curationId"] == tracking_id.as_str())
        .expect("archived card");
    assert_eq!(archived_card["historical"], true);

    harness.cleanup().await;
}
