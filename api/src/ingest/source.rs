//! Bounded local source discovery and sidecar evidence (S1-04 / MQS-06).
//!
//! The source directory is untrusted input. This module:
//!
//! * scans only regular, non-symlink files under the supplied release root, with
//!   file/size/depth bounds;
//! * reads embedded tags through `ffprobe` (`media::tags`);
//! * parses CUE, NFO, M3U/M3U8 and SFV sidecars with fixed limits, no command
//!   execution, no external fetch and no path traversal;
//! * merges field candidates with an explicit precedence and reports a field as
//!   **contradictory** when independent evidence disagrees. It never silently
//!   picks a value for a conflicting required field; the pipeline can turn that
//!   into review.
//!
//! Precedence is deliberate and field-scoped:
//!
//! | Field | Order |
//! |---|---|
//! | Track title | CUE > embedded tags > filename |
//! | Track position | CUE > M3U order > embedded tags > filename |
//! | Performers | CUE > embedded tags |
//! | Release title | CUE > NFO > embedded tags (majority) > directory |
//! | Main artist | CUE > NFO > embedded album artist > the only tag artist |
//! | Year | CUE `REM DATE` > NFO > embedded tags > release-directory `[YYYY]` prefix |
//!
//! The release-directory prefix is the owner's `Artist [id]/[YYYY] Title`
//! convention. It is deliberately the weakest year evidence: it supplies a
//! candidate only when no CUE, NFO or embedded-tag year exists, it never joins
//! the comparable [`choose`] evidence, and a disagreement with it is therefore
//! not reported as a contradiction. The value is range-checked exactly like a
//! sidecar year, so a malformed or implausible prefix contributes nothing.
//!
//! SFV is inventory/integrity evidence only: its CRC is not used to derive a
//! title, Artist or year. A single-file CUE over one lossless image is split
//! into per-track segments by the media pipeline (ADR-0090); the sheet supplies
//! the track boundaries, titles, performers and release evidence. JSON sidecars
//! can complete release and track metadata, and directory names provide a
//! low-confidence Artist/title/year fallback.

use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Component, Path, PathBuf};

use melodee_domain::artist::ArtistKind;
use melodee_domain::credit::CreditRole;
use melodee_domain::membership::{DiscNumber, TrackNumber};
use melodee_domain::quality::FieldName;
use melodee_domain::release::{ReleaseClassification, ReleaseKind, ReleaseYear};
use melodee_domain::reporting::{OperationId, SourceGeneration};

use crate::ingest::pipeline::{CreditLine, MainArtistInput, ReleaseInput, TrackInput};
use crate::media::{MediaSegment, tags};

/// Largest sidecar file this parser will read.
pub const MAX_SIDECAR_BYTES: u64 = 256 * 1024;
/// Largest number of files considered in one release root.
pub const MAX_SOURCE_FILES: usize = 2_000;
/// Deepest directory nesting below the release root.
pub const MAX_SOURCE_DEPTH: usize = 3;
/// Largest number of tracks accepted from one CUE sheet.
pub const MAX_CUE_TRACKS: usize = 1_000;
/// Largest number of M3U entries accepted.
pub const MAX_PLAYLIST_ENTRIES: usize = 2_000;
/// Largest single parsed line.
pub const MAX_LINE_CHARS: usize = 4_096;

/// Extensions accepted as release audio, shared with the auto-ingest watcher,
/// the audio-count check and the drop janitor.
///
/// MP3 is the stored target and is preserved rather than re-encoded; every other
/// accepted source is normalized to the stored MP3 profile. Video containers
/// (including VOB) never belong here: video is a separate policy and the two
/// extension sets must stay disjoint.
const AUDIO_EXTENSIONS: &[&str] = &[
    "aac", "aif", "aifc", "aiff", "alac", "ape", "dff", "dsf", "flac", "m4a", "mka", "mp3", "oga",
    "ogg", "opus", "wav", "wma", "wv",
];

/// Extensions accepted as release audio, shared with the auto-ingest watcher.
#[must_use]
pub const fn audio_extensions() -> &'static [&'static str] {
    AUDIO_EXTENSIONS
}

/// Source discovery/parse failure.
#[derive(Debug)]
pub enum SourceError {
    /// The root is not a readable directory.
    RootUnreadable {
        /// Rejected path.
        path: PathBuf,
    },
    /// A sidecar exceeded the bounded size.
    OversizedSidecar {
        /// Sidecar file.
        path: PathBuf,
        /// Measured size.
        bytes: u64,
    },
    /// A sidecar parser rejected malformed input.
    Malformed {
        /// Sidecar kind (`cue`, `nfo`, `m3u`, `sfv`).
        kind: &'static str,
        /// Bounded reason.
        detail: String,
    },
    /// A file path escaped the release root or was not a regular file.
    UnsafePath {
        /// Rejected relative path.
        path: String,
    },
    /// Filesystem failure while scanning.
    Io(std::io::Error),
    /// Too many files/entries for the accepted bound.
    TooManyEntries {
        /// The accepted maximum.
        limit: usize,
    },
    /// The source cannot form a publishable Release input because required
    /// fields are absent.
    Incomplete {
        /// Missing field names.
        missing: Vec<&'static str>,
    },
}

impl SourceError {
    /// Stable reason code for logs/review.
    #[must_use]
    pub fn reason_code(&self) -> &'static str {
        match self {
            Self::RootUnreadable { .. } => "source.root_unreadable",
            Self::OversizedSidecar { .. } => "source.sidecar_too_large",
            Self::Malformed { .. } => "source.sidecar_malformed",
            Self::UnsafePath { .. } => "source.unsafe_path",
            Self::Io(_) => "source.io",
            Self::TooManyEntries { .. } => "source.too_many_entries",
            Self::Incomplete { .. } => "source.incomplete",
        }
    }
}

impl core::fmt::Display for SourceError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::RootUnreadable { path } => {
                write!(formatter, "{} is not a directory", path.display())
            }
            Self::OversizedSidecar { path, bytes } => write!(
                formatter,
                "{} is {bytes} bytes; the sidecar limit is {MAX_SIDECAR_BYTES}",
                path.display()
            ),
            Self::Malformed { kind, detail } => write!(formatter, "{kind} is malformed: {detail}"),
            Self::UnsafePath { path } => write!(formatter, "unsafe source path {path:?}"),
            Self::Io(error) => write!(formatter, "source I/O error: {error}"),
            Self::TooManyEntries { limit } => {
                write!(formatter, "source exceeds the bound of {limit} entries")
            }
            Self::Incomplete { missing } => {
                write!(formatter, "source is missing required fields: {missing:?}")
            }
        }
    }
}

impl core::error::Error for SourceError {}

impl From<std::io::Error> for SourceError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// A CUE sheet (metadata evidence only).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CueSheet {
    /// Album title.
    pub title: Option<String>,
    /// Album performer.
    pub performer: Option<String>,
    /// `REM DATE` value.
    pub year: Option<u16>,
    /// Tracks in sheet order.
    pub tracks: Vec<CueTrack>,
    /// True when several TRACK entries share one FILE (segment extraction is not
    /// applied to separate files yet).
    pub single_file: bool,
}

/// One CUE track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CueTrack {
    /// Number from `TRACK`.
    pub number: u16,
    /// Track title.
    pub title: Option<String>,
    /// Track performer.
    pub performer: Option<String>,
    /// Referenced file name (basename only for matching).
    pub file: Option<String>,
    /// `INDEX 01` position in CD frames (75 frames per second).
    pub index01_frames: Option<u64>,
}

/// One numbered Track entry from a plain-text sidecar tracklist.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextTrack {
    /// Track number when supplied by the sidecar.
    pub number: Option<u16>,
    /// Track title text as observed.
    pub title: Option<String>,
}

/// Bounded NFO release metadata.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NfoInfo {
    /// Release title.
    pub title: Option<String>,
    /// Release artist.
    pub artist: Option<String>,
    /// Release year.
    pub year: Option<u16>,
    /// Numbered tracklist lines from a plain-text NFO.
    pub tracks: Vec<TextTrack>,
}

/// Bounded release/track metadata parsed from a text log or DR/quality sidecar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextSidecarMetadata {
    /// Release title.
    pub title: Option<String>,
    /// Release main Artist.
    pub artist: Option<String>,
    /// Release year.
    pub year: Option<u16>,
    /// Tracklist entries discovered in the text file.
    pub tracks: Vec<TextTrack>,
}

/// Parsed M3U/M3U8 sidecar metadata and order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct M3uPlaylist {
    /// Optional release title from `#EXTALB`/`#PLAYLIST`.
    pub title: Option<String>,
    /// Optional release Artist from `#EXTART`.
    pub artist: Option<String>,
    /// Optional release year from `#EXTDATE`/`#EXTYEAR`.
    pub year: Option<u16>,
    /// Relative entries in order.
    pub entries: Vec<M3uEntry>,
}

/// One M3U entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct M3uEntry {
    /// Safe relative path (forward slashes).
    pub relative_path: String,
    /// Optional display title from `#EXTINF`.
    pub title: Option<String>,
}

/// Parsed SFV inventory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SfvInventory {
    /// Entries in file order.
    pub entries: Vec<SfvEntry>,
}

/// One SFV entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SfvEntry {
    /// Relative file name.
    pub relative_path: String,
    /// Expected CRC-32, lowercase hex.
    pub crc32: String,
}

/// Bounded metadata parsed from a JSON sidecar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JsonMetadata {
    /// Release title.
    pub title: Option<String>,
    /// Release main Artist.
    pub main_artist: Option<String>,
    /// Release year.
    pub year: Option<u16>,
    /// Optional per-track completion entries.
    pub tracks: Vec<JsonTrack>,
}

/// One track entry from a JSON sidecar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonTrack {
    /// Optional relative file name/path.
    pub file: Option<String>,
    /// Track number.
    pub number: Option<u16>,
    /// Track title.
    pub title: Option<String>,
    /// Track performer.
    pub performer: Option<String>,
    /// Disc number.
    pub disc: Option<u16>,
}

/// Filename-derived hints.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilenameGuess {
    /// Leading track number, when present and valid.
    pub position: Option<u16>,
    /// Remaining stem, preserved as display text.
    pub title: Option<String>,
}

/// Stable filesystem identity captured during discovery.
///
/// The ingest pipeline re-opens every source with `O_NOFOLLOW` and requires this
/// identity, so replacing a validated file before parsing is rejected instead of
/// silently ingesting different bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileIdentity {
    /// Device number.
    pub device: u64,
    /// Inode number.
    pub inode: u64,
}

impl FileIdentity {
    /// Capture identity from metadata.
    #[must_use]
    pub fn of_metadata(metadata: &std::fs::Metadata) -> Self {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            Self {
                device: metadata.dev(),
                inode: metadata.ino(),
            }
        }
        #[cfg(not(unix))]
        {
            let _ = metadata;
            Self {
                device: 0,
                inode: 0,
            }
        }
    }
}

/// A source file opened without following a replacement symlink, kept alive so
/// every later consumer reads the exact discovered inode.
#[derive(Debug)]
pub struct VerifiedSource {
    file: File,
    path: std::path::PathBuf,
}

impl VerifiedSource {
    /// Open a source beneath `root` and verify it is still the discovered file.
    ///
    /// Every component between the trusted release root and the file is opened
    /// with `O_NOFOLLOW` (directories additionally with `O_DIRECTORY`), so a
    /// symlinked or concurrently replaced intermediate directory cannot redirect
    /// this handle outside the discovered tree. The final component is opened
    /// no-follow as well. `O_NOFOLLOW` comes from `libc`, so the flag value is
    /// correct on every supported architecture rather than assuming the `x86_64`
    /// bit pattern (where `0o400_000` is the `O_LARGEFILE` flag on `aarch64`).
    ///
    /// # Errors
    /// Returns an I/O error when `path` is not beneath `root`, contains a
    /// non-normal component, is missing, is no longer a regular file, or its
    /// device/inode differs from discovery.
    pub fn open(
        root: &std::path::Path,
        path: &std::path::Path,
        expected: Option<FileIdentity>,
    ) -> std::io::Result<Self> {
        let relative = path.strip_prefix(root).map_err(|_| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "source is outside the release root",
            )
        })?;
        #[cfg(unix)]
        let file = open_beneath(root, relative)?;
        #[cfg(not(unix))]
        let file = File::open(path)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "source is no longer a regular file",
            ));
        }
        if let Some(expected) = expected {
            let actual = FileIdentity::of_metadata(&metadata);
            if actual != expected {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "source changed after discovery",
                ));
            }
        }
        let fd_path = std::path::PathBuf::from(format!("/proc/{}/fd/{}", std::process::id(), {
            use std::os::fd::AsRawFd;
            file.as_raw_fd()
        }));
        Ok(Self {
            file,
            path: fd_path,
        })
    }

    /// Stable path for external probe/decode tools and metadata calls.
    #[must_use]
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    #[allow(dead_code)] // retained for the lifetime of the published effect
    /// The open handle, kept alive through publication.
    #[must_use]
    pub fn file(&self) -> &File {
        &self.file
    }
}

/// Open `relative` beneath the trusted `root` without following any component.
#[cfg(unix)]
fn open_beneath(root: &std::path::Path, relative: &std::path::Path) -> std::io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut names = Vec::new();
    for component in relative.components() {
        match component {
            std::path::Component::Normal(name) => names.push(name.to_os_string()),
            _ => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "source path contains a non-normal component",
                ));
            }
        }
    }
    let Some((last, parents)) = names.split_last() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "source path is the release root",
        ));
    };
    let mut directory = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY | libc::O_CLOEXEC)
        .open(root)?;
    for name in parents {
        let child = open_child(&directory, name, true)?;
        directory = child;
    }
    open_child(&directory, last, false)
}

#[cfg(unix)]
fn open_child(
    directory: &File,
    name: &std::ffi::OsStr,
    is_directory: bool,
) -> std::io::Result<File> {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;
    let path =
        std::path::PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd())).join(name);
    let mut flags = libc::O_NOFOLLOW | libc::O_CLOEXEC;
    if is_directory {
        flags |= libc::O_DIRECTORY;
    }
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(flags)
        .open(path)
}

/// One discovered Track with merged evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceTrack {
    /// Absolute source path (not exposed over an API).
    pub path: PathBuf,
    /// Identity observed during discovery.
    pub identity: Option<FileIdentity>,
    /// Safe path relative to the release root.
    pub relative_path: String,
    /// Merged title candidate.
    pub title: Option<String>,
    /// Merged position candidate.
    pub position: Option<TrackNumber>,
    /// Merged disc candidate.
    pub disc: Option<DiscNumber>,
    /// Performance billing strings.
    pub performers: Vec<String>,
    /// Evidence sources that contributed (`cue`, `tags`, `m3u`, `filename`).
    pub evidence: Vec<&'static str>,
    /// Fields with contradictory evidence.
    pub conflicts: Vec<&'static str>,
    /// CUE segment within a single-file lossless image, when applicable.
    pub segment: Option<MediaSegment>,
}

/// Merged Release-level source description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceRelease {
    /// Release root.
    pub root: PathBuf,
    /// Release title candidate.
    pub title: Option<String>,
    /// Main artist billing candidate.
    pub main_artist: Option<String>,
    /// Original year candidate.
    pub year: Option<u16>,
    /// Tracks in file order.
    pub tracks: Vec<SourceTrack>,
    /// Release-level contradictory fields.
    pub conflicts: Vec<&'static str>,
    /// True when the release is explicitly marked as a Various Artists compilation.
    pub various_artists: bool,
    /// Sidecars observed.
    pub sidecars: SidecarPresence,
}

/// Which sidecars were present and parsed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // a presence record, not a state machine
pub struct SidecarPresence {
    /// A CUE sheet was parsed.
    pub cue: bool,
    /// An NFO was parsed.
    pub nfo: bool,
    /// An M3U/M3U8 was parsed.
    pub m3u: bool,
    /// An SFV was parsed.
    pub sfv: bool,
    /// A JSON metadata sidecar was parsed.
    pub json: bool,
    /// A rendering/ripping log sidecar was parsed.
    pub log: bool,
    /// A DR/quality text sidecar was parsed.
    pub txt: bool,
}

/// Discover and merge local evidence for one release directory.
///
/// # Errors
/// Returns [`SourceError`] for an unreadable root, unsafe/bounded entries or a
/// malformed sidecar. Missing metadata is reported in the returned struct and by
/// [`SourceRelease::to_release_input`], not guessed here.
#[allow(clippy::too_many_lines)] // one bounded scan/merge pass, visible as one unit
pub fn describe(root: &Path) -> Result<SourceRelease, SourceError> {
    describe_with_probe(root, &tags::probe)
}

/// Discovery core with an injectable tag probe.
///
/// Tag evidence is collected once per eligible audio file and reused for both
/// the Track-level and Release-level claims. The previous shape called the
/// external probe twice per file in one discovery pass.
#[allow(clippy::too_many_lines)] // one bounded scan/merge pass, visible as one unit
fn describe_with_probe(
    root: &Path,
    probe: &dyn Fn(&Path) -> Result<tags::EmbeddedTags, crate::media::MediaError>,
) -> Result<SourceRelease, SourceError> {
    crate::metrics::WORK.record_discovery();
    let metadata = std::fs::symlink_metadata(root)?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(SourceError::RootUnreadable {
            path: root.to_path_buf(),
        });
    }

    let mut audio: Vec<(PathBuf, String, FileIdentity)> = Vec::new();
    let mut sidecars: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    collect(root, root, 0, &mut audio, &mut sidecars)?;
    if audio.len() > MAX_SOURCE_FILES {
        return Err(SourceError::TooManyEntries {
            limit: MAX_SOURCE_FILES,
        });
    }
    audio.sort_by(|left, right| left.1.cmp(&right.1));

    let cue = sidecars
        .get("cue")
        .and_then(|paths| paths.first())
        .map(|path| parse_cue(&read_sidecar(path, "cue")?))
        .transpose()?;
    let nfo = sidecars
        .get("nfo")
        .and_then(|paths| paths.first())
        .map(|path| parse_nfo(&read_sidecar(path, "nfo")?))
        .transpose()?;
    let m3us: Vec<M3uPlaylist> = sidecars
        .get("m3u")
        .map(|paths| {
            paths
                .iter()
                .map(|path| parse_m3u(&read_sidecar(path, "m3u")?))
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?
        .unwrap_or_default();
    let m3u = merge_m3u_playlists(&m3us);
    let sfv = sidecars
        .get("sfv")
        .and_then(|paths| paths.first())
        .map(|path| parse_sfv(&read_sidecar(path, "sfv")?))
        .transpose()?;
    let json = sidecars
        .get("json")
        .and_then(|paths| paths.first())
        .and_then(|path| read_sidecar(path, "json").ok())
        .map(|text| parse_json_metadata(&text));
    let logs: Vec<TextSidecarMetadata> = sidecars.get("log").map_or_default(|paths| {
        paths
            .iter()
            .filter_map(|path| read_sidecar(path, "log").ok())
            .map(|text| parse_log_metadata(&text))
            .collect()
    });
    let log_meta = merge_text_release(logs.iter());
    let text_metas: Vec<TextSidecarMetadata> = sidecars.get("txt").map_or_default(|paths| {
        paths
            .iter()
            .filter_map(|path| read_sidecar(path, "txt").ok())
            .map(|text| parse_text_metadata(&text))
            .collect()
    });
    let text_meta = merge_text_release(text_metas.iter());
    let mut fallback_tracklists: Vec<&[TextTrack]> = Vec::new();
    if let Some(info) = &nfo
        && !info.tracks.is_empty()
    {
        fallback_tracklists.push(&info.tracks);
    }
    for meta in &text_metas {
        if !meta.tracks.is_empty() {
            fallback_tracklists.push(&meta.tracks);
        }
    }

    // Probe each eligible audio file once; release-level claims reuse these
    // observations. A single-file CUE image is probed once for release tags but
    // its per-track fields come from the CUE, never from album-wide tags.
    let mut embedded_tags: Vec<tags::EmbeddedTags> = Vec::with_capacity(audio.len());
    for (path, _, identity) in &audio {
        let embedded = match VerifiedSource::open(root, path, Some(*identity)) {
            Ok(verified) => {
                crate::metrics::WORK.record_tag_probe();
                probe(verified.path()).unwrap_or_default()
            }
            Err(_) => tags::EmbeddedTags::default(),
        };
        embedded_tags.push(embedded);
    }

    let directory_name = root
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let (directory_meta, directory_is_structural) = resolve_directory_metadata(root);
    let ancestor_artist = ancestor_directory_artist(root);
    let ancestor_year = ancestor_directory_year(root);
    let path_disc = path_disc_number(root);

    let single_file_split = cue.as_ref().filter(|sheet| {
        sheet.single_file && audio.len() == 1 && cue_references_audio(sheet, &audio[0].0)
    });
    let cue_for_release = if single_file_split.is_some() {
        cue.as_ref()
    } else {
        cue.as_ref().filter(|sheet| !sheet.single_file)
    };
    let cue_applicable = if single_file_split.is_some() {
        None
    } else {
        cue_for_release
    };
    let mut release_conflicts: Vec<&'static str> = Vec::new();
    let mut tracks: Vec<SourceTrack> =
        Vec::with_capacity(single_file_split.map_or(audio.len(), |sheet| sheet.tracks.len()));

    if let Some(sheet) = single_file_split {
        let (path, relative, identity) = &audio[0];
        let segments = single_file_segments(sheet)?;
        for (index, cue_track) in sheet.tracks.iter().enumerate() {
            let position = TrackNumber::new(cue_track.number).ok();
            let performers: Vec<String> = cue_track
                .performer
                .clone()
                .or_else(|| sheet.performer.clone())
                .filter(|value| !value.trim().is_empty())
                .into_iter()
                .collect();
            tracks.push(SourceTrack {
                path: path.clone(),
                identity: Some(*identity),
                relative_path: relative.clone(),
                title: cue_track
                    .title
                    .clone()
                    .filter(|value| !value.trim().is_empty()),
                position,
                disc: path_disc.and_then(|disc| DiscNumber::new(disc).ok()),
                performers,
                evidence: vec!["cue"],
                conflicts: Vec::new(),
                segment: Some(segments[index]),
            });
        }
    } else {
        for (index, (path, relative, identity)) in audio.iter().enumerate() {
            let file_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_owned();
            let guess = infer_filename(&file_name);
            let embedded = &embedded_tags[index];
            let cue_track = cue_applicable.and_then(|sheet| {
                if let Some(matched) = sheet.tracks.iter().find(|track| {
                    track
                        .file
                        .as_deref()
                        .is_some_and(|file| file.eq_ignore_ascii_case(&file_name))
                }) {
                    return Some(matched);
                }
                // Index fallback only when the sheet references no FILE at all; a
                // partially named sheet must not shift titles onto the wrong files.
                if sheet.tracks.iter().all(|track| track.file.is_none()) {
                    sheet.tracks.get(index)
                } else {
                    None
                }
            });
            let m3u_match = m3us.iter().find_map(|playlist| {
                playlist
                    .entries
                    .iter()
                    .enumerate()
                    .find_map(|(index, entry)| {
                        let matched = entry.relative_path.eq_ignore_ascii_case(relative)
                            || entry
                                .relative_path
                                .rsplit('/')
                                .next()
                                .is_some_and(|name| name.eq_ignore_ascii_case(&file_name));
                        matched
                            .then(|| u16::try_from(index + 1).ok().map(|order| (order, entry)))
                            .flatten()
                    })
            });
            let m3u_entry = m3u_match.map(|(_, entry)| entry);
            let json_track = json.as_ref().and_then(|meta| {
                meta.tracks
                    .iter()
                    .find(|track| {
                        track.file.as_deref().is_some_and(|file| {
                            file.eq_ignore_ascii_case(&file_name)
                                || file.eq_ignore_ascii_case(relative)
                                || file
                                    .rsplit('/')
                                    .next()
                                    .is_some_and(|name| name.eq_ignore_ascii_case(&file_name))
                        })
                    })
                    .or_else(|| {
                        let wanted = guess.position.or(embedded.track_number)?;
                        meta.tracks
                            .iter()
                            .find(|track| track.number == Some(wanted))
                    })
            });

            let mut known_artists: Vec<String> = Vec::new();
            for part in [
                cue_track.and_then(|track| track.performer.as_deref()),
                cue_applicable.and_then(|sheet| sheet.performer.as_deref()),
                json_track.and_then(|track| track.performer.as_deref()),
                json.as_ref().and_then(|meta| meta.main_artist.as_deref()),
                embedded.album_artist.as_deref(),
                directory_meta.artist.as_deref(),
                ancestor_artist.as_deref(),
                m3u.artist.as_deref(),
                log_meta.artist.as_deref(),
                text_meta.artist.as_deref(),
            ]
            .into_iter()
            .flatten()
            .flat_map(tag_artist_parts)
            {
                if !known_artists
                    .iter()
                    .any(|existing| text_equivalent(existing, &part))
                {
                    known_artists.push(part);
                }
            }
            if let Some(artist) = embedded.artist.as_deref() {
                for part in tag_artist_parts(artist) {
                    if !known_artists
                        .iter()
                        .any(|existing| text_equivalent(existing, &part))
                    {
                        known_artists.push(part);
                    }
                }
            }

            let mut conflicts: Vec<&'static str> = Vec::new();
            let mut evidence: Vec<&'static str> = Vec::new();
            if cue_track.is_some() {
                evidence.push("cue");
            }
            if json_track.is_some() {
                evidence.push("json");
            }
            if !embedded.is_empty() {
                evidence.push("tags");
            }
            if m3u_entry.is_some() {
                evidence.push("m3u");
            }
            if guess.position.is_some() || guess.title.is_some() {
                evidence.push("filename");
            }

            let m3u_title = m3u_entry
                .and_then(|entry| entry.title.as_deref())
                .and_then(|raw| strip_known_artist_affix(raw, &known_artists));
            let fallback_known_position = cue_track
                .map(|track| track.number)
                .or_else(|| json_track.and_then(|track| track.number))
                .or(embedded.track_number)
                .or(guess.position);
            let fallback_track = find_fallback_track(
                &fallback_tracklists,
                index,
                fallback_known_position,
                audio.len(),
            );
            let fallback_title = fallback_track
                .and_then(|track| track.title.as_deref())
                .and_then(|raw| strip_known_artist_affix(raw, &known_artists));
            let filename_title = guess
                .title
                .as_deref()
                .and_then(|raw| strip_known_artist_affix(raw, &known_artists));

            // CUE, JSON and embedded tags are comparable evidence; filename/M3U/
            // tracklist order are lower-confidence fallbacks, so a difference
            // there is not reported as a contradiction.
            let title = choose_text(
                "track_title",
                [
                    ("cue", cue_track.and_then(|track| track.title.clone())),
                    ("json", json_track.and_then(|track| track.title.clone())),
                    ("tags", embedded.title.clone()),
                ],
                &mut conflicts,
            )
            .or(m3u_title)
            .or(fallback_title)
            .or(filename_title);
            let position = choose(
                "track_number",
                [
                    ("cue", cue_track.map(|track| track.number)),
                    ("json", json_track.and_then(|track| track.number)),
                    ("tags", embedded.track_number),
                ],
                &mut conflicts,
            )
            .or(m3u_match.map(|(order, _)| order))
            .or(fallback_track.and_then(|track| track.number))
            .or(guess.position);
            let position = position.and_then(|value| TrackNumber::new(value).ok());
            let disc = json_track
                .and_then(|track| track.disc)
                .or(embedded.disc_number)
                .or(path_disc)
                .and_then(|value| DiscNumber::new(value).ok());
            let cue_performer = cue_track
                .and_then(|track| track.performer.clone())
                .or_else(|| cue_applicable.and_then(|sheet| sheet.performer.clone()));
            let mut performers = choose_performers(
                vec![
                    ("cue", cue_performer),
                    ("json", json_track.and_then(|track| track.performer.clone())),
                ],
                &mut conflicts,
            );
            let tag_parts = embedded.artist.as_deref().map_or_default(tag_artist_parts);
            if !tag_parts.is_empty() {
                if performers.is_empty() {
                    performers = tag_parts;
                } else {
                    let same_set = performers.len() == tag_parts.len()
                        && performers
                            .iter()
                            .all(|value| tag_parts.iter().any(|tag| text_equivalent(value, tag)))
                        && tag_parts
                            .iter()
                            .all(|tag| performers.iter().any(|value| text_equivalent(value, tag)));
                    if !same_set {
                        conflicts.push("track_credits");
                    }
                }
            }
            if embedded.invalid.contains(&"track_number") {
                conflicts.push("track_number");
            }
            if embedded.invalid.contains(&"disc_number") {
                conflicts.push("disc_number");
            }
            tracks.push(SourceTrack {
                path: path.clone(),
                identity: Some(*identity),
                relative_path: relative.clone(),
                title,
                position,
                disc,
                performers,
                evidence,
                conflicts,
                segment: None,
            });
        }
    }

    // Release-level fields are merged from CUE > JSON > NFO > tags, then
    // lower-confidence M3U/log/text/directory fallbacks.
    let mut album_claims: Vec<String> = Vec::new();
    let mut year_claims: Vec<u16> = Vec::new();
    let mut main_artist_claims: Vec<String> = Vec::new();
    let mut track_artists: Vec<String> = Vec::new();
    for embedded in &embedded_tags {
        if let Some(album) = embedded.album.clone() {
            album_claims.push(album);
        }
        if let Some(year) = embedded.year {
            year_claims.push(year);
        }
        if let Some(artist) = embedded.album_artist.clone() {
            let parts = tag_artist_parts(&artist);
            if let Some(first) = parts.first() {
                main_artist_claims.push(first.clone());
            }
        }
        if let Some(artist) = embedded.artist.clone() {
            track_artists.push(artist);
        }
    }
    // A compilation with different track Artists has no single main Artist from
    // tags; only a unanimous Artist can be promoted, and Various Artists is never
    // inferred from disagreement.
    if main_artist_claims.is_empty() && !track_artists.is_empty() {
        let first = track_artists[0].clone();
        if track_artists
            .iter()
            .all(|artist| text_equivalent(artist, &first))
            && let Some(primary) = tag_artist_parts(&first).into_iter().next()
        {
            main_artist_claims.push(primary);
        }
    }
    let directory_title = if directory_is_structural {
        directory_meta.title.clone()
    } else {
        directory_meta
            .title
            .clone()
            .or_else(|| directory_name.map(ToOwned::to_owned))
    };
    let directory_artist = directory_meta
        .artist
        .clone()
        .or_else(|| ancestor_artist.clone());
    // Low-confidence fallback: the owner's release directories carry the year in
    // several shapes, including in an ancestor. Applied with `.or()` below, so it
    // never participates in conflict detection or overrides stronger evidence.
    let directory_year = if directory_is_structural {
        directory_meta.year
    } else {
        directory_meta
            .year
            .or_else(|| directory_name.and_then(parse_directory_year))
    };

    let title = choose_text(
        "release_title",
        [
            ("cue", cue_for_release.and_then(|sheet| sheet.title.clone())),
            ("json", json.as_ref().and_then(|meta| meta.title.clone())),
            ("nfo", nfo.as_ref().and_then(|info| info.title.clone())),
            ("tags", dominant_text(album_claims)),
        ],
        &mut release_conflicts,
    )
    .or_else(|| m3u.title.clone())
    .or_else(|| log_meta.title.clone())
    .or_else(|| text_meta.title.clone())
    .or(directory_title);
    let main_artist = choose_text(
        "main_artist",
        [
            (
                "cue",
                cue_for_release.and_then(|sheet| sheet.performer.clone()),
            ),
            (
                "json",
                json.as_ref().and_then(|meta| meta.main_artist.clone()),
            ),
            ("nfo", nfo.as_ref().and_then(|info| info.artist.clone())),
            ("tags", dominant_text(main_artist_claims)),
        ],
        &mut release_conflicts,
    )
    .or_else(|| m3u.artist.clone())
    .or_else(|| log_meta.artist.clone())
    .or_else(|| text_meta.artist.clone())
    .or(directory_artist);
    let (main_artist, various_artists) = match main_artist {
        Some(value) if is_various_marker(&value) => (Some("Various Artists".to_owned()), true),
        other => (other, false),
    };
    let year = choose(
        "release_year",
        [
            ("cue", cue_for_release.and_then(|sheet| sheet.year)),
            ("json", json.as_ref().and_then(|meta| meta.year)),
            ("nfo", nfo.as_ref().and_then(|info| info.year)),
            ("tags", dominant(year_claims.clone())),
        ],
        &mut release_conflicts,
    )
    .or(m3u.year)
    .or(log_meta.year)
    .or(directory_year)
    .or(ancestor_year);
    if let Some(year) = year
        && ReleaseYear::year_only(year, 2200).is_err()
    {
        release_conflicts.push("release_year");
    }

    let _ = sfv;
    Ok(SourceRelease {
        root: root.to_path_buf(),
        title,
        main_artist,
        year,
        tracks,
        conflicts: dedup(release_conflicts),
        various_artists,
        sidecars: SidecarPresence {
            cue: sidecars.get("cue").is_some_and(|paths| !paths.is_empty()),
            nfo: sidecars.get("nfo").is_some_and(|paths| !paths.is_empty()),
            m3u: !m3us.is_empty(),
            sfv: sidecars.get("sfv").is_some_and(|paths| !paths.is_empty()),
            json: sidecars.get("json").is_some_and(|paths| !paths.is_empty()),
            log: !logs.is_empty(),
            txt: !text_metas.is_empty(),
        },
    })
}

fn find_fallback_track<'a>(
    lists: &[&'a [TextTrack]],
    index: usize,
    known_position: Option<u16>,
    total: usize,
) -> Option<&'a TextTrack> {
    for list in lists {
        if list.len() == total
            && let Some(track) = list.get(index)
        {
            return Some(track);
        }
        if let Some(position) = known_position
            && let Some(track) = list.iter().find(|track| track.number == Some(position))
        {
            return Some(track);
        }
    }
    None
}

impl SourceRelease {
    /// Build a pipeline [`ReleaseInput`] from complete discovered evidence.
    ///
    /// Callers choose the Artist kind and classification because a source
    /// directory does not establish either. Missing or contradictory required
    /// fields return [`SourceError::Incomplete`] and must become a review case,
    /// never a fabricated value.
    ///
    /// # Errors
    /// Returns [`SourceError::Incomplete`] when a required field is absent or
    /// contradictory, and [`SourceError`] for an invalid year/position.
    pub fn to_release_input(
        &self,
        operation: OperationId,
        generation: SourceGeneration,
        source_namespace: &str,
        current_year: u16,
        main_artist_kind: ArtistKind,
        credit_kind: ArtistKind,
    ) -> Result<ReleaseInput, SourceError> {
        let mut missing: Vec<&'static str> = Vec::new();
        if self.title.is_none() || self.conflicts.contains(&"release_title") {
            missing.push("release_title");
        }
        if self.main_artist.is_none() || self.conflicts.contains(&"main_artist") {
            missing.push("main_artist");
        }
        let year = self.year.and_then(|year| {
            ReleaseYear::year_only(year, current_year)
                .ok()
                .filter(|_| !self.conflicts.contains(&"release_year"))
        });
        if year.is_none() {
            missing.push("release_year");
        }

        let mut tracks = Vec::with_capacity(self.tracks.len());
        for track in &self.tracks {
            if track.title.is_none() || track.conflicts.contains(&"track_title") {
                missing.push("track_title");
            }
            if track.position.is_none() || track.conflicts.contains(&"track_number") {
                missing.push("track_number");
            }
            let Some(title) = track.title.clone() else {
                continue;
            };
            if track.conflicts.contains(&"track_title") {
                continue;
            }
            let Some(position) = track.position else {
                continue;
            };
            if track.conflicts.contains(&"track_number") {
                continue;
            }
            let mut credits: Vec<CreditLine> = track
                .performers
                .iter()
                .filter(|billing| !billing.trim().is_empty())
                .map(|billing| CreditLine {
                    billing: billing.clone(),
                    role: CreditRole::PrimaryArtist,
                    kind: credit_kind,
                })
                .collect();
            if credits.is_empty()
                && let Some(main) = &self.main_artist
            {
                credits.push(CreditLine {
                    billing: main.clone(),
                    role: CreditRole::PrimaryArtist,
                    kind: credit_kind,
                });
            }
            tracks.push(TrackInput {
                source: track.path.clone(),
                source_identity: track.identity,
                title,
                disc: track.disc.unwrap_or_else(DiscNumber::single),
                position,
                credits,
                is_addition: false,
                display_title: None,
                source_edition: None,
                segment: track.segment,
            });
        }
        if tracks.is_empty() && self.tracks.is_empty() {
            // The source yielded no audio at all, so no Track can ever be
            // formed. Record it with the whitelisted `audio` field: the former
            // `track` pseudo-field is not a reviewable field (migration 0007's
            // CHECK constraint), so review recording rejected it and the
            // directory was stranded without a review case. When tracks exist
            // but none is publishable, the per-track `track_title` /
            // `track_number` entries already record why.
            missing.push(FieldName::Audio.as_str());
        }
        missing.sort_unstable();
        missing.dedup();
        if !missing.is_empty() {
            return Err(SourceError::Incomplete { missing });
        }
        Ok(ReleaseInput {
            operation,
            generation,
            source_namespace: source_namespace.to_owned(),
            title: self.title.clone().expect("checked"),
            kind: ReleaseKind::Real,
            classification: ReleaseClassification::Studio,
            main_artist: if self.various_artists
                || self.main_artist.as_deref().is_some_and(is_various_marker)
            {
                MainArtistInput::VariousArtists
            } else {
                MainArtistInput::Billing {
                    name: self.main_artist.clone().expect("checked"),
                    kind: main_artist_kind,
                }
            },
            year: year.expect("checked"),
            source_root: self.root.clone(),
            tracks,
        })
    }
}

fn collect(
    root: &Path,
    directory: &Path,
    depth: usize,
    audio: &mut Vec<(PathBuf, String, FileIdentity)>,
    sidecars: &mut BTreeMap<String, Vec<PathBuf>>,
) -> Result<(), SourceError> {
    if depth > MAX_SOURCE_DEPTH {
        return Ok(());
    }
    let mut entries: Vec<_> = std::fs::read_dir(directory)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        if audio.len() > MAX_SOURCE_FILES {
            return Err(SourceError::TooManyEntries {
                limit: MAX_SOURCE_FILES,
            });
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            collect(root, &path, depth + 1, audio, sidecars)?;
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .map_err(|_| SourceError::UnsafePath {
                path: path.to_string_lossy().to_string(),
            })?;
        let relative = safe_relative(relative)?;
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if AUDIO_EXTENSIONS.contains(&extension.as_str()) {
            let metadata = entry.metadata()?;
            audio.push((path, relative, FileIdentity::of_metadata(&metadata)));
        } else if matches!(
            extension.as_str(),
            "cue" | "nfo" | "m3u" | "m3u8" | "sfv" | "json" | "log" | "txt"
        ) {
            let key = if extension == "m3u8" {
                "m3u".to_owned()
            } else {
                extension
            };
            sidecars.entry(key).or_default().push(path);
        }
    }
    Ok(())
}

/// Expected number of committed Tracks for one watched directory.
///
/// Normally this equals the discovered audio-file count. A valid single-file
/// CUE over one lossless image expects one Track per CUE sheet entry, so the
/// watcher's completeness gate accounts for every segment (ADR-0090).
#[must_use]
pub fn expected_committed_tracks(root: &Path) -> Option<usize> {
    let mut audio = Vec::new();
    let mut sidecars = BTreeMap::new();
    collect(root, root, 0, &mut audio, &mut sidecars).ok()?;
    if audio.is_empty() {
        return None;
    }
    if let Some(cue_path) = sidecars.get("cue").and_then(|paths| paths.first())
        && let Ok(text) = read_sidecar(cue_path, "cue")
        && let Ok(sheet) = parse_cue(&text)
        && sheet.single_file
        && audio.len() == 1
        && cue_references_audio(&sheet, &audio[0].0)
        && single_file_segments(&sheet).is_ok()
    {
        return Some(sheet.tracks.len());
    }
    Some(audio.len())
}

fn safe_relative(path: &Path) -> Result<String, SourceError> {
    let mut parts: Vec<&str> = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(value) => {
                let value = value.to_str().ok_or_else(|| SourceError::UnsafePath {
                    path: path.to_string_lossy().to_string(),
                })?;
                parts.push(value);
            }
            _ => {
                return Err(SourceError::UnsafePath {
                    path: path.to_string_lossy().to_string(),
                });
            }
        }
    }
    Ok(parts.join("/"))
}

fn read_sidecar(path: &Path, kind: &'static str) -> Result<String, SourceError> {
    let metadata = std::fs::symlink_metadata(path)?;
    if !metadata.is_file() {
        return Err(SourceError::Malformed {
            kind,
            detail: "not a regular file".to_owned(),
        });
    }
    if metadata.len() > MAX_SIDECAR_BYTES {
        return Err(SourceError::OversizedSidecar {
            path: path.to_path_buf(),
            bytes: metadata.len(),
        });
    }
    let bytes = std::fs::read(path)?;
    Ok(decode_sidecar_bytes(&bytes))
}

/// Decode a bounded sidecar as UTF-8 or UTF-16 with BOM/heuristic detection.
///
/// EAC and some downloader logs are UTF-16 LE; treating their bytes as UTF-8
/// corrupts the metadata lines. Invalid UTF-8 remains lossy so one odd byte
/// never rejects an otherwise usable sidecar.
fn decode_sidecar_bytes(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    let (utf16, little) = if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        (Some(rest), true)
    } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        (Some(rest), false)
    } else {
        (None, true)
    };
    if let Some(rest) = utf16 {
        if let Some(text) = decode_utf16(rest, little) {
            return text;
        }
    } else if bytes.len() >= 8 && bytes.len().is_multiple_of(2) {
        let even_zeros = bytes.iter().step_by(2).filter(|byte| **byte == 0).count();
        let odd_zeros = bytes
            .iter()
            .skip(1)
            .step_by(2)
            .filter(|byte| **byte == 0)
            .count();
        if even_zeros.max(odd_zeros) * 2 > bytes.len() / 2
            && let Some(text) = decode_utf16(bytes, odd_zeros >= even_zeros)
        {
            return text;
        }
    }
    String::from_utf8_lossy(bytes).into_owned()
}

fn decode_utf16(bytes: &[u8], little: bool) -> Option<String> {
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let (pairs, _) = bytes.as_chunks::<2>();
    let units: Vec<u16> = pairs
        .iter()
        .map(|pair| {
            if little {
                u16::from_le_bytes(*pair)
            } else {
                u16::from_be_bytes(*pair)
            }
        })
        .collect();
    let text: String = char::decode_utf16(units)
        .map(|item| item.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect();
    let text = text.trim_start_matches('\u{feff}').to_owned();
    (!text.is_empty()).then_some(text)
}

/// Parse a CUE sheet with fixed bounds.
///
/// # Errors
/// Returns [`SourceError::Malformed`] for an unterminated quote, an invalid
/// number or too many tracks/lines.
pub fn parse_cue(input: &str) -> Result<CueSheet, SourceError> {
    let mut sheet = CueSheet::default();
    let mut current: Option<CueTrack> = None;
    let mut files_per_track: Vec<Option<String>> = Vec::new();
    let mut current_file: Option<String> = None;
    for (line_number, raw) in input.lines().enumerate() {
        if raw.chars().count() > MAX_LINE_CHARS {
            return Err(malformed("cue", line_number, "line too long"));
        }
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() {
            continue;
        }
        let upper = line.to_ascii_uppercase();
        if upper.starts_with("REM DATE") {
            if sheet.year.is_none()
                && let Some(value) = line.split_whitespace().nth(2)
                && let Some(year) = parse_year(value.trim_matches('"'))
            {
                sheet.year = Some(year);
            }
        } else if upper.starts_with("FILE ") {
            let file = quoted(&line[5..], line_number)?;
            let base = Path::new(&file)
                .file_name()
                .map(|name| name.to_string_lossy().to_string());
            current_file = base;
        } else if upper.starts_with("TRACK ") {
            if let Some(track) = current.take() {
                files_per_track.push(track.file.clone());
                sheet.tracks.push(track);
                if sheet.tracks.len() > MAX_CUE_TRACKS {
                    return Err(malformed("cue", line_number, "too many tracks"));
                }
            }
            let number = line[6..]
                .split_whitespace()
                .next()
                .and_then(|value| value.parse::<u16>().ok())
                .ok_or_else(|| malformed("cue", line_number, "invalid TRACK number"))?;
            if number == 0 || number > 5_000 {
                return Err(malformed("cue", line_number, "TRACK number out of range"));
            }
            current = Some(CueTrack {
                number,
                title: None,
                performer: None,
                file: current_file.clone(),
                index01_frames: None,
            });
        } else if upper.starts_with("INDEX ") {
            let mut parts = line.split_whitespace();
            let _keyword = parts.next();
            let index_number = parts
                .next()
                .and_then(|value| value.parse::<u8>().ok())
                .ok_or_else(|| malformed("cue", line_number, "invalid INDEX number"))?;
            let time = parts
                .next()
                .ok_or_else(|| malformed("cue", line_number, "missing INDEX time"))?;
            let frames = parse_cue_frames(time)
                .ok_or_else(|| malformed("cue", line_number, "invalid INDEX time"))?;
            let track = current
                .as_mut()
                .ok_or_else(|| malformed("cue", line_number, "INDEX appears before TRACK"))?;
            if index_number == 1 {
                track.index01_frames = Some(frames);
            }
        } else if upper.starts_with("TITLE ") {
            let value = quoted(&line[6..], line_number)?;
            if let Some(track) = current.as_mut() {
                track.title = Some(value);
            } else {
                sheet.title = Some(value);
            }
        } else if upper.starts_with("PERFORMER ") {
            let value = quoted(&line[10..], line_number)?;
            if let Some(track) = current.as_mut() {
                track.performer = Some(value);
            } else {
                sheet.performer = Some(value);
            }
        }
    }
    if let Some(track) = current.take() {
        files_per_track.push(track.file.clone());
        sheet.tracks.push(track);
    }
    if sheet.tracks.is_empty() {
        return Err(malformed("cue", 0, "no TRACK entries"));
    }
    // Several tracks sharing one FILE is a single-file sheet; segment handling is
    // not validated yet, so it is not applied to separate files.
    if files_per_track.first().is_some_and(Option::is_some) {
        let first = files_per_track.first().cloned().flatten();
        sheet.single_file = files_per_track
            .iter()
            .filter(|file| **file == first)
            .count()
            > 1;
    }
    Ok(sheet)
}

/// Parse a CUE `mm:ss:ff` time into CD frames (75 frames per second).
fn parse_cue_frames(value: &str) -> Option<u64> {
    let mut parts = value.split(':');
    let minutes: u64 = parts.next()?.parse().ok()?;
    let seconds: u64 = parts.next()?.parse().ok()?;
    let frames: u64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || minutes > 100_000 || seconds >= 60 || frames >= 75 {
        return None;
    }
    Some(
        (minutes.saturating_mul(60).saturating_add(seconds))
            .saturating_mul(75)
            .saturating_add(frames),
    )
}

/// Whether the single CUE sheet references the one discovered audio image.
fn cue_references_audio(sheet: &CueSheet, audio: &Path) -> bool {
    let Some(image_name) = audio.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    sheet
        .tracks
        .first()
        .and_then(|track| track.file.as_deref())
        .is_some_and(|file| file.eq_ignore_ascii_case(image_name))
}

/// Validate a single-file CUE's INDEX 01 sequence and build one segment per Track.
///
/// A missing or non-increasing INDEX 01 is rejected rather than guessed: the
/// pipeline must never cut an audio image at an invented boundary.
fn single_file_segments(sheet: &CueSheet) -> Result<Vec<MediaSegment>, SourceError> {
    let mut starts = Vec::with_capacity(sheet.tracks.len());
    for (index, track) in sheet.tracks.iter().enumerate() {
        let frames = track
            .index01_frames
            .ok_or_else(|| malformed("cue", 0, "single-file TRACK has no INDEX 01"))?;
        if index > 0 && frames <= starts[index - 1] {
            return Err(malformed(
                "cue",
                0,
                "single-file CUE INDEX 01 values are not strictly increasing",
            ));
        }
        starts.push(frames);
    }
    Ok(starts
        .iter()
        .enumerate()
        .map(|(index, &frames)| MediaSegment {
            start_ms: frames.saturating_mul(1000) / 75,
            end_ms: starts
                .get(index + 1)
                .map(|&next| next.saturating_mul(1000) / 75),
        })
        .collect())
}

/// Parse a bounded JSON metadata sidecar.
///
/// Only allowlisted scalar fields and a bounded track list are retained; an
/// unfamiliar or malformed JSON document yields no evidence rather than failing
/// ingestion, because a release may legitimately contain unrelated JSON files.
#[must_use]
pub fn parse_json_metadata(input: &str) -> JsonMetadata {
    let Ok(document) = serde_json::from_str::<serde_json::Value>(input) else {
        return JsonMetadata::default();
    };
    let Some(object) = document.as_object() else {
        return JsonMetadata::default();
    };
    let title = json_string(
        object,
        &[
            "title",
            "album",
            "release_title",
            "releasetitle",
            "album_title",
            "albumtitle",
        ],
    );
    let main_artist = json_string(
        object,
        &[
            "artist",
            "album_artist",
            "albumartist",
            "main_artist",
            "mainartist",
            "performer",
            "album_artist_name",
        ],
    );
    let year = json_year(object);
    let mut tracks = Vec::new();
    if let Some(entries) = object.get("tracks").and_then(serde_json::Value::as_array)
        && entries.len() <= MAX_CUE_TRACKS
    {
        for entry in entries {
            let Some(track) = entry.as_object() else {
                continue;
            };
            let file = json_string(track, &["file", "filename", "file_name", "path"]);
            let number = json_u16(
                track,
                &["number", "track_number", "tracknumber", "position", "track"],
                5_000,
            );
            let track_title = json_string(track, &["title", "name"]);
            let performer = json_string(
                track,
                &["artist", "performer", "album_artist", "albumartist"],
            );
            let disc = json_u16(track, &["disc", "disc_number", "discnumber"], 1_000);
            if file.is_none() && number.is_none() && track_title.is_none() && performer.is_none() {
                continue;
            }
            tracks.push(JsonTrack {
                file,
                number,
                title: track_title,
                performer,
                disc,
            });
        }
    }
    JsonMetadata {
        title,
        main_artist,
        year,
        tracks,
    }
}

fn json_lookup<'a>(
    object: &'a serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
) -> Option<&'a serde_json::Value> {
    keys.iter().find_map(|key| {
        object
            .iter()
            .find(|(candidate, _)| candidate.eq_ignore_ascii_case(key))
            .map(|(_, value)| value)
    })
}

fn json_string(
    object: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
) -> Option<String> {
    let value = match json_lookup(object, keys)? {
        serde_json::Value::String(value) => value.clone(),
        serde_json::Value::Number(value) => value.to_string(),
        _ => return None,
    };
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_LINE_CHARS {
        return None;
    }
    Some(trimmed.to_owned())
}

fn json_u16(
    object: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
    max: u16,
) -> Option<u16> {
    let value = json_lookup(object, keys)?;
    let parsed = match value {
        serde_json::Value::Number(number) => {
            number.as_u64().and_then(|value| u16::try_from(value).ok())
        }
        serde_json::Value::String(text) => text
            .trim()
            .split('/')
            .next()
            .and_then(|head| head.parse::<u16>().ok()),
        _ => None,
    }?;
    (parsed > 0 && parsed <= max).then_some(parsed)
}

fn json_year(object: &serde_json::Map<String, serde_json::Value>) -> Option<u16> {
    let value = json_lookup(
        object,
        &[
            "year",
            "date",
            "release_year",
            "releaseyear",
            "original_year",
            "originalyear",
        ],
    )?;
    let text = match value {
        serde_json::Value::Number(number) => number.to_string(),
        serde_json::Value::String(text) => text.clone(),
        _ => return None,
    };
    parse_year(&text)
}

/// Low-confidence Artist/title/year parsed from a release directory name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct DirectoryMetadata {
    artist: Option<String>,
    title: Option<String>,
    year: Option<u16>,
}

fn parse_directory_metadata(name: &str) -> DirectoryMetadata {
    let original = name.trim();
    let stripped = strip_leading_bracket_groups(original);
    let (year, without_year) = if let Some((year, rest)) = parse_leading_year(stripped.trim()) {
        (Some(year), rest.to_owned())
    } else {
        (parse_directory_year(original), stripped)
    };
    let base = without_year.trim();
    let (artist, title) = if let Some(rest) = strip_va_dotted_prefix(base) {
        (
            Some("Various Artists".to_owned()),
            strip_trailing_album_marks(&strip_leading_title_marks(rest)),
        )
    } else if let Some((left, right)) = split_spaced_dash(base) {
        let cleaned_left = clean_artist_name(left);
        let artist = if cleaned_left.as_deref().is_some_and(is_various_marker) {
            Some("Various Artists".to_owned())
        } else {
            cleaned_left
        };
        let title = strip_trailing_album_marks(&strip_leading_title_marks(right));
        (artist, title)
    } else {
        (
            None,
            strip_trailing_album_marks(&strip_leading_title_marks(base)),
        )
    };
    DirectoryMetadata {
        artist: artist.filter(|value| !value.is_empty()),
        title: (!title.is_empty()).then_some(title),
        year,
    }
}

fn is_various_marker(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "va" | "v.a." | "v.a" | "various artists" | "various artist"
    )
}

fn strip_va_dotted_prefix(input: &str) -> Option<&str> {
    for prefix in ["qobuz.va.", "qobuz.v.a.", "va.", "v.a."] {
        if let Some(head) = input.get(..prefix.len())
            && head.eq_ignore_ascii_case(prefix)
        {
            let rest = input[prefix.len()..].trim();
            if !rest.is_empty() {
                return Some(rest);
            }
        }
    }
    None
}

fn strip_leading_title_marks(input: &str) -> String {
    let mut text = input.trim().to_owned();
    // Drop separators left after an earlier artist/dash/year split.
    text = text
        .trim_start_matches([' ', '-', '\u{2013}', '\u{2014}', '_', '.'])
        .trim()
        .to_owned();
    if let Some((_, rest)) = parse_leading_year(&text) {
        text = rest
            .trim_start_matches([' ', '-', '\u{2013}', '\u{2014}', '_', '.'])
            .trim()
            .to_owned();
    }
    text
}

fn strip_leading_bracket_groups(input: &str) -> String {
    let mut text = input.trim();
    while let Some(rest) = text.strip_prefix('[')
        && let Some(end) = rest.find(']')
    {
        text = rest[end + 1..].trim();
    }
    text.to_owned()
}

fn split_spaced_dash(input: &str) -> Option<(&str, &str)> {
    let mut best: Option<(usize, usize)> = None;
    for separator in [" - ", " \u{2013} ", " \u{2014} "] {
        if let Some(index) = input.find(separator)
            && best.is_none_or(|(best_index, _)| index < best_index)
        {
            best = Some((index, separator.len()));
        }
    }
    let (index, length) = best?;
    Some((input[..index].trim(), input[index + length..].trim()))
}

fn strip_trailing_album_marks(input: &str) -> String {
    let mut text = input.trim().to_owned();
    loop {
        let trimmed = text.trim();
        let mut changed = false;
        if let Some(index) = dotted_release_suffix_index(trimmed) {
            text = trimmed[..index].trim().to_owned();
            continue;
        }
        if let Some(inner) = trailing_group(trimmed, '[', ']')
            && group_is_marker(inner)
        {
            text = trimmed[..trimmed.len() - inner.len() - 2].trim().to_owned();
            changed = true;
        } else if let Some(inner) = trailing_group(trimmed, '(', ')')
            && group_is_marker(inner)
        {
            text = trimmed[..trimmed.len() - inner.len() - 2].trim().to_owned();
            changed = true;
        } else if let Some(inner) = trailing_group(trimmed, '{', '}')
            && group_is_marker(inner)
        {
            text = trimmed[..trimmed.len() - inner.len() - 2].trim().to_owned();
            changed = true;
        } else {
            // A trailing bare year or common format token is decoration, not title.
            if let Some((head, tail)) = trimmed.rsplit_once(char::is_whitespace) {
                let token = tail.trim();
                let lower = token.to_ascii_lowercase();
                let year_token = parse_year_from_name(token).is_some() && token.len() == 4;
                let format_token = matches!(
                    lower.as_str(),
                    "flac" | "mp3" | "wav" | "aac" | "web" | "cd" | "320" | "320kbps" | "lossless"
                );
                if year_token || format_token {
                    text = head.trim().to_owned();
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    text.trim().to_owned()
}

fn dotted_release_suffix_index(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'.' {
            let tail = &text[index + 1..];
            if tail.len() >= 4
                && tail.as_bytes()[..4].iter().all(u8::is_ascii_digit)
                && tail.as_bytes().get(4).is_some_and(|next| *next == b'.')
                && let Ok(year) = tail[..4].parse::<u16>()
                && (1900..=2030).contains(&year)
            {
                // Reject a full `.YYYY.MM.DD` date as a title suffix.
                let rest = &tail[4..];
                let is_date = rest
                    .strip_prefix('.')
                    .and_then(|date| date.split_once('.'))
                    .is_some_and(|(month, day)| {
                        month.len() <= 2
                            && day.len() >= 2
                            && month.bytes().all(|byte| byte.is_ascii_digit())
                            && day[..2.min(day.len())]
                                .bytes()
                                .all(|byte| byte.is_ascii_digit())
                    });
                if !is_date {
                    return Some(index);
                }
            }
            let lower = tail.to_ascii_lowercase();
            if lower.starts_with("flac.") || lower.starts_with("mp3.") {
                return Some(index);
            }
        }
        index += 1;
    }
    None
}

fn trailing_group(text: &str, open: char, close: char) -> Option<&str> {
    let inner_end = text.strip_suffix(close)?;
    let open_index = inner_end.rfind(open)?;
    Some(&inner_end[open_index + open.len_utf8()..])
}

fn group_is_marker(inner: &str) -> bool {
    if parse_year_from_name(inner).is_some() {
        return true;
    }
    let trimmed = inner.trim();
    if trimmed.len() >= 4
        && trimmed.as_bytes()[..4].iter().all(u8::is_ascii_digit)
        && trimmed
            .as_bytes()
            .get(4)
            .is_none_or(|next| !next.is_ascii_digit())
        && let Ok(year) = trimmed[..4].parse::<u16>()
        && (1900..=2030).contains(&year)
    {
        return true;
    }
    let lower = inner.to_ascii_lowercase();
    [
        "flac", "mp3", "wav", "aac", "kbps", "web", "cd", "vinyl", "restor", "remaster",
        "lossless", "24bit", "16bit", "24-", "16-",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

fn clean_artist_name(input: &str) -> Option<String> {
    let mut text = input.trim().to_owned();
    loop {
        let trimmed = text.trim();
        let Some((open, close)) = [('(', ')'), ('[', ']')]
            .into_iter()
            .find(|(open, close)| trailing_group(trimmed, *open, *close).is_some())
        else {
            break;
        };
        let Some(inner) = trailing_group(trimmed, open, close) else {
            break;
        };
        text = trimmed[..trimmed.len() - inner.len() - 2].trim().to_owned();
    }
    let cleaned = strip_leading_bracket_groups(&text).trim().to_owned();
    (!cleaned.is_empty() && cleaned.chars().count() <= MAX_LINE_CHARS).then_some(cleaned)
}

fn is_generic_directory_name(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "albums"
            | "album"
            | "discography"
            | "singles"
            | "music"
            | "complete"
            | "incoming"
            | "inbound"
            | "media"
            | "downloads"
            | "releases"
            | "covers"
            | "artwork"
            | "scans"
            | "booklet"
            | "tech.info"
    )
}

fn parse_disc_number(name: &str) -> Option<u16> {
    let lower = name.trim().to_ascii_lowercase();
    let rest = lower
        .strip_prefix("disc")
        .or_else(|| lower.strip_prefix("disk"))
        .or_else(|| lower.strip_prefix("cd"))?;
    let rest = rest.trim_start_matches([' ', '-', '_', '.', '#']);
    if rest.is_empty() || !rest.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let value: u16 = rest.parse().ok()?;
    (1..=1_000).contains(&value).then_some(value)
}

fn is_structural_directory_name(name: &str) -> bool {
    if parse_disc_number(name).is_some() {
        return true;
    }
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "artwork" | "scans" | "covers" | "booklet" | "tech.info" | "orig. cue" | "extras" | "bonus"
    )
}

fn nearest_ancestor_metadata(root: &Path) -> Option<DirectoryMetadata> {
    const STOP: [&str; 4] = ["complete", "incoming", "inbound", "media"];
    let mut current = root.parent()?;
    for _ in 0..2 {
        let name = current.file_name()?.to_str()?.trim();
        if STOP.contains(&name.to_ascii_lowercase().as_str()) {
            return None;
        }
        if is_structural_directory_name(name) {
            current = current.parent()?;
            continue;
        }
        let meta = parse_directory_metadata(name);
        if meta.artist.is_some() || meta.title.is_some() || meta.year.is_some() {
            return Some(meta);
        }
        current = current.parent()?;
    }
    None
}

fn resolve_directory_metadata(root: &Path) -> (DirectoryMetadata, bool) {
    let Some(name) = root
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::trim)
        .filter(|name| !name.is_empty())
    else {
        return (DirectoryMetadata::default(), false);
    };
    if is_structural_directory_name(name) {
        return (nearest_ancestor_metadata(root).unwrap_or_default(), true);
    }
    let mut meta = parse_directory_metadata(name);
    if let Some(parent) = nearest_ancestor_metadata(root) {
        let base = strip_leading_bracket_groups(name);
        if let Some((left, right)) = split_spaced_dash(&base)
            && let (Some(parent_artist), Some(parent_title)) =
                (parent.artist.as_deref(), parent.title.as_deref())
        {
            let left_title = strip_trailing_album_marks(&strip_leading_title_marks(left));
            if text_equivalent(right, parent_artist) && text_equivalent(&left_title, parent_title) {
                meta.artist = clean_artist_name(right);
                meta.title = (!left_title.is_empty()).then_some(left_title);
            }
        }
    }
    (meta, false)
}

fn path_disc_number(root: &Path) -> Option<u16> {
    const STOP: [&str; 4] = ["complete", "incoming", "inbound", "media"];
    let mut current = Some(root);
    for _ in 0..3 {
        let directory = current?;
        let name = directory.file_name()?.to_str()?.trim();
        if STOP.contains(&name.to_ascii_lowercase().as_str()) {
            break;
        }
        if let Some(disc) = parse_disc_number(name) {
            return Some(disc);
        }
        current = directory.parent();
    }
    None
}

fn ancestor_directory_artist(root: &Path) -> Option<String> {
    const STOP: [&str; 4] = ["complete", "incoming", "inbound", "media"];
    let mut current = root.parent()?;
    for _ in 0..2 {
        let name = current.file_name()?.to_str()?.trim();
        if STOP.contains(&name.to_ascii_lowercase().as_str()) {
            return None;
        }
        let parsed = parse_directory_metadata(name);
        let candidate = parsed
            .artist
            .or_else(|| clean_artist_name(&parsed.title.unwrap_or_default()));
        if let Some(candidate) = candidate
            && !candidate.is_empty()
            && !is_generic_directory_name(&candidate)
        {
            return Some(candidate);
        }
        current = current.parent()?;
    }
    None
}

/// Parse a bounded Kodi-style NFO. Unknown markup is ignored; DTD/entity
/// declarations are rejected rather than expanded.
///
/// # Errors
/// Returns [`SourceError::Malformed`] for DTD/entity declarations or oversized
/// lines.
pub fn parse_nfo(input: &str) -> Result<NfoInfo, SourceError> {
    let lower = input.to_ascii_lowercase();
    if lower.contains("<!doctype") || lower.contains("<!entity") {
        return Err(malformed(
            "nfo",
            0,
            "DTD/entity declarations are not accepted",
        ));
    }
    let mut info = NfoInfo::default();
    for (line_number, raw) in input.lines().enumerate() {
        if raw.chars().count() > MAX_LINE_CHARS {
            return Err(malformed("nfo", line_number, "line too long"));
        }
        let mut matched_tag = false;
        for tag in ["title", "artist", "album", "year"] {
            if let Some(value) = simple_tag(raw, tag) {
                matched_tag = true;
                match tag {
                    "title" | "album" => info.title.get_or_insert(value),
                    "artist" => info.artist.get_or_insert(value),
                    "year" => {
                        if let Some(year) = parse_year(&value) {
                            info.year.get_or_insert(year);
                        }
                        continue;
                    }
                    _ => continue,
                };
            }
        }
        if !matched_tag
            && !raw.contains('<')
            && info.tracks.len() < MAX_CUE_TRACKS
            && let Some(track) = parse_numbered_track_line(raw)
        {
            info.tracks.push(track);
        }
    }
    Ok(info)
}

/// Parse one numbered tracklist line such as `01 - Title` or a DR row ending
/// `01-Title`. The first candidate is preferred; otherwise the last
/// whitespace-delimited numbered segment is used.
fn numbered_track_at_start(candidate: &str) -> Option<TextTrack> {
    let digits: String = candidate.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || digits.len() > 3 {
        return None;
    }
    let rest = &candidate[digits.len()..];
    let first = rest.chars().next()?;
    if !matches!(first, ' ' | '.' | '-' | '_' | ')') {
        return None;
    }
    let title = rest.trim_start_matches([' ', '.', '-', '_', ')']).trim();
    if title.is_empty() {
        return None;
    }
    let number: u16 = digits.parse().ok()?;
    if number == 0 || number > 5_000 {
        return None;
    }
    Some(TextTrack {
        number: Some(number),
        title: Some(title.to_owned()),
    })
}

fn parse_numbered_track_line(line: &str) -> Option<TextTrack> {
    let trimmed = line.trim().trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_LINE_CHARS {
        return None;
    }
    if let Some(track) = numbered_track_at_start(trimmed) {
        return Some(track);
    }
    let mut found = None;
    let chars: Vec<(usize, char)> = trimmed.char_indices().collect();
    for (position, (byte_index, character)) in chars.iter().enumerate() {
        if position == 0 || !character.is_ascii_digit() {
            continue;
        }
        let previous = chars[position - 1].1;
        if !previous.is_whitespace() {
            continue;
        }
        if let Some(track) = numbered_track_at_start(&trimmed[*byte_index..]) {
            found = Some(track);
        }
    }
    found
}

fn simple_tag(line: &str, tag: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = lower.find(&open)?;
    let end = lower[start + open.len()..].find(&close)?;
    let body = &line[start + open.len()..start + open.len() + end];
    if body.contains('<') {
        return None;
    }
    Some(decode_entities(body.trim()))
}

fn decode_entities(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        let tail = &rest[index..];
        let Some(end) = tail.find(';') else {
            out.push_str(tail);
            return out;
        };
        let entity = &tail[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => {
                entity[1..].parse::<u32>().ok().and_then(char::from_u32)
            }
            _ => None,
        };
        match decoded {
            Some(character) => out.push(character),
            None => out.push_str(&tail[..=end]),
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Parse bounded release metadata from an EAC/XLD/EZ-CD rip log.
///
/// Logs are often UTF-16 encoded and localized; this parser only reads
/// language-independent structure (`Artist / Album`, quoted `Artist - "Album"`)
/// and English key/value lines when present. It never fails a release.
#[must_use]
pub fn parse_log_metadata(input: &str) -> TextSidecarMetadata {
    let mut meta = TextSidecarMetadata::default();
    for raw in input.lines() {
        let line = raw.trim().trim_start_matches('\u{feff}').trim();
        if line.is_empty() || line.chars().count() > MAX_LINE_CHARS {
            continue;
        }
        if let Some((key, value)) = line.split_once(':') {
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim().trim_matches('"').trim();
            if value.is_empty() {
                continue;
            }
            match key.as_str() {
                "title" | "album" => {
                    meta.title.get_or_insert_with(|| value.to_owned());
                }
                "performer" | "artist" => {
                    meta.artist.get_or_insert_with(|| value.to_owned());
                }
                "year" | "date" => {
                    if let Some(year) = parse_year(value) {
                        meta.year.get_or_insert(year);
                    }
                }
                _ => {}
            }
            continue;
        }
        if meta.artist.is_some() && meta.title.is_some() {
            continue;
        }
        if !line.contains("://")
            && let Some((left, right)) = line.split_once(" / ")
        {
            let left = left.trim();
            let right = right.trim().trim_matches('"').trim();
            if !left.is_empty()
                && !right.is_empty()
                && left.chars().count() <= 200
                && right.chars().count() <= 300
            {
                meta.artist.get_or_insert_with(|| left.to_owned());
                meta.title
                    .get_or_insert_with(|| strip_trailing_album_marks(right));
                continue;
            }
        }
        if let Some((left, right)) = line.split_once(" - ") {
            let right_trimmed = right.trim();
            if right_trimmed.len() >= 2
                && right_trimmed.starts_with('"')
                && right_trimmed.ends_with('"')
            {
                let left = left.trim();
                let right = right_trimmed.trim_matches('"').trim();
                if !left.is_empty()
                    && !right.is_empty()
                    && left.chars().count() <= 200
                    && right.chars().count() <= 300
                {
                    meta.artist.get_or_insert_with(|| left.to_owned());
                    meta.title
                        .get_or_insert_with(|| strip_trailing_album_marks(right));
                }
            }
        }
    }
    meta
}

fn strip_prefix_ignore_ascii_case<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    value
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
        .then(|| &value[prefix.len()..])
}

/// Parse bounded metadata from DR/quality text logs and auCDtect-style files.
#[must_use]
pub fn parse_text_metadata(input: &str) -> TextSidecarMetadata {
    let mut meta = TextSidecarMetadata::default();
    let quality_log = input.lines().any(|line| {
        let line = line.trim().trim_start_matches('\u{feff}');
        strip_prefix_ignore_ascii_case(line, "Analyzed:").is_some()
            || strip_prefix_ignore_ascii_case(line, "FILE:").is_some()
            || (line.starts_with("DR") && line.contains(" dB "))
    });
    for raw in input.lines() {
        let line = raw.trim().trim_start_matches('\u{feff}').trim();
        if line.is_empty() || line.chars().count() > MAX_LINE_CHARS {
            continue;
        }
        if let Some(value) = strip_prefix_ignore_ascii_case(line, "Analyzed:") {
            let value = value.trim();
            if let Some((left, right)) = value.split_once(" / ") {
                let left = left.trim();
                let right = right.trim();
                if !left.is_empty() && !right.is_empty() {
                    meta.artist.get_or_insert_with(|| left.to_owned());
                    meta.title
                        .get_or_insert_with(|| strip_trailing_album_marks(right));
                }
            }
            continue;
        }
        if let Some(value) = strip_prefix_ignore_ascii_case(line, "FILE:") {
            let name = value.trim().rsplit(['/', '\\']).next().unwrap_or_default();
            let guess = infer_filename(name);
            if let Some(title) = guess.title
                && meta.tracks.len() < MAX_CUE_TRACKS
            {
                meta.tracks.push(TextTrack {
                    number: guess.position,
                    title: Some(title),
                });
            }
            continue;
        }
        if quality_log
            && meta.tracks.len() < MAX_CUE_TRACKS
            && let Some(track) = parse_numbered_track_line(line)
        {
            meta.tracks.push(track);
        }
    }
    meta
}

fn merge_text_release<'a>(
    items: impl Iterator<Item = &'a TextSidecarMetadata>,
) -> TextSidecarMetadata {
    let mut merged = TextSidecarMetadata::default();
    for item in items {
        merged.title = merged.title.or_else(|| item.title.clone());
        merged.artist = merged.artist.or_else(|| item.artist.clone());
        merged.year = merged.year.or(item.year);
    }
    merged
}

/// Parse an M3U/M3U8 order. External URLs and escaping paths are rejected.
///
/// # Errors
/// Returns [`SourceError::Malformed`] for a URL/absolute/escaping entry or too
/// many entries.
pub fn parse_m3u(input: &str) -> Result<M3uPlaylist, SourceError> {
    let mut playlist = M3uPlaylist::default();
    let mut pending_title: Option<String> = None;
    for (line_number, raw) in input.lines().enumerate() {
        if raw.chars().count() > MAX_LINE_CHARS {
            return Err(malformed("m3u", line_number, "line too long"));
        }
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() {
            continue;
        }
        if let Some(info) = line.strip_prefix("#EXTINF:") {
            pending_title = info
                .split_once(',')
                .map(|(_, title)| title.trim().to_owned())
                .filter(|title| !title.is_empty());
            continue;
        }
        if let Some(value) =
            m3u_tag_value(line, "#EXTALB:").or_else(|| m3u_tag_value(line, "#ALBUM:"))
        {
            playlist.title.get_or_insert(value);
            continue;
        }
        if let Some(value) = m3u_tag_value(line, "#PLAYLIST:") {
            playlist.title.get_or_insert(value);
            continue;
        }
        if let Some(value) =
            m3u_tag_value(line, "#EXTART:").or_else(|| m3u_tag_value(line, "#ARTIST:"))
        {
            playlist.artist.get_or_insert(value);
            continue;
        }
        if let Some(value) = m3u_tag_value(line, "#EXTDATE:")
            .or_else(|| m3u_tag_value(line, "#DATE:"))
            .or_else(|| m3u_tag_value(line, "#EXTYEAR:"))
            .or_else(|| m3u_tag_value(line, "#YEAR:"))
            && let Some(year) = parse_year(&value)
        {
            playlist.year.get_or_insert(year);
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        if line.contains("://") || line.starts_with('/') || line.contains('\\') {
            return Err(SourceError::Malformed {
                kind: "m3u",
                detail: format!("line {} is not a relative local path", line_number + 1),
            });
        }
        let normalized = line.trim_start_matches("./");
        if normalized.is_empty()
            || Path::new(normalized)
                .components()
                .any(|component| !matches!(component, Component::Normal(_)))
        {
            return Err(SourceError::Malformed {
                kind: "m3u",
                detail: format!("line {} escapes the release root", line_number + 1),
            });
        }
        if playlist.entries.len() >= MAX_PLAYLIST_ENTRIES {
            return Err(SourceError::Malformed {
                kind: "m3u",
                detail: "too many entries".to_owned(),
            });
        }
        playlist.entries.push(M3uEntry {
            relative_path: normalized.replace('\\', "/"),
            title: pending_title.take(),
        });
    }
    Ok(playlist)
}

/// Read a bounded extended-M3U directive value (`#TAG:value`), case-insensitively.
fn m3u_tag_value(line: &str, prefix: &str) -> Option<String> {
    let trimmed = line.trim();
    let head = trimmed.get(..prefix.len())?;
    if !head.eq_ignore_ascii_case(prefix) {
        return None;
    }
    let value = trimmed.get(prefix.len()..)?.trim().trim_matches('"').trim();
    (!value.is_empty() && value.chars().count() <= MAX_LINE_CHARS).then(|| value.to_owned())
}

/// Merge release metadata and order entries from every playlist sidecar.
fn merge_m3u_playlists(playlists: &[M3uPlaylist]) -> M3uPlaylist {
    let mut merged = M3uPlaylist::default();
    for playlist in playlists {
        merged.title = merged.title.or_else(|| playlist.title.clone());
        merged.artist = merged.artist.or_else(|| playlist.artist.clone());
        merged.year = merged.year.or(playlist.year);
    }
    merged
}

/// Lower-confidence track title cleanup for M3U/plain-text/filename fallbacks.
///
/// A leading `Artist - Title` or trailing `Title - Artist` affix is removed
/// only when the Artist matches known local evidence; otherwise the raw title is
/// kept rather than manufacturing an Artist from punctuation.
fn strip_known_artist_affix(raw: &str, known_artists: &[String]) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let matches_known = |candidate: &str| {
        let candidate = candidate.trim();
        known_artists
            .iter()
            .any(|artist| text_equivalent(artist.trim(), candidate))
            || candidate.split(',').map(str::trim).any(|part| {
                !part.is_empty()
                    && known_artists
                        .iter()
                        .any(|artist| text_equivalent(artist.trim(), part))
            })
    };
    for separator in [" - ", " \u{2013} ", " \u{2014} "] {
        if let Some((left, right)) = trimmed.split_once(separator) {
            let right = right.trim();
            if !right.is_empty() && matches_known(left.trim()) {
                return Some(right.to_owned());
            }
        }
        if let Some((left, right)) = trimmed.rsplit_once(separator) {
            let left = left.trim();
            if !left.is_empty() && matches_known(right.trim()) {
                return Some(left.to_owned());
            }
        }
    }
    Some(trimmed.to_owned())
}

/// Parse an SFV inventory. CRC values are validated as hex but are not used to
/// derive any metadata.
///
/// # Errors
/// Returns [`SourceError::Malformed`] for an invalid CRC/line.
pub fn parse_sfv(input: &str) -> Result<SfvInventory, SourceError> {
    let mut inventory = SfvInventory::default();
    for (line_number, raw) in input.lines().enumerate() {
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if raw.chars().count() > MAX_LINE_CHARS {
            return Err(malformed("sfv", line_number, "line too long"));
        }
        let Some((name, crc)) = line.rsplit_once(char::is_whitespace) else {
            return Err(malformed("sfv", line_number, "missing CRC"));
        };
        let name = name.trim();
        let crc = crc.trim().to_ascii_lowercase();
        if name.is_empty()
            || crc.len() != 8
            || !crc.bytes().all(|byte| byte.is_ascii_hexdigit())
            || name.contains("://")
        {
            return Err(malformed("sfv", line_number, "invalid inventory entry"));
        }
        if inventory.entries.len() >= MAX_SOURCE_FILES {
            return Err(SourceError::TooManyEntries {
                limit: MAX_SOURCE_FILES,
            });
        }
        inventory.entries.push(SfvEntry {
            relative_path: name.replace('\\', "/"),
            crc32: crc,
        });
    }
    Ok(inventory)
}

/// Infer a leading track number and the remaining title from a file stem.
///
/// Only the leading numeric prefix is structural. An `Artist - Title` filename is
/// **not** split: the whole remainder stays one title candidate, so no Artist is
/// manufactured from punctuation.
#[must_use]
pub fn infer_filename(file_name: &str) -> FilenameGuess {
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(file_name)
        .trim();
    let digits: String = stem.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || digits.len() > 3 {
        // Handle `Artist - Album - 01 Title` where the numbered segment is last.
        if let Some((_, tail)) = stem.rsplit_once(" - ")
            && let Some(guess) = leading_numbered_guess(tail)
        {
            return guess;
        }
        return FilenameGuess {
            position: None,
            title: (!stem.is_empty()).then(|| stem.to_owned()),
        };
    }
    let position = digits.parse::<u16>().ok().filter(|value| *value > 0);
    let after_digits = &stem[digits.len()..];
    let rest = if let Some(dotted) = after_digits.strip_prefix(" .") {
        // QOBUZ-style `076 .Artist. Title`.
        let rest = dotted.trim();
        rest.split_once(". ")
            .map_or(rest, |(_, title)| title.trim())
    } else {
        after_digits.trim_start_matches([' ', '-', '.', '_']).trim()
    };
    FilenameGuess {
        position,
        title: (!rest.is_empty()).then(|| rest.to_owned()),
    }
}

fn leading_numbered_guess(candidate: &str) -> Option<FilenameGuess> {
    let candidate = candidate.trim();
    let digits: String = candidate.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || digits.len() > 3 {
        return None;
    }
    let rest = &candidate[digits.len()..];
    if !rest
        .chars()
        .next()
        .is_some_and(|first| matches!(first, ' ' | '.' | '-' | '_'))
    {
        return None;
    }
    let position = digits.parse::<u16>().ok().filter(|value| *value > 0)?;
    let title = rest
        .trim_start_matches([' ', '-', '.', '_'])
        .trim()
        .to_owned();
    (!title.is_empty()).then_some(FilenameGuess {
        position: Some(position),
        title: Some(title),
    })
}

fn choose<T: Clone + PartialEq, const N: usize>(
    field: &'static str,
    candidates: [(&'static str, Option<T>); N],
    conflicts: &mut Vec<&'static str>,
) -> Option<T> {
    let mut chosen: Option<(T, &'static str)> = None;
    for (source, value) in candidates {
        let Some(value) = value else { continue };
        match &chosen {
            None => chosen = Some((value, source)),
            Some((first, _)) if *first != value => {
                conflicts.push(field);
                let _ = source;
            }
            Some(_) => {}
        }
    }
    chosen.map(|(value, _)| value)
}

/// Typographic comparison key: curly quotes/dashes and whitespace differences
/// do not create false metadata conflicts; the first display value is kept.
fn normalized_text_key(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut last_space = false;
    for character in value.trim().chars() {
        let mapped = match character {
            '’' | '‘' | '‚' | '‛' | '`' | '´' => '\'',
            '“' | '”' | '„' | '‟' => '"',
            '–' | '—' | '−' | '‐' | '‑' => '-',
            other => other,
        };
        if mapped.is_whitespace() {
            if !last_space && !out.is_empty() {
                out.push(' ');
                last_space = true;
            }
        } else {
            for lower in mapped.to_lowercase() {
                out.push(lower);
            }
            last_space = false;
        }
    }
    out.trim_end().to_owned()
}

fn text_equivalent(left: &str, right: &str) -> bool {
    normalized_text_key(left) == normalized_text_key(right)
}

fn choose_text<const N: usize>(
    field: &'static str,
    candidates: [(&'static str, Option<String>); N],
    conflicts: &mut Vec<&'static str>,
) -> Option<String> {
    let mut chosen: Option<(String, &'static str)> = None;
    for (source, value) in candidates {
        let Some(value) = value else { continue };
        match &chosen {
            None => chosen = Some((value, source)),
            Some((first, _)) if !text_equivalent(first, &value) => conflicts.push(field),
            Some(_) => {}
        }
    }
    chosen.map(|(value, _)| value)
}

fn choose_performers(
    candidates: Vec<(&'static str, Option<String>)>,
    conflicts: &mut Vec<&'static str>,
) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    for (_, value) in candidates {
        let Some(value) = value else { continue };
        if result.is_empty() {
            result.push(value);
            continue;
        }
        if !result
            .iter()
            .any(|existing| text_equivalent(existing, &value))
        {
            conflicts.push("track_credits");
        }
    }
    result
}

fn tag_artist_parts(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn dominant<T: Ord + Clone>(values: Vec<T>) -> Option<T> {
    let mut counts: BTreeMap<T, usize> = BTreeMap::new();
    for value in values {
        *counts.entry(value).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by(|left, right| left.1.cmp(&right.1).then_with(|| right.0.cmp(&left.0)))
        .map(|(value, _)| value)
}

fn dominant_text(values: Vec<String>) -> Option<String> {
    let mut counts: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for value in values {
        let key = normalized_text_key(&value);
        let entry = counts.entry(key).or_insert((0, value));
        entry.0 += 1;
    }
    counts
        .into_values()
        .max_by(|left, right| left.0.cmp(&right.0).then_with(|| right.1.cmp(&left.1)))
        .map(|(_, value)| value)
}

fn dedup(values: Vec<&'static str>) -> Vec<&'static str> {
    let mut values = values;
    values.sort_unstable();
    values.dedup();
    values
}

fn quoted(input: &str, line_number: usize) -> Result<String, SourceError> {
    let input = input.trim();
    if input.len() < 2 || !input.starts_with('"') {
        return Err(malformed("cue", line_number, "expected a quoted value"));
    }
    let mut out = String::new();
    let mut escaped = false;
    for character in input[1..].chars() {
        if escaped {
            out.push(character);
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == '"' {
            return Ok(out);
        } else {
            out.push(character);
        }
        if out.chars().count() > MAX_LINE_CHARS {
            return Err(malformed("cue", line_number, "quoted value too long"));
        }
    }
    Err(malformed("cue", line_number, "unterminated quote"))
}

fn malformed(kind: &'static str, line_number: usize, detail: &str) -> SourceError {
    SourceError::Malformed {
        kind,
        detail: format!("line {}: {detail}", line_number.saturating_add(1)),
    }
}

fn parse_year(value: &str) -> Option<u16> {
    let head = value
        .trim()
        .split(['-', '/', 'T', ' '])
        .next()
        .unwrap_or_default();
    if head.len() != 4 || !head.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let year: u16 = head.parse().ok()?;
    (1877..=2200).contains(&year).then_some(year)
}

/// A leading four-digit year followed by whitespace (`1973 Album Title`).
///
/// This is low-confidence directory evidence; the rest of the name is returned
/// so display-title parsing can omit the year prefix.
fn parse_leading_year(name: &str) -> Option<(u16, &str)> {
    let bytes = name.as_bytes();
    if bytes.len() < 5 || !bytes[..4].iter().all(u8::is_ascii_digit) {
        return None;
    }
    if bytes[4].is_ascii_digit() || !bytes[4].is_ascii_whitespace() {
        return None;
    }
    let year: u16 = name[..4].parse().ok()?;
    if !(1900..=2030).contains(&year) {
        return None;
    }
    let rest = name[4..].trim_start();
    if rest.is_empty() {
        return None;
    }
    Some((year, rest))
}

/// Parse a release year out of a directory name (ADR-0085).
///
/// The owner's directories carry the year in several shapes:
/// `[2023] Title`, `(2024) Title`, `Title (1998)`, `Title - 1990`,
/// `Title_1995`. Bracketed and parenthesised years win over
/// separator-delimited ones, which win over a bare four-digit token. The value
/// is range checked like any sidecar year, a longer digit run
/// (`Artist [17422]`) is never a year, and a decorated date (`[2023-05-01]`,
/// `(2026.11.13)`) is not year evidence.
fn parse_year_from_name(name: &str) -> Option<u16> {
    let chars: Vec<char> = name.chars().collect();
    let mut best: Option<(u8, u16)> = None;
    let mut i = 0usize;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        if i - start != 4 {
            continue;
        }
        let digits: String = chars[start..i].iter().collect();
        let Ok(year) = digits.parse::<u16>() else {
            continue;
        };
        let prev = start.checked_sub(1).map(|index| chars[index]);
        let prev2 = start.checked_sub(2).map(|index| chars[index]);
        let next = chars.get(i).copied();
        let next2 = chars.get(i + 1).copied();
        let date_like = |separator: Option<char>, digit: Option<char>| {
            matches!(separator, Some('-' | '.' | '/'))
                && digit.is_some_and(|value| value.is_ascii_digit())
        };
        // A decorated date is not year evidence.
        if date_like(next, next2) || date_like(prev, prev2) {
            continue;
        }
        let wrapped = matches!(
            (prev, next),
            (Some('['), Some(']')) | (Some('('), Some(')')) | (Some('{'), Some('}'))
        );
        let opened_group = matches!(prev, Some('[' | '(' | '{'))
            && next.is_some_and(|character| !character.is_ascii_digit())
            && chars[i..]
                .iter()
                .any(|character| matches!(character, ']' | ')' | '}'));
        let closed_after = matches!(next, Some(']' | ')' | '}'));
        let separated = matches!(prev, Some('-' | '\u{2013}' | '\u{2014}' | '_'));
        let whole_name = prev.is_none() && next.is_none();
        let trailing = prev.is_some_and(char::is_whitespace) && next.is_none();
        let leading = prev.is_none() && next.is_some_and(char::is_whitespace);
        let (score, allowed) = if wrapped {
            (3u8, (1877..=2200).contains(&year))
        } else if closed_after || opened_group || separated || whole_name {
            (2, (1877..=2200).contains(&year))
        } else if trailing || leading {
            (1, (1900..=2030).contains(&year))
        } else {
            continue;
        };
        if !allowed {
            continue;
        }
        if best.is_none_or(|(best_score, _)| score > best_score) {
            best = Some((score, year));
        }
    }
    best.map(|(_, year)| year)
}

/// Directory-name year evidence including a space-delimited plausible year
/// followed by format words (for example `Title 2026 FLAC`). The token must be
/// an exact four-digit 1900..=2030 token on its own; decorated dates and
/// out-of-range tokens remain excluded.
fn parse_directory_year(name: &str) -> Option<u16> {
    if let Some(year) = parse_year_from_name(name) {
        return Some(year);
    }
    // Dotted release folders (`QOBUZ...2026.FLAC`) and year ranges
    // (`1956.2026.FLAC`): take the last boundary-delimited plausible year,
    // rejecting full `.YYYY.MM.DD` dates.
    let bytes = name.as_bytes();
    let mut dotted_year: Option<u16> = None;
    let mut index = 0usize;
    while index + 4 <= bytes.len() {
        if bytes[index..index + 4].iter().all(u8::is_ascii_digit)
            && (index == 0 || !bytes[index - 1].is_ascii_digit())
            && (index + 4 == bytes.len() || !bytes[index + 4].is_ascii_digit())
            && let Ok(year) = name[index..index + 4].parse::<u16>()
            && (1900..=2030).contains(&year)
        {
            let prev_boundary =
                index == 0 || matches!(bytes[index - 1], b'.' | b'_' | b' ' | b'[' | b'(' | b'{');
            let next_boundary = index + 4 == bytes.len()
                || matches!(bytes[index + 4], b'.' | b'_' | b' ' | b']' | b')' | b'}');
            let tail = &name[index + 4..];
            let date_like = tail.starts_with('.')
                && tail[1..].split_once('.').is_some_and(|(month, day)| {
                    month.len() <= 2
                        && day.len() >= 2
                        && month.bytes().all(|byte| byte.is_ascii_digit())
                        && day[..2.min(day.len())]
                            .bytes()
                            .all(|byte| byte.is_ascii_digit())
                });
            if prev_boundary && next_boundary && !date_like {
                dotted_year = Some(year);
            }
            index += 4;
        } else {
            index += 1;
        }
    }
    if let Some(year) = dotted_year {
        return Some(year);
    }
    let tokens: Vec<&str> = name.split_whitespace().collect();
    for (index, token) in tokens.iter().enumerate() {
        let Some(next) = tokens.get(index + 1) else {
            continue;
        };
        let next_lower = next.to_ascii_lowercase();
        let format_follows = [
            "flac", "mp3", "wav", "aac", "ogg", "opus", "alac", "web", "cd", "vinyl", "kbps",
            "lossless", "24-", "16-", "24bit", "16bit", "320",
        ]
        .iter()
        .any(|marker| next_lower.contains(marker));
        if format_follows
            && token.len() == 4
            && token.bytes().all(|byte| byte.is_ascii_digit())
            && let Ok(year) = token.parse::<u16>()
            && (1900..=2030).contains(&year)
        {
            return Some(year);
        }
    }
    None
}

/// Year carried by one of the release root's ancestors (ADR-0085).
///
/// Bounded to two levels above the root and never read from the inbound or drop
/// directory names themselves.
fn ancestor_directory_year(root: &std::path::Path) -> Option<u16> {
    const STOP: [&str; 4] = ["complete", "incoming", "inbound", "media"];
    let mut current = root.parent()?;
    for _ in 0..2 {
        let name = current.file_name()?.to_str()?.trim();
        if STOP.contains(&name.to_ascii_lowercase().as_str()) {
            return None;
        }
        if let Some(year) = parse_year_from_name(name) {
            return Some(year);
        }
        current = current.parent()?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use melodee_domain::public_id::PublicId;

    #[test]
    fn cue_parses_album_tracks_dates_and_quoted_escapes() {
        let cue = r#"
REM GENRE "Rock"
REM DATE 1999
PERFORMER "The \"Quoted\" Band"
TITLE "Cue Album"
FILE "01 - One.wav" WAVE
  TRACK 01 AUDIO
    TITLE "Cue One"
    PERFORMER "Guest Singer"
FILE "02 - Two.wav" WAVE
  TRACK 02 AUDIO
    TITLE "Cue Two"
"#;
        let sheet = parse_cue(cue).expect("parse");
        assert_eq!(sheet.title.as_deref(), Some("Cue Album"));
        assert_eq!(sheet.performer.as_deref(), Some("The \"Quoted\" Band"));
        assert_eq!(sheet.year, Some(1999));
        assert_eq!(sheet.tracks.len(), 2);
        assert_eq!(sheet.tracks[0].title.as_deref(), Some("Cue One"));
        assert_eq!(sheet.tracks[0].performer.as_deref(), Some("Guest Singer"));
        assert_eq!(sheet.tracks[1].file.as_deref(), Some("02 - Two.wav"));
        assert!(!sheet.single_file);
    }

    #[test]
    fn cue_rejects_malformed_quotes_and_detects_single_file_sheets() {
        assert!(parse_cue("TITLE \"unterminated").is_err());
        let cue = r#"
TITLE "One File"
FILE "album.flac" WAVE
  TRACK 01 AUDIO
    TITLE "One"
  TRACK 02 AUDIO
    TITLE "Two"
"#;
        let sheet = parse_cue(cue).expect("single-file cue");
        assert!(sheet.single_file, "several TRACKs share one FILE");
    }

    #[test]
    fn nfo_reads_allowlisted_tags_and_rejects_entities() {
        let nfo = r#"
<?xml version="1.0" encoding="UTF-8"?>
<musicvideo>
  <title>Tom &amp; Jerry</title>
  <artist>Artist</artist>
  <album>Album</album>
  <year>2004</year>
  <plot>Ignored</plot>
</musicvideo>
"#;
        let info = parse_nfo(nfo).expect("nfo");
        assert_eq!(info.title.as_deref(), Some("Tom & Jerry"));
        assert_eq!(info.artist.as_deref(), Some("Artist"));
        assert_eq!(info.year, Some(2004));

        let with_title = "<title>Tom &amp; Jerry &#33;</title>";
        assert_eq!(
            parse_nfo(with_title).expect("nfo").title.as_deref(),
            Some("Tom & Jerry !")
        );
        assert!(parse_nfo("<!DOCTYPE x [<!ENTITY y \"z\">]>").is_err());
    }

    #[test]
    fn m3u_accepts_relative_entries_and_rejects_external_or_escaping_paths() {
        let playlist = parse_m3u(
            "#EXTM3U\n#EXTALB:Playlist Album\n#EXTART:Playlist Artist\n#EXTDATE:1999\n\
             #EXTINF:12,First\n./01 One.mp3\n02.mp3\n",
        )
        .expect("m3u");
        assert_eq!(playlist.title.as_deref(), Some("Playlist Album"));
        assert_eq!(playlist.artist.as_deref(), Some("Playlist Artist"));
        assert_eq!(playlist.year, Some(1999));
        assert_eq!(playlist.entries.len(), 2);
        assert_eq!(playlist.entries[0].relative_path, "01 One.mp3");
        assert_eq!(playlist.entries[0].title.as_deref(), Some("First"));

        assert!(parse_m3u("https://example.test/a.mp3").is_err());
        assert!(parse_m3u("/absolute/a.mp3").is_err());
        assert!(parse_m3u("../escape.mp3").is_err());
        // Non-ASCII bytes must never be sliced at a non-char boundary by a
        // short directive prefix (fuzz regression).
        assert!(parse_m3u("PXFi\u{a38e3}").is_ok());
    }

    #[test]
    fn m3u_playlist_fills_missing_track_and_release_metadata() {
        let root = temporary_root("m3u-metadata").join("Kiss - Killers [Flac 16-44.1]");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(
            root.join("01 - I'm A Legend Tonight - KISS.flac"),
            b"fixture",
        )
        .expect("audio");
        std::fs::write(
            root.join("Playlist Flac 16-44.1.m3u"),
            "#EXTM3U\n#EXTINF:233,KISS - I'm A Legend Tonight\n\
             01 - I'm A Legend Tonight - KISS.flac\n",
        )
        .expect("m3u");
        let probe = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source = describe_with_probe(&root, &probe).expect("describe");
        assert!(source.sidecars.m3u);
        assert_eq!(source.main_artist.as_deref(), Some("Kiss"));
        assert_eq!(source.title.as_deref(), Some("Killers"));
        assert_eq!(
            source.tracks[0].title.as_deref(),
            Some("I'm A Legend Tonight"),
            "the known directory Artist prefix is stripped from EXTINF"
        );
        assert_eq!(
            source.tracks[0].position,
            Some(TrackNumber::new(1).expect("1"))
        );
        assert!(source.tracks[0].evidence.contains(&"m3u"));
        let _ = std::fs::remove_dir_all(root.parent().expect("parent"));
    }

    #[test]
    fn sfv_is_inventory_only_and_validates_crc_shape() {
        let inventory = parse_sfv("01 One.mp3 DEADBEEF\n; comment\n").expect("sfv");
        assert_eq!(inventory.entries.len(), 1);
        assert_eq!(inventory.entries[0].crc32, "deadbeef");
        assert!(parse_sfv("01 One.mp3 zzzz").is_err());
        assert!(parse_sfv("missing-crc").is_err());
    }

    #[test]
    fn filename_inference_never_invents_an_artist() {
        let guess = infer_filename("01 - Song Name.mp3");
        assert_eq!(guess.position, Some(1));
        assert_eq!(guess.title.as_deref(), Some("Song Name"));

        let joint = infer_filename("Artist - Title.flac");
        assert_eq!(joint.position, None);
        assert_eq!(joint.title.as_deref(), Some("Artist - Title"));

        let dash = infer_filename("01 - O Sol.flac");
        assert_eq!(dash.position, Some(1));
        assert_eq!(dash.title.as_deref(), Some("O Sol"));
        let dotted = infer_filename("02. Waiting For The Band.mp3");
        assert_eq!(dotted.position, Some(2));
        assert_eq!(dotted.title.as_deref(), Some("Waiting For The Band"));

        assert_eq!(infer_filename("AC-DC.mp3").position, None);
        assert_eq!(infer_filename("12345.mp3").position, None);
    }

    #[test]
    fn describe_merges_sidecars_with_declared_precedence_and_conflicts() {
        let root = std::env::temp_dir().join(format!(
            "melodee-source-unit-{}-{}",
            std::process::id(),
            PublicId::<melodee_domain::kind::StorageVolume>::generate()
        ));
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01 - File One.mp3"), b"not real audio").expect("file");
        std::fs::write(root.join("02 - File Two.mp3"), b"not real audio").expect("file");
        std::fs::write(
            root.join("album.cue"),
            "REM DATE 1999\nPERFORMER \"Cue Artist\"\nTITLE \"Cue Album\"\n\
             FILE \"01 - File One.mp3\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"Cue One\"\n\
             FILE \"02 - File Two.mp3\" WAVE\n  TRACK 02 AUDIO\n    TITLE \"Cue Two\"\n",
        )
        .expect("cue");
        std::fs::write(
            root.join("album.m3u"),
            "#EXTM3U\n#EXTINF:1,Playlist One\n01 - File One.mp3\n02 - File Two.mp3\n",
        )
        .expect("m3u");
        std::fs::write(root.join("album.sfv"), "01 - File One.mp3 DEADBEEF\n").expect("sfv");

        let source = describe(&root).expect("describe");
        assert_eq!(source.title.as_deref(), Some("Cue Album"));
        assert_eq!(source.main_artist.as_deref(), Some("Cue Artist"));
        assert_eq!(source.year, Some(1999));
        assert!(source.sidecars.cue && source.sidecars.m3u && source.sidecars.sfv);
        assert_eq!(source.tracks.len(), 2);
        assert_eq!(source.tracks[0].title.as_deref(), Some("Cue One"));
        assert_eq!(
            source.tracks[0].position,
            Some(TrackNumber::new(1).unwrap())
        );
        assert_eq!(
            source.tracks[0].conflicts.len(),
            0,
            "M3U order/title is a fallback, not a contradiction with CUE: {:?}",
            source.tracks[0]
        );
        assert_eq!(source.tracks[0].performers, vec!["Cue Artist"]);

        let missing = source.to_release_input(
            OperationId::generate(),
            SourceGeneration::first(),
            "unit",
            2026,
            ArtistKind::Group,
            ArtistKind::Group,
        );
        // Both tracks are complete here; the fake audio has no tags, but CUE and
        // filename evidence suffice.
        assert!(missing.is_ok(), "{missing:?}");

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn discovery_probes_each_audio_file_once_and_reuses_tags_for_the_release() {
        let root = std::env::temp_dir().join(format!(
            "melodee-source-probe-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        std::fs::create_dir_all(&root).expect("root");
        for name in [
            "01 - First.mp3",
            "02 - Second.mp3",
            "03 - Third.dsf",
            "04 - Fourth.wv",
        ] {
            std::fs::write(root.join(name), b"fixture").expect("audio fixture");
        }
        let calls = std::cell::Cell::new(0_usize);
        let probe =
            |path: &Path| -> Result<crate::media::tags::EmbeddedTags, crate::media::MediaError> {
                calls.set(calls.get() + 1);
                let stem = path
                    .file_stem()
                    .map_or_else(String::new, |value| value.to_string_lossy().into_owned());
                Ok(crate::media::tags::EmbeddedTags {
                    title: Some(format!("Tagged {stem}")),
                    album: Some("Tagged Album".to_owned()),
                    artist: Some("Tagged Artist".to_owned()),
                    album_artist: Some("Tagged Artist".to_owned()),
                    ..crate::media::tags::EmbeddedTags::default()
                })
            };
        let source = describe_with_probe(&root, &probe).expect("describe");
        assert_eq!(calls.get(), 4, "one probe per eligible source file");
        assert_eq!(source.tracks.len(), 4);
        assert!(
            source
                .tracks
                .iter()
                .any(|track| track.relative_path == "03 - Third.dsf"),
            "DSF is discovered as release audio"
        );
        assert!(
            source
                .tracks
                .iter()
                .any(|track| track.relative_path == "04 - Fourth.wv"),
            "WavPack is discovered as release audio"
        );
        assert_eq!(source.title.as_deref(), Some("Tagged Album"));
        assert_eq!(source.main_artist.as_deref(), Some("Tagged Artist"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn all_accepted_extensions_are_discovered_as_release_audio() {
        let root = temporary_root("source-extensions");
        std::fs::create_dir_all(&root).expect("root");
        for (index, extension) in audio_extensions().iter().enumerate() {
            std::fs::write(
                root.join(format!("{index:02} - Track.{extension}")),
                b"fixture",
            )
            .expect("audio fixture");
        }
        // Discovery lowercases the extension; a real DSDIFF file may arrive with
        // an uppercase spelling.
        std::fs::write(root.join("uppercase.DFF"), b"fixture").expect("uppercase fixture");

        let probe = |_: &Path| Ok(crate::media::tags::EmbeddedTags::default());
        let source = describe_with_probe(&root, &probe).expect("describe");
        assert_eq!(
            source.tracks.len(),
            audio_extensions().len() + 1,
            "every accepted extension plus the uppercase alias is a track"
        );
        for extension in audio_extensions() {
            assert!(
                source.tracks.iter().any(|track| track
                    .relative_path
                    .to_ascii_lowercase()
                    .ends_with(&format!(".{extension}"))),
                "{extension} must be discovered as release audio"
            );
        }
        assert!(
            source
                .tracks
                .iter()
                .any(|track| track.relative_path == "uppercase.DFF"),
            "extension matching is case-insensitive"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn audio_extensions_are_lowercase_sorted_and_unique() {
        let extensions = audio_extensions();
        for extension in extensions {
            assert!(!extension.is_empty(), "an empty extension is not accepted");
            assert_eq!(
                *extension,
                extension.to_ascii_lowercase(),
                "extensions are stored lowercase"
            );
        }
        assert!(
            extensions.windows(2).all(|pair| pair[0] < pair[1]),
            "the shared list must stay sorted and duplicate-free: {extensions:?}"
        );
    }

    fn tagged(year: Option<u16>) -> tags::EmbeddedTags {
        tags::EmbeddedTags {
            title: Some("Tagged Title".to_owned()),
            artist: Some("Tagged Artist".to_owned()),
            album_artist: Some("Tagged Artist".to_owned()),
            album: Some("Tagged Album".to_owned()),
            track_number: Some(1),
            year,
            ..tags::EmbeddedTags::default()
        }
    }

    fn temporary_root(prefix: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "melodee-{prefix}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ))
    }

    #[test]
    fn release_directory_year_prefix_is_a_low_confidence_fallback() {
        let base = temporary_root("dir-year");
        for (name, expected) in [
            ("[2023] Title", Some(2023)),
            ("[2023]", Some(2023)),
            ("[23] Title", None),
            ("[title] Title", None),
            ("[20233] Title", None),
            ("[2023-05-01] Title", None),
            ("2023 Title", Some(2023)),
        ] {
            let root = base.join(name);
            std::fs::create_dir_all(&root).expect("root");
            std::fs::write(root.join("01 - One.mp3"), b"fixture").expect("file");
            let source = describe_with_probe(&root, &|_| Ok(tagged(None))).expect("describe");
            assert_eq!(source.year, expected, "directory name {name:?}");
            assert!(
                !source.conflicts.contains(&"release_year"),
                "a directory year must never create a contradiction: {name:?}"
            );
            let _ = std::fs::remove_dir_all(&root);
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn year_is_read_from_bracketed_separated_and_parent_directory_shapes() {
        // ADR-0085: the owner's folders carry the year in several shapes, and
        // sometimes only in an ancestor. A decorated date is never evidence, and
        // a bare implausible number (a film title, a five-digit id) is not either.
        for (name, expected) in [
            ("(2024) Title", Some(2024)),
            ("Title (1998)", Some(1998)),
            ("Title [2023]", Some(2023)),
            ("Title - 1990", Some(1990)),
            ("Title_1995", Some(1995)),
            ("1984", Some(1984)),
            ("Van Halen - 1984 (1984)", Some(1984)),
            ("[2026.11.13] Release", None),
            ("[2023-05-01] Title", None),
            ("Blade Runner 2049", None),
            ("Artist [17422]", None),
            ("2023 Title", Some(2023)),
            ("No year here", None),
        ] {
            assert_eq!(super::parse_year_from_name(name), expected, "name {name:?}");
        }
        let _ = super::ancestor_directory_year;
    }

    #[test]
    fn a_release_year_can_come_from_an_ancestor_directory() {
        let base = temporary_root("ancestor-year");
        let root = base.join("Some Collection (2004)").join("Disc 01");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01 - One.mp3"), b"fixture").expect("file");
        let source = describe_with_probe(&root, &|_| Ok(tagged(None))).expect("describe");
        assert_eq!(source.year, Some(2004), "year from the ancestor directory");
        assert!(
            !source.conflicts.contains(&"release_year"),
            "an ancestor year is low-confidence evidence, never a conflict"
        );
        let _ = std::fs::remove_dir_all(&base);

        // The inbound and drop directory names are never read as evidence.
        let base = temporary_root("ancestor-stop");
        let root = base.join("complete").join("Album").join("Disc 01");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01 - One.mp3"), b"fixture").expect("file");
        let source = describe_with_probe(&root, &|_| Ok(tagged(None))).expect("describe");
        assert_eq!(source.year, None);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn authoritative_year_wins_over_the_directory_prefix_without_a_conflict() {
        let root = temporary_root("dir-year-precedence").join("[2023] Title");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01 - One.mp3"), b"fixture").expect("file");
        let source = describe_with_probe(&root, &|_| Ok(tagged(Some(1999)))).expect("describe");
        assert_eq!(source.year, Some(1999));
        assert!(
            !source.conflicts.contains(&"release_year"),
            "the low-confidence directory year is not comparable evidence: {:?}",
            source.conflicts
        );
        let _ = std::fs::remove_dir_all(root.parent().expect("parent"));
    }

    #[test]
    fn directory_year_completes_a_source_with_no_other_year_evidence() {
        let root = temporary_root("dir-year-complete").join("[2023] Title");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01 - One.mp3"), b"fixture").expect("file");
        let source = describe_with_probe(&root, &|_| Ok(tagged(None))).expect("describe");
        assert_eq!(source.year, Some(2023));
        let input = source
            .to_release_input(
                OperationId::generate(),
                SourceGeneration::first(),
                "unit",
                2026,
                ArtistKind::Group,
                ArtistKind::Group,
            )
            .expect("the directory year completes the required fields");
        assert_eq!(input.year.year(), 2023);
        let _ = std::fs::remove_dir_all(root.parent().expect("parent"));
    }

    #[test]
    fn a_source_with_no_audio_reports_the_whitelisted_audio_field() {
        let root = temporary_root("no-audio").join("Some Artist - Some Album");
        std::fs::create_dir_all(&root).expect("root");
        // Artwork only. The watcher would not emit such a directory, but a
        // source whose audio disappeared mid-flight must still record a review
        // case: `audio` is whitelisted, while the former `track` pseudo-field
        // was not and made review recording fail silently.
        std::fs::write(root.join("cover.jpg"), b"not real image").expect("file");
        let source = describe(&root).expect("describe");
        assert_eq!(
            source.tracks.len(),
            0,
            "the artwork-only fixture yields no tracks"
        );
        match source.to_release_input(
            OperationId::generate(),
            SourceGeneration::first(),
            "unit",
            2026,
            ArtistKind::Group,
            ArtistKind::Group,
        ) {
            Err(SourceError::Incomplete { missing }) => {
                assert!(missing.contains(&"audio"), "{missing:?}");
                assert!(
                    !missing.contains(&"track"),
                    "the pseudo-field must not reach the review whitelist: {missing:?}"
                );
            }
            other => panic!("expected Incomplete, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(root.parent().expect("parent"));
    }

    #[test]
    fn unusable_tracks_record_their_own_fields_without_a_pseudo_field() {
        let root = temporary_root("no-track-numbers").join("[2020] Some Album");
        std::fs::create_dir_all(&root).expect("root");
        // No track numbers and no CUE: positions cannot be established, so no
        // Track is publishable. The per-track `track_number` entry must carry
        // the failure instead of a non-whitelisted pseudo-field.
        std::fs::write(root.join("song one.mp3"), b"fixture").expect("file");
        std::fs::write(root.join("song two.mp3"), b"fixture").expect("file");
        let source =
            describe_with_probe(&root, &|_| Ok(tags::EmbeddedTags::default())).expect("describe");
        assert_ne!(
            source.tracks.len(),
            0,
            "audio discovery must find both fixture files"
        );
        match source.to_release_input(
            OperationId::generate(),
            SourceGeneration::first(),
            "unit",
            2026,
            ArtistKind::Group,
            ArtistKind::Group,
        ) {
            Err(SourceError::Incomplete { missing }) => {
                assert!(missing.contains(&"track_number"), "{missing:?}");
                assert!(
                    !missing.contains(&"track"),
                    "per-track fields must carry the failure: {missing:?}"
                );
            }
            other => panic!("expected Incomplete, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(root.parent().expect("parent"));
    }

    #[cfg(unix)]
    #[test]
    fn verified_source_rejects_a_replaced_file_and_a_final_symlink() {
        use std::io::Write;
        use std::os::unix::fs::symlink;

        let root = std::env::temp_dir().join(format!(
            "melodee-verified-source-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).expect("temp root");
        let original = root.join("track.mp3");
        {
            let mut file = File::create(&original).expect("create");
            file.write_all(b"original bytes").expect("write");
        }
        let identity =
            FileIdentity::of_metadata(&std::fs::symlink_metadata(&original).expect("metadata"));
        let opened = VerifiedSource::open(&root, &original, Some(identity)).expect("open original");
        assert_eq!(
            std::fs::read(opened.path()).expect("read through handle"),
            b"original bytes"
        );

        // Replace the path with different bytes but the same name.
        std::fs::remove_file(&original).expect("remove");
        {
            let mut file = File::create(&original).expect("recreate");
            file.write_all(b"replacement bytes").expect("write");
        }
        let error = VerifiedSource::open(&root, &original, Some(identity))
            .expect_err("a replaced file must be refused");
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);

        // A symlink planted at the final component is never followed.
        let target = root.join("target.mp3");
        std::fs::write(&target, b"target").expect("target");
        std::fs::remove_file(&original).expect("remove again");
        symlink(&target, &original).expect("symlink");
        let error = VerifiedSource::open(&root, &original, None)
            .expect_err("a final symlink must not be followed");
        assert_ne!(error.kind(), std::io::ErrorKind::NotFound);

        let _ = std::fs::remove_dir_all(root);
    }
    #[cfg(unix)]
    #[test]
    fn verified_source_rejects_an_intermediate_symlinked_directory() {
        use std::os::unix::fs::symlink;

        let root = std::env::temp_dir().join(format!(
            "melodee-verified-nested-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let inside = root.join("Album/Disc 1/Track 01.mp3");
        std::fs::create_dir_all(inside.parent().expect("parent")).expect("inside tree");
        std::fs::write(&inside, b"inside bytes").expect("inside file");
        let identity =
            FileIdentity::of_metadata(&std::fs::symlink_metadata(&inside).expect("metadata"));
        let opened =
            VerifiedSource::open(&root, &inside, Some(identity)).expect("valid nested path");
        assert_eq!(
            std::fs::read(opened.path()).expect("read handle"),
            b"inside bytes"
        );

        // Swap the intermediate directory for a link to a same-shaped tree
        // outside the release root. Neither the identity nor the shape is enough:
        // the no-follow parent walk must reject the traversal itself.
        let outside = std::env::temp_dir().join(format!(
            "melodee-verified-nested-outside-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let outside_file = outside.join("Disc 1/Track 01.mp3");
        std::fs::create_dir_all(outside_file.parent().expect("outside parent"))
            .expect("outside tree");
        std::fs::write(&outside_file, b"outside bytes").expect("outside file");
        let disc = root.join("Album/Disc 1");
        let real_disc = root.join("Album/Disc 1.real");
        std::fs::rename(&disc, &real_disc).expect("move disc");
        symlink(&outside, &disc).expect("plant intermediate symlink");

        let error = VerifiedSource::open(&root, &inside, None)
            .expect_err("intermediate symlink must not be followed");
        assert_ne!(error.kind(), std::io::ErrorKind::NotFound);

        std::fs::remove_file(&disc).expect("remove link");
        std::fs::rename(&real_disc, &disc).expect("restore disc");
        let reopened = VerifiedSource::open(&root, &inside, None).expect("restored path opens");
        assert_eq!(
            std::fs::read(reopened.path()).expect("read restored"),
            b"inside bytes"
        );

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
    }
    #[test]
    fn filename_and_leading_directory_year_complete_missing_tags() {
        let base = temporary_root("filename-metadata");
        let root = base
            .join("Nicky Hopkins (mp3)")
            .join("1973 The Tin Man Was A Dreamer");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01. First Song.mp3"), b"fixture").expect("audio one");
        std::fs::write(root.join("02. Waiting For The Band.mp3"), b"fixture").expect("audio two");
        let probe = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source = describe_with_probe(&root, &probe).expect("describe");
        assert_eq!(source.title.as_deref(), Some("The Tin Man Was A Dreamer"));
        assert_eq!(source.main_artist.as_deref(), Some("Nicky Hopkins"));
        assert_eq!(source.year, Some(1973), "leading directory year");
        assert_eq!(source.tracks.len(), 2);
        assert_eq!(
            source.tracks[0].position,
            Some(TrackNumber::new(1).expect("1"))
        );
        assert_eq!(source.tracks[0].title.as_deref(), Some("First Song"));
        assert_eq!(
            source.tracks[1].position,
            Some(TrackNumber::new(2).expect("2"))
        );
        assert_eq!(
            source.tracks[1].title.as_deref(),
            Some("Waiting For The Band")
        );
        assert!(source.tracks[1].evidence.contains(&"filename"));
        assert_eq!(source.conflicts.len(), 0, "{:?}", source.conflicts);
        let input = source
            .to_release_input(
                OperationId::generate(),
                SourceGeneration::first(),
                "unit",
                2026,
                ArtistKind::Person,
                ArtistKind::Person,
            )
            .expect("filename and leading-year metadata complete the source");
        assert_eq!(input.year.year(), 1973);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn invalid_tag_year_falls_back_to_a_valid_leading_directory_year() {
        let base = temporary_root("invalid-tag-year");
        let root = base
            .join("Nicky Hopkins (mp3)")
            .join("1973 The Tin Man Was A Dreamer");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01 - First Song.flac"), b"fixture").expect("audio");
        let probe = |_: &Path| {
            Ok(tags::EmbeddedTags {
                title: Some("First Song".to_owned()),
                artist: Some("Nicky Hopkins".to_owned()),
                album: Some("The Tin Man Was A Dreamer".to_owned()),
                track_number: Some(1),
                invalid: vec!["year"],
                ..tags::EmbeddedTags::default()
            })
        };
        let source = describe_with_probe(&root, &probe).expect("describe");
        assert_eq!(source.year, Some(1973));
        assert!(
            !source.conflicts.contains(&"release_year"),
            "an unparseable tag date is not a competing year claim: {:?}",
            source.conflicts
        );
        assert_eq!(source.tracks[0].title.as_deref(), Some("First Song"));
        assert!(
            source
                .to_release_input(
                    OperationId::generate(),
                    SourceGeneration::first(),
                    "unit",
                    2026,
                    ArtistKind::Person,
                    ArtistKind::Person,
                )
                .is_ok()
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn single_file_cue_release_is_split_into_track_segments() {
        let root = temporary_root("cue-split").join("ABBA - Gold (Christmas) (1996)");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("ABBA - ABBA Gold Christmas.flac"), b"fixture").expect("flac");
        std::fs::write(
            root.join("ABBA - ABBA Gold Christmas.cue"),
            "PERFORMER \"ABBA\"\nTITLE \"ABBA Gold Christmas\"\n\
             FILE \"ABBA - ABBA Gold Christmas.flac\" WAVE\n\
             \x20 TRACK 01 AUDIO\n    TITLE \"Crazy World\"\n    INDEX 01 00:00:00\n\
             \x20 TRACK 02 AUDIO\n    TITLE \"Summer Night City\"\n    INDEX 00 03:49:50\n    INDEX 01 03:51:00\n\
             \x20 TRACK 03 AUDIO\n    TITLE \"Put On Your White Sombrero\"\n    INDEX 01 08:05:12\n",
        )
        .expect("cue");
        let probe = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source = describe_with_probe(&root, &probe).expect("describe");
        assert_eq!(source.title.as_deref(), Some("ABBA Gold Christmas"));
        assert_eq!(source.main_artist.as_deref(), Some("ABBA"));
        assert_eq!(source.year, Some(1996), "directory year fallback");
        assert_eq!(source.tracks.len(), 3, "one Track per CUE segment");
        assert!(source.sidecars.cue);
        let first = &source.tracks[0];
        let second = &source.tracks[1];
        assert_eq!(first.title.as_deref(), Some("Crazy World"));
        assert_eq!(first.position, Some(TrackNumber::new(1).expect("1")));
        assert_eq!(
            first.segment,
            Some(MediaSegment {
                start_ms: 0,
                end_ms: Some(231_000)
            })
        );
        assert_eq!(
            second.segment,
            Some(MediaSegment {
                start_ms: 231_000,
                end_ms: Some(485_160)
            })
        );
        assert_eq!(
            source.tracks[2].segment.map(|segment| segment.end_ms),
            Some(None)
        );
        assert_eq!(source.tracks[1].path, source.tracks[0].path);
        assert_eq!(
            expected_committed_tracks(&root),
            Some(3),
            "watcher expects one committed Track per CUE track"
        );
        let input = source
            .to_release_input(
                OperationId::generate(),
                SourceGeneration::first(),
                "unit",
                2026,
                ArtistKind::Group,
                ArtistKind::Group,
            )
            .expect("complete CUE source");
        assert_eq!(input.tracks.len(), 3);
        assert!(input.tracks[0].segment.is_some());
        let _ = std::fs::remove_dir_all(root.parent().expect("parent"));
    }

    #[test]
    fn single_file_cue_without_indexes_is_rejected_not_guessed() {
        let root = temporary_root("cue-no-index").join("[1999] Artist - Album");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("album.flac"), b"fixture").expect("flac");
        std::fs::write(
            root.join("album.cue"),
            "PERFORMER \"Artist\"\nTITLE \"Album\"\nFILE \"album.flac\" WAVE\n\
             \x20 TRACK 01 AUDIO\n    TITLE \"One\"\n\
             \x20 TRACK 02 AUDIO\n    TITLE \"Two\"\n",
        )
        .expect("cue");
        let probe = |_: &Path| Ok(tags::EmbeddedTags::default());
        let error = describe_with_probe(&root, &probe).expect_err("missing index");
        assert!(matches!(error, SourceError::Malformed { kind: "cue", .. }));
        let _ = std::fs::remove_dir_all(root.parent().expect("parent"));
    }

    #[test]
    fn json_sidecar_completes_missing_release_and_track_fields() {
        let root = temporary_root("json-sidecar").join("Some Artist - Some Album");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01 - Song One.mp3"), b"fixture").expect("audio");
        std::fs::write(
            root.join("metadata.json"),
            r#"{
                "title": "Json Album",
                "albumArtist": "Json Artist",
                "date": "2001-05-01",
                "tracks": [
                    {"file": "01 - Song One.mp3", "number": "1/1", "title": "Json Song", "artist": "Json Artist"}
                ]
            }"#,
        )
        .expect("json");
        let probe = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source = describe_with_probe(&root, &probe).expect("describe");
        assert!(source.sidecars.json);
        assert_eq!(source.title.as_deref(), Some("Json Album"));
        assert_eq!(source.main_artist.as_deref(), Some("Json Artist"));
        assert_eq!(source.year, Some(2001));
        assert_eq!(source.tracks[0].title.as_deref(), Some("Json Song"));
        assert_eq!(
            source.tracks[0].position,
            Some(TrackNumber::new(1).expect("1"))
        );
        assert!(source.tracks[0].evidence.contains(&"json"));
        assert_eq!(source.conflicts.len(), 0, "{:?}", source.conflicts);

        // Unfamiliar or malformed JSON is ignored rather than failing the source.
        let malformed = parse_json_metadata("{not json");
        assert_eq!(malformed, JsonMetadata::default());
        let _ = std::fs::remove_dir_all(root.parent().expect("parent"));
    }

    #[test]
    fn directory_name_parsing_completes_artist_title_and_year() {
        let meta = parse_directory_metadata(
            "[Blues, Rock] The Sharpeez - Automatic Mode 2026 FLAC (Jamal The Moroccan)",
        );
        assert_eq!(meta.artist.as_deref(), Some("The Sharpeez"));
        assert_eq!(
            meta.title.as_deref(),
            Some("Automatic Mode 2026 FLAC (Jamal The Moroccan)")
        );
        assert_eq!(meta.year, Some(2026));

        let abba = parse_directory_metadata("ABBA - Gold (Christmas) (1996)");
        assert_eq!(abba.artist.as_deref(), Some("ABBA"));
        assert_eq!(abba.title.as_deref(), Some("Gold (Christmas)"));
        assert_eq!(abba.year, Some(1996));

        let restored = parse_directory_metadata("Deep Forest [restored]");
        assert_eq!(restored.artist, None);
        assert_eq!(restored.title.as_deref(), Some("Deep Forest"));

        let base = temporary_root("ancestor-artist");
        let root = base.join("GONE.Fludd \u{2013} \u{412}\u{438}\u{441}\u{43a}\u{43e}\u{433}\u{440}\u{430}\u{444}\u{438}\u{44f}")
            .join("\u{412}\u{44b}\u{43f}\u{443}\u{441}\u{43a} 2025");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01 - One.mp3"), b"fixture").expect("audio");
        let probe = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source = describe_with_probe(&root, &probe).expect("describe");
        assert_eq!(source.main_artist.as_deref(), Some("GONE.Fludd"));
        let _ = std::fs::remove_dir_all(&base);
    }
    #[test]
    fn bracketed_label_brace_and_dotted_year_shapes_are_recognized() {
        for (name, expected) in [
            ("Ed Motta - Toc-Toc (2026, Dwitza)", Some(2026)),
            (
                "Arturo O'Farrill - Cuba- The Conversation Continues (2015, Motema)",
                Some(2015),
            ),
            (
                "Black Cat- The Remixes {A&M Records - PCCY-10144} {1990} [CD]",
                Some(1990),
            ),
            (
                "QOBUZ.VA.Cooking Vinyl.2026.FLAC.[24bit.44.1khz]-EICHBAUM",
                Some(2026),
            ),
            (
                "QOBUZ.VA.Hi-Res Masters _ 1956.2026.FLAC.[24bit.44.1khz]-EICHBAUM",
                Some(2026),
            ),
            ("[2026.11.13] Release", None),
        ] {
            assert_eq!(super::parse_directory_year(name), expected, "name {name:?}");
        }
        let meta = super::parse_directory_metadata("Ed Motta - Toc-Toc (2026, Dwitza)");
        assert_eq!(meta.artist.as_deref(), Some("Ed Motta"));
        assert_eq!(meta.title.as_deref(), Some("Toc-Toc"));
        assert_eq!(meta.year, Some(2026));
    }

    #[test]
    fn directory_title_cleanup_handles_artist_year_album_and_structural_discs() {
        let meta = super::parse_directory_metadata("Egdon Heath - 1996 - Nebula");
        assert_eq!(meta.artist.as_deref(), Some("Egdon Heath"));
        assert_eq!(meta.title.as_deref(), Some("Nebula"));
        assert_eq!(meta.year, Some(1996));
        let meta = super::parse_directory_metadata("2003 - My Baby Don't Tolerate");
        assert_eq!(meta.artist, None);
        assert_eq!(meta.title.as_deref(), Some("My Baby Don't Tolerate"));
        assert_eq!(meta.year, Some(2003));

        let base = temporary_root("structural-disc");
        let root = base
            .join("Arturo O'Farrill - Cuba- The Conversation Continues (2015, Motema)")
            .join("CD1");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01 - First Track.flac"), b"fixture").expect("audio");
        let probe = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source = describe_with_probe(&root, &probe).expect("describe CD1");
        assert_eq!(source.main_artist.as_deref(), Some("Arturo O'Farrill"));
        assert_eq!(
            source.title.as_deref(),
            Some("Cuba- The Conversation Continues")
        );
        assert_eq!(source.year, Some(2015));
        assert_eq!(source.tracks[0].title.as_deref(), Some("First Track"));
        assert_eq!(
            source.tracks[0].disc,
            Some(melodee_domain::membership::DiscNumber::new(1).expect("disc 1"))
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn reversed_nested_directory_and_oklou_m3u_aliases_resolve_metadata() {
        let base = temporary_root("reversed-dir");
        let parent = base.join("Oklou - In Waves (Original Soundtrack) (2026) [FLAC 24-48]");
        let root = parent.join("In Waves (Original Soundtrack) - Oklou");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01 - Oklou - meeting the wave.flac"), b"fixture").expect("audio");
        std::fs::write(
            root.join("In Waves (Original Soundtrack) - Oklou.m3u"),
            "#EXTM3U\n#PLAYLIST:In Waves (Original Soundtrack)\n#ARTIST:Oklou\n\
             #DATE:2026-12-12\n#EXTINF:79,Oklou, Rob - meeting the wave\n\
             01 - Oklou - meeting the wave.flac\n",
        )
        .expect("m3u");
        let probe = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source = describe_with_probe(&root, &probe).expect("describe");
        assert_eq!(
            source.title.as_deref(),
            Some("In Waves (Original Soundtrack)")
        );
        assert_eq!(source.main_artist.as_deref(), Some("Oklou"));
        assert_eq!(source.year, Some(2026));
        assert_eq!(source.tracks[0].title.as_deref(), Some("meeting the wave"));
        assert_eq!(
            source.tracks[0].position,
            Some(TrackNumber::new(1).expect("1"))
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn multiple_m3u_playlists_contribute_titles_and_aliases() {
        let root = temporary_root("multi-m3u").join("Michael Jackson - Dangerous (1987)");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("a.mp3"), b"one").expect("a");
        std::fs::write(root.join("b.mp3"), b"two").expect("b");
        std::fs::write(
            root.join("A.m3u"),
            "#EXTM3U\n#ALBUM:First Playlist\n#ARTIST:Michael Jackson\n#DATE:1987\n\
             #EXTINF:10,Michael Jackson - First Song\na.mp3\n",
        )
        .expect("m3u a");
        std::fs::write(
            root.join("B.m3u"),
            "#EXTM3U\n#EXTINF:11,Michael Jackson - Second Song\nb.mp3\n",
        )
        .expect("m3u b");
        let probe = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source = describe_with_probe(&root, &probe).expect("describe");
        assert_eq!(source.title.as_deref(), Some("First Playlist"));
        assert_eq!(source.main_artist.as_deref(), Some("Michael Jackson"));
        assert_eq!(source.year, Some(1987));
        assert_eq!(source.tracks.len(), 2);
        assert_eq!(source.tracks[0].title.as_deref(), Some("First Song"));
        assert_eq!(source.tracks[1].title.as_deref(), Some("Second Song"));
        let _ = std::fs::remove_dir_all(root.parent().expect("parent"));
    }

    #[test]
    fn plain_text_nfo_tracklist_completes_titles_and_numbers() {
        let root = temporary_root("plain-nfo").join("Kiss - Killers (1982) [Flac 16-44.1]");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01 - Placeholder.flac"), b"fixture").expect("audio");
        std::fs::write(
            root.join("Info (Read).nfo"),
            "Some notes without metadata\n\n01 - I'm A Legend Tonight - KISS\n",
        )
        .expect("nfo");
        let probe = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source = describe_with_probe(&root, &probe).expect("describe");
        assert!(source.sidecars.nfo);
        assert_eq!(source.main_artist.as_deref(), Some("Kiss"));
        assert_eq!(source.title.as_deref(), Some("Killers"));
        assert_eq!(source.year, Some(1982));
        assert_eq!(
            source.tracks[0].title.as_deref(),
            Some("I'm A Legend Tonight")
        );
        assert_eq!(
            source.tracks[0].position,
            Some(TrackNumber::new(1).expect("1"))
        );
        let _ = std::fs::remove_dir_all(root.parent().expect("parent"));
    }

    #[test]
    fn utf16_log_and_quality_text_fill_artist_album_and_tracklist() {
        let base = temporary_root("log-text");
        let root = base.join("ABBA - Gold (Christmas) (1996)");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01 - Crazy World.flac"), b"fixture").expect("audio");
        let log = "Exact Audio Copy V1.6\r\n\r\nABBA / ABBA Gold Christmas\r\n";
        let mut bytes = vec![0xFF, 0xFE];
        for unit in log.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        std::fs::write(root.join("ABBA - ABBA Gold Christmas.log"), bytes).expect("log");
        let probe = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source = describe_with_probe(&root, &probe).expect("describe log");
        assert!(source.sidecars.log);
        assert_eq!(source.main_artist.as_deref(), Some("ABBA"));
        assert_eq!(source.title.as_deref(), Some("ABBA Gold Christmas"));
        assert_eq!(source.year, Some(1996));
        assert_eq!(source.tracks[0].title.as_deref(), Some("Crazy World"));
        let _ = std::fs::remove_dir_all(&base);

        let base = temporary_root("dr-text");
        let root = base.join("Sublime - Robbin’ The Hood (1994) FLAC 88");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("first.flac"), b"fixture").expect("audio one");
        std::fs::write(root.join("second.flac"), b"fixture").expect("audio two");
        std::fs::write(
            root.join("DR10.txt"),
            "Analyzed: Sublime / Robbin’ The Hood (GASD11475)\n\
             DR8 -0.21 dB -9.67 dB 1:02 01-Waiting For Bud\n\
             DR9 -0.16 dB -9.94 dB 1:24 02-Steady B Loop Dub\n",
        )
        .expect("dr");
        let probe = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source = describe_with_probe(&root, &probe).expect("describe text");
        assert!(source.sidecars.txt);
        assert_eq!(source.main_artist.as_deref(), Some("Sublime"));
        assert_eq!(
            source.title.as_deref(),
            Some("Robbin’ The Hood (GASD11475)")
        );
        assert_eq!(source.tracks[0].title.as_deref(), Some("Waiting For Bud"));
        assert_eq!(source.tracks[1].title.as_deref(), Some("Steady B Loop Dub"));
        assert_eq!(
            source.tracks[1].position,
            Some(TrackNumber::new(2).expect("2"))
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn filename_patterns_and_typographic_conflicts_are_normalized() {
        let trailing =
            infer_filename("unconscious observer - midnight static - 01 still awake.flac");
        assert_eq!(trailing.position, Some(1));
        assert_eq!(trailing.title.as_deref(), Some("still awake"));
        let dotted = infer_filename("076 .Lamb. Moonshine.flac");
        assert_eq!(dotted.position, Some(76));
        assert_eq!(dotted.title.as_deref(), Some("Moonshine"));

        let root = temporary_root("typo-conflict").join("Sublime - Robbin' The Hood (1994)");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01 - Waiting For Bud.flac"), b"fixture").expect("audio");
        std::fs::write(
            root.join("album.cue"),
            "REM DATE 1994\nPERFORMER \"Sublime\"\nTITLE \"Robbin' The Hood\"\n\
             FILE \"01 - Waiting For Bud.flac\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"Waiting For Bud\"\n",
        )
        .expect("cue");
        let probe = |_: &Path| {
            Ok(tags::EmbeddedTags {
                title: Some("Waiting For Bud".to_owned()),
                artist: Some("Sublime".to_owned()),
                album_artist: Some("Sublime".to_owned()),
                album: Some("Robbin’ The Hood".to_owned()),
                track_number: Some(1),
                year: Some(1994),
                ..tags::EmbeddedTags::default()
            })
        };
        let source = describe_with_probe(&root, &probe).expect("describe");
        assert!(
            !source.conflicts.contains(&"release_title"),
            "curly vs straight apostrophe must not conflict: {:?}",
            source.conflicts
        );
        assert_eq!(source.title.as_deref(), Some("Robbin' The Hood"));
        assert!(
            source
                .to_release_input(
                    OperationId::generate(),
                    SourceGeneration::first(),
                    "unit",
                    2026,
                    ArtistKind::Group,
                    ArtistKind::Group,
                )
                .is_ok()
        );
        let _ = std::fs::remove_dir_all(root.parent().expect("parent"));
    }

    #[test]
    fn various_artists_markers_and_multi_artist_tags_are_recognized() {
        let root = temporary_root("va-dir")
            .join("QOBUZ.VA.Cooking Vinyl.2026.FLAC.[24bit.44.1khz]-EICHBAUM");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("076 .Lamb. Moonshine.flac"), b"fixture").expect("audio");
        let probe = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source = describe_with_probe(&root, &probe).expect("describe VA");
        assert_eq!(source.main_artist.as_deref(), Some("Various Artists"));
        assert_eq!(source.title.as_deref(), Some("Cooking Vinyl"));
        assert_eq!(source.year, Some(2026));
        assert_eq!(source.tracks[0].title.as_deref(), Some("Moonshine"));
        let input = source
            .to_release_input(
                OperationId::generate(),
                SourceGeneration::first(),
                "unit",
                2026,
                ArtistKind::Group,
                ArtistKind::Group,
            )
            .expect("VA input");
        assert!(matches!(input.main_artist, MainArtistInput::VariousArtists));
        let _ = std::fs::remove_dir_all(root.parent().expect("parent"));

        let root = temporary_root("multi-artist-tag").join("Oklou - In Waves (1999)");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01 - Song.flac"), b"fixture").expect("audio");
        std::fs::write(
            root.join("playlist.m3u"),
            "#EXTM3U\n#ARTIST:Oklou\n#DATE:1999-12-12\n#EXTINF:1,Title\n01 - Song.flac\n",
        )
        .expect("m3u");
        let probe = |_: &Path| {
            Ok(tags::EmbeddedTags {
                title: Some("Song".to_owned()),
                artist: Some("Oklou; Rob".to_owned()),
                track_number: Some(1),
                ..tags::EmbeddedTags::default()
            })
        };
        let source = describe_with_probe(&root, &probe).expect("describe multi artist");
        assert_eq!(source.main_artist.as_deref(), Some("Oklou"));
        assert_eq!(source.tracks[0].performers, vec!["Oklou", "Rob"]);
        assert_eq!(source.year, Some(1999));
        let _ = std::fs::remove_dir_all(root.parent().expect("parent"));
    }
}
