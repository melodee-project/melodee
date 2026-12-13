//! Hidden, signature-bound processing receipts (ADR-0067 C01/C02).
//!
//! When automatic ingestion fully processes a watched directory it writes a
//! hidden `.melodee-processed.json` receipt into that directory before
//! consumption is attempted. The receipt is durable, self-describing provenance:
//! it records the directory content signature at processing time, the ingest job,
//! a per-file digest and disposition, a timestamp and the Melodee version.
//!
//! The leading dot is load-bearing. [`crate::job_handlers::auto_ingest_signature`]
//! and the watcher walk skip hidden entries, so writing, invalidating or reading
//! the receipt can never change the directory signature or the quiescence state
//! (ADR-0067 C02). The durable audit of record remains the database; the receipt
//! is a janitor signal and an operator-visible provenance artifact.
//!
//! Receipt writing is best-effort: every failure here is reported to the caller,
//! which audits it and continues. Ingestion never fails because a receipt could
//! not be written (ADR-0067 C01).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::Digest as _;

/// Hidden receipt file name.
pub const RECEIPT_FILE_NAME: &str = ".melodee-processed.json";
/// Hidden path a stale receipt is moved to when it is invalidated.
pub const INVALIDATED_RECEIPT_FILE_NAME: &str = ".melodee-processed.invalid.json";
/// Current receipt schema version.
pub const RECEIPT_SCHEMA_VERSION: u32 = 1;
/// Hard bound on a receipt read; a receipt is a small provenance record.
pub const RECEIPT_MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Hard bound on the per-file list accepted from a receipt.
pub const RECEIPT_MAX_FILES: usize = 20_000;
/// Longest accepted relative path in a receipt.
pub const RECEIPT_MAX_PATH_CHARS: usize = 4_096;

/// Why a receipt could not be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiptError {
    /// The receipt is a symlink or is not a regular file.
    Unsafe,
    /// The receipt exceeds [`RECEIPT_MAX_BYTES`].
    Oversized,
    /// The receipt is not valid JSON, has the wrong shape, or fails validation.
    Corrupt,
    /// The receipt schema version is newer than this build understands.
    UnsupportedVersion,
    /// The receipt could not be read.
    Unreadable,
}

impl ReceiptError {
    /// Stable reason code for the audit and dry-run report.
    #[must_use]
    pub fn reason_code(self) -> &'static str {
        match self {
            Self::Unsafe => "janitor.receipt.unsafe",
            Self::Oversized => "janitor.receipt.oversized",
            Self::Corrupt => "janitor.receipt.corrupt",
            Self::UnsupportedVersion => "janitor.receipt.version",
            Self::Unreadable => "janitor.receipt.unreadable",
        }
    }
}

/// One file recorded by a receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptFile {
    /// Path relative to the processed directory, using `/`.
    pub path: String,
    /// Lowercase SHA-256 content digest.
    pub digest: String,
    /// Byte size at processing time.
    pub size: u64,
    /// What ingestion did with the file.
    pub disposition: String,
}

impl ReceiptFile {
    /// Whether the disposition authorizes the file as committed catalog media
    /// (`track:<id>`, `release-artwork:<role>` or `artist-artwork:<role>`).
    #[must_use]
    pub fn is_catalog_content(&self) -> bool {
        self.disposition.starts_with("track:")
            || self.disposition.starts_with("release-artwork:")
            || self.disposition.starts_with("artist-artwork:")
    }

    /// Whether the disposition is a re-use of already committed catalog bytes.
    #[must_use]
    pub fn is_reused(&self) -> bool {
        self.disposition == "reused"
    }
}

/// A hidden processing receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessingReceipt {
    /// Receipt schema version.
    pub schema_version: u32,
    /// Directory content signature at processing time (ADR-0051 C02 facts,
    /// direct regular non-hidden files only).
    pub signature: String,
    /// Recursive subtree signature at processing time. The receipt is bound to
    /// the whole directory, so a parent cannot be reclaimed while a verified
    /// child changed.
    pub subtree_signature: String,
    /// Ingest job public identity.
    pub job_id: String,
    /// Inbound-relative directory path.
    pub source_path: String,
    /// Inbound drop directory, inbound-relative.
    pub drop_directory: String,
    /// Processing instant, epoch milliseconds.
    pub processed_at_ms: u64,
    /// Melodee version that wrote the receipt.
    pub melodee_version: String,
    /// Every visible regular file in the directory at processing time.
    pub files: Vec<ReceiptFile>,
}

impl ProcessingReceipt {
    /// Whether the receipt was written for the directory's current signature.
    #[must_use]
    pub fn matches_signature(&self, signature: &str) -> bool {
        self.signature == signature
    }

    /// Content digests that describe catalog content (tracks and artwork).
    #[must_use]
    pub fn catalog_digests(&self) -> Vec<String> {
        self.files
            .iter()
            .filter(|file| file.is_catalog_content() || file.is_reused())
            .map(|file| file.digest.clone())
            .collect()
    }

    /// Every recorded digest, for a conservative cross-check.
    #[must_use]
    pub fn all_digests(&self) -> Vec<String> {
        self.files.iter().map(|file| file.digest.clone()).collect()
    }
}

/// Hidden receipt path inside one directory.
#[must_use]
pub fn receipt_path(directory: &Path) -> PathBuf {
    directory.join(RECEIPT_FILE_NAME)
}

/// Read and validate the hidden receipt of one directory.
///
/// Returns `Ok(None)` when the directory has no receipt. Any unsafe, oversized,
/// unreadable, corrupt or unsupported receipt is an error so the janitor can
/// fail closed to report-only (ADR-0067 C03/C10).
///
/// # Errors
/// Returns [`ReceiptError`] when a receipt exists but cannot be trusted.
pub fn read(directory: &Path) -> Result<Option<ProcessingReceipt>, ReceiptError> {
    let path = receipt_path(directory);
    let metadata = match std::fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(ReceiptError::Unreadable),
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(ReceiptError::Unsafe);
    }
    if metadata.len() > RECEIPT_MAX_BYTES {
        return Err(ReceiptError::Oversized);
    }
    let bytes = std::fs::read(&path).map_err(|_| ReceiptError::Unreadable)?;
    let receipt: ProcessingReceipt =
        serde_json::from_slice(&bytes).map_err(|_| ReceiptError::Corrupt)?;
    validate(&receipt)?;
    Ok(Some(receipt))
}

/// Validate the structure and bounds of a parsed receipt.
///
/// # Errors
/// Returns [`ReceiptError`] describing the first invalid field.
pub fn validate(receipt: &ProcessingReceipt) -> Result<(), ReceiptError> {
    if receipt.schema_version > RECEIPT_SCHEMA_VERSION {
        return Err(ReceiptError::UnsupportedVersion);
    }
    if receipt.schema_version == 0 {
        return Err(ReceiptError::Corrupt);
    }
    if !is_sha256_hex(&receipt.signature) || !is_sha256_hex(&receipt.subtree_signature) {
        return Err(ReceiptError::Corrupt);
    }
    if receipt.source_path.trim().is_empty()
        || receipt.files.len() > RECEIPT_MAX_FILES
        || receipt.melodee_version.trim().is_empty()
    {
        return Err(ReceiptError::Corrupt);
    }
    let mut seen = std::collections::BTreeSet::new();
    for file in &receipt.files {
        if !is_safe_relative(&file.path)
            || file.path.chars().count() > RECEIPT_MAX_PATH_CHARS
            || !is_sha256_hex(&file.digest)
            || !disposition_is_valid(&file.disposition)
            || !seen.insert(file.path.as_str())
        {
            return Err(ReceiptError::Corrupt);
        }
    }
    Ok(())
}

/// Write the hidden receipt atomically, replacing any existing receipt.
///
/// The temporary name is hidden too, so an interrupted write can never change
/// the directory signature or leave a visible artifact.
///
/// # Errors
/// Returns the underlying I/O error when the directory is not writable or the
/// rename fails. Callers treat this as best-effort (ADR-0067 C01).
pub fn write(directory: &Path, receipt: &ProcessingReceipt) -> std::io::Result<()> {
    validate(receipt).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "receipt failed validation",
        )
    })?;
    let encoded = serde_json::to_vec(receipt).map_err(std::io::Error::other)?;
    let temporary = directory.join(format!(
        "{RECEIPT_FILE_NAME}.tmp-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos())
    ));
    std::fs::write(&temporary, &encoded)?;
    match std::fs::rename(&temporary, receipt_path(directory)) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = std::fs::remove_file(&temporary);
            Err(error)
        }
    }
}

/// Move a stale receipt aside so the directory becomes an ordinary candidate
/// again while preserving the provenance of the invalidated version.
///
/// The rename target is hidden as well, so the directory signature is unchanged.
/// Idempotent: a second invalidation sees no current receipt and succeeds.
///
/// # Errors
/// Returns the underlying I/O error when the receipt cannot be moved.
pub fn invalidate(directory: &Path) -> std::io::Result<()> {
    let current = receipt_path(directory);
    match std::fs::symlink_metadata(&current) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "receipt is unsafe",
            ));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    }
    std::fs::rename(&current, directory.join(INVALIDATED_RECEIPT_FILE_NAME))
}

/// Stable disposition for a committed Track.
#[must_use]
pub fn disposition_track(track_public_id: &str) -> String {
    format!("track:{track_public_id}")
}

/// Stable disposition for release artwork.
#[must_use]
pub fn disposition_release_artwork(role: &str) -> String {
    format!("release-artwork:{role}")
}

/// Stable disposition for artist artwork.
#[must_use]
pub fn disposition_artist_artwork(role: &str) -> String {
    format!("artist-artwork:{role}")
}

/// Stable disposition for re-used catalog bytes.
#[must_use]
pub fn disposition_reused() -> String {
    "reused".to_owned()
}

/// Stable disposition for a sidecar.
#[must_use]
pub fn disposition_sidecar() -> String {
    "sidecar".to_owned()
}

/// Stable disposition for a file ingestion deliberately skipped.
#[must_use]
pub fn disposition_skipped(reason: &str) -> String {
    format!("skipped:{reason}")
}

fn disposition_is_valid(value: &str) -> bool {
    if matches!(value, "reused" | "sidecar") {
        return true;
    }
    for prefix in ["track:", "release-artwork:", "artist-artwork:", "skipped:"] {
        if let Some(rest) = value.strip_prefix(prefix) {
            return !rest.trim().is_empty() && rest.len() <= 128;
        }
    }
    false
}

fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn is_safe_relative(value: &str) -> bool {
    if value.trim().is_empty() || value.starts_with('/') || value.contains('\0') {
        return false;
    }
    value
        .split('/')
        .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Compute the lowercase SHA-256 digest of one regular file.
///
/// # Errors
/// Returns the underlying I/O error when the file cannot be read.
pub fn digest_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = sha2::Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    let mut read = std::io::Read::read(&mut file, &mut buffer)?;
    while read > 0 {
        hasher.update(&buffer[..read]);
        read = std::io::Read::read(&mut file, &mut buffer)?;
    }
    let hash = hasher.finalize();
    let mut out = String::with_capacity(64);
    for byte in hash {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        root: PathBuf,
    }

    impl Fixture {
        fn create() -> Self {
            let root = std::env::temp_dir().join(format!(
                "melodee-receipt-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |duration| duration.as_nanos())
            ));
            std::fs::create_dir_all(&root).expect("fixture");
            Self { root }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn sample(files: Vec<ReceiptFile>) -> ProcessingReceipt {
        ProcessingReceipt {
            schema_version: RECEIPT_SCHEMA_VERSION,
            signature: "a".repeat(64),
            subtree_signature: "d".repeat(64),
            job_id: "00000000-0000-0000-0000-000000000001".to_owned(),
            source_path: "incoming/Album".to_owned(),
            drop_directory: "incoming".to_owned(),
            processed_at_ms: 1_700_000_000_000,
            melodee_version: "1.7.0".to_owned(),
            files,
        }
    }

    #[test]
    fn receipt_round_trips_and_is_hidden() {
        let fixture = Fixture::create();
        let receipt = sample(vec![ReceiptFile {
            path: "01 Track.flac".to_owned(),
            digest: "b".repeat(64),
            size: 12,
            disposition: disposition_track("00000000-0000-0000-0000-000000000002"),
        }]);
        write(&fixture.root, &receipt).expect("write");
        assert!(fixture.root.join(RECEIPT_FILE_NAME).is_file());
        assert!(RECEIPT_FILE_NAME.starts_with('.'));
        assert_eq!(read(&fixture.root).expect("read"), Some(receipt));
    }

    #[test]
    fn absent_receipt_is_not_an_error() {
        let fixture = Fixture::create();
        assert_eq!(read(&fixture.root).expect("read"), None);
    }

    #[test]
    fn corrupt_and_unsafe_receipts_fail_closed() {
        let fixture = Fixture::create();
        std::fs::write(fixture.root.join(RECEIPT_FILE_NAME), b"{not json").expect("write");
        assert_eq!(read(&fixture.root), Err(ReceiptError::Corrupt));

        std::fs::write(fixture.root.join(RECEIPT_FILE_NAME), b"{}").expect("write");
        assert_eq!(read(&fixture.root), Err(ReceiptError::Corrupt));

        let mut receipt = sample(Vec::new());
        receipt.schema_version = RECEIPT_SCHEMA_VERSION + 1;
        std::fs::write(
            fixture.root.join(RECEIPT_FILE_NAME),
            serde_json::to_vec(&receipt).expect("encode"),
        )
        .expect("write");
        assert_eq!(read(&fixture.root), Err(ReceiptError::UnsupportedVersion));

        let mut receipt = sample(Vec::new());
        receipt.files.push(ReceiptFile {
            path: "../escape".to_owned(),
            digest: "c".repeat(64),
            size: 1,
            disposition: disposition_sidecar(),
        });
        std::fs::write(
            fixture.root.join(RECEIPT_FILE_NAME),
            serde_json::to_vec(&receipt).expect("encode"),
        )
        .expect("write");
        assert_eq!(read(&fixture.root), Err(ReceiptError::Corrupt));
    }

    #[test]
    fn invalidation_moves_the_receipt_aside_idempotently() {
        let fixture = Fixture::create();
        write(&fixture.root, &sample(Vec::new())).expect("write");
        invalidate(&fixture.root).expect("invalidate");
        assert!(!fixture.root.join(RECEIPT_FILE_NAME).exists());
        assert!(fixture.root.join(INVALIDATED_RECEIPT_FILE_NAME).is_file());
        assert_eq!(read(&fixture.root).expect("read"), None);
        invalidate(&fixture.root).expect("second invalidation is a no-op");
    }

    #[test]
    fn dispositions_classify_and_validate() {
        assert!(
            ReceiptFile {
                path: "a".to_owned(),
                digest: "a".repeat(64),
                size: 1,
                disposition: disposition_track("x")
            }
            .is_catalog_content()
        );
        assert!(
            ReceiptFile {
                path: "a".to_owned(),
                digest: "a".repeat(64),
                size: 1,
                disposition: disposition_reused()
            }
            .is_reused()
        );
        assert!(
            !ReceiptFile {
                path: "a".to_owned(),
                digest: "a".repeat(64),
                size: 1,
                disposition: disposition_sidecar()
            }
            .is_catalog_content()
        );
        for value in [
            disposition_track("x"),
            disposition_release_artwork("primary"),
            disposition_artist_artwork("additional"),
            disposition_reused(),
            disposition_sidecar(),
            disposition_skipped("non-media"),
        ] {
            assert!(disposition_is_valid(&value), "{value}");
        }
        for value in ["", "track:", "unknown", "skipped:"] {
            assert!(!disposition_is_valid(value), "{value}");
        }
    }
}
