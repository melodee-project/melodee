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
use melodee_metadata::{FieldKey, FieldKind, Location, SourceClass, TrackRef};

use crate::ingest::metadata::cue::{CueSheet, CueSheetParser, CueTrack};
#[cfg(test)]
pub(crate) use crate::ingest::metadata::directory::parse_year_from_name;
use crate::ingest::metadata::directory::{
    DirectoryMetadata, DirectoryNameParser, is_various_marker, parse_directory_year,
};
use crate::ingest::metadata::equivalence::MetadataEquivalence;
use crate::ingest::metadata::filename::FilenameParser;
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
/// Operator metadata override sidecar filename (ADR-0094).
const OVERRIDE_JSON_NAME: &str = "melodee-metadata.json";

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
    /// Release type hint such as Album, Live, Compilation or Soundtrack.
    pub release_type: Option<String>,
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
    /// Leading/embedded track number, when present and valid.
    pub position: Option<u16>,
    /// Vinyl side+track hint (for example `A1`, `D3`, `F4`).
    pub vinyl_position: Option<(char, u16)>,
    /// Bare vinyl side hint (for example `A Title`), promoted only with siblings.
    pub bare_vinyl_side: Option<char>,
    /// Disc number from `CDn`/`D-nn` filename prefixes, when present.
    pub disc: Option<u16>,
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

/// Run-owned staged metadata file. Dropping it removes the file on success,
/// error, retry and cancellation paths in the ingest job.
#[derive(Debug)]
pub struct StagedMetadataDocument {
    path: PathBuf,
    /// Document read back and validated from the staged file.
    pub document: melodee_metadata::MetadataDocumentV2,
}

impl Drop for StagedMetadataDocument {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        if let Some(directory) = self.path.parent() {
            // Succeeds when this was the last run-owned file in the directory.
            let _ = std::fs::remove_dir(directory);
        }
    }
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
    /// Shared normalized resolution consumed by release/Track construction.
    pub metadata_document: melodee_metadata::MetadataDocumentV2,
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

    let cue = select_cue_sheet(sidecars.get("cue").map_or(&[], Vec::as_slice), &audio)?;
    let nfo = sidecars
        .get("nfo")
        .and_then(|paths| paths.first())
        .map(|path| parse_nfo(&read_sidecar(path, "nfo")?))
        .transpose()?;
    let m3us: Vec<M3uPlaylist> = sidecars.get("m3u").map_or_default(|paths| {
        paths
            .iter()
            .filter_map(|path| read_sidecar(path, "m3u").ok())
            .filter_map(|text| parse_m3u(&text).ok())
            .collect()
    });
    let m3u = merge_m3u_playlists(&m3us);
    let sfv = sidecars
        .get("sfv")
        .and_then(|paths| paths.first())
        .map(|path| parse_sfv(&read_sidecar(path, "sfv")?))
        .transpose()?;
    // Operator metadata overrides use a visible `melodee-metadata.json` sidecar
    // written by the inbound action API. It is authoritative for the fields it
    // supplies (ADR-0094) and is excluded from ordinary JSON evidence selection.
    let override_text = sidecars
        .get("json")
        .and_then(|paths| {
            paths.iter().find(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.eq_ignore_ascii_case(OVERRIDE_JSON_NAME))
            })
        })
        .and_then(|path| read_sidecar(path, "json").ok());
    let override_metadata = override_text.as_deref().map(parse_json_metadata);
    let override_claims = override_text.as_deref().map_or_else(Vec::new, |text| {
        crate::ingest::metadata::shared::operator_claims(text, OVERRIDE_JSON_NAME)
    });
    let json = sidecars
        .get("json")
        .and_then(|paths| {
            paths
                .iter()
                .find(|path| {
                    !path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.eq_ignore_ascii_case(OVERRIDE_JSON_NAME))
                })
                .or_else(|| paths.first())
        })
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

    let split_plan = match cue.as_ref() {
        Some(sheet) => plan_cue_image_split(sheet, &audio)?,
        None => None,
    };
    let cue_for_release = if split_plan.is_some() {
        cue.as_ref()
    } else {
        cue.as_ref().filter(|sheet| !sheet.single_file)
    };
    let cue_applicable = if split_plan.is_some() {
        None
    } else {
        cue_for_release
    };
    let mut release_conflicts: Vec<&'static str> = Vec::new();
    let mut tracks: Vec<SourceTrack> =
        Vec::with_capacity(split_plan.as_ref().map_or(audio.len(), Vec::len));
    let mut vinyl_assigned: Vec<Option<(u16, bool, bool)>> = Vec::new();

    if let Some(planned) = split_plan.as_ref() {
        let sheet = cue.as_ref().expect("split plan requires cue");
        for &(audio_index, cue_track, segment) in planned {
            let (path, relative, identity) = &audio[audio_index];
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
                segment: Some(segment),
            });
        }
    } else {
        let mut vinyl_hints: Vec<VinylHint> = Vec::with_capacity(audio.len());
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
                        .is_some_and(|file| cue_file_matches_audio(file, &file_name))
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
                    .any(|existing| artist_equivalent(existing, &part))
                {
                    known_artists.push(part);
                }
            }
            if let Some(artist) = embedded.artist.as_deref() {
                for part in tag_artist_parts(artist) {
                    if !known_artists
                        .iter()
                        .any(|existing| artist_equivalent(existing, &part))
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

            let has_stronger_title = cue_track.and_then(|t| t.title.as_ref()).is_some()
                || json_track.and_then(|t| t.title.as_ref()).is_some()
                || embedded.title.is_some()
                || m3u_title.is_some()
                || fallback_title.is_some();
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
                .or(guess.disc)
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
                            .all(|value| tag_parts.iter().any(|tag| artist_equivalent(value, tag)))
                        && tag_parts.iter().all(|tag| {
                            performers.iter().any(|value| artist_equivalent(value, tag))
                        });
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
            let title_from_filename_only = !has_stronger_title && title.is_some();
            vinyl_hints.push(VinylHint {
                embedded: embedded.vinyl_position,
                filename: guess.vinyl_position,
                bare_side: guess.bare_vinyl_side,
                title_from_filename_only,
            });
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
        vinyl_assigned = assign_vinyl_track_positions(&mut tracks, &vinyl_hints);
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
    // tags; only a unanimous Artist can be promoted. On a single-file CUE
    // image, the container's single embedded ARTIST tag cannot represent every
    // split track and must not override or conflict with the CUE sheet PERFORMER.
    if split_plan.is_none() && main_artist_claims.is_empty() && !track_artists.is_empty() {
        let first = track_artists[0].clone();
        if track_artists
            .iter()
            .all(|artist| artist_equivalent(artist, &first))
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

    let mut title = choose_text(
        "release_title",
        [
            ("cue", cue_for_release.and_then(|sheet| sheet.title.clone())),
            ("json", json.as_ref().and_then(|meta| meta.title.clone())),
            ("nfo", nfo.as_ref().and_then(|info| info.title.clone())),
            ("tags", dominant_text(album_claims.clone())),
        ],
        &mut release_conflicts,
    )
    .or_else(|| m3u.title.clone())
    .or_else(|| log_meta.title.clone())
    .or_else(|| text_meta.title.clone())
    .or(directory_title.clone());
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
            ("tags", dominant_text(main_artist_claims.clone())),
        ],
        &mut release_conflicts,
    )
    .or_else(|| m3u.artist.clone())
    .or_else(|| log_meta.artist.clone())
    .or_else(|| text_meta.artist.clone())
    .or(directory_artist.clone());
    let (mut main_artist, mut various_artists) = match main_artist {
        Some(value) if is_various_marker(&value) => (Some("Various Artists".to_owned()), true),
        other => (other, false),
    };
    // When no album-level main Artist was supplied anywhere (tags, sidecars, or
    // directory name) and the tracks carry multiple distinct Artists, infer a
    // Various Artists compilation rather than failing as source.incomplete.
    if main_artist.is_none()
        && !release_conflicts.contains(&"main_artist")
        && track_artists.len() >= 2
    {
        let first = &track_artists[0];
        if track_artists
            .iter()
            .skip(1)
            .any(|artist| !artist_equivalent(artist, first))
        {
            main_artist = Some("Various Artists".to_owned());
            various_artists = true;
        }
    }
    let mut year = choose(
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

    // Apply operator-supplied metadata overrides last: the explicit human
    // decision wins over conflicting CUE/tag evidence for the supplied fields.
    if let Some(override_meta) = override_metadata {
        if let Some(value) = override_meta
            .title
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            title = Some(value.to_owned());
            release_conflicts.retain(|field| *field != "release_title");
        }
        if let Some(value) = override_meta
            .main_artist
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            if is_various_marker(value) {
                main_artist = Some("Various Artists".to_owned());
                various_artists = true;
            } else {
                main_artist = Some(value.to_owned());
                various_artists = false;
            }
            release_conflicts.retain(|field| *field != "main_artist");
        }
        if let Some(value) = override_meta.year
            && ReleaseYear::year_only(value, 2200).is_ok()
        {
            year = Some(value);
            release_conflicts.retain(|field| *field != "release_year");
        }
        for override_track in &override_meta.tracks {
            let target_index = override_track
                .file
                .as_deref()
                .and_then(|wanted| {
                    tracks.iter().position(|track| {
                        track.relative_path.eq_ignore_ascii_case(wanted)
                            || track
                                .path
                                .file_name()
                                .and_then(|name| name.to_str())
                                .is_some_and(|name| name.eq_ignore_ascii_case(wanted))
                    })
                })
                .or_else(|| {
                    override_track.number.and_then(|number| {
                        tracks
                            .iter()
                            .position(|track| track.position.is_some_and(|pos| pos.get() == number))
                    })
                });
            let Some(track) = target_index.and_then(|index| tracks.get_mut(index)) else {
                continue;
            };
            if let Some(value) = override_track
                .title
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                track.title = Some(value.to_owned());
                track.conflicts.retain(|field| *field != "track_title");
            }
            if let Some(number) = override_track.number
                && let Ok(position) = TrackNumber::new(number)
            {
                track.position = Some(position);
                track.conflicts.retain(|field| *field != "track_number");
            }
            if let Some(disc) = override_track.disc
                && let Ok(disc) = DiscNumber::new(disc)
            {
                track.disc = Some(disc);
                track.conflicts.retain(|field| *field != "disc_number");
            }
            if let Some(performer) = override_track
                .performer
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                track.performers = vec![performer.to_owned()];
                track.conflicts.retain(|field| *field != "track_credits");
            }
        }
    }

    let mut shared_claims: Vec<melodee_metadata::Claim> = Vec::new();
    let mut shared_sources: Vec<crate::ingest::metadata::shared::SharedSource> = Vec::new();
    let mut add_source = |id: &str, parser: &str| {
        if !shared_sources.iter().any(|source| source.id == id) {
            shared_sources.push(crate::ingest::metadata::shared::SharedSource {
                id: id.to_owned(),
                parser: parser.to_owned(),
            });
        }
    };
    add_source("cue", "cue");
    add_source("json", "json");
    add_source("nfo", "nfo");
    add_source("playlist", "playlist.m3u");
    add_source("log", "rip-log");
    add_source("quality", "quality.text");
    add_source("tags", "tag");
    add_source("filename", "filename");
    add_source(".", "directory");
    add_source("ancestor", "ancestor");
    add_source(OVERRIDE_JSON_NAME, "json");

    // Release evidence: the same source order as the established API merge is
    // represented as typed claims and decided by the shared resolver.
    if let Some(sheet) = cue_for_release {
        add_release_text_claim(
            &mut shared_claims,
            FieldKind::ReleaseTitle,
            sheet.title.as_deref(),
            SourceClass::Cue,
            "cue",
        );
        add_release_text_claim(
            &mut shared_claims,
            FieldKind::ReleaseArtist,
            sheet.performer.as_deref(),
            SourceClass::Cue,
            "cue",
        );
        add_release_year_claim(&mut shared_claims, sheet.year, SourceClass::Cue, "cue");
    }
    if let Some(meta) = &json {
        add_release_text_claim(
            &mut shared_claims,
            FieldKind::ReleaseTitle,
            meta.title.as_deref(),
            SourceClass::Json,
            "json",
        );
        add_release_text_claim(
            &mut shared_claims,
            FieldKind::ReleaseArtist,
            meta.main_artist.as_deref(),
            SourceClass::Json,
            "json",
        );
        add_release_year_claim(&mut shared_claims, meta.year, SourceClass::Json, "json");
    }
    if let Some(info) = &nfo {
        add_release_text_claim(
            &mut shared_claims,
            FieldKind::ReleaseTitle,
            info.title.as_deref(),
            SourceClass::Nfo,
            "nfo",
        );
        add_release_text_claim(
            &mut shared_claims,
            FieldKind::ReleaseArtist,
            info.artist.as_deref(),
            SourceClass::Nfo,
            "nfo",
        );
        add_release_year_claim(&mut shared_claims, info.year, SourceClass::Nfo, "nfo");
    }
    add_release_text_claim(
        &mut shared_claims,
        FieldKind::ReleaseTitle,
        dominant_text(album_claims.clone()).as_deref(),
        SourceClass::EmbeddedTag,
        "tags",
    );
    add_release_text_claim(
        &mut shared_claims,
        FieldKind::ReleaseArtist,
        dominant_text(main_artist_claims.clone()).as_deref(),
        SourceClass::EmbeddedTag,
        "tags",
    );
    add_release_year_claim(
        &mut shared_claims,
        dominant(year_claims.clone()),
        SourceClass::EmbeddedTag,
        "tags",
    );
    if let Some(value) = m3u.title.as_deref() {
        add_release_text_claim(
            &mut shared_claims,
            FieldKind::ReleaseTitle,
            Some(value),
            SourceClass::Playlist,
            "playlist",
        );
    }
    if let Some(value) = m3u.artist.as_deref() {
        add_release_text_claim(
            &mut shared_claims,
            FieldKind::ReleaseArtist,
            Some(value),
            SourceClass::Playlist,
            "playlist",
        );
    }
    add_release_year_claim(
        &mut shared_claims,
        m3u.year,
        SourceClass::Playlist,
        "playlist",
    );
    {
        let meta = &log_meta;
        add_release_text_claim(
            &mut shared_claims,
            FieldKind::ReleaseTitle,
            meta.title.as_deref(),
            SourceClass::RipLog,
            "log",
        );
        add_release_text_claim(
            &mut shared_claims,
            FieldKind::ReleaseArtist,
            meta.artist.as_deref(),
            SourceClass::RipLog,
            "log",
        );
        add_release_year_claim(&mut shared_claims, meta.year, SourceClass::RipLog, "log");
    }
    {
        let meta = &text_meta;
        add_release_text_claim(
            &mut shared_claims,
            FieldKind::ReleaseTitle,
            meta.title.as_deref(),
            SourceClass::QualityText,
            "quality",
        );
        add_release_text_claim(
            &mut shared_claims,
            FieldKind::ReleaseArtist,
            meta.artist.as_deref(),
            SourceClass::QualityText,
            "quality",
        );
        add_release_year_claim(
            &mut shared_claims,
            meta.year,
            SourceClass::QualityText,
            "quality",
        );
    }
    add_release_text_claim(
        &mut shared_claims,
        FieldKind::ReleaseTitle,
        directory_title.as_deref(),
        SourceClass::Directory,
        ".",
    );
    add_release_text_claim(
        &mut shared_claims,
        FieldKind::ReleaseArtist,
        directory_artist.as_deref(),
        SourceClass::Directory,
        ".",
    );
    add_release_year_claim(
        &mut shared_claims,
        directory_year,
        SourceClass::Directory,
        ".",
    );
    add_release_text_claim(
        &mut shared_claims,
        FieldKind::ReleaseArtist,
        ancestor_artist.as_deref(),
        SourceClass::Ancestor,
        "ancestor",
    );
    add_release_year_claim(
        &mut shared_claims,
        ancestor_year,
        SourceClass::Ancestor,
        "ancestor",
    );

    // Track evidence is bound to the already verified audio/material identity
    // (relative path and CUE segment). The shared resolver decides the values,
    // not the file split or source identity.
    for (index, track) in tracks.iter().enumerate() {
        let segment = if track.segment.is_some() {
            u16::try_from(
                tracks[..=index]
                    .iter()
                    .filter(|candidate| candidate.relative_path == track.relative_path)
                    .count(),
            )
            .ok()
        } else {
            None
        };
        let reference = melodee_metadata::TrackRef {
            disc: track.disc.map(DiscNumber::get),
            number: track.position.map(TrackNumber::get),
            file: Some(track.relative_path.clone()),
            segment,
        };
        if let Some(sheet) = cue.as_ref()
            && let Some(cue_track) = cue_track_for_track(sheet, track, index, split_plan.is_some())
        {
            add_track_text_claim(
                &mut shared_claims,
                &reference,
                FieldKind::TrackTitle,
                cue_track.title.as_deref(),
                SourceClass::Cue,
                "cue",
            );
            add_track_text_claim(
                &mut shared_claims,
                &reference,
                FieldKind::TrackArtist,
                cue_track.performer.as_deref(),
                SourceClass::Cue,
                "cue",
            );
            add_track_number_claim(
                &mut shared_claims,
                &reference,
                Some(cue_track.number),
                SourceClass::Cue,
                "cue",
            );
        }
        if let Some(meta) = &json
            && let Some(json_track) = json_track_for_track(meta, track)
        {
            add_track_text_claim(
                &mut shared_claims,
                &reference,
                FieldKind::TrackTitle,
                json_track.title.as_deref(),
                SourceClass::Json,
                "json",
            );
            add_track_text_claim(
                &mut shared_claims,
                &reference,
                FieldKind::TrackArtist,
                json_track.performer.as_deref(),
                SourceClass::Json,
                "json",
            );
            add_track_number_claim(
                &mut shared_claims,
                &reference,
                json_track.number,
                SourceClass::Json,
                "json",
            );
            add_track_disc_claim(
                &mut shared_claims,
                &reference,
                json_track.disc,
                SourceClass::Json,
                "json",
            );
        }
        for playlist in &m3us {
            for (entry_index, entry) in playlist.entries.iter().enumerate() {
                if path_matches(&entry.relative_path, &track.relative_path) {
                    let title = strip_affix_for_known_artist(
                        entry.title.as_deref(),
                        main_artist.as_deref(),
                    );
                    add_track_text_claim(
                        &mut shared_claims,
                        &reference,
                        FieldKind::TrackTitle,
                        title.as_deref(),
                        SourceClass::Playlist,
                        "playlist",
                    );
                    add_track_number_claim(
                        &mut shared_claims,
                        &reference,
                        u16::try_from(entry_index + 1).ok(),
                        SourceClass::Playlist,
                        "playlist",
                    );
                }
            }
        }
        if let Some(position) = track.position {
            let number = position.get();
            for meta in &logs {
                if let Some(found) = meta
                    .tracks
                    .iter()
                    .find(|entry| entry.number == Some(number))
                    .or_else(|| {
                        meta.tracks
                            .get(index)
                            .filter(|entry| entry.number.is_none())
                    })
                {
                    add_track_text_claim(
                        &mut shared_claims,
                        &reference,
                        FieldKind::TrackTitle,
                        strip_affix_for_known_artist(
                            found.title.as_deref(),
                            main_artist.as_deref(),
                        )
                        .as_deref(),
                        SourceClass::RipLog,
                        "log",
                    );
                }
            }
            for meta in &text_metas {
                if let Some(found) = meta
                    .tracks
                    .iter()
                    .find(|entry| entry.number == Some(number))
                    .or_else(|| {
                        meta.tracks
                            .get(index)
                            .filter(|entry| entry.number.is_none())
                    })
                {
                    add_track_text_claim(
                        &mut shared_claims,
                        &reference,
                        FieldKind::TrackTitle,
                        strip_affix_for_known_artist(
                            found.title.as_deref(),
                            main_artist.as_deref(),
                        )
                        .as_deref(),
                        SourceClass::QualityText,
                        "quality",
                    );
                }
            }
            if let Some(info) = &nfo
                && let Some(found) = info
                    .tracks
                    .iter()
                    .find(|entry| entry.number == Some(number))
                    .or_else(|| {
                        info.tracks
                            .get(index)
                            .filter(|entry| entry.number.is_none())
                    })
            {
                let mut known_artists = track.performers.clone();
                if let Some(main) = main_artist.as_deref() {
                    known_artists.push(main.to_owned());
                }
                add_track_text_claim(
                    &mut shared_claims,
                    &reference,
                    FieldKind::TrackTitle,
                    strip_affix_for_known_artists(found.title.as_deref(), &known_artists)
                        .as_deref(),
                    SourceClass::Nfo,
                    "nfo",
                );
            }
        }
        if track.segment.is_none()
            && let Some(idx) = audio
                .iter()
                .position(|(_, relative, _)| relative == &track.relative_path)
            && let Some(embedded) = embedded_tags.get(idx)
        {
            add_track_text_claim(
                &mut shared_claims,
                &reference,
                FieldKind::TrackTitle,
                embedded.title.as_deref(),
                SourceClass::EmbeddedTag,
                "tags",
            );
            add_track_text_claim(
                &mut shared_claims,
                &reference,
                FieldKind::TrackArtist,
                embedded.artist.as_deref(),
                SourceClass::EmbeddedTag,
                "tags",
            );
            add_track_number_claim(
                &mut shared_claims,
                &reference,
                embedded.track_number,
                SourceClass::EmbeddedTag,
                "tags",
            );
            add_track_disc_claim(
                &mut shared_claims,
                &reference,
                embedded.disc_number,
                SourceClass::EmbeddedTag,
                "tags",
            );
        }
        let file_name = Path::new(&track.relative_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        let guess = infer_filename(file_name);
        let vinyl_entry = vinyl_assigned.get(index).copied().flatten();
        let filename_title = if vinyl_entry.is_some_and(|(_, _, was_bare)| was_bare) {
            track.title.as_deref()
        } else {
            guess.title.as_deref()
        };
        add_track_text_claim(
            &mut shared_claims,
            &reference,
            FieldKind::TrackTitle,
            filename_title,
            SourceClass::Filename,
            "filename",
        );
        if let Some((seq, from_tag, _)) = vinyl_entry {
            add_track_number_claim(
                &mut shared_claims,
                &reference,
                Some(seq),
                if from_tag {
                    SourceClass::EmbeddedTag
                } else {
                    SourceClass::Filename
                },
                if from_tag { "tags" } else { "filename" },
            );
        } else {
            add_track_number_claim(
                &mut shared_claims,
                &reference,
                guess.position,
                SourceClass::Filename,
                "filename",
            );
        }
        add_track_disc_claim(
            &mut shared_claims,
            &reference,
            guess.disc,
            SourceClass::Filename,
            "filename",
        );
        add_track_disc_claim(
            &mut shared_claims,
            &reference,
            path_disc,
            SourceClass::Directory,
            ".",
        );
    }
    if various_artists
        && !shared_claims
            .iter()
            .any(|claim| matches!(claim.key, FieldKey::Release(FieldKind::ReleaseArtist)))
    {
        add_release_text_claim(
            &mut shared_claims,
            FieldKind::ReleaseArtist,
            Some("Various Artists"),
            SourceClass::EmbeddedTag,
            "tags",
        );
    }
    shared_claims.extend(override_claims.iter().cloned());
    let shared_input = melodee_metadata::ResolutionInput {
        claims: shared_claims,
        sources: shared_sources
            .iter()
            .map(|source| melodee_metadata::SourceInfo {
                id: source.id.clone(),
                path: source.id.clone(),
                parser: source.parser.clone(),
                application: None,
                version: None,
            })
            .collect(),
        audio_files: audio
            .iter()
            .map(|(_, relative, _)| relative.clone())
            .collect(),
    };
    let shared_resolution = melodee_metadata::resolve(shared_input);
    apply_shared_resolution(
        &mut title,
        &mut main_artist,
        &mut year,
        &mut tracks,
        &mut release_conflicts,
        &shared_resolution,
    );
    let metadata_document = shared_resolution.document.clone();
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
        metadata_document,
    })
}

fn classification_confidence(class: SourceClass) -> melodee_metadata::Confidence {
    match class {
        SourceClass::Operator | SourceClass::Cue => melodee_metadata::Confidence::High,
        SourceClass::Json | SourceClass::Nfo | SourceClass::EmbeddedTag | SourceClass::RipLog => {
            melodee_metadata::Confidence::Medium
        }
        _ => melodee_metadata::Confidence::Low,
    }
}

fn add_release_text_claim(
    claims: &mut Vec<melodee_metadata::Claim>,
    field: FieldKind,
    value: Option<&str>,
    class: SourceClass,
    source_id: &str,
) {
    if let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) {
        claims.push(
            melodee_metadata::Claim::text(
                FieldKey::Release(field),
                value,
                class,
                source_id,
                Location::File,
            )
            .with_confidence(classification_confidence(class)),
        );
    }
}

fn add_release_year_claim(
    claims: &mut Vec<melodee_metadata::Claim>,
    value: Option<u16>,
    class: SourceClass,
    source_id: &str,
) {
    if let Some(value) = value {
        claims.push(
            melodee_metadata::Claim::year(
                FieldKey::Release(FieldKind::ReleaseYear),
                value,
                class,
                source_id,
                Location::File,
            )
            .with_confidence(classification_confidence(class)),
        );
    }
}

fn add_track_text_claim(
    claims: &mut Vec<melodee_metadata::Claim>,
    reference: &TrackRef,
    field: FieldKind,
    value: Option<&str>,
    class: SourceClass,
    source_id: &str,
) {
    if let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) {
        claims.push(
            melodee_metadata::Claim::text(
                FieldKey::Track {
                    track: reference.clone(),
                    field,
                },
                value,
                class,
                source_id,
                Location::File,
            )
            .with_confidence(classification_confidence(class)),
        );
    }
}

fn add_track_number_claim(
    claims: &mut Vec<melodee_metadata::Claim>,
    reference: &TrackRef,
    value: Option<u16>,
    class: SourceClass,
    source_id: &str,
) {
    if let Some(value) = value.filter(|value| (1..=5_000).contains(value)) {
        claims.push(
            melodee_metadata::Claim::numeric(
                FieldKey::Track {
                    track: reference.clone(),
                    field: FieldKind::TrackNumber,
                },
                u32::from(value),
                class,
                source_id,
                Location::File,
            )
            .with_confidence(classification_confidence(class)),
        );
    }
}

fn add_track_disc_claim(
    claims: &mut Vec<melodee_metadata::Claim>,
    reference: &TrackRef,
    value: Option<u16>,
    class: SourceClass,
    source_id: &str,
) {
    if let Some(value) = value.filter(|value| (1..=1_000).contains(value)) {
        claims.push(
            melodee_metadata::Claim::numeric(
                FieldKey::Track {
                    track: reference.clone(),
                    field: FieldKind::TrackDisc,
                },
                u32::from(value),
                class,
                source_id,
                Location::File,
            )
            .with_confidence(classification_confidence(class)),
        );
    }
}

fn strip_affix_for_known_artist(raw: Option<&str>, main_artist: Option<&str>) -> Option<String> {
    let raw = raw?;
    let known: Vec<String> = main_artist.map_or_else(Vec::new, |value| vec![value.to_owned()]);
    strip_known_artist_affix(raw, &known)
}

fn strip_affix_for_known_artists(raw: Option<&str>, known: &[String]) -> Option<String> {
    let raw = raw?;
    strip_known_artist_affix(raw, known)
}

fn path_matches(left: &str, right: &str) -> bool {
    if left.eq_ignore_ascii_case(right) {
        return true;
    }
    let left_name = left.rsplit('/').next().unwrap_or(left);
    let right_name = right.rsplit('/').next().unwrap_or(right);
    left_name.eq_ignore_ascii_case(right_name)
}

fn cue_track_for_track<'a>(
    sheet: &'a CueSheet,
    track: &SourceTrack,
    index: usize,
    single_file: bool,
) -> Option<&'a crate::ingest::metadata::cue::CueTrack> {
    if single_file {
        return sheet.tracks.get(index);
    }
    let position = track.position.map(TrackNumber::get);
    if sheet
        .tracks
        .iter()
        .all(|candidate| candidate.file.is_none())
    {
        return sheet.tracks.get(index);
    }
    let basename = track
        .relative_path
        .rsplit('/')
        .next()
        .unwrap_or(&track.relative_path);
    let mut candidates = sheet.tracks.iter().filter(|candidate| {
        candidate
            .file
            .as_deref()
            .is_some_and(|file| cue_file_matches_audio(file, basename))
    });
    let first = candidates.next()?;
    if candidates.next().is_some() {
        sheet.tracks.iter().find(|candidate| {
            candidate
                .file
                .as_deref()
                .is_some_and(|file| cue_file_matches_audio(file, basename))
                && Some(candidate.number) == position
        })
    } else {
        Some(first)
    }
}

fn json_track_for_track<'a>(meta: &'a JsonMetadata, track: &SourceTrack) -> Option<&'a JsonTrack> {
    let basename = track
        .relative_path
        .rsplit('/')
        .next()
        .unwrap_or(&track.relative_path);
    let position = track.position.map(TrackNumber::get);
    meta.tracks
        .iter()
        .find(|candidate| {
            candidate
                .file
                .as_deref()
                .is_some_and(|file| path_matches(file, basename))
                && candidate.number == position
        })
        .or_else(|| {
            meta.tracks.iter().find(|candidate| {
                candidate
                    .file
                    .as_deref()
                    .is_some_and(|file| path_matches(file, basename))
            })
        })
        .or_else(|| {
            let matches: Vec<_> = meta
                .tracks
                .iter()
                .filter(|candidate| candidate.number == position)
                .collect();
            (matches.len() == 1).then(|| matches[0])
        })
}

fn apply_shared_resolution(
    title: &mut Option<String>,
    artist: &mut Option<String>,
    year: &mut Option<u16>,
    tracks: &mut [SourceTrack],
    conflicts: &mut Vec<&'static str>,
    resolution: &melodee_metadata::Resolution,
) {
    title.clone_from(&resolution.document.release.title);
    if resolution.document.release.artist.is_some() {
        artist.clone_from(&resolution.document.release.artist);
    }
    *year = resolution.document.release.year;
    conflicts.retain(|name| !matches!(*name, "release_title" | "main_artist" | "release_year"));
    for conflict in &resolution.document.conflicts {
        if conflict.target != "release" || conflict.resolution != "unresolved" {
            continue;
        }
        let name = match conflict.field.as_str() {
            "title" => "release_title",
            "artist" => "main_artist",
            "year" => "release_year",
            _ => continue,
        };
        if !conflicts.contains(&name) {
            conflicts.push(name);
        }
    }
    let segment_ordinals: Vec<Option<u16>> = tracks
        .iter()
        .enumerate()
        .map(|(index, track)| {
            track
                .segment
                .is_some()
                .then(|| {
                    u16::try_from(
                        tracks[..=index]
                            .iter()
                            .filter(|candidate| candidate.relative_path == track.relative_path)
                            .count(),
                    )
                    .ok()
                })
                .flatten()
        })
        .collect();
    for (index, track) in tracks.iter_mut().enumerate() {
        let segment = segment_ordinals[index];
        let reference = TrackRef {
            disc: track.disc.map(DiscNumber::get),
            number: track.position.map(TrackNumber::get),
            file: Some(track.relative_path.clone()),
            segment,
        };
        track
            .conflicts
            .retain(|name| !matches!(*name, "track_title" | "track_number" | "disc_number"));
        for conflict in &resolution.document.conflicts {
            if conflict.target != reference.key() || conflict.resolution != "unresolved" {
                continue;
            }
            let name = match conflict.field.as_str() {
                "title" => "track_title",
                "number" => "track_number",
                "disc" => "disc_number",
                _ => continue,
            };
            if !track.conflicts.contains(&name) {
                track.conflicts.push(name);
            }
        }
        let Some(document_track) = resolution.document.tracks.iter().find(|candidate| {
            candidate
                .file
                .as_deref()
                .is_some_and(|file| file.eq_ignore_ascii_case(&track.relative_path))
                && candidate.segment == segment
        }) else {
            continue;
        };
        track.title.clone_from(&document_track.title);
        track.position = document_track
            .number
            .and_then(|number| TrackNumber::new(number).ok());
        track.disc = document_track
            .disc
            .and_then(|disc| DiscNumber::new(disc).ok());
    }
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
    /// Serialize the canonical document to a private run-owned staging file
    /// outside watched inputs, validate the serialized bytes and read them back
    /// for the actual release/Track decisions. The guard removes the file on
    /// every normal return, error and future cancellation.
    ///
    /// # Errors
    /// Returns a bounded source failure if staging cannot be written or the
    /// serialized document fails its own v2 validation.
    pub fn stage_metadata_document(
        &self,
        run_id: &str,
    ) -> Result<StagedMetadataDocument, SourceError> {
        use std::io::{Read, Write};
        use std::sync::atomic::{AtomicU64, Ordering};

        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let run: String = run_id
            .chars()
            .filter(|character| character.is_ascii_alphanumeric() || *character == '-')
            .take(80)
            .collect();
        let run = if run.is_empty() {
            "run".to_owned()
        } else {
            run
        };
        let directory =
            std::env::temp_dir().join(format!("melodee-ingest-metadata-{}", std::process::id()));
        match std::fs::symlink_metadata(&directory) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                return Err(SourceError::Malformed {
                    kind: "metadata-document",
                    detail: "staging directory is not a private regular directory".to_owned(),
                });
            }
            Ok(metadata) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if metadata.permissions().mode() & 0o077 != 0 {
                        return Err(SourceError::Malformed {
                            kind: "metadata-document",
                            detail: "staging directory is accessible to other users".to_owned(),
                        });
                    }
                }
                let _ = metadata;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir(&directory)?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700))?;
                }
            }
            Err(error) => return Err(error.into()),
        }
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = directory.join(format!("document-{run}-{sequence}.json"));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let json = self
            .metadata_document
            .to_json()
            .map_err(|detail| SourceError::Malformed {
                kind: "metadata-document",
                detail,
            })?;
        let mut file = options.open(&path)?;
        let mut staged = StagedMetadataDocument {
            path: path.clone(),
            document: melodee_metadata::MetadataDocumentV2::default(),
        };
        file.write_all(json.as_bytes())?;
        file.sync_all()?;
        drop(file);
        let mut readback = Vec::new();
        std::fs::File::open(&path)?.read_to_end(&mut readback)?;
        let text = std::str::from_utf8(&readback).map_err(|_| SourceError::Malformed {
            kind: "metadata-document",
            detail: "staged document is not UTF-8".to_owned(),
        })?;
        let document = melodee_metadata::MetadataDocumentV2::from_json(
            text,
            melodee_metadata::document::DocumentContext::Generated,
        )
        .map_err(|detail| SourceError::Malformed {
            kind: "metadata-document",
            detail,
        })?;
        staged.document = document;
        Ok(staged)
    }

    fn document_track_for(&self, track: &SourceTrack) -> Option<&melodee_metadata::TrackRecord> {
        let segment = if track.segment.is_some() {
            let ordinal = self
                .tracks
                .iter()
                .take_while(|candidate| {
                    candidate.relative_path != track.relative_path
                        || candidate.segment != track.segment
                })
                .filter(|candidate| candidate.relative_path == track.relative_path)
                .count()
                + 1;
            u16::try_from(ordinal).ok()
        } else {
            None
        };
        self.metadata_document.tracks.iter().find(|candidate| {
            candidate
                .file
                .as_deref()
                .is_some_and(|file| file.eq_ignore_ascii_case(&track.relative_path))
                && candidate.segment == segment
        })
    }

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
    #[allow(clippy::too_many_lines)] // one bounded conversion with explicit missing/conflict checks
    pub fn to_release_input(
        &self,
        operation: OperationId,
        generation: SourceGeneration,
        source_namespace: &str,
        current_year: u16,
        main_artist_kind: ArtistKind,
        credit_kind: ArtistKind,
    ) -> Result<ReleaseInput, SourceError> {
        let document_title = self.metadata_document.release.title.as_deref();
        let document_artist = self.metadata_document.release.artist.as_deref();
        let document_year = self.metadata_document.release.year;
        let mut missing: Vec<&'static str> = Vec::new();
        if document_title.is_none() || self.conflicts.contains(&"release_title") {
            missing.push("release_title");
        }
        if document_artist.is_none() || self.conflicts.contains(&"main_artist") {
            missing.push("main_artist");
        }
        let year = document_year.and_then(|year| {
            ReleaseYear::year_only(year, current_year)
                .ok()
                .filter(|_| !self.conflicts.contains(&"release_year"))
        });
        if year.is_none() {
            missing.push("release_year");
        }

        let mut tracks = Vec::with_capacity(self.tracks.len());
        for track in &self.tracks {
            let document_track = self.document_track_for(track);
            let title = document_track
                .and_then(|document| document.title.clone())
                .or_else(|| track.title.clone());
            let disc = document_track
                .and_then(|document| document.disc)
                .and_then(|disc| DiscNumber::new(disc).ok())
                .or(track.disc);
            let position = document_track
                .and_then(|document| document.number)
                .and_then(|number| TrackNumber::new(number).ok())
                .or(track.position);
            if title.is_none() || track.conflicts.contains(&"track_title") {
                missing.push("track_title");
            }
            if position.is_none() || track.conflicts.contains(&"track_number") {
                missing.push("track_number");
            }
            let Some(title) = title else {
                continue;
            };
            if track.conflicts.contains(&"track_title") {
                continue;
            }
            let Some(position) = position else {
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
                && let Some(main) = document_artist
            {
                credits.push(CreditLine {
                    billing: main.to_owned(),
                    role: CreditRole::PrimaryArtist,
                    kind: credit_kind,
                });
            }
            tracks.push(TrackInput {
                source: track.path.clone(),
                source_identity: track.identity,
                title,
                disc: disc.unwrap_or_else(DiscNumber::single),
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
            classification: release_classification_for_type(
                self.metadata_document.release.release_type.as_deref(),
            ),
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
    if let Ok(Some(sheet)) =
        select_cue_sheet(sidecars.get("cue").map_or(&[], Vec::as_slice), &audio)
        && let Ok(Some(planned)) = plan_cue_image_split(&sheet, &audio)
    {
        return Some(planned.len());
    }
    Some(audio.len())
}

fn select_cue_sheet(
    cue_paths: &[PathBuf],
    audio: &[(PathBuf, String, FileIdentity)],
) -> Result<Option<CueSheet>, SourceError> {
    if cue_paths.is_empty() {
        return Ok(None);
    }
    let mut parsed: Vec<CueSheet> = Vec::new();
    let mut first_error: Option<SourceError> = None;
    for path in cue_paths {
        match read_sidecar(path, "cue").and_then(|text| parse_cue(&text)) {
            Ok(sheet) => parsed.push(sheet),
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    if parsed.is_empty() {
        return Err(first_error.expect("at least one cue path failed"));
    }
    if audio.len() == 1 {
        let image_name = audio[0].0.file_name().and_then(|name| name.to_str());
        if let Some(matched) = parsed.iter().find(|sheet| {
            sheet.single_file
                && image_name.is_some_and(|name| {
                    sheet
                        .tracks
                        .first()
                        .and_then(|track| track.file.as_deref())
                        .is_some_and(|file| file.eq_ignore_ascii_case(name))
                })
        }) {
            return Ok(Some(matched.clone()));
        }
        if let Some(matched) = parsed
            .iter()
            .find(|sheet| sheet.single_file && cue_references_audio(sheet, &audio[0].0))
        {
            return Ok(Some(matched.clone()));
        }
    }
    if audio.len() > 1 {
        if let Some(matched) = parsed
            .iter()
            .find(|sheet| matches!(plan_cue_image_split(sheet, audio), Ok(Some(_))))
        {
            return Ok(Some(matched.clone()));
        }
        let audio_names: Vec<String> = audio
            .iter()
            .filter_map(|(path, _, _)| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .map(ToOwned::to_owned)
            })
            .collect();
        if let Some(matched) = parsed.iter().find(|sheet| {
            !sheet.single_file
                && sheet.tracks.iter().any(|track| {
                    track.file.as_deref().is_some_and(|file| {
                        audio_names
                            .iter()
                            .any(|name| cue_file_matches_audio(file, name))
                    })
                })
        }) {
            return Ok(Some(matched.clone()));
        }
        if let Some(non_single) = parsed.iter().find(|sheet| !sheet.single_file) {
            return Ok(Some(non_single.clone()));
        }
    }
    Ok(parsed.into_iter().next())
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
    decode_sidecar_bytes(&bytes, kind)
}

fn decode_sidecar_bytes(bytes: &[u8], kind: &'static str) -> Result<String, SourceError> {
    melodee_metadata::decode(bytes)
        .map(|decoded| decoded.text)
        .map_err(|error| SourceError::Malformed {
            kind,
            detail: format!("bounded text decoding failed: {error:?}"),
        })
}

/// Parse a CUE sheet using the focused resilient parser component.
///
/// # Errors
/// Returns [`SourceError::Malformed`] for an invalid TRACK/INDEX or too many
/// tracks/lines. Malformed TITLE/PERFORMER metadata lines are salvaged/skipped.
pub fn parse_cue(input: &str) -> Result<CueSheet, SourceError> {
    CueSheetParser::parse(input)
}

/// Whether a CUE `FILE` entry matches an audio filename, allowing exact
/// basename matches first and extension-independent stem matches second (so
/// noncompliant `.wav` CUE references match `.flac`/`.mp3`/`.wv` tracks).
fn cue_file_matches_audio(cue_file: &str, audio_name: &str) -> bool {
    let cue_name = cue_file.rsplit(['/', '\\']).next().unwrap_or(cue_file);
    if cue_name.eq_ignore_ascii_case(audio_name) {
        return true;
    }
    let cue_stem = Path::new(cue_name).file_stem().and_then(|s| s.to_str());
    let audio_stem = Path::new(audio_name).file_stem().and_then(|s| s.to_str());
    matches!((cue_stem, audio_stem), (Some(left), Some(right)) if !left.is_empty() && left.eq_ignore_ascii_case(right))
}

fn ascii_alnum_stem(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Whether the single CUE sheet references the one discovered audio image.
fn cue_references_audio(sheet: &CueSheet, audio: &Path) -> bool {
    let Some(image_name) = audio.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let Some(cue_file) = sheet.tracks.first().and_then(|track| track.file.as_deref()) else {
        return false;
    };
    if cue_file_matches_audio(cue_file, image_name) {
        return true;
    }
    let cue_ascii = ascii_alnum_stem(cue_file);
    let audio_ascii = ascii_alnum_stem(image_name);
    cue_ascii.len() >= 4 && cue_ascii == audio_ascii
}

type CueSplitPlan<'a> = Vec<(usize, &'a CueTrack, MediaSegment)>;

/// Plan CUE segment splitting for either a single-file CUE over one image or
/// a multi-image CUE where multiple LP-side images carry multiple `TRACK`s each.
fn plan_cue_image_split<'a>(
    sheet: &'a CueSheet,
    audio: &[(PathBuf, String, FileIdentity)],
) -> Result<Option<CueSplitPlan<'a>>, SourceError> {
    if sheet.single_file && audio.len() == 1 && cue_references_audio(sheet, &audio[0].0) {
        let segments = single_file_segments(sheet)?;
        return Ok(Some(
            sheet
                .tracks
                .iter()
                .enumerate()
                .map(|(index, track)| (0, track, segments[index]))
                .collect(),
        ));
    }
    if audio.len() <= 1 || sheet.tracks.len() <= audio.len() {
        return Ok(None);
    }
    let audio_names: Vec<String> = audio
        .iter()
        .filter_map(|(path, _, _)| {
            path.file_name()
                .and_then(|name| name.to_str())
                .map(ToOwned::to_owned)
        })
        .collect();
    if audio_names.len() != audio.len() {
        return Ok(None);
    }
    let mut track_audio_indices: Vec<usize> = Vec::with_capacity(sheet.tracks.len());
    for track in &sheet.tracks {
        let Some(file) = track.file.as_deref() else {
            return Ok(None);
        };
        let cue_name = file.rsplit(['/', '\\']).next().unwrap_or(file);
        let matched = audio_names
            .iter()
            .position(|name| name.eq_ignore_ascii_case(cue_name))
            .or_else(|| {
                audio_names
                    .iter()
                    .position(|name| cue_file_matches_audio(cue_name, name))
            });
        let Some(audio_idx) = matched else {
            return Ok(None);
        };
        track_audio_indices.push(audio_idx);
    }
    let mut runs: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut seen_audio: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
    for (track_idx, &audio_idx) in track_audio_indices.iter().enumerate() {
        if let Some((last_audio, indices)) = runs.last_mut()
            && *last_audio == audio_idx
        {
            indices.push(track_idx);
        } else {
            if !seen_audio.insert(audio_idx) {
                return Ok(None);
            }
            runs.push((audio_idx, vec![track_idx]));
        }
    }
    if !runs.iter().any(|(_, indices)| indices.len() > 1) {
        return Ok(None);
    }
    let mut planned = Vec::with_capacity(sheet.tracks.len());
    for (audio_idx, indices) in runs {
        let mut starts = Vec::with_capacity(indices.len());
        for (pos, &track_idx) in indices.iter().enumerate() {
            let frames = sheet.tracks[track_idx]
                .index01_frames
                .ok_or_else(|| malformed("cue", 0, "multi-image CUE TRACK has no INDEX 01"))?;
            if pos > 0 && frames <= starts[pos - 1] {
                return Err(malformed(
                    "cue",
                    0,
                    "multi-image CUE INDEX 01 values are not strictly increasing",
                ));
            }
            starts.push(frames);
        }
        for (pos, &track_idx) in indices.iter().enumerate() {
            let frames = starts[pos];
            let segment = MediaSegment {
                start_ms: frames.saturating_mul(1000) / 75,
                end_ms: starts
                    .get(pos + 1)
                    .map(|&next| next.saturating_mul(1000) / 75),
            };
            planned.push((audio_idx, &sheet.tracks[track_idx], segment));
        }
    }
    Ok(Some(planned))
}

#[derive(Debug, Clone, Copy)]
struct VinylHint {
    embedded: Option<(char, u16)>,
    filename: Option<(char, u16)>,
    bare_side: Option<char>,
    title_from_filename_only: bool,
}

fn assign_vinyl_track_positions(
    tracks: &mut [SourceTrack],
    hints: &[VinylHint],
) -> Vec<Option<(u16, bool, bool)>> {
    if tracks.len() != hints.len()
        || tracks.iter().all(|track| track.position.is_some())
        || !hints
            .iter()
            .any(|hint| hint.embedded.is_some() || hint.filename.is_some())
    {
        return Vec::new();
    }
    let mut candidates: Vec<((char, u16), usize, bool, bool)> = Vec::new();
    for (index, (track, hint)) in tracks.iter().zip(hints.iter()).enumerate() {
        if track.position.is_some() {
            continue;
        }
        if let Some(pos) = hint.embedded {
            candidates.push((pos, index, true, false));
        } else if let Some(pos) = hint.filename {
            candidates.push((pos, index, false, false));
        } else if let Some(side) = hint.bare_side {
            candidates.push(((side, 1), index, false, true));
        } else {
            return Vec::new();
        }
    }
    let mut unique = std::collections::BTreeSet::new();
    if !candidates.iter().all(|(pos, _, _, _)| unique.insert(*pos)) {
        return Vec::new();
    }
    candidates.sort_by_key(|(pos, index, _, _)| (*pos, *index));
    let base = tracks
        .iter()
        .filter_map(|track| track.position.map(TrackNumber::get))
        .max()
        .unwrap_or(0);
    let mut assigned = vec![None; tracks.len()];
    for (offset, (_, track_idx, from_tag, was_bare)) in candidates.into_iter().enumerate() {
        let Some(seq) = u16::try_from(offset + 1)
            .ok()
            .and_then(|n| base.checked_add(n))
        else {
            return Vec::new();
        };
        let Ok(track_num) = TrackNumber::new(seq) else {
            return Vec::new();
        };
        tracks[track_idx].position = Some(track_num);
        if was_bare
            && hints[track_idx].title_from_filename_only
            && let Some(raw_title) = tracks[track_idx].title.clone()
        {
            let rest = raw_title
                .chars()
                .next()
                .map_or(raw_title.as_str(), |first| &raw_title[first.len_utf8()..])
                .trim_start_matches([' ', '.', '-', '_'])
                .trim();
            if !rest.is_empty() {
                tracks[track_idx].title = Some(rest.to_owned());
            }
        }
        assigned[track_idx] = Some((seq, from_tag, was_bare));
    }
    assigned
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

/// Map a source Release type hint to the independent classification dimension.
///
/// Ambiguous or absent hints are Studio; recognized live, compilation,
/// soundtrack, cast, classical and spoken-word markers are preserved.
#[must_use]
pub fn release_classification_for_type(value: Option<&str>) -> ReleaseClassification {
    let Some(value) = value else {
        return ReleaseClassification::Studio;
    };
    let lower = value.trim().to_ascii_lowercase();
    if lower.contains("live") {
        ReleaseClassification::Live
    } else if lower.contains("remix") {
        ReleaseClassification::Remix
    } else if lower.contains("compil") || lower.contains("greatest hits") {
        ReleaseClassification::Compilation
    } else if lower.contains("soundtrack") || lower == "ost" {
        ReleaseClassification::Soundtrack
    } else if lower.contains("original cast") || lower.contains("cast recording") {
        ReleaseClassification::OriginalCast
    } else if lower.contains("classical") {
        ReleaseClassification::Classical
    } else if lower.contains("spoken") || lower.contains("audiobook") {
        ReleaseClassification::SpokenWord
    } else if lower == "ep" || lower.contains("extended play") {
        ReleaseClassification::Ep
    } else if lower.contains("single") || lower.contains("maxi") {
        ReleaseClassification::Single
    } else if lower.contains("studio")
        || lower.contains("album")
        || lower == "lp"
        || lower == "cd"
        || lower == "cds"
    {
        ReleaseClassification::Studio
    } else {
        ReleaseClassification::Other
    }
}

/// Parse a bounded JSON metadata sidecar.
///
/// Only allowlisted scalar fields and a bounded track list are retained; an
/// unfamiliar or malformed JSON document yields no evidence rather than failing
/// ingestion, because a release may legitimately contain unrelated JSON files.
#[must_use]
pub fn parse_json_metadata(input: &str) -> JsonMetadata {
    let Some(shared) = crate::ingest::metadata::shared::parse(input, "metadata.json", Some("json"))
    else {
        return JsonMetadata::default();
    };
    let document = shared.resolution.document;
    JsonMetadata {
        title: document.release.title,
        main_artist: document.release.artist,
        year: document.release.year,
        release_type: document.release.release_type,
        tracks: document
            .tracks
            .into_iter()
            .map(|track| JsonTrack {
                file: track.file,
                number: track.number,
                title: track.title,
                performer: track.artist,
                disc: track.disc,
            })
            .collect(),
    }
}

/// Low-confidence Artist/title/year parsed from a release directory name.
#[cfg(test)]
fn parse_directory_metadata(name: &str) -> DirectoryMetadata {
    DirectoryNameParser::parse(name)
}

fn resolve_directory_metadata(root: &Path) -> (DirectoryMetadata, bool) {
    DirectoryNameParser::resolve_path(root)
}

fn path_disc_number(root: &Path) -> Option<u16> {
    DirectoryNameParser::path_disc_number(root)
}

fn ancestor_directory_artist(root: &Path) -> Option<String> {
    DirectoryNameParser::ancestor_artist(root)
}

fn ancestor_directory_year(root: &Path) -> Option<u16> {
    DirectoryNameParser::ancestor_year(root)
}

/// Parse a bounded Kodi-style NFO. Unknown markup is ignored; DTD/entity
/// declarations are rejected rather than expanded.
///
/// # Errors
/// Returns [`SourceError::Malformed`] for DTD/entity declarations or oversized
/// lines.
pub fn parse_nfo(input: &str) -> Result<NfoInfo, SourceError> {
    let Some(shared) = crate::ingest::metadata::shared::parse(input, "sidecar.nfo", Some("nfo"))
    else {
        return Ok(NfoInfo::default());
    };
    if shared
        .parsed
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == "EXTERNAL_ENTITY_REFUSED")
    {
        return Err(malformed(
            "nfo",
            0,
            "DTD/entity declarations are not accepted",
        ));
    }
    let document = shared.resolution.document;
    Ok(NfoInfo {
        title: document.release.title,
        artist: document.release.artist,
        year: document.release.year,
        tracks: document
            .tracks
            .into_iter()
            .map(|track| TextTrack {
                number: track.number,
                title: track.title,
            })
            .collect(),
    })
}

/// Parse bounded release metadata from an EAC/XLD/EZ-CD rip log.
///
/// Logs are often UTF-16 encoded and localized; this parser only reads
/// language-independent structure (`Artist / Album`, quoted `Artist - "Album"`)
/// and English key/value lines when present. It never fails a release.
#[must_use]
pub fn parse_log_metadata(input: &str) -> TextSidecarMetadata {
    let Some(shared) = crate::ingest::metadata::shared::parse(input, "rip.log", None) else {
        return TextSidecarMetadata::default();
    };
    let document = shared.resolution.document;
    TextSidecarMetadata {
        title: document.release.title,
        artist: document.release.artist,
        year: document.release.year,
        tracks: document
            .tracks
            .into_iter()
            .map(|track| TextTrack {
                number: track.number,
                title: track.title,
            })
            .collect(),
    }
}

/// Parse bounded metadata from DR/quality text logs and auCDtect-style files.
#[must_use]
pub fn parse_text_metadata(input: &str) -> TextSidecarMetadata {
    let Some(shared) =
        crate::ingest::metadata::shared::parse(input, "quality.txt", Some("quality.text"))
    else {
        return TextSidecarMetadata::default();
    };
    let document = shared.resolution.document;
    TextSidecarMetadata {
        title: document.release.title,
        artist: document.release.artist,
        year: document.release.year,
        tracks: document
            .tracks
            .into_iter()
            .map(|track| TextTrack {
                number: track.number,
                title: track.title,
            })
            .collect(),
    }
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
    let Some(shared) =
        crate::ingest::metadata::shared::parse(input, "playlist.m3u", Some("playlist.m3u"))
    else {
        return Ok(M3uPlaylist::default());
    };
    if shared
        .parsed
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == "UNSAFE_REFERENCE")
    {
        return Err(malformed(
            "m3u",
            0,
            "playlist contains an unsafe external or escaping reference",
        ));
    }
    let document = shared.resolution.document;
    let mut tracks = document.tracks;
    tracks.sort_by_key(|track| track.order.unwrap_or(u32::MAX));
    Ok(M3uPlaylist {
        title: document.release.title,
        artist: document.release.artist,
        year: document.release.year,
        entries: tracks
            .into_iter()
            .filter_map(|track| {
                track.file.map(|relative_path| M3uEntry {
                    relative_path,
                    title: track.title,
                })
            })
            .collect(),
    })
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
    let Some(shared) = crate::ingest::metadata::shared::parse(input, "checksums.sfv", Some("sfv"))
    else {
        return Ok(SfvInventory::default());
    };
    if shared.parsed.outcome == melodee_metadata::Outcome::LimitExceeded {
        return Err(SourceError::TooManyEntries {
            limit: MAX_SOURCE_FILES,
        });
    }
    let entries: Vec<SfvEntry> = match shared.parsed.structure {
        melodee_metadata::Structure::Inventory { items, .. } => items
            .into_iter()
            .map(|item| SfvEntry {
                relative_path: item.path,
                crc32: item.declared,
            })
            .collect(),
        _ => Vec::new(),
    };
    let has_content = input
        .lines()
        .map(str::trim)
        .any(|line| !line.is_empty() && !line.starts_with(';'));
    if entries.is_empty() && has_content {
        return Err(malformed(
            "sfv",
            0,
            "no valid CRC32 and relative path entry was found",
        ));
    }
    Ok(SfvInventory { entries })
}

/// Infer a low-confidence position, disc and title from one filename.
#[must_use]
pub fn infer_filename(file_name: &str) -> FilenameGuess {
    let parsed = FilenameParser::parse(file_name);
    FilenameGuess {
        position: parsed.position,
        vinyl_position: parsed.vinyl_position,
        bare_vinyl_side: parsed.bare_vinyl_side,
        disc: parsed.disc,
        title: parsed.title,
    }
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

fn text_equivalent(left: &str, right: &str) -> bool {
    MetadataEquivalence::text_equivalent(left, right)
}

fn artist_equivalent(left: &str, right: &str) -> bool {
    MetadataEquivalence::artist_equivalent(left, right)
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
            Some((first, _)) if !MetadataEquivalence::field_equivalent(field, first, &value) => {
                conflicts.push(field);
            }
            Some((first, _)) if field == "release_title" && value.len() < first.len() => {
                // When two equivalent release titles agree (e.g. "One By One (BVCM-35132)"
                // in a CUE sheet vs "One By One" in embedded tags), prefer the cleaner
                // title without trailing edition/catalog markers.
                chosen = Some((value, source));
            }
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
            .any(|existing| artist_equivalent(existing, &value))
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
    MetadataEquivalence::dominant_text(values)
}

fn dedup(values: Vec<&'static str>) -> Vec<&'static str> {
    let mut values = values;
    values.sort_unstable();
    values.dedup();
    values
}

fn malformed(kind: &'static str, line_number: usize, detail: &str) -> SourceError {
    SourceError::Malformed {
        kind,
        detail: format!("line {}: {detail}", line_number.saturating_add(1)),
    }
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
    fn shared_legacy_byte_cue_is_accepted_and_split() {
        let root =
            temporary_root("cue-shared-legacy").join("Bad Boys Blue (1988) A World Without You");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("album.wv"), b"fixture").expect("wv");
        // 0x96 is an en dash in both CP1251 and CP1252. The CUE must not be
        // rejected as encoding-ambiguous because the decoded text is identical.
        std::fs::write(
            root.join("album.cue"),
            b"REM DATE 1988\r\nREM COMMENT Coconut \x96 611 811 (Germany)\r\nPERFORMER \"Bad Boys Blue\"\r\nTITLE \"A World Without You\"\r\nFILE \"album.wv\" WAVE\r\n  TRACK 01 AUDIO\r\n    TITLE \"Remix\"\r\n    INDEX 01 00:00:00\r\n  TRACK 02 AUDIO\r\n    TITLE \"Radio Edit\"\r\n    INDEX 01 06:20:68\r\n",
        )
        .expect("cue");
        let probe = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source = describe_with_probe(&root, &probe).expect("describe");
        assert_eq!(source.tracks.len(), 2, "one Track per CUE segment");
        assert!(source.sidecars.cue);
        assert_eq!(source.tracks[0].title.as_deref(), Some("Remix"));
        assert_eq!(source.tracks[1].title.as_deref(), Some("Radio Edit"));
        let _ = std::fs::remove_dir_all(root.parent().expect("parent"));
    }

    #[test]
    fn operator_metadata_override_wins_over_conflicting_cue_and_tags() {
        let root = temporary_root("metadata-override").join("Bad English (1989) Price of Love");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01.flac"), b"fixture").expect("audio");
        std::fs::write(root.join("album.cue"), "PERFORMER \"Bad English\"\nTITLE \"Price Of Love CDS\"\nFILE \"01.flac\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"Price Of Love\"\n    INDEX 01 00:00:00\n").expect("cue");
        std::fs::write(
            root.join("melodee-metadata.json"),
            r#"{"title":"Price of Love","artist":"Bad English","year":1990,"tracks":[{"file":"01.flac","number":1,"title":"Price of Love"}]}"#,
        )
        .expect("override");
        let probe = |_: &Path| {
            Ok(tags::EmbeddedTags {
                album: Some("Price of Love".to_owned()),
                album_artist: Some("Bad English".to_owned()),
                year: Some(1990),
                ..tags::EmbeddedTags::default()
            })
        };
        let source = describe_with_probe(&root, &probe).expect("describe");
        assert_eq!(source.title.as_deref(), Some("Price of Love"));
        assert_eq!(source.main_artist.as_deref(), Some("Bad English"));
        assert_eq!(source.year, Some(1990));
        assert!(!source.conflicts.contains(&"release_title"));
        assert_eq!(source.tracks.len(), 1);
        assert_eq!(source.tracks[0].title.as_deref(), Some("Price of Love"));
        let _ = std::fs::remove_dir_all(root.parent().expect("parent"));
    }

    #[test]
    fn canonical_document_stages_outside_inputs_round_trips_and_cleans_up() {
        let root = temporary_root("canonical-stage").join("Example Album 音");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01.flac"), b"fixture").expect("audio");
        std::fs::write(
            root.join("album.cue"),
            "PERFORMER \"Example Artist\"\nTITLE \"Example Album\"\nFILE \"01.flac\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"Opening Track\"\n    INDEX 01 00:00:00\n",
        )
        .expect("cue");
        let probe = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source = describe_with_probe(&root, &probe).expect("describe");
        let directory =
            std::env::temp_dir().join(format!("melodee-ingest-metadata-{}", std::process::id()));
        let count = |directory: &Path| {
            std::fs::read_dir(directory).map_or(0, |entries| {
                entries
                    .filter_map(std::result::Result::ok)
                    .filter(|entry| entry.file_name().to_string_lossy().ends_with(".json"))
                    .count()
            })
        };
        let before = count(&directory);
        let staged = source
            .stage_metadata_document("source-unit-test")
            .expect("stage");
        assert_eq!(staged.document, source.metadata_document);
        assert_eq!(count(&directory), before + 1);
        assert!(
            staged
                .document
                .sources
                .iter()
                .all(|source| !source.path.starts_with('/'))
        );
        drop(staged);
        assert_eq!(count(&directory), before);
        let _ = std::fs::remove_dir_all(root.parent().expect("parent"));
    }

    #[test]
    fn versioned_scoped_operator_correction_applies_to_one_track() {
        let root = temporary_root("metadata-override-v2").join("Artist - Album");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01.flac"), b"fixture").expect("audio");
        std::fs::write(root.join("album.cue"), "PERFORMER \"Artist\"\nTITLE \"Wrong Album\"\nFILE \"01.flac\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"Wrong Track\"\n    INDEX 01 00:00:00\n").expect("cue");
        std::fs::write(
            root.join("melodee-metadata.json"),
            r#"{"schemaVersion":2,"overrides":{"release.title":"Corrected Album","track[number=1,file=01.flac].title":"Corrected Track"}}"#,
        )
        .expect("override");
        let probe = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source = describe_with_probe(&root, &probe).expect("describe");
        assert_eq!(source.title.as_deref(), Some("Corrected Album"));
        assert_eq!(source.tracks.len(), 1);
        assert_eq!(source.tracks[0].title.as_deref(), Some("Corrected Track"));
        assert!(!source.conflicts.contains(&"release_title"));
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
    #[allow(clippy::too_many_lines)]
    fn quirky_nfo_tracklist_does_not_conflict_with_per_track_tags() {
        let base = temporary_root("nfo-quirky");
        let root = base.join(
            "A Perfect Pitch For - A Perfect Pitch For Un-Grinching Scrooge (2026 Hip Hop Rap) [FLAC 24-44]",
        );
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(
            root.join("01. Yewtree - Oh, What a Merry Christmas Day.flac"),
            b"fixture one",
        )
        .expect("audio one");
        std::fs::write(
            root.join("02. Knows Yne - All I Want for Christmas Is You.flac"),
            b"fixture two",
        )
        .expect("audio two");
        std::fs::write(
            root.join("00.Info.nfo"),
            "Artist...............: A Perfect Pitch For\n\
             Album................: A Perfect Pitch For Un-Grinching Scrooge\n\
             Year.................: 2026\n\n\
             Tracklisting\n\
             001. Yewtree - Oh, What a Merry Christmas Day [01:49]\n\
             002. Knows Yne - All I Want for Christmas Is You (02:17)\n",
        )
        .expect("nfo");
        let probe = |path: &Path| {
            let contents = std::fs::read(path).unwrap_or_default();
            Ok(if contents == b"fixture one" {
                tags::EmbeddedTags {
                    title: Some("Oh, What a Merry Christmas Day".to_owned()),
                    artist: Some("Yewtree".to_owned()),
                    album: Some("A Perfect Pitch For Un-Grinching Scrooge".to_owned()),
                    track_number: Some(1),
                    year: Some(2026),
                    ..tags::EmbeddedTags::default()
                }
            } else {
                tags::EmbeddedTags {
                    title: Some("All I Want for Christmas Is You".to_owned()),
                    artist: Some("Knows Yne".to_owned()),
                    album: Some("A Perfect Pitch For Un-Grinching Scrooge".to_owned()),
                    track_number: Some(2),
                    year: Some(2026),
                    ..tags::EmbeddedTags::default()
                }
            })
        };
        let source = describe_with_probe(&root, &probe).expect("describe");
        assert!(source.sidecars.nfo);
        assert_eq!(source.main_artist.as_deref(), Some("A Perfect Pitch For"));
        assert_eq!(
            source.tracks[0].title.as_deref(),
            Some("Oh, What a Merry Christmas Day")
        );
        assert_eq!(
            source.tracks[1].title.as_deref(),
            Some("All I Want for Christmas Is You")
        );
        assert!(
            !source.conflicts.contains(&"release_title")
                && !source.conflicts.contains(&"main_artist")
                && !source.conflicts.contains(&"release_year"),
            "release conflicts: {:?}",
            source.conflicts
        );
        assert!(
            source
                .tracks
                .iter()
                .all(|track| !track.conflicts.contains(&"track_title")),
            "track conflicts: {:?}",
            source
                .tracks
                .iter()
                .map(|t| &t.conflicts)
                .collect::<Vec<_>>()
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
            .expect("quirky NFO source remains publishable");
        assert_eq!(
            input
                .tracks
                .iter()
                .map(|track| track.title.as_str())
                .collect::<Vec<_>>(),
            vec![
                "Oh, What a Merry Christmas Day",
                "All I Want for Christmas Is You"
            ]
        );
        let _ = std::fs::remove_dir_all(&base);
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

    #[test]
    fn unsafe_m3u8_is_ignored_when_audio_tags_are_valid() {
        let root = temporary_root("unsafe-m3u8").join("Rkomi - A Milano EP (2026)");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01 - SOTTERRANEO.flac"), b"fixture").expect("audio");
        std::fs::write(
            root.join("A Milano.m3u8"),
            "D:\\Musica\\XIta 2026\\2026 - Rkomi - A Milano\\01 - SOTTERRANEO.flac\n",
        )
        .expect("m3u8");
        let probe = |_: &Path| {
            Ok(tags::EmbeddedTags {
                title: Some("SOTTERRANEO".to_owned()),
                artist: Some("Rkomi".to_owned()),
                album_artist: Some("Rkomi".to_owned()),
                album: Some("A Milano".to_owned()),
                year: Some(2026),
                track_number: Some(1),
                ..tags::EmbeddedTags::default()
            })
        };
        let source = describe_with_probe(&root, &probe).expect("unsafe m3u8 should not fail");
        assert!(!source.sidecars.m3u);
        assert_eq!(source.title.as_deref(), Some("A Milano"));
        assert_eq!(source.main_artist.as_deref(), Some("Rkomi"));
        assert_eq!(source.tracks[0].title.as_deref(), Some("SOTTERRANEO"));
        let _ = std::fs::remove_dir_all(root.parent().expect("parent"));
    }

    #[test]
    fn selects_matching_cue_when_multiple_cue_files_exist() {
        let root = temporary_root("multi-cue").join("Artist - Album (2007)");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("Album.wv"), b"fixture").expect("audio");
        std::fs::write(
            root.join("Album.cue"),
            "PERFORMER \"Artist\"\nTITLE \"Album\"\nREM DATE 2007\n\
             FILE \"Album.wav\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"One\"\n    INDEX 01 00:00:00\n\
               TRACK 02 AUDIO\n    TITLE \"Two\"\n    INDEX 01 03:00:00\n",
        )
        .expect("wav cue");
        std::fs::write(
            root.join("Album.wv.cue"),
            "PERFORMER \"Artist\"\nTITLE \"Album\"\nREM DATE 2007\n\
             FILE \"Album.wv\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"One\"\n    INDEX 01 00:00:00\n\
               TRACK 02 AUDIO\n    TITLE \"Two\"\n    INDEX 01 03:00:00\n",
        )
        .expect("wv cue");
        let probe = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source = describe_with_probe(&root, &probe).expect("multi cue describe");
        assert_eq!(source.tracks.len(), 2);
        assert!(source.tracks[0].segment.is_some());
        assert!(source.tracks[1].segment.is_some());
        assert_eq!(expected_committed_tracks(&root), Some(2));
        let _ = std::fs::remove_dir_all(root.parent().expect("parent"));
    }

    #[test]
    fn inferred_various_artists_survives_shared_resolution() {
        let base = temporary_root("va-inferred");
        let root = base.join("complete").join("Between The Tide And The Riffs");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(
            root.join("001. Cocteau Twins - Five Ten Fiftyfold.mp3"),
            b"t1",
        )
        .expect("t1");
        std::fs::write(root.join("002. Wetmut - Soul Reaper's Vow.mp3"), b"t2").expect("t2");
        std::fs::write(root.join("003. Third Artist - Final Song.mp3"), b"t3").expect("t3");
        let probe = |path: &Path| {
            let contents = std::fs::read(path).unwrap_or_default();
            if contents == b"t1" {
                Ok(tags::EmbeddedTags {
                    title: Some("Five Ten Fiftyfold".to_owned()),
                    artist: Some("Cocteau Twins".to_owned()),
                    album: Some("Between The Tide And The Riffs".to_owned()),
                    year: Some(2026),
                    track_number: Some(1),
                    ..tags::EmbeddedTags::default()
                })
            } else if contents == b"t2" {
                Ok(tags::EmbeddedTags {
                    title: Some("Soul Reaper's Vow".to_owned()),
                    artist: Some("Wetmut".to_owned()),
                    album: Some("Between The Tide And The Riffs".to_owned()),
                    year: Some(2026),
                    track_number: Some(2),
                    ..tags::EmbeddedTags::default()
                })
            } else {
                Ok(tags::EmbeddedTags {
                    title: Some("Final Song".to_owned()),
                    artist: Some("Third Artist".to_owned()),
                    album: Some("Between The Tide And The Riffs".to_owned()),
                    year: Some(2026),
                    track_number: Some(3),
                    ..tags::EmbeddedTags::default()
                })
            }
        };
        let source = describe_with_probe(&root, &probe).expect("describe inferred VA");
        assert!(source.various_artists);
        assert_eq!(source.main_artist.as_deref(), Some("Various Artists"));
        assert_eq!(
            source.metadata_document.release.artist.as_deref(),
            Some("Various Artists")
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
            .expect("VA release input");
        assert!(matches!(input.main_artist, MainArtistInput::VariousArtists));
        assert_eq!(input.tracks.len(), 3);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn vinyl_side_track_numbers_map_sequentially_and_bare_a_only_promotes_with_siblings() {
        let base = temporary_root("vinyl-tags");
        let root = base
            .join("complete")
            .join("Genesis - 1981 - Abacab (2025 AP75 Reissue)");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("A1 - Abacab.flac"), b"a1").expect("a1");
        std::fs::write(root.join("B1 - Me And Sarah Jane.flac"), b"b1").expect("b1");
        std::fs::write(root.join("D3 - Another Record.flac"), b"d3").expect("d3");
        let probe = |path: &Path| {
            let contents = std::fs::read(path).unwrap_or_default();
            let (title, raw_track) = if contents == b"a1" {
                ("Abacab", "A1")
            } else if contents == b"b1" {
                ("Me And Sarah Jane", "B1")
            } else {
                ("Another Record", "D3")
            };
            Ok(tags::EmbeddedTags {
                title: Some(title.to_owned()),
                artist: Some("Genesis".to_owned()),
                album_artist: Some("Genesis".to_owned()),
                album: Some("Abacab".to_owned()),
                year: Some(1981),
                vinyl_position: tags::parse_vinyl_position(raw_track),
                ..tags::EmbeddedTags::default()
            })
        };
        let source = describe_with_probe(&root, &probe).expect("vinyl describe");
        assert_eq!(
            source
                .tracks
                .iter()
                .map(|t| t.position.map(TrackNumber::get))
                .collect::<Vec<_>>(),
            vec![Some(1), Some(2), Some(3)]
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
            .expect("vinyl release input");
        assert_eq!(input.tracks.len(), 3);
        let _ = std::fs::remove_dir_all(&base);

        // Bare `A ` promotes when B1/B2 exist, and is ignored on normal albums.
        let base_bare = temporary_root("vinyl-bare");
        let root_bare = base_bare
            .join("complete")
            .join("Santa Esmeralda - Another Cha-Cha (1979)");
        std::fs::create_dir_all(&root_bare).expect("root");
        std::fs::write(root_bare.join("A Another Cha-Cha.dsf"), b"a").expect("a");
        std::fs::write(root_bare.join("B1 Track One.dsf"), b"b1").expect("b1");
        std::fs::write(root_bare.join("B2 Answer.dsf"), b"b2").expect("b2");
        let probe_bare = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source_bare = describe_with_probe(&root_bare, &probe_bare).expect("bare vinyl");
        assert_eq!(
            source_bare
                .tracks
                .iter()
                .map(|t| t.position.map(TrackNumber::get))
                .collect::<Vec<_>>(),
            vec![Some(1), Some(2), Some(3)]
        );
        assert_eq!(
            source_bare.tracks[0].title.as_deref(),
            Some("Another Cha-Cha")
        );
        let _ = std::fs::remove_dir_all(&base_bare);

        // Normal track starting with `A ` must NOT be misparsed without vinyl siblings.
        let base_normal = temporary_root("normal-a");
        let root_normal = base_normal
            .join("complete")
            .join("The Beatles - Help (1965)");
        std::fs::create_dir_all(&root_normal).expect("root");
        std::fs::write(root_normal.join("A Hard Day's Night.flac"), b"a").expect("a");
        let probe_normal = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source_normal = describe_with_probe(&root_normal, &probe_normal).expect("normal");
        assert_eq!(source_normal.tracks[0].position, None);
        assert_eq!(
            source_normal.tracks[0].title.as_deref(),
            Some("A Hard Day's Night")
        );
        let _ = std::fs::remove_dir_all(&base_normal);
    }

    #[test]
    fn multi_image_cue_splits_each_side_image_into_segments() {
        let base = temporary_root("multi-image-cue");
        let root = base.join("complete").join("Tiamat - 1992 - Clouds");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("Tiamat 1992 - Clouds - Side A.flac"), b"side-a").expect("a");
        std::fs::write(root.join("Tiamat 1992 - Clouds - Side B.flac"), b"side-b").expect("b");
        std::fs::write(
            root.join("Tiamat 1992 - Clouds.cue"),
            "REM DATE 1992\nPERFORMER \"Tiamat\"\nTITLE \"Clouds\"\n\
             FILE \"Tiamat 1992 - Clouds - Side A.flac\" WAVE\n\
               TRACK 01 AUDIO\n    TITLE \"In A Dream\"\n    INDEX 01 00:00:00\n\
               TRACK 02 AUDIO\n    TITLE \"Clouds\"\n    INDEX 01 05:12:00\n\
             FILE \"Tiamat 1992 - Clouds - Side B.flac\" WAVE\n\
               TRACK 03 AUDIO\n    TITLE \"The Sleeping Beauty\"\n    INDEX 01 00:00:00\n\
               TRACK 04 AUDIO\n    TITLE \"Forever Burning Flames\"\n    INDEX 01 04:10:00\n",
        )
        .expect("cue");
        let probe = |_: &Path| Ok(tags::EmbeddedTags::default());
        let source = describe_with_probe(&root, &probe).expect("multi-image split");
        assert_eq!(source.tracks.len(), 4);
        assert_eq!(
            source.tracks[0].relative_path,
            "Tiamat 1992 - Clouds - Side A.flac"
        );
        assert_eq!(
            source.tracks[0].segment,
            Some(MediaSegment {
                start_ms: 0,
                end_ms: Some(312_000)
            })
        );
        assert_eq!(
            source.tracks[1].segment,
            Some(MediaSegment {
                start_ms: 312_000,
                end_ms: None
            })
        );
        assert_eq!(
            source.tracks[2].relative_path,
            "Tiamat 1992 - Clouds - Side B.flac"
        );
        assert_eq!(
            source.tracks[2].segment,
            Some(MediaSegment {
                start_ms: 0,
                end_ms: Some(250_000)
            })
        );
        assert_eq!(
            source.tracks[3].segment,
            Some(MediaSegment {
                start_ms: 250_000,
                end_ms: None
            })
        );
        assert_eq!(expected_committed_tracks(&root), Some(4));
        let input = source
            .to_release_input(
                OperationId::generate(),
                SourceGeneration::first(),
                "unit",
                2026,
                ArtistKind::Group,
                ArtistKind::Group,
            )
            .expect("multi-image input");
        assert_eq!(input.tracks.len(), 4);

        // Non-increasing INDEX 01 inside Side B must fail as malformed CUE.
        std::fs::write(
            root.join("Tiamat 1992 - Clouds.cue"),
            "REM DATE 1992\nPERFORMER \"Tiamat\"\nTITLE \"Clouds\"\n\
             FILE \"Tiamat 1992 - Clouds - Side A.flac\" WAVE\n\
               TRACK 01 AUDIO\n    TITLE \"In A Dream\"\n    INDEX 01 00:00:00\n\
               TRACK 02 AUDIO\n    TITLE \"Clouds\"\n    INDEX 01 05:12:00\n\
             FILE \"Tiamat 1992 - Clouds - Side B.flac\" WAVE\n\
               TRACK 03 AUDIO\n    TITLE \"The Sleeping Beauty\"\n    INDEX 01 05:00:00\n\
               TRACK 04 AUDIO\n    TITLE \"Forever Burning Flames\"\n    INDEX 01 04:10:00\n",
        )
        .expect("bad cue");
        let err = describe_with_probe(&root, &probe).expect_err("non-increasing Side B");
        assert!(matches!(err, SourceError::Malformed { kind: "cue", .. }));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn cue_wav_stem_and_harmless_punctuation_variants_do_not_conflict() {
        let base = temporary_root("cue-equiv");
        let root = base
            .join("complete")
            .join("Bruce Broughton - Collection (2025)");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join("01. Track One.flac"), b"t1").expect("t1");
        std::fs::write(
            root.join("album.cue"),
            "REM DATE 2025\nPERFORMER \"Tyler Bates and Joel J. Richard\"\n\
             TITLE \"The Collection: Volume 1 (Expanded Edition)\"\n\
             FILE \"01. Track One.wav\" WAVE\n  TRACK 01 AUDIO\n\
               TITLE \"Santa Claus Is Comin To Town (Non-LP B-Side)\"\n    INDEX 01 00:00:00\n",
        )
        .expect("cue");
        let probe = |_: &Path| {
            Ok(tags::EmbeddedTags {
                title: Some("Santa Claus Is Comin' To Town".to_owned()),
                artist: Some("Tyler Bates, Joel Richard".to_owned()),
                album_artist: Some("Tyler Bates, Joel Richard".to_owned()),
                album: Some("The Collection, Volume 1 (88697 73818 2)".to_owned()),
                year: Some(2025),
                track_number: Some(1),
                ..tags::EmbeddedTags::default()
            })
        };
        let source = describe_with_probe(&root, &probe).expect("describe");
        assert!(source.conflicts.is_empty(), "{:?}", source.conflicts);
        assert!(
            source.tracks[0].conflicts.is_empty(),
            "{:?}",
            source.tracks[0].conflicts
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
            .expect("publishable input");
        assert_eq!(input.tracks.len(), 1);
        let _ = std::fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod release_classification_tests {
    use super::release_classification_for_type;
    use melodee_domain::release::ReleaseClassification;

    #[test]
    fn release_type_hints_preserve_meaningful_classifications() {
        assert_eq!(
            release_classification_for_type(Some("Album")),
            ReleaseClassification::Studio
        );
        assert_eq!(
            release_classification_for_type(Some("EP")),
            ReleaseClassification::Ep
        );
        assert_eq!(
            release_classification_for_type(Some("Single")),
            ReleaseClassification::Single
        );
        assert_eq!(
            release_classification_for_type(Some("Remix")),
            ReleaseClassification::Remix
        );
        assert_eq!(
            release_classification_for_type(Some("Live")),
            ReleaseClassification::Live
        );
        assert_eq!(
            release_classification_for_type(Some("Compilation")),
            ReleaseClassification::Compilation
        );
        assert_eq!(
            release_classification_for_type(Some("Original Soundtrack")),
            ReleaseClassification::Soundtrack
        );
        assert_eq!(
            release_classification_for_type(Some("Original Cast Recording")),
            ReleaseClassification::OriginalCast
        );
        assert_eq!(
            release_classification_for_type(Some("Spoken Word")),
            ReleaseClassification::SpokenWord
        );
        assert_eq!(
            release_classification_for_type(None),
            ReleaseClassification::Studio
        );
        assert_eq!(
            release_classification_for_type(Some("Other")),
            ReleaseClassification::Other
        );
    }
}
