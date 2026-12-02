//! Bounded, read-only access to the legacy user-state ZIP package.
//!
//! The authoritative schema-1 export wraps its members in one top-level
//! directory (`legacy-user-state/`). This reader accepts either that layout or a
//! flat archive, but never a mixture, a deeper tree, a link, a duplicate or an
//! unknown member. It reads one member at a time and never extracts to disk.

use crate::{
    error::{CliError, Result},
    io::{open_regular, read_limit},
};
use std::{
    collections::{BTreeMap, HashSet},
    io::Cursor,
    path::Path,
};

pub const FILE_LIMIT: u64 = 32 * 1024 * 1024;
pub const TOTAL_LIMIT: u64 = 64 * 1024 * 1024;
pub const LINE_LIMIT: usize = 1024 * 1024;
pub const ROW_LIMIT: usize = 250_000;
pub const MANIFEST: &str = "manifest.json";
pub const DATA_MEMBERS: [&str; 12] = [
    "users.ndjson",
    "groups.ndjson",
    "group-members.ndjson",
    "catalog-evidence.ndjson",
    "entity-states.ndjson",
    "track-plays.ndjson",
    "playlists.ndjson",
    "playlist-items.ndjson",
    "smart-playlists.ndjson",
    "bookmarks.ndjson",
    "playback-settings.ndjson",
    "equalizer-presets.ndjson",
];

#[derive(Debug, Clone, Copy)]
pub struct Member {
    index: usize,
    declared: u64,
}

#[derive(Debug)]
pub struct Package {
    archive: zip::ZipArchive<Cursor<Vec<u8>>>,
    members: BTreeMap<&'static str, Member>,
    total_declared: u64,
    root: Option<String>,
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        data.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

/// Reject duplicate central-directory names before `zip` silently collapses
/// them in its name-indexed archive representation.
fn scan_central_directory(data: &[u8]) -> Result<usize> {
    let eocd = (0..=data.len().saturating_sub(22))
        .rev()
        .find(|offset| data[*offset..].starts_with(b"PK\x05\x06"))
        .ok_or_else(|| CliError::input("invalid or unsupported ZIP archive"))?;
    let comment_len = usize::from(read_u16(data, eocd + 20).unwrap_or(0));
    if eocd + 22 + comment_len != data.len() {
        return Err(CliError::input("invalid or unsupported ZIP archive"));
    }
    let entries = usize::from(read_u16(data, eocd + 10).unwrap_or(0xffff));
    let size = read_u32(data, eocd + 12).unwrap_or(0xffff_ffff) as usize;
    let offset = read_u32(data, eocd + 16).unwrap_or(0xffff_ffff) as usize;
    if entries == usize::from(u16::MAX) || size == u32::MAX as usize || offset == u32::MAX as usize
    {
        return Err(CliError::input("ZIP64 archives are not supported"));
    }
    let end = offset
        .checked_add(size)
        .filter(|end| *end <= data.len())
        .ok_or_else(|| CliError::input("invalid or unsupported ZIP archive"))?;
    let mut position = offset;
    let mut names = HashSet::new();
    for _ in 0..entries {
        if read_u32(data, position) != Some(0x0201_4b50) {
            return Err(CliError::input("invalid or unsupported ZIP archive"));
        }
        let name_len = usize::from(read_u16(data, position + 28).unwrap_or(0));
        let extra_len = usize::from(read_u16(data, position + 30).unwrap_or(0));
        let comment_len = usize::from(read_u16(data, position + 32).unwrap_or(0));
        let name_start = position + 46;
        let name_end = name_start
            .checked_add(name_len)
            .filter(|name_end| *name_end <= end)
            .ok_or_else(|| CliError::input("invalid or unsupported ZIP archive"))?;
        let name = std::str::from_utf8(&data[name_start..name_end])
            .map_err(|_| CliError::input("archive member name is not UTF-8"))?;
        if !names.insert(name.to_owned()) {
            return Err(CliError::input("duplicate archive member name"));
        }
        position = name_end
            .checked_add(extra_len)
            .and_then(|position| position.checked_add(comment_len))
            .filter(|position| *position <= end)
            .ok_or_else(|| CliError::input("invalid or unsupported ZIP archive"))?;
    }
    if position != end {
        return Err(CliError::input("invalid or unsupported ZIP archive"));
    }
    Ok(entries)
}

fn safe_component(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && value.len() <= 255
        && !value
            .bytes()
            .any(|byte| byte < 0x20 || byte == 0x7f || byte == b'\\' || byte == b':')
}

fn known(name: &str) -> Option<&'static str> {
    std::iter::once(MANIFEST)
        .chain(DATA_MEMBERS)
        .find(|candidate| *candidate == name)
}

/// Resolve a member name to `(optional root, canonical flat name)`.
fn resolve_file(name: &str) -> Result<(Option<&str>, &'static str)> {
    if name.len() > 512 || name.starts_with('/') || name.contains("//") {
        return Err(CliError::input("unsafe or unsupported archive member path"));
    }
    let parts: Vec<&str> = name.split('/').collect();
    let (root, file) = match parts.as_slice() {
        [file] => (None, *file),
        [root, file] => (Some(*root), *file),
        _ => {
            return Err(CliError::input(
                "archive members must be flat or inside one root directory",
            ));
        }
    };
    if !safe_component(file) || root.is_some_and(|root| !safe_component(root)) {
        return Err(CliError::input("unsafe or unsupported archive member path"));
    }
    let canonical =
        known(file).ok_or_else(|| CliError::input("unknown member in legacy archive"))?;
    Ok((root, canonical))
}

fn resolve_dir(name: &str) -> Result<&str> {
    let root = name
        .strip_suffix('/')
        .ok_or_else(|| CliError::input("unsupported archive directory member"))?;
    if root.contains('/') || !safe_component(root) {
        return Err(CliError::input(
            "unsafe or unsupported archive directory member",
        ));
    }
    Ok(root)
}

impl Package {
    /// Open and validate the archive layout. The manifest may be absent; callers
    /// decide whether that is an error for their scope.
    pub fn open(path: &Path) -> Result<Self> {
        let file = open_regular(path, FILE_LIMIT)?;
        let bytes = read_limit(file, FILE_LIMIT)?;
        scan_central_directory(&bytes)?;
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
            .map_err(|_| CliError::input("invalid or unsupported ZIP archive"))?;
        if archive.is_empty() || archive.len() > DATA_MEMBERS.len() + 2 {
            return Err(CliError::input("unsupported legacy archive member count"));
        }
        let mut members: BTreeMap<&'static str, Member> = BTreeMap::new();
        let mut root: Option<String> = None;
        let mut directories: Vec<String> = Vec::new();
        let mut total_declared = 0u64;
        for index in 0..archive.len() {
            let member = archive
                .by_index(index)
                .map_err(|_| CliError::input("could not read archive member"))?;
            let name = member
                .name()
                .map_err(|_| CliError::input("archive member name is not UTF-8"))?
                .into_owned();
            let mode = member.unix_mode();
            if mode.is_some_and(|mode| !matches!(mode & 0o170000, 0 | 0o100000 | 0o040000)) {
                return Err(CliError::input(
                    "archive member has an unsupported file type",
                ));
            }
            if member.is_dir() {
                if mode.is_some_and(|mode| (mode & 0o170000) != 0o040000) || member.size() != 0 {
                    return Err(CliError::input("unsupported archive directory member"));
                }
                directories.push(resolve_dir(&name)?.to_owned());
                continue;
            }
            if mode.is_some_and(|mode| !matches!(mode & 0o170000, 0 | 0o100000)) {
                return Err(CliError::input("archive member is not a regular file"));
            }
            let (prefix, canonical) = resolve_file(&name)?;
            if let Some(prefix) = prefix {
                match &root {
                    Some(existing) if existing != prefix => {
                        return Err(CliError::input(
                            "archive mixes flat and root-directory members",
                        ));
                    }
                    Some(_) => {}
                    None => root = Some(prefix.to_owned()),
                }
            } else if root.is_some() {
                return Err(CliError::input(
                    "archive mixes flat and root-directory members",
                ));
            }
            let declared = member.size();
            if declared > FILE_LIMIT {
                return Err(CliError::input("archive member exceeds the size limit"));
            }
            total_declared = total_declared
                .checked_add(declared)
                .filter(|total| *total <= TOTAL_LIMIT)
                .ok_or_else(|| CliError::input("archive exceeds the expansion limit"))?;
            if members
                .insert(canonical, Member { index, declared })
                .is_some()
            {
                return Err(CliError::input("duplicate archive member name"));
            }
        }
        if directories.len() > 1 {
            return Err(CliError::input("unsupported nested archive directories"));
        }
        if let Some(directory) = directories.first()
            && root.as_deref() != Some(directory.as_str())
        {
            return Err(CliError::input("unexpected archive directory member"));
        }
        Ok(Self {
            archive,
            members,
            total_declared,
            root,
        })
    }

    pub fn layout(&self) -> &'static str {
        if self.root.is_some() {
            "single_root"
        } else {
            "flat"
        }
    }

    pub fn present(&self, name: &str) -> bool {
        known(name).is_some_and(|canonical| self.members.contains_key(canonical))
    }

    pub fn has_manifest(&self) -> bool {
        self.present(MANIFEST)
    }

    pub fn expanded_bytes(&self) -> u64 {
        self.total_declared
    }

    pub fn missing(&self) -> Vec<&'static str> {
        DATA_MEMBERS
            .iter()
            .chain(std::iter::once(&MANIFEST))
            .filter(|name| {
                known(name).is_some_and(|canonical| !self.members.contains_key(canonical))
            })
            .copied()
            .collect()
    }

    /// Read one known member within its declared size.
    pub fn read(&mut self, name: &str) -> Result<Vec<u8>> {
        let canonical = known(name).ok_or_else(|| CliError::input("unknown archive member"))?;
        let member = *self
            .members
            .get(canonical)
            .ok_or_else(|| CliError::input(format!("archive member {canonical} is missing")))?;
        let mut file = self
            .archive
            .by_index(member.index)
            .map_err(|_| CliError::input("could not read archive member"))?;
        if file.size() != member.declared {
            return Err(CliError::input("archive member size mismatch"));
        }
        let data = read_limit(&mut file, member.declared)
            .map_err(|_| CliError::input("archive member exceeds bounds or could not be read"))?;
        if data.len() as u64 != member.declared {
            return Err(CliError::input("archive member size mismatch"));
        }
        Ok(data)
    }
}
