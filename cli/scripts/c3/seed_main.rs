use std::path::{Path, PathBuf};
use std::process::Command;

use melodee_api::auth::{AccountId, durable};
use melodee_api::ingest::pipeline::{
    self, CreditLine, MainArtistInput, ReleaseInput, TrackInput,
};
use melodee_api::media::WorkDir;
use melodee_api::storage::{Volume, VolumeStatus};
use melodee_api::store::catalog::{self, NewMediaAsset};
use melodee_api::store::reporting::RecordOutcome;
use melodee_api::store::storage::{
    self as storage_store, LocationState, NewLocation, NewVolume,
};
use melodee_api::store::Database;
use melodee_domain::artist::ArtistKind;
use melodee_domain::credit::CreditRole;
use melodee_domain::membership::{DiscNumber, TrackNumber};
use melodee_domain::public_id::{kind, PublicId};
use melodee_domain::release::{ReleaseClassification, ReleaseKind, ReleaseYear};
use melodee_domain::reporting::{OperationId, SourceGeneration, Timestamp};
use serde_json::{Value, json};

const NOW: u64 = 1_700_000_000_000;
const TITLES: [&str; 10] = [
    "Opening \"Quote\"",
    "Ampersand & Friends",
    "Backslash \\ Path",
    "Reserved ?#/%",
    "Étoile",
    "夜の道",
    "Emoji 🎵",
    "Apostrophe's Song",
    "Brackets [x]",
    "Final Track",
];

fn year(value: u16) -> ReleaseYear {
    ReleaseYear::year_only(value, 2026).expect("year")
}

fn tone(path: &Path, frequency: u32) {
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            &format!("sine=frequency={frequency}:duration=35:sample_rate=44100"),
            "-ac",
            "2",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "192k",
            path.to_str().unwrap(),
        ])
        .status()
        .expect("ffmpeg");
    assert!(status.success(), "ffmpeg failed for {}", path.display());
}

fn track(source: &Path, title: &str, number: u16, artists: &[&str], addition: bool) -> TrackInput {
    TrackInput {
        source: source.to_path_buf(),
        source_identity: None,
        title: title.to_owned(),
        disc: DiscNumber::single(),
        position: TrackNumber::new(number).expect("position"),
        credits: artists
            .iter()
            .map(|name| CreditLine {
                billing: (*name).to_owned(),
                role: CreditRole::PrimaryArtist,
                kind: ArtistKind::Group,
            })
            .collect(),
        is_addition: addition,
        display_title: None,
        source_edition: None,
    }
}

fn release(
    title: &str,
    kind: ReleaseKind,
    classification: ReleaseClassification,
    artist: MainArtistInput,
    release_year: u16,
    tracks: Vec<TrackInput>,
) -> ReleaseInput {
    ReleaseInput {
        operation: OperationId::generate(),
        generation: SourceGeneration::first(),
        source_namespace: "c3-flagship".to_owned(),
        title: title.to_owned(),
        kind,
        classification,
        main_artist: artist,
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

fn read_manifest(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).expect("manifest")).expect("manifest JSON")
}

fn volume_from(manifest: &Value) -> (Volume, i64) {
    let root = manifest["volume_root"].as_str().expect("root");
    let public_id: uuid::Uuid = manifest["volume_public_id"]
        .as_str()
        .expect("public id")
        .parse()
        .expect("uuid");
    let volume = Volume::open(
        root,
        PublicId::<kind::StorageVolume>::from_uuid(public_id),
        1,
        VolumeStatus::Active,
    )
    .expect("open volume");
    (volume, manifest["volume_id"].as_i64().expect("volume id"))
}

fn effects(report: &pipeline::ReleaseReport) -> Value {
    json!({
        "tracks_created": report.effects.tracks_created,
        "tracks_reused": report.effects.tracks_reused,
        "assets_created": report.effects.assets_created,
        "assets_reused": report.effects.assets_reused,
        "memberships_added": report.effects.memberships_added,
        "releases_created": report.effects.releases_created,
        "artists_created": report.effects.artists_created,
        "terminal": format!("{:?}", report.outcome.terminal),
        "elapsed_ms": report.elapsed_ms
    })
}

async fn stage1(root: &Path, manifest_path: &Path) {
    let url = std::env::var("MELODEE_DATABASE_URL").expect("database URL");
    let db = Database::connect(&url).await.expect("connect");
    db.apply_migrations().await.expect("migrations");
    let sources = root.join("sources");
    std::fs::create_dir_all(&sources).expect("sources");
    let public_id = PublicId::<kind::StorageVolume>::generate();
    let volume = Volume::initialise(root, public_id).expect("volume");
    let volume_id = match storage_store::register_volume(
        &db.pool(),
        &NewVolume {
            public_id,
            name: "c3-flagship",
            kind: "local",
            mount_path: root.to_str().expect("root"),
            identity_marker: ".melodee-volume",
            filesystem_device: None,
        },
    )
    .await
    .expect("register volume")
    {
        RecordOutcome::Recorded(id) | RecordOutcome::AlreadyRecorded(id) => id,
    };
    let mut files = Vec::new();
    for (index, title) in TITLES.iter().enumerate() {
        let path = sources.join(format!("{index:02}.mp3"));
        tone(&path, 300 + u32::try_from(index).unwrap() * 37);
        files.push((title.to_string(), path));
    }
    let input = release(
        "Synthetic Album — Déjà vu",
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: "Example Ensemble & Friends".to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        files
            .iter()
            .enumerate()
            .map(|(index, (title, path))| {
                track(
                    path,
                    title,
                    u16::try_from(index + 1).unwrap(),
                    &["Example Ensemble & Friends"],
                    false,
                )
            })
            .collect(),
    );
    let workspace = WorkDir::create("c3-stage1").expect("workspace");
    let report = pipeline::ingest_release(
        &db.pool(),
        &volume,
        volume_id,
        volume.owner_epoch(),
        &input,
        &workspace,
        Timestamp::from_millis(NOW),
    )
    .await
    .expect("ingest original");
    let release_id = report.release.as_ref().expect("release").public_id.to_hyphenated();
    let tracks: Vec<Value> = report
        .tracks
        .iter()
        .map(|track| {
            json!({
                "id": track.track.as_ref().expect("track").public_id.to_hyphenated(),
                "title": track.title,
                "position": u16::from(track.position.get()),
                "asset_digest": track.digest,
                "action": format!("{:?}", track.action)
            })
        })
        .collect();
    let manifest = json!({
        "stage": 1,
        "volume_root": root.to_str().expect("root"),
        "volume_public_id": public_id.to_hyphenated(),
        "volume_id": volume_id,
        "release": {"id": release_id, "title": "Synthetic Album — Déjà vu"},
        "artist": "Example Ensemble & Friends",
        "tracks": tracks,
        "sources": files.iter().map(|(title, path)| json!({"title": title, "path": path})).collect::<Vec<_>>(),
        "effects": effects(&report)
    });
    std::fs::write(manifest_path, serde_json::to_vec_pretty(&manifest).unwrap()).expect("write manifest");
    println!("{}", serde_json::to_string(&manifest).unwrap());
}

async fn stage2(root: &Path, input_manifest: &Path, output_manifest: &Path) {
    let first = read_manifest(input_manifest);
    let url = std::env::var("MELODEE_DATABASE_URL").expect("database URL");
    let db = Database::connect(&url).await.expect("connect");
    let (volume, volume_id) = volume_from(&first);
    let workspace = WorkDir::create("c3-stage2").expect("workspace");
    let sources: Vec<(String, PathBuf)> = first["sources"]
        .as_array()
        .expect("sources")
        .iter()
        .map(|entry| {
            (
                entry["title"].as_str().expect("title").to_owned(),
                PathBuf::from(entry["path"].as_str().expect("path")),
            )
        })
        .collect();
    let release_title = "Synthetic Album — Déjà vu";
    let artist = "Example Ensemble & Friends";
    let mut reissue_tracks: Vec<TrackInput> = sources
        .iter()
        .enumerate()
        .map(|(index, (title, path))| {
            track(
                path,
                title,
                u16::try_from(index + 1).unwrap(),
                &[artist],
                false,
            )
        })
        .collect();
    let delta = root.join("sources").join("delta");
    std::fs::create_dir_all(&delta).expect("delta sources");
    let delta_titles = ["Delta One", "Delta Two", "Delta Three"];
    for (offset, title) in delta_titles.iter().enumerate() {
        let path = delta.join(format!("{offset}.mp3"));
        tone(&path, 900 + u32::try_from(offset).unwrap() * 41);
        reissue_tracks.push(track(
            &path,
            title,
            u16::try_from(sources.len() + offset + 1).unwrap(),
            &[artist],
            true,
        ));
    }
    let reissue = release(
        release_title,
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: artist.to_owned(),
            kind: ArtistKind::Group,
        },
        2010,
        reissue_tracks,
    );
    let reissue_report = pipeline::ingest_release(
        &db.pool(),
        &volume,
        volume_id,
        volume.owner_epoch(),
        &reissue,
        &workspace,
        Timestamp::from_millis(NOW + 1_000),
    )
    .await
    .expect("ingest reissue");
    let reissue_release = reissue_report.release.as_ref().expect("reissue").public_id.to_hyphenated();
    let reissue_track_ids: Vec<String> = reissue_report
        .tracks
        .iter()
        .map(|track| track.track.as_ref().expect("track").public_id.to_hyphenated())
        .collect();
    let first_internal = reissue_report.tracks[0].track.as_ref().expect("track").id;
    let before_digest = first["tracks"][0]["asset_digest"].as_str().unwrap_or("").to_owned();

    // Duplicate ingestion of the original source: equivalent reuse, no new identity.
    let duplicate = release(
        release_title,
        ReleaseKind::Real,
        ReleaseClassification::Studio,
        MainArtistInput::Billing {
            name: artist.to_owned(),
            kind: ArtistKind::Group,
        },
        2001,
        sources
            .iter()
            .enumerate()
            .map(|(index, (title, path))| {
                track(
                    path,
                    title,
                    u16::try_from(index + 1).unwrap(),
                    &[artist],
                    false,
                )
            })
            .collect(),
    );
    let duplicate_report = pipeline::ingest_release(
        &db.pool(),
        &volume,
        volume_id,
        volume.owner_epoch(),
        &duplicate,
        &workspace,
        Timestamp::from_millis(NOW + 2_000),
    )
    .await
    .expect("duplicate ingest");

    // Virtual Release: all canonical Tracks plus two exclusive studio Tracks.
    let exclusive_dir = root.join("sources").join("exclusive");
    std::fs::create_dir_all(&exclusive_dir).expect("exclusive sources");
    let mut virtual_tracks: Vec<TrackInput> = sources
        .iter()
        .enumerate()
        .map(|(index, (title, path))| {
            track(
                path,
                title,
                u16::try_from(index + 1).unwrap(),
                &[artist],
                false,
            )
        })
        .collect();
    for (offset, title) in ["Exclusive One", "Exclusive Two"].iter().enumerate() {
        let path = exclusive_dir.join(format!("{offset}.mp3"));
        tone(&path, 1200 + u32::try_from(offset).unwrap() * 53);
        virtual_tracks.push(track(
            &path,
            title,
            u16::try_from(sources.len() + 3 + offset + 1).unwrap(),
            &["Other Artist"],
            false,
        ));
    }
    let virtual_release = release(
        "Synthetic Anthology",
        ReleaseKind::Virtual,
        ReleaseClassification::Compilation,
        MainArtistInput::VariousArtists,
        2005,
        virtual_tracks,
    );
    let virtual_report = pipeline::ingest_release(
        &db.pool(),
        &volume,
        volume_id,
        volume.owner_epoch(),
        &virtual_release,
        &workspace,
        Timestamp::from_millis(NOW + 3_000),
    )
    .await
    .expect("virtual release");
    let virtual_id = virtual_report.release.as_ref().expect("virtual").public_id.to_hyphenated();
    let virtual_track_ids: Vec<String> = virtual_report
        .tracks
        .iter()
        .map(|track| track.track.as_ref().expect("track").public_id.to_hyphenated())
        .collect();

    // Accepted preferred-media switch: new asset for the first Track, no new
    // Track identity and no automatic upgrade policy.
    let digest = format!("c3{}", "ab".repeat(31));
    let asset = catalog::create_media_asset(
        &db.pool(),
        &NewMediaAsset {
            track_id: first_internal,
            digest_algorithm: "sha256",
            content_digest: &digest,
            byte_size: 1_100_000,
            media_format: "mp3",
            sample_rate_hz: Some(48_000),
            channel_count: Some(2),
            duration_ms: Some(1_000),
        },
    )
    .await
    .expect("preferred asset");
    storage_store::record_location(
        &db.pool(),
        &NewLocation {
            asset,
            volume_id,
            relative_path: "objects/sha256/c3/preferred.mp3",
            byte_size: 1_100_000,
            generation: 1,
            owner_epoch: i64::try_from(volume.owner_epoch()).unwrap(),
        },
    )
    .await
    .expect("preferred location");
    for (from, to) in [
        (LocationState::Staged, LocationState::Published),
        (LocationState::Published, LocationState::Verified),
    ] {
        storage_store::advance_location(
            &db.pool(),
            asset,
            1,
            from,
            to,
            Timestamp::from_millis(NOW + 4_000),
        )
        .await
        .expect("advance preferred location");
    }
    catalog::set_preferred_asset(&db.pool(), first_internal, asset)
        .await
        .expect("set preferred");

    let manifest = json!({
        "stage": 2,
        "release_id": reissue_release,
        "tracks": reissue_track_ids,
        "delta_count": delta_titles.len(),
        "original_track_count": sources.len(),
        "virtual_release_id": virtual_id,
        "virtual_track_ids": virtual_track_ids,
        "preferred": {
            "track_id": first["tracks"][0]["id"],
            "before_digest": before_digest,
            "after_digest": digest
        },
        "reissue_effects": effects(&reissue_report),
        "duplicate_effects": effects(&duplicate_report),
        "virtual_effects": effects(&virtual_report),
        "duplicate_actions": duplicate_report.tracks.iter().map(|track| format!("{:?}", track.action)).collect::<Vec<_>>()
    });
    std::fs::write(output_manifest, serde_json::to_vec_pretty(&manifest).unwrap()).expect("write manifest");
    println!("{}", serde_json::to_string(&manifest).unwrap());
}

async fn session() {
    let url = std::env::var("MELODEE_DATABASE_URL").expect("database URL");
    let account = std::env::var("C3_SESSION_ACCOUNT").expect("C3_SESSION_ACCOUNT");
    let uuid: uuid::Uuid = account.parse().expect("account uuid");
    let db = Database::connect(&url).await.expect("connect");
    db.apply_migrations().await.expect("migrations");
    let now = melodee_domain::reporting::Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| {
                u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
            }),
    );
    let issued = durable::issue(
        db.pool(),
        AccountId::from_public(PublicId::<kind::Account>::from_uuid(uuid)),
        "c4-test-session",
        now,
        3_600_000,
        86_400_000,
    )
    .await
    .expect("durable session");
    println!("{}", issued.token.expose());
}

#[tokio::main]
async fn main() {
    let stage: u8 = std::env::var("C3_STAGE").expect("C3_STAGE").parse().expect("stage");
    if stage == 3 {
        session().await;
        return;
    }
    let root = PathBuf::from(std::env::var("C3_VOLUME_ROOT").expect("C3_VOLUME_ROOT"));
    let manifest = PathBuf::from(std::env::var("C3_MANIFEST").expect("C3_MANIFEST"));
    let input = std::env::var("C3_INPUT_MANIFEST").map_or_else(|_| manifest.clone(), PathBuf::from);
    let output = std::env::var("C3_OUTPUT_MANIFEST").map_or_else(|_| manifest.clone(), PathBuf::from);
    std::fs::create_dir_all(&root).expect("root");
    match stage {
        1 => stage1(&root, &output).await,
        2 => stage2(&root, &input, &output).await,
        _ => panic!("unknown stage"),
    }
}
