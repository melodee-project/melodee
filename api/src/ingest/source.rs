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
//! title, Artist or year. A single-file CUE describing several segments is not
//! applied to separate files; segment extraction is not validated yet.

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
use crate::media::tags;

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
}

/// Parsed M3U order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct M3uPlaylist {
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
    let mut sidecars: BTreeMap<String, PathBuf> = BTreeMap::new();
    collect(root, root, 0, &mut audio, &mut sidecars)?;
    if audio.len() > MAX_SOURCE_FILES {
        return Err(SourceError::TooManyEntries {
            limit: MAX_SOURCE_FILES,
        });
    }
    audio.sort_by(|left, right| left.1.cmp(&right.1));

    let cue = sidecars
        .get("cue")
        .map(|path| parse_cue(&read_sidecar(path, "cue")?))
        .transpose()?;
    let nfo = sidecars
        .get("nfo")
        .map(|path| parse_nfo(&read_sidecar(path, "nfo")?))
        .transpose()?;
    let m3u = sidecars
        .get("m3u")
        .map(|path| parse_m3u(&read_sidecar(path, "m3u")?))
        .transpose()?;
    let sfv = sidecars
        .get("sfv")
        .map(|path| parse_sfv(&read_sidecar(path, "sfv")?))
        .transpose()?;

    let cue_applicable = cue.as_ref().filter(|sheet| !sheet.single_file);
    let mut release_conflicts: Vec<&'static str> = Vec::new();
    let mut tracks = Vec::with_capacity(audio.len());
    let mut embedded_tags: Vec<tags::EmbeddedTags> = Vec::with_capacity(audio.len());

    for (index, (path, relative, identity)) in audio.iter().enumerate() {
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned();
        let guess = infer_filename(&file_name);
        // Probe the verified descriptor, never the discovered path: a component
        // replaced after discovery is rejected here, and external tools read the
        // exact inode the pipeline will later publish.
        let embedded = match VerifiedSource::open(root, path, Some(*identity)) {
            Ok(verified) => {
                crate::metrics::WORK.record_tag_probe();
                probe(verified.path()).unwrap_or_default()
            }
            Err(_) => tags::EmbeddedTags::default(),
        };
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
        let m3u_match = m3u.as_ref().and_then(|playlist| {
            playlist.entries.iter().enumerate().find(|(_, entry)| {
                entry.relative_path.eq_ignore_ascii_case(relative)
                    || entry
                        .relative_path
                        .rsplit('/')
                        .next()
                        .is_some_and(|name| name.eq_ignore_ascii_case(&file_name))
            })
        });
        let m3u_entry = m3u_match.map(|(_, entry)| entry);

        let mut conflicts: Vec<&'static str> = Vec::new();
        let mut evidence: Vec<&'static str> = Vec::new();
        if cue_track.is_some() {
            evidence.push("cue");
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

        // CUE and embedded tags are comparable evidence; filename/M3U order are
        // lower-confidence fallbacks, so a difference there is not a contradiction.
        let title = choose(
            "track_title",
            [
                ("cue", cue_track.and_then(|track| track.title.clone())),
                ("tags", embedded.title.clone()),
            ],
            &mut conflicts,
        )
        .or(guess.title.clone());
        let position = choose(
            "track_number",
            [
                ("cue", cue_track.map(|track| track.number)),
                ("tags", embedded.track_number),
            ],
            &mut conflicts,
        )
        .or(m3u_match.and_then(|(index, _)| u16::try_from(index + 1).ok()))
        .or(guess.position);
        let position = position.and_then(|value| TrackNumber::new(value).ok());
        let disc = embedded
            .disc_number
            .and_then(|value| DiscNumber::new(value).ok());
        let perf_candidates: Vec<(&str, Option<String>)> = vec![
            (
                "cue",
                cue_track
                    .and_then(|track| track.performer.clone())
                    .or_else(|| cue_applicable.and_then(|sheet| sheet.performer.clone())),
            ),
            ("tags", embedded.artist.clone()),
        ];
        let performers = choose_performers(perf_candidates, &mut conflicts);
        if embedded.invalid.contains(&"track_number") {
            conflicts.push("track_number");
        }
        if embedded.invalid.contains(&"disc_number") {
            conflicts.push("disc_number");
        }
        if embedded.invalid.contains(&"year") {
            release_conflicts.push("release_year");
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
        });
        embedded_tags.push(embedded);
    }

    // Release-level fields are merged from CUE > NFO > tags > directory, reusing
    // the tag evidence collected above instead of probing every file again.
    let mut album_claims: Vec<String> = Vec::new();
    let mut year_claims: Vec<u16> = Vec::new();
    let mut main_artist_claims: Vec<String> = Vec::new();
    let mut track_artists: Vec<String> = Vec::new();
    for (index, _) in audio.iter().enumerate() {
        let embedded = &embedded_tags[index];
        if let Some(album) = embedded.album.clone() {
            album_claims.push(album);
        }
        if let Some(year) = embedded.year {
            year_claims.push(year);
        }
        if let Some(artist) = embedded.album_artist.clone() {
            main_artist_claims.push(artist);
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
        if track_artists.iter().all(|artist| artist == &first) {
            main_artist_claims.push(first);
        }
    }
    let directory_name = root
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let directory_title = directory_name.map(ToOwned::to_owned);
    // Low-confidence fallback: the owner's release directories are named
    // `[YYYY] Title`. It is applied with `.or()` below, so it never participates
    // in conflict detection and never overrides a sidecar or tag year.
    let directory_year = directory_name.and_then(parse_year_from_name);
    let ancestor_year = ancestor_directory_year(root);

    let title = choose(
        "release_title",
        [
            ("cue", cue_applicable.and_then(|sheet| sheet.title.clone())),
            ("nfo", nfo.as_ref().and_then(|info| info.title.clone())),
            ("tags", dominant(album_claims)),
        ],
        &mut release_conflicts,
    )
    .or(directory_title);
    let main_artist = choose(
        "main_artist",
        [
            (
                "cue",
                cue_applicable.and_then(|sheet| sheet.performer.clone()),
            ),
            ("nfo", nfo.as_ref().and_then(|info| info.artist.clone())),
            ("tags", dominant(main_artist_claims)),
        ],
        &mut release_conflicts,
    );
    let year = choose(
        "release_year",
        [
            ("cue", cue_applicable.and_then(|sheet| sheet.year)),
            ("nfo", nfo.as_ref().and_then(|info| info.year)),
            ("tags", dominant(year_claims.clone())),
        ],
        &mut release_conflicts,
    )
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
        sidecars: SidecarPresence {
            cue: sidecars.contains_key("cue"),
            nfo: sidecars.contains_key("nfo"),
            m3u: sidecars.contains_key("m3u"),
            sfv: sidecars.contains_key("sfv"),
        },
    })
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
            main_artist: MainArtistInput::Billing {
                name: self.main_artist.clone().expect("checked"),
                kind: main_artist_kind,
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
    sidecars: &mut BTreeMap<String, PathBuf>,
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
        } else if matches!(extension.as_str(), "cue" | "nfo" | "m3u" | "m3u8" | "sfv") {
            let key = if extension == "m3u8" {
                "m3u".to_owned()
            } else {
                extension
            };
            sidecars.entry(key).or_insert(path);
        }
    }
    Ok(())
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
    Ok(String::from_utf8_lossy(&bytes).into_owned())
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
            });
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
        for tag in ["title", "artist", "album", "year"] {
            if let Some(value) = simple_tag(raw, tag) {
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
    }
    Ok(info)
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
        return FilenameGuess {
            position: None,
            title: (!stem.is_empty()).then(|| stem.to_owned()),
        };
    }
    let position = digits.parse::<u16>().ok().filter(|value| *value > 0);
    let rest = stem[digits.len()..]
        .trim_start_matches([' ', '-', '.', '_'])
        .trim();
    FilenameGuess {
        position,
        title: (!rest.is_empty()).then(|| rest.to_owned()),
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
        if !result.iter().any(|existing| existing == &value) {
            conflicts.push("track_credits");
        }
    }
    result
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
            (Some('['), Some(']')) | (Some('('), Some(')'))
        );
        let closed_after = matches!(next, Some(']' | ')'));
        let separated = matches!(prev, Some('-' | '\u{2013}' | '\u{2014}' | '_'));
        let whole_name = prev.is_none() && next.is_none();
        let trailing = prev.is_some_and(char::is_whitespace) && next.is_none();
        let (score, allowed) = if wrapped {
            (3u8, (1877..=2200).contains(&year))
        } else if closed_after || separated || whole_name {
            (2, (1877..=2200).contains(&year))
        } else if trailing {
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
        let playlist = parse_m3u("#EXTM3U\n#EXTINF:12,First\n./01 One.mp3\n02.mp3\n").expect("m3u");
        assert_eq!(playlist.entries.len(), 2);
        assert_eq!(playlist.entries[0].relative_path, "01 One.mp3");
        assert_eq!(playlist.entries[0].title.as_deref(), Some("First"));

        assert!(parse_m3u("https://example.test/a.mp3").is_err());
        assert!(parse_m3u("/absolute/a.mp3").is_err());
        assert!(parse_m3u("../escape.mp3").is_err());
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
            ("2023 Title", None),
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
            ("2023 Title", None),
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
}
