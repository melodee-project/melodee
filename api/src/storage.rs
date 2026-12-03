//! Storage publication spike (S0-05 / V11, V04).
//!
//! This module owns the filesystem boundary. It proves the mechanics the S1
//! ingestion slice will depend on, without claiming NAS/NFS or container
//! qualification:
//!
//! * **Verified volume identity.** A volume root must contain a marker file whose
//!   volume public identifier matches the expected one. An empty mountpoint, a
//!   replaced mount or a wiped volume therefore never looks writable, and the
//!   code never falls back to a different directory. The marker is re-read
//!   before every mutating operation, so losing the mount after startup cannot
//!   redirect writes into the underlying mount-point directory.
//! * **Deterministic, non-binary references.** The relative path is derived from
//!   the validated digest algorithm, digest and format, so a retry produces the
//!   same path and the database stores text, never bytes.
//! * **Staged, atomic publication.** Content is streamed to a hidden staging file
//!   while its SHA-256 is recomputed, fsynced, then renamed into place, and the
//!   parent directory is fsynced. A crash before the rename leaves no visible
//!   object; a crash after it leaves a complete object.
//! * **Fencing.** Every mutating operation presents the volume owner epoch. A
//!   stale owner cannot publish or reclaim.
//! * **Pin-aware reclamation.** Reclaim refuses when a pin or an active playback
//!   reference exists, and reports verified bytes only.
//!
//! Limits recorded for V11: only local directories are exercised. Network
//! filesystem semantics (NFS close-to-open, rename atomicity, stale handles) and
//! container mount propagation are not proven here.

use melodee_domain::public_id::{PublicId, kind};
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Marker file that anchors a directory to one registered volume.
pub const MARKER_FILE: &str = ".melodee-volume";
/// Maximum marker file size accepted by a live identity check.
const MAX_MARKER_BYTES: u64 = 1024;
/// Hidden staging directory inside a volume.
pub const STAGING_DIR: &str = ".staging";
/// Content-addressed object root inside a volume.
pub const OBJECTS_DIR: &str = "objects";
/// Auxiliary (evidence/payload) object subtree inside the object root.
pub const AUXILIARY_DIR: &str = "aux";

/// Whether a volume accepts writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeStatus {
    /// Writes and reads allowed.
    Active,
    /// Reads allowed, writes refused.
    Locked,
    /// The volume is not present; no local fallback is attempted.
    Missing,
}

impl VolumeStatus {
    /// Schema/log spelling.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Locked => "locked",
            Self::Missing => "missing",
        }
    }

    /// Whether new publication is permitted.
    #[must_use]
    pub fn accepts_writes(self) -> bool {
        self == Self::Active
    }

    /// Parse the schema spelling; unknown values are rejected rather than guessed.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "locked" => Some(Self::Locked),
            "missing" => Some(Self::Missing),
            _ => None,
        }
    }
}

/// Failure reasons for storage operations.
#[derive(Debug)]
pub enum StorageError {
    /// Filesystem operation failed.
    Io {
        /// What was being attempted.
        operation: &'static str,
        /// The affected path, when one applies.
        path: Option<PathBuf>,
        /// The underlying error.
        source: io::Error,
    },
    /// The volume root is not a directory.
    NotAVolumeRoot {
        /// The checked path.
        path: PathBuf,
    },
    /// The marker is missing or names a different volume.
    VolumeIdentityMismatch {
        /// Expected volume public identifier.
        expected: String,
        /// What the marker contained, if readable.
        found: Option<String>,
    },
    /// The volume does not accept writes in its current status.
    VolumeNotWritable {
        /// Its status.
        status: VolumeStatus,
    },
    /// A mutating operation presented an out-of-date owner epoch.
    StaleOwner {
        /// The epoch currently in force.
        current_epoch: u64,
        /// The epoch that was presented.
        presented_epoch: u64,
    },
    /// A digest was not 64 lowercase hexadecimal characters.
    InvalidDigest {
        /// The rejected value, bounded.
        digest: String,
    },
    /// A relative object path is absolute, escapes the volume or is not an object.
    UnsafePath {
        /// The rejected value, bounded.
        path: String,
    },
    /// The staged content did not match the expected digest.
    DigestMismatch {
        /// Expected digest.
        expected: String,
        /// Measured digest.
        actual: String,
    },
    /// An object already exists at the deterministic path with different content.
    ExistingObjectCorrupt {
        /// The affected relative path.
        relative_path: String,
    },
    /// Reclamation was refused.
    ReclaimRefused {
        /// Why.
        reason: ReclaimRefusal,
    },
    /// Free-space probing is unavailable or returned unusable output.
    CapacityProbe {
        /// Bounded explanation.
        detail: String,
    },
    /// A verified object path changed identity or traversed a symlink while the
    /// operation was in flight. Nothing outside the volume may be read, written
    /// or deleted.
    ContainmentViolation {
        /// The affected relative path, bounded.
        path: String,
        /// What was detected.
        detail: &'static str,
    },
}

/// Why a reclaim request was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReclaimRefusal {
    /// A pin protects the asset.
    Pinned,
    /// An active playback session references the asset.
    ActivePlayback,
    /// The object does not exist (nothing to reclaim).
    NotFound,
}

impl StorageError {
    fn io(operation: &'static str, path: Option<&Path>, source: io::Error) -> Self {
        Self::Io {
            operation,
            path: path.map(Path::to_path_buf),
            source,
        }
    }

    /// Stable, log-safe reason code.
    #[must_use]
    pub fn reason_code(&self) -> &'static str {
        match self {
            Self::Io { .. } => "storage.io",
            Self::NotAVolumeRoot { .. } => "storage.not_a_volume_root",
            Self::VolumeIdentityMismatch { .. } => "storage.volume_identity_mismatch",
            Self::VolumeNotWritable { .. } => "storage.volume_not_writable",
            Self::StaleOwner { .. } => "storage.stale_owner",
            Self::InvalidDigest { .. } => "storage.invalid_digest",
            Self::UnsafePath { .. } => "storage.unsafe_path",
            Self::DigestMismatch { .. } => "storage.digest_mismatch",
            Self::ExistingObjectCorrupt { .. } => "storage.existing_object_corrupt",
            Self::ReclaimRefused { .. } => "storage.reclaim_refused",
            Self::CapacityProbe { .. } => "storage.capacity_probe",
            Self::ContainmentViolation { .. } => "storage.containment_violation",
        }
    }
}

impl core::fmt::Display for StorageError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Io {
                operation,
                path,
                source,
            } => {
                write!(formatter, "{operation} failed")?;
                if let Some(path) = path {
                    write!(formatter, " for {}", path.display())?;
                }
                write!(formatter, ": {source}")
            }
            Self::NotAVolumeRoot { path } => {
                write!(formatter, "{} is not a storage volume root", path.display())
            }
            Self::VolumeIdentityMismatch { expected, found } => match found {
                Some(found) => write!(
                    formatter,
                    "volume marker names {found}, expected {expected}; refusing to write"
                ),
                None => write!(
                    formatter,
                    "volume marker is missing or unreadable; expected {expected}; refusing to write"
                ),
            },
            Self::VolumeNotWritable { status } => {
                write!(
                    formatter,
                    "volume is {} and does not accept writes",
                    status.as_str()
                )
            }
            Self::StaleOwner {
                current_epoch,
                presented_epoch,
            } => write!(
                formatter,
                "stale volume owner epoch {presented_epoch}; current epoch is {current_epoch}"
            ),
            Self::InvalidDigest { digest } => {
                write!(
                    formatter,
                    "digest {digest:?} is not lowercase SHA-256 hexadecimal"
                )
            }
            Self::UnsafePath { path } => {
                write!(formatter, "object path {path:?} is outside the object root")
            }
            Self::DigestMismatch { expected, actual } => write!(
                formatter,
                "staged content digest {actual} does not match expected {expected}"
            ),
            Self::ExistingObjectCorrupt { relative_path } => write!(
                formatter,
                "an object already exists at {relative_path} with different content"
            ),
            Self::ReclaimRefused { reason } => match reason {
                ReclaimRefusal::Pinned => formatter.write_str("the asset is pinned"),
                ReclaimRefusal::ActivePlayback => {
                    formatter.write_str("an active playback session references the asset")
                }
                ReclaimRefusal::NotFound => formatter.write_str("the object does not exist"),
            },
            Self::CapacityProbe { detail } => {
                write!(formatter, "cannot determine volume free space: {detail}")
            }
            Self::ContainmentViolation { path, detail } => {
                write!(
                    formatter,
                    "object containment failed for {path:?}: {detail}"
                )
            }
        }
    }
}

impl core::error::Error for StorageError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// A verified storage volume.
#[derive(Debug, Clone)]
pub struct Volume {
    root: PathBuf,
    public_id: PublicId<kind::StorageVolume>,
    owner_epoch: u64,
    status: VolumeStatus,
}

/// Marker file content written on initialisation.
fn marker_content(public_id: PublicId<kind::StorageVolume>) -> String {
    format!("volume_id={public_id}\n")
}

impl Volume {
    /// Create the directory layout and marker for a new volume root.
    ///
    /// This is an explicit registration step. Nothing in the read/publish path
    /// creates a root or marker, so a missing mount can never be turned into an
    /// empty volume by accident.
    ///
    /// # Errors
    /// Returns [`StorageError`] when the directory cannot be created or written.
    pub fn initialise(
        root: impl AsRef<Path>,
        public_id: PublicId<kind::StorageVolume>,
    ) -> Result<Self, StorageError> {
        let root = root.as_ref().to_path_buf();
        fs::create_dir_all(root.join(OBJECTS_DIR))
            .map_err(|error| StorageError::io("create object root", Some(&root), error))?;
        fs::create_dir_all(root.join(STAGING_DIR))
            .map_err(|error| StorageError::io("create staging root", Some(&root), error))?;
        write_marker(&root, &marker_content(public_id))?;
        Ok(Self {
            root,
            public_id,
            owner_epoch: 1,
            status: VolumeStatus::Active,
        })
    }

    /// Open an existing volume, verifying its identity marker.
    ///
    /// # Errors
    /// Returns [`StorageError::NotAVolumeRoot`] or
    /// [`StorageError::VolumeIdentityMismatch`] when the directory is not the
    /// expected volume.
    pub fn open(
        root: impl AsRef<Path>,
        public_id: PublicId<kind::StorageVolume>,
        owner_epoch: u64,
        status: VolumeStatus,
    ) -> Result<Self, StorageError> {
        let volume = Self {
            root: root.as_ref().to_path_buf(),
            public_id,
            owner_epoch,
            status,
        };
        volume.verify_identity()?;
        Ok(volume)
    }

    /// Re-verify that the root is still the mounted, registered volume.
    ///
    /// This is a read-only, bounded check: it stats the root, reads a bounded
    /// prefix of the marker and compares it with this handle's public identifier.
    /// Callers must run it before any mutation, because a mount that disappeared
    /// after [`Volume::open`] can make the stored root resolve to the underlying
    /// mount-point directory.
    ///
    /// # Errors
    /// Returns [`StorageError::NotAVolumeRoot`] when the root is not a directory,
    /// [`StorageError::VolumeIdentityMismatch`] when the marker is missing,
    /// oversized or names another volume, and [`StorageError::Io`] when the root
    /// or marker cannot be inspected.
    pub fn verify_identity(&self) -> Result<(), StorageError> {
        let metadata = fs::metadata(&self.root)
            .map_err(|error| StorageError::io("stat volume root", Some(&self.root), error))?;
        if !metadata.is_dir() {
            return Err(StorageError::NotAVolumeRoot {
                path: self.root.clone(),
            });
        }
        let found = read_marker_bounded(&self.root)?;
        let expected = self.public_id.to_hyphenated();
        if found.as_deref() == Some(expected.as_str()) {
            Ok(())
        } else {
            Err(StorageError::VolumeIdentityMismatch { expected, found })
        }
    }

    /// The volume root directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Stable volume public identifier.
    #[must_use]
    pub fn public_id(&self) -> PublicId<kind::StorageVolume> {
        self.public_id
    }

    /// The owner epoch this handle presents on writes.
    #[must_use]
    pub fn owner_epoch(&self) -> u64 {
        self.owner_epoch
    }

    /// The current status.
    #[must_use]
    pub fn status(&self) -> VolumeStatus {
        self.status
    }

    /// Free bytes on the volume's filesystem.
    ///
    /// Uses the platform `df -P -k` probe (GNU/POSIX coreutils). A native
    /// `statvfs` binding would need `unsafe`, which this crate forbids; the
    /// supported deployment installs coreutils. A failed/unparseable probe is an
    /// explicit error, never an assumed capacity.
    ///
    /// # Errors
    /// Returns [`StorageError::CapacityProbe`] when the probe cannot be run or
    /// parsed.
    pub fn available_bytes(&self) -> Result<u64, StorageError> {
        let mut command = std::process::Command::new("df");
        command.args(["-P", "-k"]).arg(&self.root);
        let output = crate::subprocess::run(
            command,
            crate::subprocess::OutputLimits {
                stdout: 64 * 1024,
                stderr: 16 * 1024,
            },
            std::time::Duration::from_secs(10),
            &|| false,
        )
        .map_err(|error| StorageError::CapacityProbe {
            detail: format!("cannot run bounded df: {error:?}"),
        })?;
        if output.truncated {
            return Err(StorageError::CapacityProbe {
                detail: "df output exceeded the bounded retention limit".to_owned(),
            });
        }
        let output = output.into_output();
        if !output.status.success() {
            return Err(StorageError::CapacityProbe {
                detail: "df exited unsuccessfully".to_owned(),
            });
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let line = text
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .ok_or_else(|| StorageError::CapacityProbe {
                detail: "df produced no data".to_owned(),
            })?;
        let available_kib = line
            .split_whitespace()
            .nth(3)
            .ok_or_else(|| StorageError::CapacityProbe {
                detail: "df output has fewer than four fields".to_owned(),
            })?
            .parse::<u64>()
            .map_err(|_| StorageError::CapacityProbe {
                detail: "df available-block field is not a number".to_owned(),
            })?;
        available_kib
            .checked_mul(1024)
            .ok_or_else(|| StorageError::CapacityProbe {
                detail: "available bytes overflow u64".to_owned(),
            })
    }

    /// Replace this handle's owner epoch (after re-acquisition).
    #[must_use]
    pub fn with_owner_epoch(mut self, owner_epoch: u64) -> Self {
        self.owner_epoch = owner_epoch;
        self
    }

    /// Deterministic object path for one content identity.
    ///
    /// The path is `objects/<algorithm>/<aa>/<bb>/<digest>.<format>`; it depends
    /// only on validated inputs, so retries reuse it and a different volume layout
    /// cannot change the reference.
    ///
    /// # Errors
    /// Rejects a malformed digest, an unknown algorithm or an unknown format.
    pub fn deterministic_relative_path(
        algorithm: &str,
        digest: &str,
        media_format: MediaFormat,
    ) -> Result<String, StorageError> {
        if algorithm != "sha256" {
            return Err(StorageError::UnsafePath {
                path: format!("unknown digest algorithm {algorithm:?}"),
            });
        }
        validate_sha256_hex(digest)?;
        let format = media_format.as_str();
        Ok(format!(
            "{OBJECTS_DIR}/{algorithm}/{}/{}/{digest}.{format}",
            &digest[0..2],
            &digest[2..4]
        ))
    }

    /// Lexically resolve a stored relative path inside the object root.
    ///
    /// This deliberately does **not** touch the filesystem or verify the
    /// components. It exists for internal containment construction and for
    /// debug/test fixtures that must plant a hostile entry; production reads and
    /// writes must use [`Volume::open_object`], [`Volume::read_object`],
    /// [`Volume::publish`] or [`Volume::remove_object`]. The public accessor is
    /// compiled out of release builds so it cannot become an escape hatch.
    ///
    /// # Errors
    /// Rejects absolute paths, `.`/`..` components and paths outside `objects/`.
    fn object_path_impl(&self, relative_path: &str) -> Result<PathBuf, StorageError> {
        let relative = Path::new(relative_path);
        let mut components = relative.components();
        let first = components.next();
        if first != Some(Component::Normal(OBJECTS_DIR.as_ref())) {
            return Err(StorageError::UnsafePath {
                path: bounded(relative_path),
            });
        }
        for component in components {
            if !matches!(component, Component::Normal(_)) {
                return Err(StorageError::UnsafePath {
                    path: bounded(relative_path),
                });
            }
        }
        if relative_path.contains('\0') {
            return Err(StorageError::UnsafePath {
                path: bounded(relative_path),
            });
        }
        Ok(self.root.join(relative))
    }

    /// Debug/test-only lexical path accessor. Never present in release builds.
    ///
    /// # Errors
    /// Same as [`Volume::object_path_impl`].
    #[cfg(any(test, debug_assertions))]
    pub fn object_path(&self, relative_path: &str) -> Result<PathBuf, StorageError> {
        self.object_path_impl(relative_path)
    }

    /// Publish content at its deterministic path.
    ///
    /// `presented_epoch` must equal this handle's owner epoch; a worker that lost
    /// ownership cannot publish. Fencing order is owner epoch, then live volume
    /// identity, then writable status. Identity is checked again at the internal
    /// creation point, immediately before any directory or file is created. The
    /// content is streamed to a staging file while SHA-256 is recomputed; a
    /// mismatch aborts before anything becomes visible. If an object already
    /// exists at the destination, its bytes are re-hashed: identical content is
    /// reused, different content is reported as corruption rather than
    /// overwritten.
    ///
    /// Every parent directory is opened component by component with a no-follow
    /// identity check, and file operations then run relative to the verified
    /// directory handle. A symlinked or replaced object-tree parent therefore
    /// cannot redirect a write outside the volume, and a replacement during the
    /// operation is detected instead of silently followed.
    ///
    /// # Errors
    /// Returns [`StorageError`] for a locked/missing volume, stale owner, identity
    /// loss, invalid digest, read/write failure, digest mismatch, containment
    /// violation or corrupt existing object.
    pub fn publish(
        &self,
        presented_epoch: u64,
        digest: &str,
        media_format: MediaFormat,
        content: impl Read,
    ) -> Result<PublishedObject, StorageError> {
        self.assert_owner(presented_epoch)?;
        self.verify_identity()?;
        self.assert_writable()?;
        validate_sha256_hex(digest)?;
        let relative_path = Self::deterministic_relative_path("sha256", digest, media_format)?;
        self.publish_relative(&relative_path, digest, content)
    }

    /// Deterministic path for an auxiliary evidence object (S1-02).
    ///
    /// Opaque payloads such as an audio fingerprint belong in file storage, not
    /// in PostgreSQL (AGENTS.md absolute storage rule; architecture 04 §4). They
    /// live beside media in the same volume under `objects/aux/<category>/...`,
    /// so the database can hold the digest and path reference only.
    ///
    /// # Errors
    /// Rejects a malformed digest, a non-token category or extension, or an
    /// unknown digest algorithm.
    pub fn auxiliary_relative_path(
        category: &str,
        digest: &str,
        extension: &str,
    ) -> Result<String, StorageError> {
        validate_sha256_hex(digest)?;
        validate_storage_token(category, "category")?;
        validate_storage_token(extension, "extension")?;
        Ok(format!(
            "{OBJECTS_DIR}/{AUXILIARY_DIR}/{category}/{}/{}/{digest}.{extension}",
            &digest[0..2],
            &digest[2..4]
        ))
    }

    /// Publish an opaque auxiliary payload at its deterministic path.
    ///
    /// Uses the same owner, live identity and writable fencing order as
    /// [`Volume::publish`], and the same staged, fsynced, digest-verified rename
    /// protocol. The caller stores the returned path and its digest in the
    /// database; the payload itself never enters a database column.
    ///
    /// # Errors
    /// Same failures as [`Volume::publish`], plus an invalid category/extension.
    pub fn publish_auxiliary(
        &self,
        presented_epoch: u64,
        category: &str,
        extension: &str,
        digest: &str,
        content: impl Read,
    ) -> Result<PublishedObject, StorageError> {
        self.assert_owner(presented_epoch)?;
        self.verify_identity()?;
        self.assert_writable()?;
        validate_sha256_hex(digest)?;
        let relative_path = Self::auxiliary_relative_path(category, digest, extension)?;
        self.publish_relative(&relative_path, digest, content)
    }

    fn publish_relative(
        &self,
        relative_path: &str,
        digest: &str,
        mut content: impl Read,
    ) -> Result<PublishedObject, StorageError> {
        // Re-check identity at the creation point: the containment walk below
        // re-verifies the marker through the opened root handle before any
        // directory or file is created.
        self.verify_identity()?;
        let target = self.contained_target(relative_path, true)?;
        let staging_dir = self.contained_dir(&[STAGING_DIR], false)?;
        let staging_path = staging_dir.child(OsStr::new(&format!(
            "{}.part",
            PublicId::<kind::StorageVolume>::generate()
        )));
        let (staged_size, computed) = Self::stage(&staging_path, &mut content)?;
        if computed != digest {
            let _ = fs::remove_file(&staging_path);
            return Err(StorageError::DigestMismatch {
                expected: digest.to_owned(),
                actual: computed,
            });
        }

        match fs::symlink_metadata(&target.path) {
            Ok(existing) if existing.file_type().is_symlink() || !existing.is_file() => {
                let _ = fs::remove_file(&staging_path);
                return Err(StorageError::ContainmentViolation {
                    path: bounded(relative_path),
                    detail: "existing destination is not a regular object",
                });
            }
            Ok(_) => {
                crate::metrics::WORK.record_existing_object_check();
                let existing = Self::digest_of_path(&target.path)?;
                let _ = fs::remove_file(&staging_path);
                if existing == digest {
                    return Ok(PublishedObject {
                        relative_path: relative_path.to_owned(),
                        byte_size: staged_size,
                        reused: true,
                    });
                }
                return Err(StorageError::ExistingObjectCorrupt {
                    relative_path: relative_path.to_owned(),
                });
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                let _ = fs::remove_file(&staging_path);
                return Err(StorageError::io(
                    "stat object destination",
                    Some(&target.path),
                    error,
                ));
            }
        }

        crate::metrics::WORK.record_publication();
        fs::rename(&staging_path, &target.path).map_err(|error| {
            let _ = fs::remove_file(&staging_path);
            StorageError::io("rename staged object", Some(&target.path), error)
        })?;
        target.sync_parent()?;
        Ok(PublishedObject {
            relative_path: relative_path.to_owned(),
            byte_size: staged_size,
            reused: false,
        })
    }

    /// Read one published object through the containment boundary.
    ///
    /// The parent chain is opened component by component with a no-follow
    /// identity check and the final component is rejected if it is a symlink or
    /// was replaced between the identity check and the open. Reading therefore
    /// cannot be redirected outside the verified object root.
    ///
    /// # Errors
    /// Returns [`StorageError::ContainmentViolation`] for a symlinked/replaced
    /// component, [`StorageError::UnsafePath`] for a path outside `objects/`, and
    /// [`StorageError::Io`] for a missing or unreadable object.
    pub fn read_object(&self, relative_path: &str) -> Result<Vec<u8>, StorageError> {
        let mut file = self.open_object(relative_path)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .map_err(|error| StorageError::io("read object", None, error))?;
        Ok(bytes)
    }

    /// Open one published object for streaming through the containment boundary.
    ///
    /// The returned handle refers to the verified inode, so a replacement of the
    /// path after validation cannot redirect the reader.
    ///
    /// # Errors
    /// Same as [`Volume::read_object`].
    pub fn open_object(&self, relative_path: &str) -> Result<File, StorageError> {
        self.verify_identity()?;
        let target = self.contained_target(relative_path, false)?;
        let before = fs::symlink_metadata(&target.path)
            .map_err(|error| StorageError::io("stat object", Some(&target.path), error))?;
        if before.file_type().is_symlink() || !before.is_file() {
            return Err(StorageError::ContainmentViolation {
                path: bounded(relative_path),
                detail: "object is not a regular file",
            });
        }
        let file = File::open(&target.path)
            .map_err(|error| StorageError::io("open object", Some(&target.path), error))?;
        verify_open_identity(&before, &file, relative_path)?;
        Ok(file)
    }

    /// Remove one published object through the containment boundary.
    ///
    /// Returns `false` when the object is already absent. A symlinked or
    /// non-regular path is refused instead of being followed.
    ///
    /// # Errors
    /// Returns [`StorageError::ContainmentViolation`] for a symlink/non-regular
    /// entry and [`StorageError::Io`] for a failed removal.
    pub fn remove_object(&self, relative_path: &str) -> Result<bool, StorageError> {
        self.verify_identity()?;
        let target = self.contained_target(relative_path, false)?;
        match fs::symlink_metadata(&target.path) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
                Err(StorageError::ContainmentViolation {
                    path: bounded(relative_path),
                    detail: "remove target is not a regular object",
                })
            }
            Ok(_) => {
                fs::remove_file(&target.path).map_err(|error| {
                    StorageError::io("remove object", Some(&target.path), error)
                })?;
                target.sync_parent()?;
                Ok(true)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(StorageError::io("stat object", Some(&target.path), error)),
        }
    }

    /// Resolve an object destination through the verified no-follow chain.
    fn contained_target(
        &self,
        relative_path: &str,
        create: bool,
    ) -> Result<ContainedTarget, StorageError> {
        // Validate the lexical shape first: absolute paths, `..` and paths that
        // do not start at `objects/` are rejected before the filesystem is touched.
        self.object_path_impl(relative_path)?;
        let relative = Path::new(relative_path);
        let mut names: Vec<&OsStr> = Vec::new();
        for component in relative.components() {
            match component {
                Component::Normal(name) => names.push(name),
                _ => {
                    return Err(StorageError::UnsafePath {
                        path: bounded(relative_path),
                    });
                }
            }
        }
        let (parent_components, file_name) = names.split_at(names.len().saturating_sub(1));
        let file_name = file_name.first().ok_or_else(|| StorageError::UnsafePath {
            path: bounded(relative_path),
        })?;
        let parent = self.contained_dir_os(parent_components, create)?;
        Ok(ContainedTarget {
            path: parent.child(file_name),
            parent,
        })
    }

    /// Resolve a fixed directory below the volume root through the same
    /// no-follow chain.
    fn contained_dir(
        &self,
        components: &[&str],
        create: bool,
    ) -> Result<ContainedDir, StorageError> {
        let names: Vec<&OsStr> = components.iter().map(OsStr::new).collect();
        self.contained_dir_os(&names, create)
    }

    #[allow(clippy::unnecessary_wraps)] // keeps one call shape across platforms
    fn contained_dir_os(
        &self,
        components: &[&OsStr],
        create: bool,
    ) -> Result<ContainedDir, StorageError> {
        self.verify_identity()?;
        #[cfg(target_os = "linux")]
        {
            let mut directory = File::open(&self.root).map_err(|error| {
                StorageError::io("open volume root directory", Some(&self.root), error)
            })?;
            let marker = read_marker_bounded(&proc_fd_path(&directory, OsStr::new("")))?;
            let expected = self.public_id.to_hyphenated();
            if marker.as_deref() != Some(expected.as_str()) {
                return Err(StorageError::VolumeIdentityMismatch {
                    expected,
                    found: marker,
                });
            }
            for name in components {
                let child = proc_fd_path(&directory, name);
                if create {
                    match fs::create_dir(&child) {
                        Ok(()) => {}
                        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                        Err(error) => {
                            return Err(StorageError::io(
                                "create object directory",
                                Some(&child),
                                error,
                            ));
                        }
                    }
                }
                let before = fs::symlink_metadata(&child).map_err(|error| {
                    StorageError::io("stat object directory", Some(&child), error)
                })?;
                if before.file_type().is_symlink() {
                    return Err(StorageError::ContainmentViolation {
                        path: bounded(&child.to_string_lossy()),
                        detail: "object directory component is a symlink",
                    });
                }
                if !before.is_dir() {
                    return Err(StorageError::ContainmentViolation {
                        path: bounded(&child.to_string_lossy()),
                        detail: "object directory component is not a directory",
                    });
                }
                let next = File::open(&child).map_err(|error| {
                    StorageError::io("open object directory", Some(&child), error)
                })?;
                verify_open_identity(&before, &next, &child.to_string_lossy())?;
                directory = next;
            }
            Ok(ContainedDir::Fd(directory))
        }
        #[cfg(not(target_os = "linux"))]
        {
            // Portable fallback: canonicalise the parent and require it to equal
            // the canonical root plus the lexical components. This rejects
            // symlinked parents but cannot fully close a concurrent swap between
            // the check and the following path operation; Linux uses the
            // descriptor-relative path above.
            let mut path = self.root.clone();
            for name in components {
                path.push(name);
            }
            if create {
                fs::create_dir_all(&path).map_err(|error| {
                    StorageError::io("create object directory", Some(&path), error)
                })?;
            }
            let canonical_root = fs::canonicalize(&self.root).map_err(|error| {
                StorageError::io("canonicalize volume root", Some(&self.root), error)
            })?;
            let canonical = fs::canonicalize(&path).map_err(|error| {
                StorageError::io("canonicalize object directory", Some(&path), error)
            })?;
            let expected = components.iter().fold(canonical_root, |mut base, name| {
                base.push(name);
                base
            });
            if canonical != expected {
                return Err(StorageError::ContainmentViolation {
                    path: bounded(&path.to_string_lossy()),
                    detail: "object directory resolves outside the verified volume",
                });
            }
            Ok(ContainedDir::Path(canonical))
        }
    }

    fn stage(staging_path: &Path, content: &mut impl Read) -> Result<(u64, String), StorageError> {
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(staging_path)
            .map_err(|error| StorageError::io("create staging file", Some(staging_path), error))?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0_u8; 64 * 1024];
        let mut written: u64 = 0;
        loop {
            let read = content
                .read(&mut buffer)
                .map_err(|error| StorageError::io("read source", None, error))?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            file.write_all(&buffer[..read]).map_err(|error| {
                StorageError::io("write staging file", Some(staging_path), error)
            })?;
            written = written.saturating_add(u64::try_from(read).map_err(|_| {
                StorageError::io(
                    "count staged bytes",
                    Some(staging_path),
                    io::Error::other("read length overflow"),
                )
            })?);
        }
        file.sync_all()
            .map_err(|error| StorageError::io("fsync staging file", Some(staging_path), error))?;
        Ok((written, hex_lower(&hasher.finalize())))
    }

    fn digest_of_path(path: &Path) -> Result<String, StorageError> {
        let mut file = File::open(path)
            .map_err(|error| StorageError::io("open existing object", Some(path), error))?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0_u8; 64 * 1024];
        loop {
            let read = file
                .read(&mut buffer)
                .map_err(|error| StorageError::io("read existing object", Some(path), error))?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        Ok(hex_lower(&hasher.finalize()))
    }

    /// Remove staging leftovers older than `older_than`.
    ///
    /// Publication is atomic, so any staging file is an interrupted attempt. The
    /// grace period keeps a concurrently publishing process's file safe. Live
    /// identity is verified first, so a lost mount cannot redirect the cleanup
    /// into the underlying mount-point directory.
    ///
    /// # Errors
    /// Returns [`StorageError`] when the volume identity cannot be verified or the
    /// staging directory cannot be read/cleaned.
    pub fn recover_staging(&self, older_than: Duration) -> Result<Vec<PathBuf>, StorageError> {
        self.verify_identity()?;
        // The staging directory travels through the same no-follow containment
        // chain, so a replaced `.staging` symlink cannot redirect deletion.
        let staging = self.contained_dir(&[STAGING_DIR], false)?;
        let staging_path = staging.path();
        let entries = match fs::read_dir(&staging_path) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => {
                return Err(StorageError::io(
                    "read staging directory",
                    Some(&staging_path),
                    error,
                ));
            }
        };
        let now = SystemTime::now();
        let mut removed = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| {
                StorageError::io("read staging entry", Some(&staging_path), error)
            })?;
            let path = entry.path();
            let metadata = entry
                .metadata()
                .map_err(|error| StorageError::io("stat staging entry", Some(&path), error))?;
            if metadata.file_type().is_symlink() || !metadata.is_file() {
                // Never follow a planted link; leave it for the operator.
                continue;
            }
            let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            let age = now.duration_since(modified).unwrap_or_default();
            if age >= older_than {
                fs::remove_file(&path)
                    .map_err(|error| StorageError::io("remove staging file", Some(&path), error))?;
                removed.push(path);
            }
        }
        if !removed.is_empty() {
            staging.sync()?;
        }
        Ok(removed)
    }

    /// Walk published objects, returning count and bytes (staging excluded).
    ///
    /// # Errors
    /// Returns [`StorageError`] when the object root cannot be walked.
    pub fn inventory(&self) -> Result<Inventory, StorageError> {
        let mut inventory = Inventory::default();
        let objects = self.root.join(OBJECTS_DIR);
        walk(&objects, &mut inventory)?;
        Ok(inventory)
    }

    /// Delete one object when no pin or playback reference protects it.
    ///
    /// Fencing order is owner epoch, then live volume identity, then pin and
    /// playback refusal. Identity is verified before the object path is touched,
    /// so a lost mount cannot delete a same-named file at the mount point.
    ///
    /// # Errors
    /// Returns [`StorageError::ReclaimRefused`] for a pin/playback reference or a
    /// missing object, and stale-owner/identity/IO errors otherwise.
    pub fn reclaim(
        &self,
        relative_path: &str,
        authorization: &ReclaimAuthorization,
    ) -> Result<ReclaimedObject, StorageError> {
        self.assert_owner(authorization.owner_epoch)?;
        self.verify_identity()?;
        if authorization.pinned {
            return Err(StorageError::ReclaimRefused {
                reason: ReclaimRefusal::Pinned,
            });
        }
        if authorization.active_playback {
            return Err(StorageError::ReclaimRefused {
                reason: ReclaimRefusal::ActivePlayback,
            });
        }
        let target = self.contained_target(relative_path, false)?;
        let metadata = match fs::symlink_metadata(&target.path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(StorageError::ReclaimRefused {
                    reason: ReclaimRefusal::NotFound,
                });
            }
            Err(error) => {
                return Err(StorageError::io("stat object", Some(&target.path), error));
            }
        };
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(StorageError::ContainmentViolation {
                path: bounded(relative_path),
                detail: "reclaim target is not a regular object",
            });
        }
        let byte_size = metadata.len();
        fs::remove_file(&target.path)
            .map_err(|error| StorageError::io("remove object", Some(&target.path), error))?;
        target.sync_parent()?;
        Ok(ReclaimedObject {
            relative_path: relative_path.to_owned(),
            byte_size,
        })
    }

    fn assert_writable(&self) -> Result<(), StorageError> {
        if !self.status.accepts_writes() {
            return Err(StorageError::VolumeNotWritable {
                status: self.status,
            });
        }
        Ok(())
    }

    /// Verify that a presented owner epoch is still current.
    ///
    /// # Errors
    /// Returns [`StorageError::StaleOwner`] for an older epoch.
    pub fn assert_owner(&self, presented_epoch: u64) -> Result<(), StorageError> {
        if presented_epoch != self.owner_epoch {
            return Err(StorageError::StaleOwner {
                current_epoch: self.owner_epoch,
                presented_epoch,
            });
        }
        Ok(())
    }
}

/// One candidate volume for new placement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacementCandidate {
    /// Database key.
    pub volume_id: i64,
    /// Public identifier.
    pub public_id: PublicId<kind::StorageVolume>,
    /// Lower values are preferred.
    pub priority: i32,
    /// Free bytes reserved below which the volume is not eligible.
    pub min_free_bytes: u64,
    /// Current status.
    pub status: VolumeStatus,
}

/// Choose a placement volume by priority, then free space, then stable id.
///
/// A locked/missing volume is never eligible. The required bytes plus the
/// configured reserve must fit. Returns `None` rather than writing into a volume
/// that cannot prove capacity.
#[must_use]
pub fn select_placement(
    candidates: &[PlacementCandidate],
    required_bytes: u64,
    available: impl Fn(i64) -> Option<u64>,
) -> Option<&PlacementCandidate> {
    let mut eligible: Vec<(&PlacementCandidate, u64)> = candidates
        .iter()
        .filter(|candidate| candidate.status == VolumeStatus::Active)
        .filter_map(|candidate| {
            let free = available(candidate.volume_id)?;
            let needed = candidate.min_free_bytes.saturating_add(required_bytes);
            (free >= needed).then_some((candidate, free))
        })
        .collect();
    eligible.sort_by(|(left, left_free), (right, right_free)| {
        left.priority
            .cmp(&right.priority)
            .then_with(|| right_free.cmp(left_free))
            .then_with(|| left.volume_id.cmp(&right.volume_id))
    });
    eligible.first().map(|(candidate, _)| *candidate)
}

/// Stored media formats, mirrored from the database check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaFormat {
    /// MPEG-1 Audio Layer III.
    Mp3,
    /// Free Lossless Audio Codec.
    Flac,
    /// MPEG-4 audio.
    M4a,
    /// Ogg container.
    Ogg,
    /// Opus.
    Opus,
    /// Uncompressed WAV.
    Wav,
}

impl MediaFormat {
    /// Parse the schema/format spelling.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "mp3" => Some(Self::Mp3),
            "flac" => Some(Self::Flac),
            "m4a" => Some(Self::M4a),
            "ogg" => Some(Self::Ogg),
            "opus" => Some(Self::Opus),
            "wav" => Some(Self::Wav),
            _ => None,
        }
    }

    /// Extension used in deterministic paths.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Flac => "flac",
            Self::M4a => "m4a",
            Self::Ogg => "ogg",
            Self::Opus => "opus",
            Self::Wav => "wav",
        }
    }
}

/// Result of a successful publication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedObject {
    /// Deterministic relative path.
    pub relative_path: String,
    /// Verified byte size.
    pub byte_size: u64,
    /// Whether identical content already existed (no new bytes written).
    pub reused: bool,
}

/// Pin/playback state presented by the caller before reclaim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReclaimAuthorization {
    /// Volume owner epoch.
    pub owner_epoch: u64,
    /// Whether any database pin protects the asset.
    pub pinned: bool,
    /// Whether an active playback session references the asset.
    pub active_playback: bool,
}

/// Verified reclamation result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReclaimedObject {
    /// The removed relative path.
    pub relative_path: String,
    /// Bytes removed, measured before unlink.
    pub byte_size: u64,
}

/// Published object inventory.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Inventory {
    /// Number of files.
    pub objects: u64,
    /// Total bytes.
    pub bytes: u64,
}

/// A directory handle/path whose chain was verified against the volume root.
enum ContainedDir {
    /// Linux: an opened directory descriptor. Children resolve through
    /// `/proc/self/fd/<n>`, which is inode-based and immune to a later path swap.
    #[cfg(target_os = "linux")]
    Fd(File),
    /// Portable fallback: a canonical directory path checked against the root.
    #[cfg(not(target_os = "linux"))]
    Path(PathBuf),
}

impl ContainedDir {
    fn child(&self, name: &OsStr) -> PathBuf {
        match self {
            #[cfg(target_os = "linux")]
            Self::Fd(file) => proc_fd_path(file, name),
            #[cfg(not(target_os = "linux"))]
            Self::Path(path) => path.join(name),
        }
    }

    fn path(&self) -> PathBuf {
        match self {
            #[cfg(target_os = "linux")]
            Self::Fd(file) => proc_fd_path(file, OsStr::new("")),
            #[cfg(not(target_os = "linux"))]
            Self::Path(path) => path.clone(),
        }
    }

    fn sync(&self) -> Result<(), StorageError> {
        match self {
            #[cfg(target_os = "linux")]
            Self::Fd(file) => file
                .sync_all()
                .map_err(|error| StorageError::io("fsync object directory", None, error)),
            #[cfg(not(target_os = "linux"))]
            Self::Path(path) => sync_directory(path),
        }
    }
}

/// A resolved object destination plus the verified parent directory.
struct ContainedTarget {
    path: PathBuf,
    parent: ContainedDir,
}

impl ContainedTarget {
    fn sync_parent(&self) -> Result<(), StorageError> {
        self.parent.sync()
    }
}

#[cfg(target_os = "linux")]
fn proc_fd_path(directory: &File, name: &OsStr) -> PathBuf {
    use std::os::fd::AsRawFd;
    PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd())).join(name)
}

/// Compare the identity of a path entry with the handle just opened for it.
///
/// A writer that replaces a component between the no-follow stat and the open is
/// detected here instead of being followed.
#[cfg(unix)]
fn verify_open_identity(
    expected: &fs::Metadata,
    file: &File,
    path: &str,
) -> Result<(), StorageError> {
    use std::os::unix::fs::MetadataExt;
    let actual = file
        .metadata()
        .map_err(|error| StorageError::io("stat opened object", None, error))?;
    if (actual.dev(), actual.ino()) != (expected.dev(), expected.ino()) {
        return Err(StorageError::ContainmentViolation {
            path: bounded(path),
            detail: "opened entry changed identity during the operation",
        });
    }
    Ok(())
}

#[cfg(not(unix))]
fn verify_open_identity(
    _expected: &fs::Metadata,
    _file: &File,
    _path: &str,
) -> Result<(), StorageError> {
    Ok(())
}

fn walk(directory: &Path, inventory: &mut Inventory) -> Result<(), StorageError> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(StorageError::io(
                "read object directory",
                Some(directory),
                error,
            ));
        }
    };
    for entry in entries {
        let entry =
            entry.map_err(|error| StorageError::io("read object entry", Some(directory), error))?;
        let file_type = entry
            .file_type()
            .map_err(|error| StorageError::io("stat object entry", Some(&entry.path()), error))?;
        if file_type.is_dir() {
            walk(&entry.path(), inventory)?;
        } else if file_type.is_file() {
            let metadata = entry
                .metadata()
                .map_err(|error| StorageError::io("stat object", Some(&entry.path()), error))?;
            inventory.objects = inventory.objects.saturating_add(1);
            inventory.bytes = inventory.bytes.saturating_add(metadata.len());
        }
    }
    Ok(())
}

fn write_marker(root: &Path, content: &str) -> Result<(), StorageError> {
    let marker = root.join(MARKER_FILE);
    let staging = root.join(STAGING_DIR).join(format!("{MARKER_FILE}.part"));
    let mut file = File::create(&staging)
        .map_err(|error| StorageError::io("create volume marker", Some(&staging), error))?;
    file.write_all(content.as_bytes())
        .map_err(|error| StorageError::io("write volume marker", Some(&staging), error))?;
    file.sync_all()
        .map_err(|error| StorageError::io("fsync volume marker", Some(&staging), error))?;
    fs::rename(&staging, &marker)
        .map_err(|error| StorageError::io("publish volume marker", Some(&marker), error))?;
    sync_directory(root)
}

fn sync_directory(directory: &Path) -> Result<(), StorageError> {
    let handle = File::open(directory)
        .map_err(|error| StorageError::io("open directory for fsync", Some(directory), error))?;
    handle
        .sync_all()
        .map_err(|error| StorageError::io("fsync directory", Some(directory), error))
}

fn parse_marker(content: &str) -> Option<String> {
    content.lines().find_map(|line| {
        line.trim()
            .strip_prefix("volume_id=")
            .map(|value| value.trim().to_owned())
    })
}

/// Read the marker with a bounded allocation budget.
///
/// A missing, non-regular or oversized marker yields `None` so the caller reports
/// an identity mismatch rather than trusting unreadable content.
fn read_marker_bounded(root: &Path) -> Result<Option<String>, StorageError> {
    let marker = root.join(MARKER_FILE);
    let metadata = match fs::metadata(&marker) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(StorageError::io("stat volume marker", Some(&marker), error)),
    };
    if !metadata.is_file() || metadata.len() > MAX_MARKER_BYTES {
        return Ok(None);
    }
    let file = match File::open(&marker) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(StorageError::io("open volume marker", Some(&marker), error)),
    };
    let mut content = String::new();
    match file
        .take(MAX_MARKER_BYTES.saturating_add(1))
        .read_to_string(&mut content)
    {
        Ok(_) => {}
        // Invalid UTF-8 is not a marker this process wrote.
        Err(error) if error.kind() == io::ErrorKind::InvalidData => return Ok(None),
        Err(error) => return Err(StorageError::io("read volume marker", Some(&marker), error)),
    }
    if u64::try_from(content.len()).unwrap_or(u64::MAX) > MAX_MARKER_BYTES {
        return Ok(None);
    }
    Ok(parse_marker(&content))
}

fn validate_storage_token(value: &str, label: &'static str) -> Result<(), StorageError> {
    let valid = !value.is_empty()
        && value.len() <= 32
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'
        });
    if valid {
        Ok(())
    } else {
        Err(StorageError::UnsafePath {
            path: format!("invalid {label}: {}", bounded(value)),
        })
    }
}

fn validate_sha256_hex(digest: &str) -> Result<(), StorageError> {
    if digest.len() != 64
        || !digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(StorageError::InvalidDigest {
            digest: bounded(digest),
        });
    }
    Ok(())
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(HEX[usize::from(byte >> 4)]));
        out.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    out
}

fn bounded(value: &str) -> String {
    value.chars().take(120).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "melodee-storage-unit-{name}-{}-{}",
            std::process::id(),
            PublicId::<kind::StorageVolume>::generate()
        ));
        let _ = fs::remove_dir_all(&root);
        root
    }

    fn volume(name: &str) -> (PathBuf, Volume) {
        let root = scratch(name);
        let volume = Volume::initialise(&root, PublicId::generate()).expect("initialise");
        (root, volume)
    }

    fn digest(content: &[u8]) -> String {
        hex_lower(&Sha256::digest(content))
    }

    #[test]
    fn deterministic_paths_are_stable_and_validated() {
        let digest = digest(b"content");
        let first =
            Volume::deterministic_relative_path("sha256", &digest, MediaFormat::Mp3).expect("path");
        let second =
            Volume::deterministic_relative_path("sha256", &digest, MediaFormat::Mp3).expect("path");
        assert_eq!(first, second);
        assert!(first.starts_with("objects/sha256/"));
        assert_eq!(first.rsplit_once('.').map(|(_, ext)| ext), Some("mp3"));
        assert!(Volume::deterministic_relative_path("sha256", "ABC", MediaFormat::Mp3).is_err());
        assert!(Volume::deterministic_relative_path("md5", &digest, MediaFormat::Mp3).is_err());
    }

    #[test]
    fn object_paths_cannot_escape_the_object_root() {
        let (root, volume) = volume("paths");
        assert!(volume.object_path("objects/sha256/aa/bb/file.mp3").is_ok());
        assert!(volume.object_path("/etc/passwd").is_err());
        assert!(volume.object_path("objects/../../etc/passwd").is_err());
        assert!(volume.object_path("elsewhere/file.mp3").is_err());
        assert!(volume.object_path("objects/a\0b").is_err());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn marker_must_match_the_registered_volume() {
        let root = scratch("marker");
        let registered = PublicId::<kind::StorageVolume>::generate();
        Volume::initialise(&root, registered).expect("initialise");
        let reopened = Volume::open(&root, registered, 1, VolumeStatus::Active);
        assert!(reopened.is_ok());
        let other = Volume::open(&root, PublicId::generate(), 1, VolumeStatus::Active)
            .expect_err("mismatched marker");
        assert_eq!(other.reason_code(), "storage.volume_identity_mismatch");

        // A marker larger than the bounded read limit is never trusted, even if
        // its first line names the expected volume.
        let marker = root.join(MARKER_FILE);
        let original = fs::read_to_string(&marker).expect("marker");
        fs::write(&marker, format!("{original}{}", "x".repeat(2048))).expect("oversized marker");
        let oversized =
            Volume::open(&root, registered, 1, VolumeStatus::Active).expect_err("oversized marker");
        assert_eq!(oversized.reason_code(), "storage.volume_identity_mismatch");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn empty_directory_is_not_a_volume() {
        let root = scratch("empty");
        fs::create_dir_all(&root).expect("dir");
        let error = Volume::open(&root, PublicId::generate(), 1, VolumeStatus::Active)
            .expect_err("no marker");
        assert_eq!(error.reason_code(), "storage.volume_identity_mismatch");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn free_space_probe_returns_positive_bytes_for_a_real_directory() {
        let (root, volume) = volume("space");
        let bytes = volume.available_bytes().expect("df probe");
        assert!(bytes > 0, "available bytes {bytes}");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn placement_prefers_priority_then_free_space_and_skips_locked_or_small_volumes() {
        let candidate = |id, priority, min_free, status| PlacementCandidate {
            volume_id: id,
            public_id: PublicId::generate(),
            priority,
            min_free_bytes: min_free,
            status,
        };
        let candidates = vec![
            candidate(1, 100, 0, VolumeStatus::Active),
            candidate(2, 10, 0, VolumeStatus::Locked),
            candidate(3, 10, 0, VolumeStatus::Active),
            candidate(4, 10, 0, VolumeStatus::Active),
            candidate(5, 1, 900, VolumeStatus::Active),
        ];
        let free = |id| match id {
            1 | 2 => Some(10_000),
            3 => Some(5_000),
            4 => Some(8_000),
            5 => Some(2_000),
            _ => None,
        };
        let selected = select_placement(&candidates, 500, free).expect("candidate");
        assert_eq!(
            selected.volume_id, 5,
            "highest priority that fits the reserve"
        );
        let selected = select_placement(&candidates[..4], 500, free).expect("candidate");
        assert_eq!(
            selected.volume_id, 4,
            "more free space wins within a priority"
        );
        assert!(
            select_placement(&candidates, 10_001, free).is_none(),
            "no volume can prove the required capacity"
        );
        let unavailable = |_| None;
        assert!(select_placement(&candidates, 0, unavailable).is_none());
    }
}
