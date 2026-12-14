//! Bounded drop-janitor classification for the reserved inbound drop (ADR-0067).
//!
//! The janitor is a periodic job kind on the existing scheduler. This module owns
//! the parts that are pure or filesystem-only and therefore cheap to unit test:
//!
//! * the operator-configurable file-type policy (sidecar, residue, report-only,
//!   downloader provenance) — the lists **classify** residue, they never
//!   authorize deletion;
//! * a bounded, symlink-refusing walk that computes the ADR-0051 direct content
//!   signature and a recursive subtree signature per directory, plus per-file
//!   facts and structural flags;
//! * the fail-closed classification of one directory into the ADR-0067 §4.2
//!   cases, given a receipt result, the catalog digest-resolution set, open-job
//!   evidence and the previous run's recorded signature.
//!
//! The handler in [`crate::job_handlers`] performs the database lookups, harvest,
//! report persistence and the guarded `.consumed` reclamation.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use crate::ingest::receipt::{self, ProcessingReceipt, ReceiptError};

/// Default sidecar extensions: deleted only with a verified processed directory.
pub const DEFAULT_SIDECAR_EXTENSIONS: &[&str] = &[
    "nfo", "sfv", "m3u", "m3u8", "cue", "log", "url", "ffp", "md5", "sha1", "sha256", "accurip",
    "toc",
];
/// Default image extensions treated as residue-of-processed (harvested first).
pub const DEFAULT_RESIDUE_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "heic", "avif",
];
/// Default report-only extensions: non-media that was never ingested is never
/// auto-deleted, whatever the directory state.
pub const DEFAULT_REPORT_ONLY_EXTENSIONS: &[&str] = &[
    "pdf", "epub", "mobi", "azw3", "djvu", "doc", "docx", "odt", "rtf", "txt", "html", "htm",
    "xml", "csv", "xls", "xlsx", "ppt", "pptx", "resume",
];
/// Default downloader-provenance extensions: their presence means the download
/// is still in flight or incomplete, so the directory is never touched.
pub const DEFAULT_PROVENANCE_EXTENSIONS: &[&str] =
    &["json", "part", "crdownload", "torrent", "aria2", "!ut"];
/// Visible marker file a downloader leaves when a source is incomplete.
pub const HELD_INCOMPLETE_MARKER: &str = "source.incomplete";
/// Hidden storage-volume identity marker; a directory carrying it is never
/// classified or deleted.
pub const STORAGE_MARKER_FILE: &str = ".melodee-volume";
/// Hidden consumed area inside the drop root (never classified or deleted).
pub const CONSUMED_DIRECTORY: &str = ".consumed";

/// Default per-cycle directory budget.
pub const DEFAULT_MAX_DIRECTORIES: usize = 500;
/// Default per-cycle visited-entry budget.
pub const DEFAULT_MAX_ENTRIES: usize = 250_000;
/// Default maximum drop nesting depth.
pub const DEFAULT_MAX_DEPTH: usize = 12;
/// Default quiescence settle window (milliseconds).
pub const DEFAULT_SETTLE_MS: u64 = 300_000;
/// Default per-cycle content-hash budget for the no-receipt ledger fallback.
pub const DEFAULT_MAX_HASH_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Operator-configurable janitor policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JanitorPolicy {
    /// Sidecar extensions (classify residue; never authorize deletion).
    pub sidecar_extensions: BTreeSet<String>,
    /// Image-residue extensions (harvested before reclaim).
    pub residue_extensions: BTreeSet<String>,
    /// Report-only extensions (never auto-deleted).
    pub report_only_extensions: BTreeSet<String>,
    /// Downloader-provenance extensions (held-incomplete).
    pub provenance_extensions: BTreeSet<String>,
    /// Effective enforce mode. Always false unless the owner enabled it.
    pub enforce: bool,
    /// Quiescence settle window.
    pub settle_ms: u64,
    /// Per-cycle directory budget.
    pub max_directories: usize,
    /// Per-cycle visited-entry budget.
    pub max_entries: usize,
    /// Maximum drop nesting depth.
    pub max_depth: usize,
    /// Per-cycle content-hash budget for ledger verification.
    pub max_hash_bytes: u64,
}

impl JanitorPolicy {
    /// The report-only policy used when no operator configuration is supplied.
    #[must_use]
    pub fn report_only() -> Self {
        Self {
            sidecar_extensions: default_extensions(DEFAULT_SIDECAR_EXTENSIONS),
            residue_extensions: default_extensions(DEFAULT_RESIDUE_EXTENSIONS),
            report_only_extensions: default_extensions(DEFAULT_REPORT_ONLY_EXTENSIONS),
            provenance_extensions: default_extensions(DEFAULT_PROVENANCE_EXTENSIONS),
            enforce: false,
            settle_ms: DEFAULT_SETTLE_MS,
            max_directories: DEFAULT_MAX_DIRECTORIES,
            max_entries: DEFAULT_MAX_ENTRIES,
            max_depth: DEFAULT_MAX_DEPTH,
            max_hash_bytes: DEFAULT_MAX_HASH_BYTES,
        }
    }
}

impl Default for JanitorPolicy {
    fn default() -> Self {
        Self::report_only()
    }
}

fn default_extensions(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

/// Normalize one configured extension (lowercase, no leading dot).
#[must_use]
pub fn normalize_extension(value: &str) -> Option<String> {
    let trimmed = value.trim().trim_start_matches('.').to_ascii_lowercase();
    if trimmed.is_empty()
        || trimmed.len() > 32
        || !trimmed
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'!'))
    {
        return None;
    }
    Some(trimmed)
}

/// How one visible regular file is classified by policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// Release audio.
    Audio,
    /// Release video (never deleted by the janitor).
    Video,
    /// Image residue (eligible for harvest, then reassessed).
    Image,
    /// Sidecar residue.
    Sidecar,
    /// Non-media that is never auto-deleted.
    ReportOnly,
    /// Downloader provenance / incomplete-download marker.
    Provenance,
    /// Anything the policy does not recognize: fail closed.
    Unknown,
}

impl FileKind {
    /// Stable name for the dry-run report.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Audio => "audio",
            Self::Video => "video",
            Self::Image => "image",
            Self::Sidecar => "sidecar",
            Self::ReportOnly => "report-only",
            Self::Provenance => "provenance",
            Self::Unknown => "unknown",
        }
    }
}

/// One visible regular file discovered by the walk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileFacts {
    /// Path relative to the directory being classified, using `/`.
    pub relative: String,
    /// Byte size.
    pub size: u64,
    /// Modification epoch milliseconds.
    pub mtime_ms: u64,
    /// Policy classification.
    pub kind: FileKind,
}

/// Filesystem facts for one drop directory (and its whole subtree).
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // independent structural safety flags
pub struct DirectoryFacts {
    /// Inbound-relative directory path, using `/`.
    pub relative: String,
    /// Absolute path inside the resolved inbound root.
    pub absolute: PathBuf,
    /// Direct content signature (ADR-0051 C02: regular, non-hidden, direct files).
    pub direct_signature: String,
    /// Recursive subtree signature over visible names, sizes and mtimes.
    pub subtree_signature: String,
    /// Recursive visible files, relative to this directory.
    pub files: Vec<FileFacts>,
    /// Total visible bytes in the subtree.
    pub total_bytes: u64,
    /// Newest visible file modification time in the subtree.
    pub newest_mtime_ms: Option<u64>,
    /// Whether any audio is present.
    pub has_audio: bool,
    /// Whether any video is present.
    pub has_video: bool,
    /// Whether any image is present.
    pub has_image: bool,
    /// Whether any report-only file is present.
    pub has_report_only: bool,
    /// Whether any downloader provenance or incomplete marker is present.
    pub has_provenance: bool,
    /// Whether any policy-unknown file is present.
    pub has_unknown: bool,
    /// Whether a visible symlink exists anywhere in the subtree.
    pub has_symlink: bool,
    /// Whether a visible hidden entry (other than receipt artifacts) exists.
    pub has_hidden_content: bool,
    /// Whether the directory carries a storage-volume identity marker.
    pub has_storage_marker: bool,
    /// Whether the subtree holds no visible regular file at all.
    pub empty: bool,
    /// Hidden processing-receipt read result.
    pub receipt: Result<Option<ProcessingReceipt>, ReceiptError>,
}

impl DirectoryFacts {
    /// Number of visible regular files in the subtree.
    #[must_use]
    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    /// Relative depth below the drop root (0 for a direct child).
    #[must_use]
    pub fn depth(&self) -> usize {
        self.relative.matches('/').count()
    }

    /// Whether the subtree holds anything a reclamation would destroy.
    #[must_use]
    pub fn reclaimable_shape(&self) -> bool {
        !self.has_video
            && !self.has_provenance
            && !self.has_report_only
            && !self.has_unknown
            && !self.has_symlink
            && !self.has_hidden_content
            && !self.has_storage_marker
    }
}

/// Result of one bounded drop walk.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DropWalk {
    /// Directory facts, sorted by relative path.
    pub directories: Vec<DirectoryFacts>,
    /// First stable walk failure reason.
    pub failure: Option<&'static str>,
    /// Whether a walk bound cut the walk short.
    pub truncated: bool,
    /// Entries visited.
    pub entries_visited: usize,
}

/// Reasons the walk itself cannot proceed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WalkError {
    /// The drop directory could not be resolved or read safely.
    pub reason: &'static str,
}

/// Compute the recursive subtree signature of one directory.
///
/// Every visible regular file contributes `name/size/mtime`, every visible
/// subdirectory contributes its own name and its subtree signature, and hidden
/// entries are ignored exactly like the ADR-0051 direct signature. The result is
/// cheap (no file reads) and changes when nested content is added, removed or
/// modified — the receipt uses it so a parent directory cannot be reclaimed while
/// a verified child changed.
///
/// # Errors
/// Returns `None` when a directory cannot be listed or the walk is over-bound.
#[must_use]
pub fn subtree_signature(
    directory: &Path,
    depth: usize,
    max_depth: usize,
    visited: &mut usize,
    max_entries: usize,
) -> Option<String> {
    use sha2::Digest as _;
    if depth > max_depth {
        return None;
    }
    let mut entries: Vec<std::fs::DirEntry> = std::fs::read_dir(directory)
        .ok()?
        .collect::<Result<_, _>>()
        .ok()?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    let mut facts: Vec<String> = Vec::new();
    for entry in entries {
        *visited = visited.saturating_add(1);
        if *visited > max_entries {
            return None;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let metadata = std::fs::symlink_metadata(entry.path()).ok()?;
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_file() {
            let modified = metadata
                .modified()
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos());
            facts.push(format!("{name}\0{}\0{modified}\n", metadata.len()));
        } else if metadata.is_dir() {
            let nested =
                subtree_signature(&entry.path(), depth + 1, max_depth, visited, max_entries)?;
            facts.push(format!("{name}/\0{nested}\n"));
        }
    }
    let mut digest = <sha2::Sha256 as sha2::Digest>::new();
    for fact in &facts {
        digest.update(fact.as_bytes());
    }
    let hash = digest.finalize();
    let mut out = String::with_capacity(64);
    for byte in &hash {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    Some(out)
}

/// Whether one file is a hidden receipt artifact (the only hidden entries the
/// janitor itself creates inside a drop directory).
#[must_use]
pub fn is_receipt_artifact(name: &str) -> bool {
    name == receipt::RECEIPT_FILE_NAME || name == receipt::INVALIDATED_RECEIPT_FILE_NAME
}

/// Whether a hidden entry is a known downloader or desktop residue file
/// (ADR-0084). Those are sidecar residue, not an unknown hidden payload: a
/// directory holding only its normal content plus one of these can still be
/// classified and reclaimed. Anything else hidden still fails closed.
#[must_use]
pub fn is_known_residue_dotfile(name: &str) -> bool {
    let lowered = name.to_ascii_lowercase();
    matches!(
        lowered.as_str(),
        ".ds_store" | ".resume" | ".partial" | ".crdownload" | ".parts" | ".aria2" | ".stfolder"
    ) || lowered.ends_with(".provenance.json")
        || lowered.ends_with(".resume")
}

/// Classify one file name/extension by policy.
#[must_use]
pub fn classify_file(name: &str, policy: &JanitorPolicy) -> FileKind {
    if name.eq_ignore_ascii_case(HELD_INCOMPLETE_MARKER) {
        return FileKind::Provenance;
    }
    let extension = Path::new(name)
        .extension()
        .and_then(|value| value.to_str())
        .map_or_default(str::to_ascii_lowercase);
    if crate::job_handlers::auto_ingest_audio_extensions()
        .iter()
        .any(|known| *known == extension)
    {
        return FileKind::Audio;
    }
    if crate::job_handlers::auto_ingest_video_extensions()
        .iter()
        .any(|known| *known == extension)
    {
        return FileKind::Video;
    }
    if policy.provenance_extensions.contains(&extension) {
        return FileKind::Provenance;
    }
    if policy.report_only_extensions.contains(&extension) {
        return FileKind::ReportOnly;
    }
    if policy.residue_extensions.contains(&extension) {
        return FileKind::Image;
    }
    if policy.sidecar_extensions.contains(&extension) {
        return FileKind::Sidecar;
    }
    FileKind::Unknown
}

struct WalkState<'a> {
    policy: &'a JanitorPolicy,
    visited: usize,
    truncated: bool,
    failure: Option<&'static str>,
    directories: Vec<DirectoryFacts>,
}

/// Walk the drop tree and collect bounded facts for every directory.
///
/// Hidden entries and symlinks are never followed; a visible symlink, hidden
/// content, storage marker, report-only file or unknown file is recorded so the
/// classifier can fail closed. The drop root itself is never emitted as a
/// candidate and the hidden `.consumed` area is never entered.
///
/// # Errors
/// Returns [`WalkError`] when the drop root itself cannot be resolved or listed.
pub fn walk_drop(
    drop: &Path,
    drop_relative: &str,
    policy: &JanitorPolicy,
) -> Result<DropWalk, WalkError> {
    let metadata = std::fs::symlink_metadata(drop).map_err(|_| WalkError {
        reason: "janitor.drop.missing",
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(WalkError {
            reason: "janitor.drop.unsafe",
        });
    }
    let mut state = WalkState {
        policy,
        visited: 0,
        truncated: false,
        failure: None,
        directories: Vec::new(),
    };
    walk_directory(drop, drop_relative, 0, &mut state);
    state
        .directories
        .sort_by(|left, right| left.relative.cmp(&right.relative));
    Ok(DropWalk {
        directories: state.directories,
        failure: state.failure,
        truncated: state.truncated,
        entries_visited: state.visited,
    })
}

#[allow(clippy::too_many_lines)] // one explicit bounded walk with every flag
fn walk_directory(directory: &Path, relative: &str, depth: usize, state: &mut WalkState<'_>) {
    if state.truncated || state.failure.is_some() {
        return;
    }
    if depth > state.policy.max_depth {
        state.truncated = true;
        return;
    }
    let Ok(dir_entries) = std::fs::read_dir(directory) else {
        state.failure = Some("janitor.directory.unreadable");
        return;
    };
    let mut entries: Vec<std::fs::DirEntry> = Vec::new();
    for entry in dir_entries {
        state.visited = state.visited.saturating_add(1);
        if state.visited > state.policy.max_entries {
            state.truncated = true;
            return;
        }
        let Ok(entry) = entry else {
            state.failure = Some("janitor.directory.unreadable");
            return;
        };
        entries.push(entry);
    }
    entries.sort_by_key(std::fs::DirEntry::file_name);
    let mut files: Vec<FileFacts> = Vec::new();
    let mut has_audio = false;
    let mut has_video = false;
    let mut has_image = false;
    let mut has_report_only = false;
    let mut has_provenance = false;
    let mut has_unknown = false;
    let mut has_symlink = false;
    let mut has_hidden_content = false;
    let mut has_storage_marker = std::fs::symlink_metadata(directory.join(STORAGE_MARKER_FILE))
        .is_ok_and(|metadata| metadata.is_file() && !metadata.file_type().is_symlink());
    let mut direct_facts: Vec<String> = Vec::new();
    let mut subdirectories: Vec<(PathBuf, String)> = Vec::new();
    for entry in entries {
        let name = entry.file_name();
        let name = name.to_string_lossy().into_owned();
        let path = entry.path();
        let Ok(metadata) = std::fs::symlink_metadata(&path) else {
            state.failure = Some("janitor.directory.unreadable");
            return;
        };
        if metadata.file_type().is_symlink() {
            if !name.starts_with('.') {
                has_symlink = true;
            }
            continue;
        }
        if name.starts_with('.') {
            if !is_receipt_artifact(&name)
                && name != CONSUMED_DIRECTORY
                && !is_known_residue_dotfile(&name)
            {
                has_hidden_content = true;
            }
            continue;
        }
        if metadata.is_file() {
            let modified_at = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok());
            let modified = modified_at.map_or(0, |duration| {
                u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
            });
            // The direct signature must be byte-identical to
            // `auto_ingest_signature`, which hashes `as_nanos`; do not derive it
            // from the truncated millisecond timestamp.
            let nanos = modified_at.map_or(0, |duration| duration.as_nanos());
            let kind = classify_file(&name, state.policy);
            match kind {
                FileKind::Audio => has_audio = true,
                FileKind::Video => has_video = true,
                FileKind::Image => has_image = true,
                FileKind::ReportOnly => has_report_only = true,
                FileKind::Provenance => has_provenance = true,
                FileKind::Unknown => has_unknown = true,
                FileKind::Sidecar => {}
            }
            direct_facts.push(format!("{name}\0{}\0{nanos}\n", metadata.len()));
            files.push(FileFacts {
                relative: name,
                size: metadata.len(),
                mtime_ms: modified,
                kind,
            });
            continue;
        }
        if metadata.is_dir() {
            let child_relative = format!("{relative}/{name}");
            subdirectories.push((path, child_relative));
            continue;
        }
        // FIFOs, sockets and device nodes are never touched.
        has_unknown = true;
    }
    // Children are walked before this directory is emitted so the subtree flags
    // and signatures can aggregate upward (post-order collection).
    let mut child_direct_signatures: Vec<String> = Vec::new();
    for (path, child_relative) in subdirectories {
        walk_directory(&path, &child_relative, depth + 1, state);
        if state.truncated || state.failure.is_some() {
            return;
        }
        // The child facts are the last ones collected for that path; find them.
        if let Some(child) = state
            .directories
            .iter()
            .rev()
            .find(|facts| facts.relative == child_relative)
        {
            child_direct_signatures.push(format!(
                "{}\0{}\n",
                path.file_name()
                    .map_or(String::new(), |name| name.to_string_lossy().into_owned()),
                child.subtree_signature
            ));
            files.extend(child.files.iter().map(|file| FileFacts {
                relative: format!(
                    "{}/{}",
                    path.file_name()
                        .map_or(String::new(), |name| name.to_string_lossy().into_owned()),
                    file.relative
                ),
                size: file.size,
                mtime_ms: file.mtime_ms,
                kind: file.kind,
            }));
            has_audio |= child.has_audio;
            has_video |= child.has_video;
            has_image |= child.has_image;
            has_report_only |= child.has_report_only;
            has_provenance |= child.has_provenance;
            has_unknown |= child.has_unknown;
            has_symlink |= child.has_symlink;
            has_hidden_content |= child.has_hidden_content;
            has_storage_marker |= child.has_storage_marker;
        }
    }
    // Direct signature: exactly the ADR-0051 primitive (direct files only).
    let direct_signature = digest_text(&direct_facts);
    // Subtree signature: direct facts plus each child's subtree signature.
    let mut subtree_facts = direct_facts;
    subtree_facts.extend(child_direct_signatures);
    let subtree_signature = digest_text(&subtree_facts);
    let total_bytes = files.iter().map(|file| file.size).sum();
    let newest_mtime_ms = files.iter().map(|file| file.mtime_ms).max();
    let empty = files.is_empty();
    let receipt = receipt::read(directory);
    state.directories.push(DirectoryFacts {
        relative: relative.to_owned(),
        absolute: directory.to_path_buf(),
        direct_signature,
        subtree_signature,
        files,
        total_bytes,
        newest_mtime_ms,
        has_audio,
        has_video,
        has_image,
        has_report_only,
        has_provenance,
        has_unknown,
        has_symlink,
        has_hidden_content,
        has_storage_marker,
        empty,
        receipt,
    });
}

/// Stable digest over already-canonical fact strings.
#[must_use]
pub fn digest_text(facts: &[String]) -> String {
    use sha2::Digest as _;
    let mut digest = <sha2::Sha256 as sha2::Digest>::new();
    for fact in facts {
        digest.update(fact.as_bytes());
    }
    let hash = digest.finalize();
    let mut out = String::with_capacity(64);
    for byte in &hash {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// The seven ADR-0067 §4.2 outcomes plus the fail-closed deferrals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Case 1: receipt matches and the catalog confirms every digest.
    Reclaim,
    /// Case 4: no receipt, but the ledger verifies every media digest.
    Backfill,
    /// Case 2: a receipt exists but the directory changed since processing.
    Invalidate,
    /// Case 5: a truly empty, quiescent directory.
    Empty,
    /// Case 3/unknown state: fail closed to report-only.
    FailClosed,
    /// Case 6: in-flight or held-incomplete; never touched.
    HeldIncomplete,
    /// Case 7: non-media that was never ingested; report only.
    ReportOnly,
    /// Unprocessed audio/video: an ordinary candidate, never deleted.
    Pending,
    /// Eligible but not quiescent, or over the per-cycle budget.
    Deferred,
}

impl Verdict {
    /// Stable label for the dry-run report.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reclaim => "reclaim",
            Self::Backfill => "backfill",
            Self::Invalidate => "invalidate",
            Self::Empty => "empty",
            Self::FailClosed => "fail_closed",
            Self::HeldIncomplete => "held_incomplete",
            Self::ReportOnly => "report_only",
            Self::Pending => "pending",
            Self::Deferred => "deferred",
        }
    }

    /// Whether the verdict would destroy something in enforce mode.
    #[must_use]
    pub fn deletes(self) -> bool {
        matches!(self, Self::Reclaim | Self::Backfill | Self::Empty)
    }
}

/// Inputs to one directory classification.
pub struct ClassifyInput<'a> {
    /// Filesystem facts.
    pub facts: &'a DirectoryFacts,
    /// Receipt read result (`Ok(None)` when absent).
    pub receipt: Result<Option<&'a ProcessingReceipt>, ReceiptError>,
    /// Digests verified as committed catalog assets or artwork.
    pub resolved_digests: &'a HashSet<String>,
    /// Whether a queued/running job references the directory or a descendant.
    pub open_job: bool,
    /// Whether the directory is quiescent by the inherited gate.
    pub quiescent: bool,
    /// Content digests available for ledger verification (no-receipt path).
    pub ledger_digests: Option<&'a [String]>,
    /// Whether harvest already ran for this directory in enforce mode.
    pub harvested: bool,
}

/// One classification decision and its stable explanation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classification {
    /// Outcome.
    pub verdict: Verdict,
    /// Stable reason code.
    pub reason: &'static str,
    /// Whether a receipt was present/valid/stale.
    pub receipt_state: &'static str,
    /// Whether the directory may proceed once quiescent.
    pub quiescent: bool,
}

/// Classify one directory using the ADR-0067 §4.2 cases and the layered
/// fail-closed rules. This function never performs I/O.
#[allow(clippy::too_many_lines)] // explicit, auditable case order
#[must_use]
pub fn classify(input: &ClassifyInput<'_>) -> Classification {
    let facts = input.facts;
    let fail = |reason: &'static str, receipt_state| Classification {
        verdict: Verdict::FailClosed,
        reason,
        receipt_state,
        quiescent: input.quiescent,
    };
    // The drop root itself and storage-marker directories are never candidates.
    if facts.relative.is_empty()
        || facts.relative == CONSUMED_DIRECTORY
        || facts
            .relative
            .starts_with(&format!("{CONSUMED_DIRECTORY}/"))
    {
        return Classification {
            verdict: Verdict::FailClosed,
            reason: "janitor.protected",
            receipt_state: "none",
            quiescent: false,
        };
    }
    if facts.has_storage_marker {
        return Classification {
            verdict: Verdict::FailClosed,
            reason: "janitor.protected.marker",
            receipt_state: "none",
            quiescent: false,
        };
    }
    // Case 6: in-flight references, downloader provenance and incomplete markers
    // always win, even over a matching receipt.
    if input.open_job {
        return Classification {
            verdict: Verdict::HeldIncomplete,
            reason: "janitor.held.in_flight",
            receipt_state: "none",
            quiescent: false,
        };
    }
    if facts.has_provenance {
        return Classification {
            verdict: Verdict::HeldIncomplete,
            reason: "janitor.held.incomplete",
            receipt_state: "none",
            quiescent: false,
        };
    }
    // Case 7 / fail-closed structural protection: report-only or unknown files,
    // visible symlinks, hidden content and video are never destroyed.
    if facts.has_report_only {
        return Classification {
            verdict: Verdict::ReportOnly,
            reason: "janitor.report_only.non_media",
            receipt_state: "none",
            quiescent: input.quiescent,
        };
    }
    if facts.has_symlink {
        return fail("janitor.unsafe.symlink", "none");
    }
    if facts.has_hidden_content {
        return fail("janitor.unsafe.hidden_content", "none");
    }
    if facts.has_unknown {
        return fail("janitor.unknown_content", "none");
    }
    if facts.has_video {
        // ADR-0050 / C05: video is never deleted by the janitor.
        return Classification {
            verdict: Verdict::Pending,
            reason: "janitor.video.untouched",
            receipt_state: "none",
            quiescent: input.quiescent,
        };
    }
    let receipt_state = match input.receipt {
        Ok(None) => "missing",
        Ok(Some(receipt)) => {
            if receipt.matches_signature(&facts.direct_signature)
                && receipt.subtree_signature == facts.subtree_signature
            {
                "valid"
            } else {
                "stale"
            }
        }
        Err(_) => "corrupt",
    };
    // Case 3: any untrustworthy receipt fails closed, even when the directory is
    // otherwise empty (ADR-0067 C10: a corrupt receipt is never deleted).
    if let Err(error) = input.receipt {
        return fail(error.reason_code(), "corrupt");
    }
    // Case 2: a stale receipt is invalidated; the directory is not deleted on a
    // stale receipt even if its content disappeared.
    if receipt_state == "stale" {
        return Classification {
            verdict: Verdict::Invalidate,
            reason: "janitor.receipt.stale",
            receipt_state,
            quiescent: false,
        };
    }
    // Case 5: truly empty directories (only a valid receipt, if any) can be
    // deleted. Quiescence is reported but does not hide the classification: the
    // caller gates the destructive action on it.
    if facts.empty {
        return Classification {
            verdict: Verdict::Empty,
            reason: "janitor.empty",
            receipt_state,
            quiescent: input.quiescent,
        };
    }
    // Case 1: a matching receipt authorizes reclamation only after the catalog
    // confirms every committed content digest.
    if let Ok(Some(receipt)) = input.receipt {
        let mut unresolved = false;
        for file in &receipt.files {
            if !file.is_catalog_content() && !file.is_reused() {
                continue;
            }
            if !input.resolved_digests.contains(&file.digest) {
                unresolved = true;
                break;
            }
        }
        if unresolved {
            return fail("janitor.digest.unresolved", receipt_state);
        }
        return Classification {
            verdict: Verdict::Reclaim,
            reason: "janitor.receipt.confirmed",
            receipt_state,
            quiescent: input.quiescent,
        };
    }
    // No receipt. Audio/content-bearing directories need ledger verification;
    // media-free directories may be reclaimed only when every image resolves.
    if facts.has_audio {
        let Some(digests) = input.ledger_digests else {
            return Classification {
                verdict: Verdict::Deferred,
                reason: "janitor.budget.hash",
                receipt_state,
                quiescent: input.quiescent,
            };
        };
        let unresolved = digests
            .iter()
            .any(|digest| !input.resolved_digests.contains(digest));
        if unresolved {
            // Unprocessed audio is an ordinary candidate, never janitor residue.
            return Classification {
                verdict: Verdict::Pending,
                reason: "janitor.pending.unprocessed",
                receipt_state,
                quiescent: input.quiescent,
            };
        }
        return Classification {
            verdict: Verdict::Backfill,
            reason: if input.harvested {
                "janitor.ledger.harvested"
            } else {
                "janitor.ledger.confirmed"
            },
            receipt_state,
            quiescent: input.quiescent,
        };
    }
    // Media-free directories: every image must already be catalog content (there
    // is no release context to harvest into), so nothing is lost by reclaiming.
    if facts.has_image {
        let Some(digests) = input.ledger_digests else {
            return Classification {
                verdict: Verdict::Deferred,
                reason: "janitor.budget.hash",
                receipt_state,
                quiescent: input.quiescent,
            };
        };
        let unresolved = digests
            .iter()
            .any(|digest| !input.resolved_digests.contains(digest));
        if unresolved {
            return Classification {
                verdict: Verdict::ReportOnly,
                reason: "janitor.artwork.unresolved",
                receipt_state,
                quiescent: input.quiescent,
            };
        }
        return Classification {
            verdict: Verdict::Backfill,
            reason: "janitor.ledger.artwork_only",
            receipt_state,
            quiescent: input.quiescent,
        };
    }
    // Sidecar-only directories with no receipt have no processing evidence.
    Classification {
        verdict: Verdict::ReportOnly,
        reason: "janitor.sidecar.unverified",
        receipt_state,
        quiescent: input.quiescent,
    }
}

/// Whether the newest visible file is older than the settle window.
#[must_use]
pub fn age_settled(newest_mtime_ms: Option<u64>, now_ms: u64, settle_ms: u64) -> bool {
    let Some(newest) = newest_mtime_ms else {
        return true;
    };
    now_ms.saturating_sub(newest) >= settle_ms
}

/// Content digests the ledger fallback must verify for one directory.
///
/// Audio is mandatory; images are included so an image-only directory can be
/// verified as already-catalogued artwork. Sidecars, report-only and provenance
/// files are never hashed (they neither prove nor block processing).
#[must_use]
pub fn ledger_content_files(facts: &DirectoryFacts) -> Vec<&FileFacts> {
    facts
        .files
        .iter()
        .filter(|file| matches!(file.kind, FileKind::Audio | FileKind::Image))
        .collect()
}

/// Hash every visible file for the no-receipt ledger fallback, bounded by
/// `remaining_bytes`.
///
/// Returns `(relative path, SHA-256)` pairs so the caller can both verify media
/// content and write a self-describing backfilled receipt. Returns `None` when
/// the per-cycle hash budget cannot cover the directory, so the caller defers it
/// fairly instead of reading unbounded content.
#[must_use]
pub fn hash_ledger_content(
    facts: &DirectoryFacts,
    remaining_bytes: u64,
) -> Option<(Vec<(String, String)>, u64)> {
    let required: u64 = facts.files.iter().map(|file| file.size).sum();
    if required > remaining_bytes {
        return None;
    }
    let mut digests = Vec::with_capacity(facts.files.len());
    for file in &facts.files {
        let absolute = facts.absolute.join(&file.relative);
        let digest = receipt::digest_file(&absolute).ok()?;
        digests.push((file.relative.clone(), digest));
    }
    Some((digests, required))
}

/// Build the backfilled receipt for a ledger-verified directory (ADR-0067 case 4).
///
/// Audio and image files are recorded as `reused` (their bytes are committed
/// catalog content or artwork), sidecars as `sidecar`, and everything else as
/// skipped non-media. The caller only writes this for a directory that is
/// otherwise reclaimable, so an unknown file never reaches this builder.
#[must_use]
pub fn build_backfilled_receipt(
    facts: &DirectoryFacts,
    digests: &[(String, String)],
    job_id: &str,
    drop_directory: &str,
    now_ms: u64,
    melodee_version: &str,
) -> ProcessingReceipt {
    use std::collections::HashMap;
    let by_path: HashMap<&str, &str> = digests
        .iter()
        .map(|(path, digest)| (path.as_str(), digest.as_str()))
        .collect();
    let files = facts
        .files
        .iter()
        .map(|file| receipt::ReceiptFile {
            path: file.relative.clone(),
            digest: by_path
                .get(file.relative.as_str())
                .copied()
                .unwrap_or_default()
                .to_owned(),
            size: file.size,
            disposition: match file.kind {
                FileKind::Audio | FileKind::Image => receipt::disposition_reused(),
                FileKind::Sidecar => receipt::disposition_sidecar(),
                _ => receipt::disposition_skipped("non-media"),
            },
        })
        .collect();
    ProcessingReceipt {
        schema_version: receipt::RECEIPT_SCHEMA_VERSION,
        signature: facts.direct_signature.clone(),
        subtree_signature: facts.subtree_signature.clone(),
        job_id: job_id.to_owned(),
        source_path: facts.relative.clone(),
        drop_directory: drop_directory.to_owned(),
        processed_at_ms: now_ms,
        melodee_version: melodee_version.to_owned(),
        files,
    }
}

/// Aggregate counts for the audit and dry-run report.
#[must_use]
pub fn summarize(entries: &[ReportEntry]) -> BTreeMap<String, u64> {
    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    for entry in entries {
        *counts.entry(entry.classification.clone()).or_default() += 1;
        if entry.action != "none" {
            *counts.entry(entry.action.clone()).or_default() += 1;
        }
    }
    counts
}

/// One per-directory dry-run report entry.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReportEntry {
    /// Inbound-relative directory path.
    pub path: String,
    /// Classification label.
    pub classification: String,
    /// Action taken or that would be taken.
    pub action: String,
    /// Stable reason code.
    pub reason: String,
    /// Receipt state (`valid`, `stale`, `corrupt`, `missing`).
    pub receipt: String,
    /// Direct content signature (recorded for the next run's quiescence gate).
    pub signature: String,
    /// Visible regular files in the subtree.
    pub files: usize,
    /// Visible bytes in the subtree.
    pub bytes: u64,
    /// Age of the newest visible file, milliseconds.
    pub age_ms: Option<u64>,
    /// Whether the directory is quiescent.
    pub quiescent: bool,
    /// Whether audio is present.
    pub has_audio: bool,
    /// Whether video is present.
    pub has_video: bool,
}

/// One janitor run's bounded dry-run report (also the persisted snapshot payload).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JanitorReport {
    /// Report schema version.
    pub schema_version: u32,
    /// Storage Volume public id.
    pub volume: String,
    /// Inbound drop directory.
    pub drop_directory: String,
    /// Effective enforce flag.
    pub enforce: bool,
    /// Report instant, epoch milliseconds.
    pub generated_at_ms: u64,
    /// Janitor job public id.
    pub job_id: String,
    /// Whether a per-cycle bound cut the run short.
    pub truncated: bool,
    /// Cursor for the next run, when truncated.
    pub next_cursor: Option<String>,
    /// Per-classification and per-action counts.
    pub counts: BTreeMap<String, u64>,
    /// First stable failure reason, for operator triage.
    pub first_failure_reason: Option<String>,
    /// Effective classification policy.
    pub policy: ReportPolicy,
    /// Per-directory entries.
    pub entries: Vec<ReportEntry>,
}

/// Policy view embedded in the dry-run report.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReportPolicy {
    /// Sidecar extensions.
    pub sidecars: Vec<String>,
    /// Image-residue extensions.
    pub residue: Vec<String>,
    /// Report-only extensions.
    pub report_only: Vec<String>,
    /// Downloader-provenance extensions.
    pub provenance: Vec<String>,
    /// Quiescence settle window, milliseconds.
    pub settle_ms: u64,
}

impl ReportPolicy {
    /// Build the report view from a policy.
    #[must_use]
    pub fn from_policy(policy: &JanitorPolicy) -> Self {
        Self {
            sidecars: policy.sidecar_extensions.iter().cloned().collect(),
            residue: policy.residue_extensions.iter().cloned().collect(),
            report_only: policy.report_only_extensions.iter().cloned().collect(),
            provenance: policy.provenance_extensions.iter().cloned().collect(),
            settle_ms: policy.settle_ms,
        }
    }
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
                "melodee-janitor-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |duration| duration.as_nanos())
            ));
            std::fs::create_dir_all(&root).expect("fixture");
            Self { root }
        }

        fn write(&self, relative: &str, bytes: &[u8]) {
            let path = self.root.join(relative);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).expect("parent");
            }
            std::fs::write(path, bytes).expect("write");
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn walk(fixture: &Fixture) -> DropWalk {
        let policy = JanitorPolicy::report_only();
        walk_drop(&fixture.root, "incoming", &policy).expect("walk")
    }

    fn find<'a>(walk: &'a DropWalk, relative: &str) -> &'a DirectoryFacts {
        walk.directories
            .iter()
            .find(|facts| facts.relative == relative)
            .expect("directory")
    }

    fn empty_input(facts: &DirectoryFacts) -> ClassifyInput<'_> {
        ClassifyInput {
            facts,
            receipt: Ok(None),
            resolved_digests: &EMPTY,
            open_job: false,
            quiescent: true,
            ledger_digests: None,
            harvested: false,
        }
    }

    static EMPTY: std::sync::LazyLock<HashSet<String>> = std::sync::LazyLock::new(HashSet::new);

    #[test]
    fn walk_skips_hidden_and_symlinks_and_computes_signatures() {
        let fixture = Fixture::create();
        fixture.write("Album/a.flac", b"audio");
        fixture.write("Album/cover.jpg", b"image");
        fixture.write("Album/.hidden", b"hidden");
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/passwd", fixture.root.join("Album/link"))
            .expect("symlink");
        let walk = walk(&fixture);
        let album = find(&walk, "incoming/Album");
        assert!(album.has_audio);
        assert!(album.has_image);
        assert!(album.has_symlink);
        assert!(album.has_hidden_content);
        assert_eq!(album.file_count(), 2);
        assert_eq!(album.direct_signature.len(), 64);
        assert_eq!(album.subtree_signature.len(), 64);
    }

    #[test]
    fn nested_changes_change_the_subtree_signature() {
        let fixture = Fixture::create();
        fixture.write("Album/disc/a.flac", b"a");
        let first = walk(&fixture);
        fixture.write("Album/sibling.flac", b"b");
        let second = walk(&fixture);
        assert_ne!(
            find(&first, "incoming/Album").subtree_signature,
            find(&second, "incoming/Album").subtree_signature
        );
        assert_eq!(
            find(&first, "incoming/Album/disc").direct_signature,
            find(&second, "incoming/Album/disc").direct_signature,
            "adding a sibling does not change the child's own direct signature"
        );
    }

    #[test]
    fn classification_handles_empty_report_only_and_held_incomplete() {
        let fixture = Fixture::create();
        std::fs::create_dir_all(fixture.root.join("Empty")).expect("empty");
        fixture.write("Docs/magazine.pdf", b"pdf");
        fixture.write("Held/source.incomplete", b"x");
        let walk = walk(&fixture);
        let empty = find(&walk, "incoming/Empty");
        assert_eq!(classify(&empty_input(empty)).verdict, Verdict::Empty);
        let docs = find(&walk, "incoming/Docs");
        assert_eq!(classify(&empty_input(docs)).verdict, Verdict::ReportOnly);
        let held = find(&walk, "incoming/Held");
        assert_eq!(
            classify(&empty_input(held)).verdict,
            Verdict::HeldIncomplete
        );
    }

    #[test]
    fn classification_is_fail_closed_for_unknown_and_symlinks() {
        let fixture = Fixture::create();
        fixture.write("Unknown/data.bin", b"x");
        fixture.write("Audio/a.flac", b"x");
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/passwd", fixture.root.join("Audio/link"))
            .expect("symlink");
        let walk = walk(&fixture);
        assert_eq!(
            classify(&empty_input(find(&walk, "incoming/Unknown"))).verdict,
            Verdict::FailClosed
        );
        assert_eq!(
            classify(&empty_input(find(&walk, "incoming/Audio"))).verdict,
            Verdict::FailClosed
        );
    }

    #[test]
    fn age_settled_requires_the_full_window() {
        assert!(age_settled(None, 1_000, 300));
        assert!(!age_settled(Some(900), 1_000, 300));
        assert!(age_settled(Some(700), 1_000, 300));
    }

    #[test]
    fn extension_normalization_rejects_unsafe_values() {
        assert_eq!(normalize_extension(" .FLAC "), Some("flac".to_owned()));
        assert_eq!(normalize_extension("a/b"), None);
        assert_eq!(normalize_extension(""), None);
        assert_eq!(normalize_extension("a".repeat(64).as_str()), None);
    }

    #[test]
    fn dsf_is_classified_as_release_audio() {
        // A DSF source must be seen as audio, not unknown residue, so the drop
        // policy never reports or reclaims an unprocessed DSD release.
        let policy = JanitorPolicy::report_only();
        assert_eq!(classify_file("03 - Third.dsf", &policy), FileKind::Audio);
        assert_eq!(classify_file("03 - Third.DSF", &policy), FileKind::Audio);
    }

    #[test]
    fn new_source_extensions_are_classified_as_release_audio_and_vob_is_video() {
        let policy = JanitorPolicy::report_only();
        for name in [
            "03 - Third.aac",
            "03 - Third.aiff",
            "03 - Third.ALAC",
            "03 - Third.ape",
            "03 - Third.dff",
            "03 - Third.mka",
            "03 - Third.oga",
            "03 - Third.wma",
        ] {
            assert_eq!(classify_file(name, &policy), FileKind::Audio, "{name}");
        }
        // ADR-0079: M4B is the audiobook container, so it is no longer release
        // audio for the music catalog.
        assert_eq!(
            classify_file("03 - Third.m4b", &policy),
            FileKind::Unknown,
            "M4B is excluded as audiobook content"
        );
        assert_eq!(
            classify_file("movie.vob", &policy),
            FileKind::Video,
            "VOB remains video, not source audio"
        );
    }
}

#[cfg(test)]
mod residue_dotfile_tests {
    use super::is_known_residue_dotfile;

    #[test]
    fn downloader_residue_dotfiles_are_recognised_and_unknown_hidden_files_are_not() {
        // ADR-0084: these are residue; anything else hidden still fails closed.
        for name in [
            ".DS_Store",
            ".resume",
            ".partial",
            ".crdownload",
            ".parts",
            ".aria2",
            ".blackbeard.provenance.json",
            ".qBittorrent.resume",
        ] {
            assert!(is_known_residue_dotfile(name), "{name} is known residue");
        }
        for name in [
            ".env",
            ".git",
            ".melodee-processed.json",
            ".secret",
            ".hidden",
        ] {
            assert!(
                !is_known_residue_dotfile(name),
                "{name} must keep failing closed"
            );
        }
    }
}
