//! Guarded drop-directory consumption and ancestor cleanup (ADR-0064, ADR-0094).

use crate::job_handlers::{
    AUTO_INGEST_MAX_DEPTH, AUTO_INGEST_MAX_ENTRIES, is_auto_ingest_audio, is_auto_ingest_video,
    resolve_inbound_entry, resolve_inbound_root, safe_inbound_relative,
};

/// How a directory left the drop tree during consumption.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropConsumption {
    /// Moved out of the drop tree and deleted.
    Removed,
    /// Moved out of the drop tree, but the moved tree could not be deleted yet
    /// (for example a nested directory or one of its files is not writable by
    /// the service user). It waits in the hidden consumed area for the bounded
    /// purge pass.
    Deferred,
}

/// The effect of consuming one completed release directory (ADR-0064).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsumedDrop {
    /// How the consumed directory itself left the drop tree.
    pub consumption: DropConsumption,
    /// Ancestor release directories consumed by the cleanup walk, each with
    /// its inbound-relative path and the outcome of its move.
    pub ancestors: Vec<(String, DropConsumption)>,
    /// Stable reason that stopped the ancestor cleanup walk, if any.
    pub ancestor_failure: Option<&'static str>,
}

/// Map a filesystem failure to a stable reason an operator can act on.
#[must_use]
pub fn consume_reason(error: &std::io::Error) -> &'static str {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        "job.source.permission"
    } else {
        "job.source.consume"
    }
}

/// Whether any audio or video file exists in the bounded subtree rooted at
/// `directory`.
///
/// Used only by the ADR-0064 ancestor cleanup: cleanup proceeds only when the
/// subtree is provably media-free. Unreadable or over-bound subtrees report
/// `true` so the cleanup stops instead of deleting a tree the watcher could
/// not fully inspect.
pub fn subtree_contains_media(
    directory: &std::path::Path,
    depth: usize,
    visited: &mut usize,
) -> bool {
    if depth > AUTO_INGEST_MAX_DEPTH {
        return true;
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
            if is_auto_ingest_audio(&entry.path()) || is_auto_ingest_video(&entry.path()) {
                return true;
            }
        } else if metadata.is_dir() && subtree_contains_media(&entry.path(), depth + 1, visited) {
            return true;
        }
    }
    false
}

/// Consume the ancestor directories a fully ingested release leaves behind
/// (ADR-0064).
///
/// Walks from the consumed directory's parent up to, but not including, the
/// drop root. Each ancestor whose remaining bounded subtree holds no audio and
/// no video — every Track it accounted for was already committed by the child
/// ingest jobs — is consumed through the same guarded rename-then-delete
/// mechanism, so artwork-only residue leaves the drop with its release. The
/// walk stops at the first ancestor that still holds media, cannot be resolved
/// inside the inbound root, or cannot be moved; ancestors above the stop are
/// left for the operator. The drop root itself is never consumed.
#[must_use]
pub fn prune_consumed_parents(
    volume_root: &std::path::Path,
    drop_directory: &str,
    source_path: &str,
    tag: &str,
) -> (Vec<(String, DropConsumption)>, Option<&'static str>) {
    let inbound = match resolve_inbound_root(volume_root) {
        Ok(value) => value,
        Err(reason) => return (Vec::new(), Some(reason)),
    };
    let drop = match resolve_inbound_entry(&inbound, drop_directory, true) {
        Ok(value) => value,
        Err(reason) => return (Vec::new(), Some(reason)),
    };
    let Ok(drop_relative) = safe_inbound_relative(drop_directory) else {
        return (Vec::new(), Some("job.source.unsafe"));
    };
    let mut ancestors: Vec<(String, DropConsumption)> = Vec::new();
    let mut current = std::path::Path::new(source_path).parent();
    while let Some(relative) = current {
        // The drop root is never consumed: other pending releases may live
        // directly inside it.
        if relative == drop_relative || !relative.starts_with(drop_relative) {
            break;
        }
        let relative_text = relative.to_string_lossy().into_owned();
        // An unresolvable ancestor means the tree changed underneath the scan;
        // stop rather than guess.
        let Ok(directory) = resolve_inbound_entry(&inbound, &relative_text, true) else {
            break;
        };
        if directory == drop || !directory.starts_with(&drop) {
            break;
        }
        let Ok(metadata) = std::fs::symlink_metadata(&directory) else {
            break;
        };
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return (ancestors, Some("job.source.unsafe"));
        }
        // Fail closed: media, or a subtree the watcher cannot fully inspect.
        let mut visited = 0_usize;
        if subtree_contains_media(&directory, 0, &mut visited) {
            break;
        }
        match move_directory_to_consumed(&drop, &directory, tag) {
            Ok(consumption) => ancestors.push((relative_text, consumption)),
            Err(reason) => return (ancestors, Some(reason)),
        }
        current = relative.parent();
    }
    (ancestors, None)
}

/// Move one completed release directory out of the watcher's drop tree and try
/// to delete it, then clean up its fully ingested release ancestors
/// (ADR-0064).
///
/// Moving the directory first keeps a partial deletion out of the drop tree.
/// A cross-directory rename updates the moved directory's `..` entry, so the
/// service user needs write access to the directory itself as well as to the
/// drop root; a release copied as `0755` owned by another user therefore fails
/// with `job.source.permission` and is left untouched for the operator instead
/// of being deleted partially. The drop root itself is never consumed, because
/// other pending releases may live directly inside it. Ancestors left media-free
/// by the consumption are cleaned up by [`prune_consumed_parents`].
pub fn consume_drop_directory(
    volume_root: &std::path::Path,
    drop_directory: &str,
    source_path: &str,
    tag: &str,
) -> Result<ConsumedDrop, &'static str> {
    let drop_relative = safe_inbound_relative(drop_directory)?;
    let source_relative = safe_inbound_relative(source_path)?;
    if source_relative == drop_relative || !source_relative.starts_with(drop_relative) {
        return Err("job.source.unsafe");
    }
    let inbound = resolve_inbound_root(volume_root)?;
    let drop = resolve_inbound_entry(&inbound, drop_directory, true)?;
    let source = resolve_inbound_entry(&inbound, source_path, true)?;
    if source == drop || !source.starts_with(&drop) {
        return Err("job.source.unsafe");
    }
    let metadata = std::fs::symlink_metadata(&source).map_err(|_| "job.source.missing")?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("job.source.unsafe");
    }
    let consumption = move_directory_to_consumed(&drop, &source, tag)?;
    let (ancestors, ancestor_failure) =
        prune_consumed_parents(volume_root, drop_directory, source_path, tag);
    Ok(ConsumedDrop {
        consumption,
        ancestors,
        ancestor_failure,
    })
}

/// Move one resolved directory out of the drop tree into the hidden consumed
/// area and try to delete it.
///
/// The consumed area is hidden inside the drop root. The scan skips hidden
/// entries, and the drop root is the one directory the watcher is guaranteed
/// to be able to create inside (it created it itself when it was missing).
pub fn move_directory_to_consumed(
    drop: &std::path::Path,
    source: &std::path::Path,
    tag: &str,
) -> Result<DropConsumption, &'static str> {
    // Idempotent handoff: a second actor that lost the race sees "already
    // gone" instead of a generic rename failure (ADR-0067 C06).
    match std::fs::symlink_metadata(source) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err("job.source.missing");
        }
        Err(_) => return Err("job.source.consume"),
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            return Err("job.source.unsafe");
        }
        Ok(_) => {}
    }
    let consumed = drop.join(".consumed");
    match std::fs::symlink_metadata(&consumed) {
        Ok(existing) if existing.file_type().is_symlink() || !existing.is_dir() => {
            return Err("job.source.unsafe");
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir(&consumed).map_err(|error| consume_reason(&error))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let _ =
                    std::fs::set_permissions(&consumed, std::fs::Permissions::from_mode(0o2770));
            }
        }
        Err(_) => return Err("job.source.consume"),
    }
    let name = source
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or("job.source.unsafe")?;
    let destination = consumed.join(format!("{tag}-{name}"));
    if destination.exists() {
        return Err("job.source.consume");
    }
    std::fs::rename(source, &destination).map_err(|error| consume_reason(&error))?;
    match std::fs::remove_dir_all(&destination) {
        Ok(()) => Ok(DropConsumption::Removed),
        Err(_) => Ok(DropConsumption::Deferred),
    }
}

/// Retry deferred deletions in the hidden consumed area, bounded per scan.
#[must_use]
pub fn purge_consumed_drop(volume_root: &std::path::Path, drop_directory: &str) -> usize {
    const PURGE_LIMIT: usize = 8;
    let Ok(inbound) = resolve_inbound_root(volume_root) else {
        return 0;
    };
    let Ok(drop) = resolve_inbound_entry(&inbound, drop_directory, true) else {
        return 0;
    };
    let consumed = drop.join(".consumed");
    // The drop is operator-writable, so a symlinked consumed area must never be
    // followed: doing so could delete unrelated directories as the service user.
    let Ok(metadata) = std::fs::symlink_metadata(&consumed) else {
        return 0;
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(&consumed) else {
        return 0;
    };
    let mut removed = 0_usize;
    for entry in entries.take(PURGE_LIMIT) {
        let Ok(entry) = entry else {
            continue;
        };
        let path = entry.path();
        let Ok(metadata) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let deleted = if metadata.file_type().is_symlink() || !metadata.is_dir() {
            std::fs::remove_file(&path).is_ok()
        } else {
            std::fs::remove_dir_all(&path).is_ok()
        };
        if deleted {
            removed = removed.saturating_add(1);
        }
    }
    removed
}
