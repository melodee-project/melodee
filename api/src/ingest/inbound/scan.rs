//! Bounded inbound drop discovery and classification (ADR-0004, ADR-0055, ADR-0094).

use sha2::Digest as _;
use std::fmt::Write as _;

use crate::ingest::inbound::classify::AudiobookClassifier;
use crate::job_handlers::{resolve_inbound_root, safe_inbound_relative};
use melodee_domain::reporting::Timestamp;

// Per-scan candidate budget, not a failure condition: a scan that reaches it
// emits what it found and truncates fairly so the next scan continues (ADR-
// 0055). Failing the whole scan on overflow stalled ingestion entirely once
// the migration dropped more releases than one scan could consume.
/// Per-scan candidate budget (ADR-0055 fair truncation).
pub const AUTO_INGEST_MAX_ALBUMS: usize = 1000;
/// Maximum directory entries visited per scan.
// One scan walks the whole drop tree, including already-consumed releases.
// The bound must cover the largest drop the migration produces (~22,700
// releases, order one million entries) with headroom; exceeding it fails the
// scan (job.scan.limit) and stalls ingestion entirely.
pub const AUTO_INGEST_MAX_ENTRIES: usize = 4_000_000;
/// Maximum drop-directory nesting depth searched for release directories.
pub const AUTO_INGEST_MAX_DEPTH: usize = 4;
/// Maximum truly empty directories removed during one auto-ingest scan (ADR-0091).
pub(crate) const MAX_EMPTY_DIRS_PER_SCAN: usize = 1_000;
/// Ingest child priority, matching the manually submitted ingest endpoint.
pub(crate) const AUTO_INGEST_CHILD_PRIORITY: i16 = 0;

/// A release directory candidate discovered by a watcher scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoIngestCandidate {
    /// Directory path relative to the volume's `inbound/` root, using `/`.
    pub source_path: String,
    /// Content signature of the directory's release files.
    pub signature: String,
    /// Number of audio files the ingest pipeline would discover beneath the
    /// directory, or `None` when the tree is unreadable or exceeds the discovery
    /// bounds. The watcher only consumes a completed release when this count can
    /// be matched exactly against the job's committed Track count.
    pub audio_files: Option<usize>,
}

/// File extensions the watcher treats as release audio.
#[must_use]
pub fn auto_ingest_audio_extensions() -> &'static [&'static str] {
    crate::ingest::source::audio_extensions()
}

/// File extensions the watcher treats as video for the inbound-folder policy.
///
/// This list is deliberately conservative and extension-based, matching the
/// watcher's audio classification. `.m4a` is audio and is never listed here.
pub const AUTO_INGEST_VIDEO_EXTENSIONS: [&str; 18] = [
    "3g2", "3gp", "avi", "divx", "flv", "m2ts", "m4v", "mkv", "mov", "mp4", "mpeg", "mpg", "ogv",
    "ts", "vob", "webm", "wmv", "xvid",
];

/// Video extensions recognized by the inbound-folder policy.
#[must_use]
pub fn auto_ingest_video_extensions() -> &'static [&'static str] {
    &AUTO_INGEST_VIDEO_EXTENSIONS
}

/// Whether a path has an accepted release-audio extension.
pub fn is_auto_ingest_audio(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|extension| auto_ingest_audio_extensions().contains(&extension.as_str()))
}

/// Whether a path has an inbound video extension.
pub fn is_auto_ingest_video(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|extension| auto_ingest_video_extensions().contains(&extension.as_str()))
}

/// Outcome of one watcher scan, including the video policy's effects.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AutoIngestScan {
    /// Release directories to enqueue.
    pub candidates: Vec<AutoIngestCandidate>,
    /// Video-only directories skipped without descending.
    pub video_only_skipped: usize,
    /// Video files deleted from music-bearing directories.
    pub video_files_deleted: usize,
    /// Files immediately purged because their extension matched the configured purge list.
    pub purge_files_deleted: usize,
    /// Music-bearing directories skipped because video deletion failed.
    pub video_delete_failures: usize,
    /// First stable failure reason, for the scan audit.
    pub first_video_delete_failure: Option<&'static str>,
    /// True when a scan budget cut the walk short (ADR-0055): the candidates
    /// found so far are still emitted and the next scan continues the walk.
    pub truncated: bool,
    /// Music-bearing directories skipped at emission because their last
    /// watcher job reached a terminal state without committed effects and
    /// their content is unchanged since observation (ADR-0055 continuation).
    /// Skipping them keeps the per-scan candidate budget for directories that
    /// still need work instead of letting handled directories pin the walk.
    pub stable_handled_skipped: usize,
    /// Truly empty directories removed from the drop during this scan (ADR-0091).
    pub empty_dirs_removed: usize,
    /// Visible non-empty audio files directly in the drop root that were ignored
    /// because the drop root is a container of release directories, not a release.
    pub root_audio_files_ignored: usize,
    /// Directory paths skipped at emission because an operator ignored them.
    pub ignored_skipped: usize,
    /// All visible root-level files ignored by the scan (any file type).
    pub ignored_root_files: usize,
    /// Media-free residual directories observed below the drop root.
    pub residue_dirs: usize,
    /// Excluded audiobook/spoken-word directories skipped without enqueueing.
    pub excluded_skipped: usize,
}

/// Compute the watcher content signature of one release directory: a SHA-256
/// over the sorted `name/size/mtime` facts of its regular, non-hidden files.
///
/// The signature is deliberately cheap (no file reads) and deliberately
/// sensitive to in-place edits and continued copies: a directory whose files
/// are still arriving changes signature between scans and is re-enqueued once
/// it stops changing, and byte-identical re-drops are accepted by the idempotent
/// ingest pipeline rather than duplicating catalog state.
///
/// # Errors
/// Returns a stable reason code if the directory cannot be listed.
pub fn auto_ingest_signature(
    directory: &std::path::Path,
) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
    let mut facts: Vec<String> = Vec::new();
    let mut entries: Vec<std::fs::DirEntry> = Vec::new();
    for entry in std::fs::read_dir(directory)? {
        entries.push(entry?);
    }
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let metadata = std::fs::symlink_metadata(entry.path())?;
        if !metadata.is_file() {
            continue;
        }
        let modified = metadata
            .modified()?
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        facts.push(format!("{name}\0{}\0{modified}\n", metadata.len()));
    }
    let mut digest = <sha2::Sha256 as sha2::Digest>::new();
    for fact in &facts {
        digest.update(fact.as_bytes());
    }
    let hash = digest.finalize();
    let mut out = String::with_capacity(hash.len() * 2);
    for byte in &hash {
        write!(out, "{byte:02x}").expect("hex digest");
    }
    Ok(out)
}

/// Expected number of committed Tracks for one release root.
///
/// Normally this equals the audio-file count the ingest pipeline would discover
/// beneath the root. A valid single-file CUE over one lossless image expects one
/// Track per CUE track, so the watcher's completeness gate can consume the
/// directory only after every segment was committed (ADR-0090).
#[must_use]
pub fn auto_ingest_audio_count(root: &std::path::Path) -> Option<usize> {
    crate::ingest::source::expected_committed_tracks(root)
}

/// Whether a completed ingest job accounts for every audio file still present
/// in a watched directory.
///
/// Exact equality is deliberate: a review case, a rejected file or a partial
/// publication commits fewer Tracks than the directory contains, so its source
/// is retained for the operator. `files > 0` is also deliberate: if every audio
/// file in a drop was quarantined as an ADR-0056 loser, the directory is empty
/// and is *not* consumed — there is no committed Track to attribute to it, so
/// it is left in place for the operator rather than silently deleted.
#[must_use]
pub fn auto_ingest_release_is_complete(
    committed_tracks: Option<u64>,
    audio_files: Option<usize>,
) -> bool {
    match (committed_tracks, audio_files) {
        (Some(tracks), Some(files)) => {
            files > 0 && tracks == u64::try_from(files).unwrap_or(u64::MAX)
        }
        _ => false,
    }
}

/// Discover release directories under a volume's drop directory.
///
/// A directory is a release candidate when it contains at least one regular,
/// non-hidden audio file (see [`auto_ingest_audio_extensions`]); candidates are
/// not descended further, hidden and symlinked entries are skipped, and both
/// the directory count and the visited-entry count are bounded. The drop
/// directory is created when absent, component by component, refusing symlinks
/// anywhere under the inbound root.
///
/// # Errors
/// Returns a stable reason code when a path is unsafe or the scan exceeds its
/// bounds; a missing drop directory is created group-writable (mode 2770 with
/// setgid), not an error. The container user owns a created drop directory, so
/// it must stay group-writable or the operator could never drop a release into
/// the very folder the watcher watches.
pub fn scan_auto_ingest_drop(
    volume_root: &std::path::Path,
    drop_directory: &str,
) -> Result<Vec<AutoIngestCandidate>, &'static str> {
    scan_auto_ingest_drop_with_policy(
        volume_root,
        drop_directory,
        true,
        &std::collections::HashMap::new(),
    )
    .map(|scan| scan.candidates)
}

/// Discover release directories under a volume's drop directory with the
/// inbound video policy applied.
///
/// A directory is a release candidate when it contains at least one regular,
/// non-hidden, non-empty audio file; candidates are not descended further.
/// A directory that contains video files but no audio anywhere beneath it is
/// skipped without descending (nothing to ingest). When `delete_videos` is
/// true, every non-hidden regular video file beneath an emitted candidate is
/// deleted before the candidate signature is computed; a deletion failure
/// skips that candidate for this scan so the source is never partially
/// enqueued.
///
/// # Errors
/// Returns a stable reason code when a path is unsafe or the scan exceeds its
/// bounds; a missing drop directory is created group-writable (mode 2770 with
/// setgid), not an error. The container user owns a created drop directory, so
/// it must stay group-writable or the operator could never drop a release into
/// the very folder the watcher watches.
#[allow(clippy::too_many_lines)] // explicit bounded walk and video policy
pub fn scan_auto_ingest_drop_with_policy<S: std::hash::BuildHasher>(
    volume_root: &std::path::Path,
    drop_directory: &str,
    delete_videos: bool,
    stable_handled: &std::collections::HashMap<String, String, S>,
) -> Result<AutoIngestScan, &'static str> {
    let ignored = std::collections::HashSet::new();
    scan_auto_ingest_drop_with_state(
        volume_root,
        drop_directory,
        delete_videos,
        stable_handled,
        &ignored,
    )
}

/// Whether a filename matches any extension in the configured immediate-purge
/// list (handles both `name.ext` and dotfile markers like `.blackbeard-album`).
#[must_use]
pub fn matches_purge_extension(
    file_name: &str,
    purge_extensions: &std::collections::BTreeSet<String>,
) -> bool {
    if purge_extensions.is_empty() || file_name == ".melodee-volume" || file_name == ".consumed" {
        return false;
    }
    if let Some(ext) = std::path::Path::new(file_name)
        .extension()
        .and_then(|value| value.to_str())
        && purge_extensions.contains(&ext.to_ascii_lowercase())
    {
        return true;
    }
    if let Some(dot_name) = file_name.strip_prefix('.')
        && !dot_name.contains('.')
        && purge_extensions.contains(&dot_name.to_ascii_lowercase())
    {
        return true;
    }
    false
}

/// Scan the drop with stable-handled, ignored-path and classification policy.
#[allow(clippy::too_many_lines)] // explicit bounded walk and video/purge policy
pub fn scan_auto_ingest_drop_with_state<S, I>(
    volume_root: &std::path::Path,
    drop_directory: &str,
    delete_videos: bool,
    stable_handled: &std::collections::HashMap<String, String, S>,
    ignored_paths: &std::collections::HashSet<String, I>,
) -> Result<AutoIngestScan, &'static str>
where
    S: std::hash::BuildHasher,
    I: std::hash::BuildHasher,
{
    let empty_purge = std::collections::BTreeSet::new();
    scan_auto_ingest_drop_with_purge(
        volume_root,
        drop_directory,
        delete_videos,
        &empty_purge,
        stable_handled,
        ignored_paths,
    )
}

/// Scan the drop with stable-handled, ignored-path, video and immediate-purge policy.
#[allow(clippy::too_many_lines)] // explicit bounded walk and video/purge policy
pub fn scan_auto_ingest_drop_with_purge<S, I>(
    volume_root: &std::path::Path,
    drop_directory: &str,
    delete_videos: bool,
    purge_extensions: &std::collections::BTreeSet<String>,
    stable_handled: &std::collections::HashMap<String, String, S>,
    ignored_paths: &std::collections::HashSet<String, I>,
) -> Result<AutoIngestScan, &'static str>
where
    S: std::hash::BuildHasher,
    I: std::hash::BuildHasher,
{
    let inbound = resolve_inbound_root(volume_root)?;
    let mut drop = inbound.clone();
    for component in safe_inbound_relative(drop_directory)?.components() {
        let next = drop.join(component.as_os_str());
        if std::fs::symlink_metadata(&next).is_ok_and(|metadata| metadata.file_type().is_symlink())
        {
            return Err("job.source.unsafe");
        }
        drop = next;
    }
    let drop_existed = drop.exists();
    std::fs::create_dir_all(&drop).map_err(|_| "job.source.missing")?;
    if !drop_existed {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&drop, std::fs::Permissions::from_mode(0o2770))
                .map_err(|_| "job.source.missing")?;
        }
    }
    // Candidates are named from the inbound root, so a release discovered at
    // any drop nesting depth is addressable by the ingest job argument.
    let drop_relative = drop
        .strip_prefix(&inbound)
        .map_err(|_| "job.source.unsafe")?
        .to_string_lossy()
        .into_owned();
    let mut scan = AutoIngestScan::default();
    let mut stack: Vec<(std::path::PathBuf, String, usize)> = vec![(drop, String::new(), 0)];
    let mut visited_dirs: Vec<std::path::PathBuf> = Vec::new();
    let mut visited = 0_usize;
    'walk: while let Some((directory, prefix, depth)) = stack.pop() {
        let at_drop_root = depth == 0;
        if depth > 0 {
            visited_dirs.push(directory.clone());
        }
        let mut entries: Vec<std::fs::DirEntry> = Vec::new();
        for entry in std::fs::read_dir(&directory).map_err(|_| "job.source.unsafe")? {
            entries.push(entry.map_err(|_| "job.source.unsafe")?);
        }
        entries.sort_by_key(std::fs::DirEntry::file_name);
        let mut has_audio = false;
        let mut has_video = false;
        let mut has_m4b = false;
        let mut visible_files = 0_usize;
        let mut audio_names: Vec<String> = Vec::new();
        let mut subdirectories: Vec<std::path::PathBuf> = Vec::new();
        for entry in entries {
            visited += 1;
            if visited > AUTO_INGEST_MAX_ENTRIES {
                scan.truncated = true;
                break 'walk;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy().into_owned();
            let metadata =
                std::fs::symlink_metadata(entry.path()).map_err(|_| "job.source.unsafe")?;
            if metadata.file_type().is_symlink() {
                continue;
            }
            if metadata.is_file()
                && matches_purge_extension(&name, purge_extensions)
                && std::fs::remove_file(entry.path()).is_ok()
            {
                scan.purge_files_deleted = scan.purge_files_deleted.saturating_add(1);
                continue;
            }
            if name.starts_with('.') {
                continue;
            }
            if metadata.is_file() {
                visible_files = visible_files.saturating_add(1);
                let path = entry.path();
                if at_drop_root {
                    scan.ignored_root_files = scan.ignored_root_files.saturating_add(1);
                    let _reason = AudiobookClassifier::root_file_reason(&name);
                }
                if path
                    .extension()
                    .and_then(|value| value.to_str())
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("m4b"))
                {
                    has_m4b = true;
                }
                if is_auto_ingest_video(&path) {
                    has_video = true;
                }
                if is_auto_ingest_audio(&path) && metadata.len() > 0 {
                    if at_drop_root {
                        scan.root_audio_files_ignored =
                            scan.root_audio_files_ignored.saturating_add(1);
                    }
                    audio_names.push(name.clone());
                    has_audio = true;
                }
            } else if metadata.is_dir() {
                subdirectories.push(std::path::Path::new(&name).to_path_buf());
            }
        }
        // The drop root is a container of release directories, never a release
        // itself. Loose audio files directly in the drop root (for example an
        // operator dropping a single file beside release folders) must not turn
        // the entire drop into one candidate and hide every subdirectory behind
        // it. Ignore root-level files and continue descending into children.
        if has_audio && !at_drop_root {
            let source_path = if prefix.is_empty() {
                drop_relative.clone()
            } else {
                format!("{drop_relative}/{prefix}")
            };
            safe_inbound_relative(&source_path)?;
            if ignored_paths.contains(&source_path) {
                scan.ignored_skipped = scan.ignored_skipped.saturating_add(1);
                continue;
            }
            if AudiobookClassifier::is_excluded_directory(&source_path, &audio_names, has_m4b) {
                scan.excluded_skipped = scan.excluded_skipped.saturating_add(1);
                continue;
            }
            // ADR-0055 continuation: a directory already handled to a terminal
            // state with unchanged content is skipped at emission, without
            // consuming the per-scan candidate budget, so the walk continues
            // past handled directories instead of stalling behind them.
            if let Some(expected) = stable_handled.get(&source_path)
                && auto_ingest_signature(&directory).map_err(|_| "job.scan.unreadable")?
                    == *expected
            {
                scan.stable_handled_skipped += 1;
                continue;
            }
            if scan.candidates.len() >= AUTO_INGEST_MAX_ALBUMS {
                scan.truncated = true;
                break 'walk;
            }
            if delete_videos {
                let mut videos_visited = 0_usize;
                match delete_videos_under(&directory, 0, &mut videos_visited) {
                    Ok(deleted) => {
                        scan.video_files_deleted = scan.video_files_deleted.saturating_add(deleted);
                    }
                    Err(reason) => {
                        scan.video_delete_failures = scan.video_delete_failures.saturating_add(1);
                        scan.first_video_delete_failure.get_or_insert(reason);
                        // Do not enqueue a folder whose video policy did not
                        // complete; retry on the next scan.
                        continue;
                    }
                }
            }
            // The signature is computed after deletion so the next scan sees a
            // stable tree instead of treating the removal as new content.
            scan.candidates.push(AutoIngestCandidate {
                source_path,
                signature: auto_ingest_signature(&directory).map_err(|_| "job.scan.unreadable")?,
                audio_files: auto_ingest_audio_count(&directory),
            });
            continue;
        }
        if !has_audio
            && !has_video
            && !at_drop_root
            && visible_files > 0
            && subdirectories.is_empty()
        {
            scan.residue_dirs = scan.residue_dirs.saturating_add(1);
        }
        // Video files with no music anywhere beneath: ignore the whole subtree.
        if has_video && !subtree_has_audio(&directory, depth) {
            scan.video_only_skipped = scan.video_only_skipped.saturating_add(1);
            continue;
        }
        if depth >= AUTO_INGEST_MAX_DEPTH {
            continue;
        }
        for subdirectory in subdirectories {
            let next_prefix = if prefix.is_empty() {
                subdirectory.to_string_lossy().into_owned()
            } else {
                format!("{prefix}/{}", subdirectory.to_string_lossy())
            };
            stack.push((directory.join(&subdirectory), next_prefix, depth + 1));
        }
    }
    // Empty directories discovered during the walk are removed bottom-up. Only
    // a directory that is still truly empty is unlinked; a non-empty parent,
    // hidden entry, symlink or permission failure is left untouched for the
    // next scan/janitor (ADR-0091). The drop root and hidden .consumed area are
    // never in visited_dirs.
    visited_dirs.sort_by_key(|path| std::cmp::Reverse(path.components().count()));
    for directory in visited_dirs {
        if scan.empty_dirs_removed >= MAX_EMPTY_DIRS_PER_SCAN {
            break;
        }
        let Ok(metadata) = std::fs::symlink_metadata(&directory) else {
            continue;
        };
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            continue;
        }
        let Ok(mut entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        if entries.next().is_some() {
            continue;
        }
        if std::fs::remove_dir(&directory).is_ok() {
            scan.empty_dirs_removed = scan.empty_dirs_removed.saturating_add(1);
        }
    }
    scan.candidates
        .sort_by(|left, right| left.source_path.cmp(&right.source_path));
    Ok(scan)
}

/// Whether any audio file exists in the bounded subtree rooted at `directory`.
///
/// Used only to avoid pruning a video-bearing parent that still contains music
/// below it. Unreadable or over-bound subtrees report `true` so the caller
/// descends and the scan's normal error handling applies instead of silently
/// discarding music.
#[must_use]
pub fn subtree_has_audio(directory: &std::path::Path, depth: usize) -> bool {
    let mut visited = 0_usize;
    subtree_has_audio_inner(directory, depth, &mut visited)
}

fn subtree_has_audio_inner(directory: &std::path::Path, depth: usize, visited: &mut usize) -> bool {
    if depth > AUTO_INGEST_MAX_DEPTH {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(directory) else {
        return true;
    };
    for entry in entries {
        let Ok(entry) = entry else {
            return true;
        };
        *visited = visited.saturating_add(1);
        if *visited > AUTO_INGEST_MAX_ENTRIES {
            return true;
        }
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(metadata) = std::fs::symlink_metadata(entry.path()) else {
            return true;
        };
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_file() {
            if is_auto_ingest_audio(&entry.path()) {
                return true;
            }
        } else if metadata.is_dir() && subtree_has_audio_inner(&entry.path(), depth + 1, visited) {
            return true;
        }
    }
    false
}

/// Delete non-hidden regular video files beneath a candidate directory.
///
/// Symlinks are skipped and the walk is depth/entry bounded. Returns the number
/// of files removed. Any removal failure aborts the walk with a stable reason so
/// the caller can keep the source un-enqueued and retry.
pub fn delete_videos_under(
    directory: &std::path::Path,
    depth: usize,
    visited: &mut usize,
) -> Result<usize, &'static str> {
    if depth > AUTO_INGEST_MAX_DEPTH {
        return Ok(0);
    }
    let entries = std::fs::read_dir(directory).map_err(|_| "job.source.video_delete")?;
    let mut removed = 0_usize;
    for entry in entries {
        let entry = entry.map_err(|_| "job.source.video_delete")?;
        *visited = visited.saturating_add(1);
        if *visited > AUTO_INGEST_MAX_ENTRIES {
            return Err("job.scan.limit");
        }
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let metadata =
            std::fs::symlink_metadata(entry.path()).map_err(|_| "job.source.video_delete")?;
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_file() {
            if is_auto_ingest_video(&entry.path()) {
                std::fs::remove_file(entry.path()).map_err(|_| "job.source.video_delete")?;
                removed = removed.saturating_add(1);
            }
        } else if metadata.is_dir() {
            removed =
                removed.saturating_add(delete_videos_under(&entry.path(), depth + 1, visited)?);
        }
    }
    Ok(removed)
}

/// The release-root cover directories of one watcher candidate (ADR-0065).
///
/// Returns the candidate's ancestor directories within the drop directory,
/// nearest first and excluding the drop root itself, so a nested candidate
/// (a disc directory under a release root) can find a conventional cover file
/// beside the discs. A candidate directly under the drop root has no cover
/// roots. The result is inbound-relative and matches the candidate's own path
/// namespace, so the ingest job resolves it with the same inbound contract.
#[must_use]
pub fn auto_ingest_cover_roots(source_path: &str, drop_directory: &str) -> Vec<String> {
    let Ok(drop_relative) = safe_inbound_relative(drop_directory) else {
        return Vec::new();
    };
    let mut roots = Vec::new();
    let mut current = std::path::Path::new(source_path).parent();
    while let Some(relative) = current {
        if relative == drop_relative || !relative.starts_with(drop_relative) {
            break;
        }
        roots.push(relative.to_string_lossy().into_owned());
        current = relative.parent();
    }
    roots
}

/// The calendar year stamped onto ingest jobs enqueued by a watcher.
#[must_use]
pub fn auto_ingest_current_year(now: Timestamp) -> u16 {
    let days = now.as_millis() / 86_400_000;
    let z = i64::try_from(days).unwrap_or(i64::MAX) + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let year = if shifted_month >= 10 { year + 1 } else { year };
    u16::try_from(year).unwrap_or(2026)
}
