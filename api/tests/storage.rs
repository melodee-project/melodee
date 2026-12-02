//! S0-05 storage publication suite (V11/V04 spike scope).
//!
//! Exercises the filesystem boundary only: no database, no network, no media
//! tooling and no sleeps (staging recovery takes the grace period as an argument).
//! Network filesystem and container-mount semantics are **not** proven here; that
//! limitation is recorded in the packet evidence.

use melodee_api::http::VolumeRegistry;
use melodee_api::storage::{
    MediaFormat, ReclaimAuthorization, ReclaimRefusal, StorageError, Volume, VolumeStatus,
};
use melodee_domain::public_id::{PublicId, kind};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

struct Scratch {
    root: PathBuf,
    volume: Volume,
}

impl Scratch {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "melodee-storage-{name}-{}-{}",
            std::process::id(),
            PublicId::<kind::StorageVolume>::generate()
        ));
        let _ = fs::remove_dir_all(&root);
        let volume = Volume::initialise(&root, PublicId::generate()).expect("initialise volume");
        Self { root, volume }
    }

    fn object_path(&self, relative: &str) -> PathBuf {
        self.volume.object_path(relative).expect("safe path")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn sha256_hex(content: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(content);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push(char::from(HEX[usize::from(byte >> 4)]));
        out.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    out
}

fn publish(volume: &Volume, content: &[u8]) -> String {
    let digest = sha256_hex(content);
    let published = volume
        .publish(volume.owner_epoch(), &digest, MediaFormat::Flac, content)
        .expect("publish");
    published.relative_path
}

#[test]
fn publication_is_visible_only_after_atomic_rename() {
    let scratch = Scratch::new("atomic");
    let content = b"complete flac bytes";
    let relative = publish(&scratch.volume, content);

    let path = scratch.object_path(&relative);
    assert_eq!(fs::read(&path).expect("object bytes"), content);
    let staging = fs::read_dir(scratch.root.join(".staging"))
        .expect("staging dir")
        .count();
    assert_eq!(
        staging, 0,
        "a successful publication leaves no staging file"
    );

    let inventory = scratch.volume.inventory().expect("inventory");
    assert_eq!(inventory.objects, 1);
    assert_eq!(
        inventory.bytes,
        u64::try_from(content.len()).expect("length")
    );
}

#[test]
fn digest_mismatch_publishes_nothing() {
    let scratch = Scratch::new("mismatch");
    let wrong = sha256_hex(b"expected content");
    let error = scratch
        .volume
        .publish(
            scratch.volume.owner_epoch(),
            &wrong,
            MediaFormat::Flac,
            b"different content".as_slice(),
        )
        .expect_err("digest mismatch");
    assert_eq!(error.reason_code(), "storage.digest_mismatch");

    let path = scratch.object_path(
        &Volume::deterministic_relative_path("sha256", &wrong, MediaFormat::Flac).expect("path"),
    );
    assert!(!path.exists(), "unverified content must not be visible");
    assert_eq!(
        fs::read_dir(scratch.root.join(".staging"))
            .expect("staging")
            .count(),
        0,
        "the failed staging file is removed"
    );
}

#[test]
fn identical_content_is_reused_and_different_content_is_not_overwritten() {
    let scratch = Scratch::new("reuse");
    let content = b"one master, one object";
    let digest = sha256_hex(content);

    let first = scratch
        .volume
        .publish(
            scratch.volume.owner_epoch(),
            &digest,
            MediaFormat::Flac,
            content.as_slice(),
        )
        .expect("first publish");
    assert!(!first.reused);
    let second = scratch
        .volume
        .publish(
            scratch.volume.owner_epoch(),
            &digest,
            MediaFormat::Flac,
            content.as_slice(),
        )
        .expect("second publish");
    assert!(second.reused, "identical bytes are one object identity");
    assert_eq!(first.relative_path, second.relative_path);

    let path = scratch.object_path(&first.relative_path);
    fs::write(&path, b"corrupted replacement").expect("corrupt object");
    let error = scratch
        .volume
        .publish(
            scratch.volume.owner_epoch(),
            &digest,
            MediaFormat::Flac,
            content.as_slice(),
        )
        .expect_err("existing object differs");
    assert_eq!(error.reason_code(), "storage.existing_object_corrupt");
    assert_eq!(
        fs::read(&path).expect("bytes"),
        b"corrupted replacement",
        "publication never silently overwrites an existing object"
    );
}

#[test]
fn interrupted_staging_files_are_recovered_with_a_grace_period() {
    let scratch = Scratch::new("staging");
    let staging = scratch.root.join(".staging");
    let leftover = staging.join("interrupted.part");
    fs::write(&leftover, b"partial").expect("leftover");

    let kept = scratch
        .volume
        .recover_staging(Duration::from_secs(3_600))
        .expect("recover with grace");
    assert!(
        kept.is_empty(),
        "a fresh staging file may belong to a live publisher"
    );
    assert!(leftover.exists());

    let removed = scratch
        .volume
        .recover_staging(Duration::ZERO)
        .expect("recover immediately");
    assert_eq!(removed.len(), 1);
    assert!(!leftover.exists());
}

#[test]
fn inventory_excludes_staging_bytes() {
    let scratch = Scratch::new("inventory");
    publish(&scratch.volume, b"published");
    fs::write(
        scratch.root.join(".staging").join("pending.part"),
        b"staged",
    )
    .expect("staged file");
    let inventory = scratch.volume.inventory().expect("inventory");
    assert_eq!(inventory.objects, 1);
    assert_eq!(inventory.bytes, 9);
}

#[test]
fn locked_or_missing_volume_refuses_writes() {
    let scratch = Scratch::new("status");
    for status in [VolumeStatus::Locked, VolumeStatus::Missing] {
        let volume = Volume::open(&scratch.root, scratch.volume.public_id(), 1, status)
            .expect("open volume");
        let error = volume
            .publish(1, &sha256_hex(b"x"), MediaFormat::Mp3, b"x".as_slice())
            .expect_err("writes refused");
        assert_eq!(error.reason_code(), "storage.volume_not_writable");
    }
}

#[test]
fn stale_owner_epoch_cannot_publish_or_reclaim() {
    let scratch = Scratch::new("fencing");
    let content = b"fenced content";
    let digest = sha256_hex(content);
    let relative = publish(&scratch.volume, content);

    // The current epoch has advanced; a stale worker presents the old one.
    let current = scratch.volume.clone().with_owner_epoch(2);
    let stale_publish = current
        .publish(1, &digest, MediaFormat::Flac, content.as_slice())
        .expect_err("stale publish");
    assert_eq!(stale_publish.reason_code(), "storage.stale_owner");

    let stale_reclaim = current
        .reclaim(
            &relative,
            &ReclaimAuthorization {
                owner_epoch: 1,
                pinned: false,
                active_playback: false,
            },
        )
        .expect_err("stale reclaim");
    assert_eq!(stale_reclaim.reason_code(), "storage.stale_owner");
}

#[test]
fn reclaim_requires_no_pin_or_playback_and_counts_verified_bytes_once() {
    let scratch = Scratch::new("reclaim");
    let content = b"reclaimable object";
    let relative = publish(&scratch.volume, content);
    let authorization = |pinned, active_playback| ReclaimAuthorization {
        owner_epoch: scratch.volume.owner_epoch(),
        pinned,
        active_playback,
    };

    let pinned = scratch
        .volume
        .reclaim(&relative, &authorization(true, false))
        .expect_err("pinned");
    assert!(matches!(
        pinned,
        StorageError::ReclaimRefused {
            reason: ReclaimRefusal::Pinned
        }
    ));
    let playback = scratch
        .volume
        .reclaim(&relative, &authorization(false, true))
        .expect_err("playback");
    assert!(matches!(
        playback,
        StorageError::ReclaimRefused {
            reason: ReclaimRefusal::ActivePlayback
        }
    ));

    let reclaimed = scratch
        .volume
        .reclaim(&relative, &authorization(false, false))
        .expect("reclaim");
    assert_eq!(
        reclaimed.byte_size,
        u64::try_from(content.len()).expect("length")
    );
    assert!(!scratch.object_path(&relative).exists());
    let gone = scratch
        .volume
        .reclaim(&relative, &authorization(false, false))
        .expect_err("second reclaim");
    assert!(matches!(
        gone,
        StorageError::ReclaimRefused {
            reason: ReclaimRefusal::NotFound
        }
    ));
}

#[test]
fn reclaim_refuses_paths_outside_the_object_root() {
    let scratch = Scratch::new("traversal");
    let outside = scratch.root.join("outside.bin");
    fs::write(&outside, b"keep me").expect("outside file");

    for relative in ["/etc/passwd", "objects/../../outside.bin", "outside.bin"] {
        let error = scratch
            .volume
            .reclaim(
                relative,
                &ReclaimAuthorization {
                    owner_epoch: scratch.volume.owner_epoch(),
                    pinned: false,
                    active_playback: false,
                },
            )
            .expect_err("unsafe path");
        assert_eq!(error.reason_code(), "storage.unsafe_path");
    }
    assert!(outside.exists());
    let _ = Path::new(&outside);
}

#[test]
fn auxiliary_evidence_uses_a_deterministic_non_media_path() {
    let scratch = Scratch::new("auxiliary");
    let payload = b"AQAAAAIAAAA";
    let digest = sha256_hex(payload);

    let path = Volume::auxiliary_relative_path("fingerprint", &digest, "txt").expect("path");
    assert_eq!(
        path,
        format!(
            "objects/aux/fingerprint/{}/{}/{digest}.txt",
            &digest[0..2],
            &digest[2..4]
        )
    );
    assert_ne!(
        path,
        Volume::deterministic_relative_path("sha256", &digest, MediaFormat::Mp3)
            .expect("media path"),
        "evidence never shares the media object namespace"
    );

    let first = scratch
        .volume
        .publish_auxiliary(
            scratch.volume.owner_epoch(),
            "fingerprint",
            "txt",
            &digest,
            &payload[..],
        )
        .expect("publish auxiliary");
    assert!(!first.reused);
    let retry = scratch
        .volume
        .publish_auxiliary(
            scratch.volume.owner_epoch(),
            "fingerprint",
            "txt",
            &digest,
            &payload[..],
        )
        .expect("reuse auxiliary");
    assert!(retry.reused);
    assert_eq!(retry.relative_path, first.relative_path);
    assert_eq!(
        fs::read(scratch.object_path(&first.relative_path)).expect("read payload"),
        payload
    );

    // A path traversal or an invalid token is refused before any filesystem work.
    assert!(Volume::auxiliary_relative_path("../escape", &digest, "txt").is_err());
    assert!(Volume::auxiliary_relative_path("fingerprint", &digest, "../x").is_err());
    assert!(
        scratch
            .volume
            .publish_auxiliary(
                scratch.volume.owner_epoch(),
                "fingerprint",
                "txt",
                &digest.to_uppercase(),
                &payload[..],
            )
            .is_err()
    );

    // A stale owner cannot publish evidence either.
    assert!(matches!(
        scratch.volume.publish_auxiliary(
            scratch.volume.owner_epoch() + 1,
            "fingerprint",
            "txt",
            &digest,
            &payload[..],
        ),
        Err(StorageError::StaleOwner { .. })
    ));
}

#[cfg(unix)]
#[test]
fn read_only_staging_rejects_publication_without_visible_partial_assets() {
    use std::os::unix::fs::PermissionsExt;

    struct Restore(PathBuf);
    impl Drop for Restore {
        fn drop(&mut self) {
            if let Ok(metadata) = fs::metadata(&self.0) {
                let mut permissions = metadata.permissions();
                permissions.set_mode(0o755);
                let _ = fs::set_permissions(&self.0, permissions);
            }
        }
    }

    let scratch = Scratch::new("read-only-staging");
    let staging = scratch.root.join(".staging");
    fs::set_permissions(&staging, fs::Permissions::from_mode(0o555)).expect("read-only staging");
    let _restore = Restore(staging);
    let content = b"read-only rejection bytes";
    let digest = sha256_hex(content);
    let error = scratch
        .volume
        .publish(
            scratch.volume.owner_epoch(),
            &digest,
            MediaFormat::Flac,
            content.as_slice(),
        )
        .expect_err("read-only publication");
    assert_eq!(error.reason_code(), "storage.io");
    let relative =
        Volume::deterministic_relative_path("sha256", &digest, MediaFormat::Flac).expect("path");
    assert!(!scratch.object_path(&relative).exists());
}

#[test]
fn post_startup_marker_loss_refuses_publication_and_recovers() {
    let scratch = Scratch::new("marker-loss");
    let marker = scratch.root.join(".melodee-volume");
    let marker_bytes = fs::read(&marker).expect("marker bytes");
    fs::remove_file(&marker).expect("remove marker after open");

    let content = b"must not be written after marker loss";
    let digest = sha256_hex(content);
    let error = scratch
        .volume
        .publish(
            scratch.volume.owner_epoch(),
            &digest,
            MediaFormat::Flac,
            content.as_slice(),
        )
        .expect_err("publish without a marker");
    assert_eq!(error.reason_code(), "storage.volume_identity_mismatch");

    let relative =
        Volume::deterministic_relative_path("sha256", &digest, MediaFormat::Flac).expect("path");
    let object = scratch.object_path(&relative);
    assert!(!object.exists(), "unverified content must not be visible");
    assert!(
        !object.parent().expect("object parent").exists(),
        "identity failure must not create the objects tree"
    );
    assert_eq!(
        fs::read_dir(scratch.root.join(".staging"))
            .expect("staging")
            .count(),
        0,
        "identity failure must not create a staging file"
    );
    let staging_error = scratch
        .volume
        .recover_staging(Duration::ZERO)
        .expect_err("staging recovery without a marker");
    assert_eq!(
        staging_error.reason_code(),
        "storage.volume_identity_mismatch"
    );
    let reclaim_error = scratch
        .volume
        .reclaim(
            &relative,
            &ReclaimAuthorization {
                owner_epoch: scratch.volume.owner_epoch(),
                pinned: false,
                active_playback: false,
            },
        )
        .expect_err("reclaim without a marker");
    assert_eq!(
        reclaim_error.reason_code(),
        "storage.volume_identity_mismatch"
    );

    fs::write(&marker, marker_bytes).expect("restore marker");
    let published = scratch
        .volume
        .publish(
            scratch.volume.owner_epoch(),
            &digest,
            MediaFormat::Flac,
            content.as_slice(),
        )
        .expect("publish after marker recovery");
    assert_eq!(published.relative_path, relative);
    assert_eq!(fs::read(&object).expect("object bytes"), content);
}

#[test]
fn mount_loss_does_not_write_into_the_underlying_directory() {
    let scratch = Scratch::new("mount-loss");
    let displaced = scratch.root.with_extension("displaced");
    fs::rename(&scratch.root, &displaced).expect("simulate mount loss");
    fs::create_dir_all(&scratch.root).expect("empty mount-point directory");

    let content = b"must not land in the mount-point directory";
    let digest = sha256_hex(content);
    let error = scratch
        .volume
        .publish(
            scratch.volume.owner_epoch(),
            &digest,
            MediaFormat::Flac,
            content.as_slice(),
        )
        .expect_err("publish onto an empty mount point");
    assert_eq!(error.reason_code(), "storage.volume_identity_mismatch");
    assert_eq!(
        fs::read_dir(&scratch.root)
            .expect("mount-point directory")
            .count(),
        0,
        "no objects or staging tree may be created at the mount point"
    );

    fs::remove_dir_all(&scratch.root).expect("remove mount-point directory");
    fs::rename(&displaced, &scratch.root).expect("restore mount");
    assert!(scratch.volume.verify_identity().is_ok());
    let published = scratch
        .volume
        .publish(
            scratch.volume.owner_epoch(),
            &digest,
            MediaFormat::Flac,
            content.as_slice(),
        )
        .expect("publish after mount recovery");
    assert_eq!(
        published.relative_path,
        Volume::deterministic_relative_path("sha256", &digest, MediaFormat::Flac).expect("path")
    );
}

#[test]
fn identity_verification_and_readiness_recover_after_marker_loss() {
    let scratch = Scratch::new("identity-recovery");
    let mut registry = VolumeRegistry::new();
    registry.register(1, scratch.volume.clone());
    assert!(scratch.volume.verify_identity().is_ok());
    assert!(registry.verified_writable());

    let marker = scratch.root.join(".melodee-volume");
    let marker_bytes = fs::read(&marker).expect("marker bytes");
    fs::remove_file(&marker).expect("remove marker");
    assert_eq!(
        scratch
            .volume
            .verify_identity()
            .expect_err("identity lost")
            .reason_code(),
        "storage.volume_identity_mismatch"
    );
    assert!(
        !registry.verified_writable(),
        "readiness degrades without live identity"
    );

    fs::write(&marker, marker_bytes).expect("restore marker");
    assert!(scratch.volume.verify_identity().is_ok());
    assert!(
        registry.verified_writable(),
        "readiness recovers without a process restart"
    );
}

#[cfg(unix)]
#[test]
fn size_limited_write_does_not_publish_a_partial_object() {
    let root = std::env::temp_dir().join(format!(
        "melodee-storage-write-fault-{}-{}",
        std::process::id(),
        PublicId::<kind::StorageVolume>::generate()
    ));
    fs::create_dir_all(&root).expect("root");
    let script = format!(
        "ulimit -f 1; exec {} {}",
        env!("CARGO_BIN_EXE_storage_fault"),
        root.display()
    );
    let status = std::process::Command::new("bash")
        .arg("-c")
        .arg(script)
        .status()
        .expect("fault fixture");
    assert!(!status.success(), "size-limited publication must fail");
    let objects = root.join("objects");
    let published = objects.read_dir().map_or(0, |entries| {
        entries
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_file())
            .count()
    });
    assert_eq!(published, 0, "no partial object may be visible");
    let _ = fs::remove_dir_all(&root);
}
