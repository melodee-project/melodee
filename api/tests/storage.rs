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
#[ignore = "requires a 1 MiB tmpfs; set MELODEE_DISK_FULL_TEST=1 and TMPDIR"]
fn disk_full_publication_fails_without_visible_object() {
    if std::env::var_os("MELODEE_DISK_FULL_TEST").is_none() {
        return;
    }
    let scratch = Scratch::new("disk-full");
    let content = vec![0x5a_u8; 2 * 1024 * 1024];
    let digest = sha256_hex(&content);
    let error = scratch
        .volume
        .publish(
            scratch.volume.owner_epoch(),
            &digest,
            MediaFormat::Flac,
            content.as_slice(),
        )
        .expect_err("full filesystem publication");
    assert_eq!(error.reason_code(), "storage.io");
    let relative =
        Volume::deterministic_relative_path("sha256", &digest, MediaFormat::Flac).expect("path");
    assert!(!scratch.object_path(&relative).exists());
}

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

/// Run the disposable storage fault fixture against an already-registered
/// volume and return its exit status.
#[cfg(unix)]
fn run_storage_fault(volume: &Volume, root: &Path, mode: &str) -> std::process::ExitStatus {
    std::process::Command::new(env!("CARGO_BIN_EXE_storage_fault"))
        .arg(root)
        .arg(mode)
        .arg(volume.public_id().to_hyphenated())
        .status()
        .expect("run storage fault fixture")
}

#[cfg(unix)]
#[test]
fn abrupt_termination_during_staging_leaves_no_visible_object_and_recovers() {
    let scratch = Scratch::new("crash-staging");
    let content = b"staged then killed";
    let status = run_storage_fault(&scratch.volume, &scratch.root, "abort-staged");
    assert!(!status.success(), "the fixture terminates while staging");

    let digest = sha256_hex(content);
    let relative =
        Volume::deterministic_relative_path("sha256", &digest, MediaFormat::Flac).expect("path");
    assert!(
        !scratch.object_path(&relative).exists(),
        "a crash before rename must not expose a partial object"
    );
    let staged: Vec<PathBuf> = fs::read_dir(scratch.root.join(".staging"))
        .expect("staging directory")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    assert_eq!(
        staged.len(),
        1,
        "the interrupted staging file remains for recovery"
    );

    // A restarted process reopens the same volume and reclaims only the staging
    // leftover, then publishes normally.
    let reopened = Volume::open(
        &scratch.root,
        scratch.volume.public_id(),
        scratch.volume.owner_epoch(),
        VolumeStatus::Active,
    )
    .expect("reopen volume after crash");
    let removed = reopened
        .recover_staging(Duration::ZERO)
        .expect("recover staging after restart");
    assert_eq!(removed.len(), 1);
    let published = reopened
        .publish(
            reopened.owner_epoch(),
            &digest,
            MediaFormat::Flac,
            content.as_slice(),
        )
        .expect("publish after restart");
    assert_eq!(
        reopened
            .read_object(&published.relative_path)
            .expect("read"),
        content
    );
}

#[cfg(unix)]
#[test]
fn abrupt_exit_immediately_after_publish_leaves_a_complete_reusable_object() {
    let scratch = Scratch::new("crash-after-publish");
    let status = run_storage_fault(&scratch.volume, &scratch.root, "abort-after-publish");
    assert!(!status.success(), "the fixture aborts after the rename");

    let content = vec![0_u8; 4096];
    let digest = sha256_hex(&content);
    let relative =
        Volume::deterministic_relative_path("sha256", &digest, MediaFormat::Mp3).expect("path");
    let object = scratch.object_path(&relative);
    assert_eq!(
        fs::read(&object).expect("complete object"),
        content,
        "a crash after rename leaves a complete object, never a partial one"
    );
    assert_eq!(
        fs::read_dir(scratch.root.join(".staging"))
            .expect("staging")
            .count(),
        0,
        "the successful publication left no staging file"
    );

    // A restarted process reuses the accepted object instead of rewriting it.
    let reopened = Volume::open(
        &scratch.root,
        scratch.volume.public_id(),
        scratch.volume.owner_epoch(),
        VolumeStatus::Active,
    )
    .expect("reopen volume");
    let published = reopened
        .publish(
            reopened.owner_epoch(),
            &digest,
            MediaFormat::Mp3,
            content.as_slice(),
        )
        .expect("reuse after restart");
    assert!(
        published.reused,
        "a complete object is reused after restart"
    );
}

/// Files below a directory, recursively (test helper).
fn files_below(directory: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let Ok(entries) = fs::read_dir(directory) else {
        return files;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            files.extend(files_below(&path));
        } else {
            files.push(path);
        }
    }
    files
}

#[cfg(unix)]
#[test]
fn symlinked_object_parents_cannot_escape_read_write_or_delete() {
    use std::os::unix::fs::symlink;

    let scratch = Scratch::new("symlink-parent");
    let content = b"published object bytes";
    let relative = publish(&scratch.volume, content);
    let shard = scratch.root.join("objects").join("sha256");

    // An attacker-controlled directory outside the volume.
    let outside = std::env::temp_dir().join(format!(
        "melodee-storage-outside-{}-{}",
        std::process::id(),
        PublicId::<kind::StorageVolume>::generate()
    ));
    let _ = fs::remove_dir_all(&outside);
    fs::create_dir_all(&outside).expect("outside directory");
    fs::write(outside.join("sentinel.bin"), b"outside data").expect("sentinel");
    // Mirror the published relative path outside the volume so a followed symlink
    // would make the read succeed with the wrong bytes.
    let outside_object = outside.join(
        relative
            .strip_prefix("objects/sha256")
            .expect("shard prefix")
            .trim_start_matches('/'),
    );
    fs::create_dir_all(outside_object.parent().expect("parent")).expect("mirror parent");
    fs::write(&outside_object, b"OUTSIDE").expect("mirror object");

    fs::remove_dir_all(&shard).expect("remove real shard");
    symlink(&outside, &shard).expect("symlink the shard outside the volume");

    // Read must be refused, not redirected.
    let error = scratch
        .volume
        .read_object(&relative)
        .expect_err("read through a symlinked parent");
    assert_eq!(error.reason_code(), "storage.containment_violation");
    // Write must be refused and must not land outside.
    let new_content = b"must not escape";
    let digest = sha256_hex(new_content);
    let write = scratch
        .volume
        .publish(
            scratch.volume.owner_epoch(),
            &digest,
            MediaFormat::Flac,
            new_content.as_slice(),
        )
        .expect_err("write through a symlinked parent");
    assert_eq!(write.reason_code(), "storage.containment_violation");
    assert_eq!(
        fs::read(&outside_object).expect("outside object intact"),
        b"OUTSIDE",
        "no write may replace an out-of-volume file"
    );
    // Reclaim must not delete the out-of-volume file.
    let reclaim = scratch
        .volume
        .reclaim(
            &relative,
            &ReclaimAuthorization {
                owner_epoch: scratch.volume.owner_epoch(),
                pinned: false,
                active_playback: false,
            },
        )
        .expect_err("reclaim through a symlinked parent");
    assert_eq!(reclaim.reason_code(), "storage.containment_violation");
    assert!(
        outside_object.exists(),
        "the out-of-volume file must remain"
    );

    fs::remove_file(&shard).expect("remove symlink");
    fs::create_dir_all(&shard).expect("restore shard");
    let _ = fs::remove_dir_all(&outside);
}

#[cfg(unix)]
#[test]
fn symlinked_object_file_cannot_be_read_or_deleted_outside_the_volume() {
    use std::os::unix::fs::symlink;

    let scratch = Scratch::new("symlink-file");
    let relative = publish(&scratch.volume, b"real object");
    let object = scratch.object_path(&relative);
    let outside = std::env::temp_dir().join(format!(
        "melodee-storage-file-{}-{}",
        std::process::id(),
        PublicId::<kind::StorageVolume>::generate()
    ));
    fs::create_dir_all(&outside).expect("outside");
    let target = outside.join("target.bin");
    fs::write(&target, b"sensitive").expect("target");
    fs::remove_file(&object).expect("remove object");
    symlink(&target, &object).expect("symlink object to outside file");

    let read = scratch
        .volume
        .read_object(&relative)
        .expect_err("read a symlinked object");
    assert_eq!(read.reason_code(), "storage.containment_violation");
    let reclaim = scratch
        .volume
        .reclaim(
            &relative,
            &ReclaimAuthorization {
                owner_epoch: scratch.volume.owner_epoch(),
                pinned: false,
                active_playback: false,
            },
        )
        .expect_err("reclaim a symlinked object");
    assert_eq!(reclaim.reason_code(), "storage.containment_violation");
    assert_eq!(fs::read(&target).expect("target intact"), b"sensitive");

    let _ = fs::remove_dir_all(&outside);
}

#[cfg(target_os = "linux")]
#[test]
fn concurrent_shard_replacement_never_writes_outside_the_volume() {
    use std::os::unix::fs::symlink;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let scratch = Scratch::new("shard-race");
    let outside = std::env::temp_dir().join(format!(
        "melodee-storage-race-{}-{}",
        std::process::id(),
        PublicId::<kind::StorageVolume>::generate()
    ));
    let _ = fs::remove_dir_all(&outside);
    fs::create_dir_all(&outside).expect("outside");

    let shard = scratch.root.join("objects").join("sha256");
    let parked = scratch.root.join(".sha256-real");
    let stop = Arc::new(AtomicBool::new(false));
    let racer_stop = Arc::clone(&stop);
    let racer_outside = outside.clone();
    let racer_shard = shard.clone();
    let racer_parked = parked.clone();
    let racer = std::thread::spawn(move || {
        let mut linked = false;
        while !racer_stop.load(Ordering::Relaxed) {
            if !linked && fs::symlink_metadata(&racer_shard).is_ok_and(|metadata| metadata.is_dir())
            {
                if fs::rename(&racer_shard, &racer_parked).is_ok() {
                    let _ = symlink(&racer_outside, &racer_shard);
                    linked = true;
                }
            } else if linked && fs::remove_file(&racer_shard).is_ok() {
                let _ = fs::rename(&racer_parked, &racer_shard);
                linked = false;
            }
            std::thread::yield_now();
        }
        // Leave a real directory in place for the final functional publish.
        if linked {
            let _ = fs::remove_file(&racer_shard);
            let _ = fs::rename(&racer_parked, &racer_shard);
        }
    });

    let mut successes = 0_u32;
    for index in 0..40_u32 {
        let content = format!("racing object {index}");
        let digest = sha256_hex(content.as_bytes());
        if scratch
            .volume
            .publish(
                scratch.volume.owner_epoch(),
                &digest,
                MediaFormat::Flac,
                content.as_bytes(),
            )
            .is_ok()
        {
            successes = successes.saturating_add(1);
        }
        let _ = scratch.volume.read_object(
            &Volume::deterministic_relative_path("sha256", &digest, MediaFormat::Flac)
                .expect("path"),
        );
    }
    stop.store(true, Ordering::Relaxed);
    racer.join().expect("racer thread");

    assert_eq!(
        files_below(&outside),
        Vec::<PathBuf>::new(),
        "no publication or read may escape through a replaced shard"
    );
    // Normal nested publication still works once the race stops.
    let final_content = b"after the race";
    let digest = sha256_hex(final_content);
    let published = scratch
        .volume
        .publish(
            scratch.volume.owner_epoch(),
            &digest,
            MediaFormat::Flac,
            final_content.as_slice(),
        )
        .expect("publish after the race");
    assert_eq!(
        scratch
            .volume
            .read_object(&published.relative_path)
            .expect("read after race"),
        final_content
    );
    assert!(
        successes > 0,
        "the race test must also exercise normal publication"
    );
    let _ = fs::remove_dir_all(&outside);
}
