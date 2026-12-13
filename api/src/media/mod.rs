//! Media inspection, normalization and publication (S1-02 / V12).
//!
//! Executes the accepted media policy with real tooling:
//!
//! * inspect with `ffprobe` (container, codec, duration, bitrate, rate, channels);
//! * verify decodability with a bounded `ffmpeg` decode to the null muxer, so a
//!   header-only probe is not treated as proof;
//! * **preserve** an existing valid MP3 without re-encoding;
//! * **normalize** accepted non-MP3 audio to MP3 320 kbps CBR at 48 kHz with
//!   libmp3lame, then verify the output before publication;
//! * publish the verified bytes through the storage boundary and report its digest.
//!
//! Packaging/redistribution of `FFmpeg` remains a distribution decision (V20); this
//! module only invokes the installed executables. Tests use generated synthetic
//! audio, never real music.

pub mod fingerprint;
pub mod tag_write;
pub mod tags;

use crate::cancel::CancellationToken;
use crate::storage::{MediaFormat, PublishedObject, StorageError, Volume};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

const HEX: &[u8; 16] = b"0123456789abcdef";

/// Accepted stored profile for normalized audio.
pub const TARGET_BITRATE_KBPS: u16 = 320;
/// Accepted stored sample rate.
pub const TARGET_SAMPLE_RATE_HZ: u32 = 48_000;
/// Tolerance when comparing source and output duration.
pub const DURATION_TOLERANCE_MS: u64 = 750;
/// Wider tolerance for Direct Stream Digital sources.
///
/// A DSD-to-PCM decoder translates the 1-bit stream through a low-pass filter and
/// the MP3 encoder adds its own gapless padding, so a real DSD64 track lands a
/// little over a second away from the probe-reported source duration (measured:
/// 1214 ms on a 4-minute DSD64 track). The stored audio is unchanged; this only
/// stops a correct conversion being rejected as `media.output_invalid`.
pub const DSD_DURATION_TOLERANCE_MS: u64 = 3_000;
/// Base bound for probe/decode subprocesses.
const INSPECT_TIMEOUT: Duration = Duration::from_mins(2);
/// Extra decode time granted per started hour of probed source duration.
const DECODE_TIMEOUT_PER_HOUR: Duration = Duration::from_mins(1);
/// Hard cap for a decode subprocess, even for a very long source.
const MAX_DECODE_TIMEOUT: Duration = Duration::from_mins(30);
/// Base bound for a normalization subprocess.
const NORMALIZE_TIMEOUT: Duration = Duration::from_mins(5);
/// Extra normalization time granted per started hour of source duration.
const NORMALIZE_TIMEOUT_PER_HOUR: Duration = Duration::from_mins(2);
/// Hard cap for a normalization subprocess, even for a very long audiobook.
const MAX_NORMALIZE_TIMEOUT: Duration = Duration::from_hours(1);

/// A codec whose content is speech/voice-over rather than music.
///
/// WMA Voice arrives in `.wma` files but is not a music source, so it is kept out
/// of the conversion path instead of publishing a speech track as music.
const VOICE_ONLY_CODEC: &str = "wmavoice";

/// Scale a subprocess bound by the probed duration, with a hard cap.
fn scaled_timeout(
    base: Duration,
    per_hour: Duration,
    maximum: Duration,
    duration_ms: u64,
) -> Duration {
    let hours = duration_ms.div_ceil(3_600_000);
    let extra = per_hour.saturating_mul(u32::try_from(hours).unwrap_or(u32::MAX));
    base.saturating_add(extra).min(maximum)
}

/// Decode bound for a source of the given probed duration.
fn decode_timeout(duration_ms: u64) -> Duration {
    scaled_timeout(
        INSPECT_TIMEOUT,
        DECODE_TIMEOUT_PER_HOUR,
        MAX_DECODE_TIMEOUT,
        duration_ms,
    )
}

/// Normalization bound for a source of the given probed duration.
fn normalization_timeout(duration_ms: u64) -> Duration {
    scaled_timeout(
        NORMALIZE_TIMEOUT,
        NORMALIZE_TIMEOUT_PER_HOUR,
        MAX_NORMALIZE_TIMEOUT,
        duration_ms,
    )
}
/// Failure reasons for media work.
#[derive(Debug)]
pub enum MediaError {
    /// The external tool is not installed.
    ToolMissing {
        /// Tool name.
        tool: &'static str,
    },
    /// A tool failed.
    ToolFailed {
        /// What was attempted.
        operation: &'static str,
        /// Bounded stderr tail.
        detail: String,
    },
    /// The file is not supported/decodable audio.
    Unsupported {
        /// Why.
        detail: String,
    },
    /// The normalized output did not match the accepted profile.
    OutputInvalid {
        /// Why.
        detail: String,
    },
    /// The fingerprint tool produced unusable evidence.
    FingerprintInvalid {
        /// Why the evidence was refused.
        detail: String,
    },
    /// Filesystem failure.
    Io(std::io::Error),
    /// Storage publication failure.
    Storage(StorageError),
}

impl MediaError {
    fn io(operation: &'static str, path: Option<&Path>, source: &std::io::Error) -> Self {
        // Keep the path in the message bounded; media errors reach structured logs.
        let detail = match path {
            Some(path) => format!("{operation}: {}: {source}", path.display()),
            None => format!("{operation}: {source}"),
        };
        Self::Io(std::io::Error::other(detail))
    }

    /// Stable, log-safe reason code.
    #[must_use]
    pub fn reason_code(&self) -> &'static str {
        match self {
            Self::ToolMissing { .. } => "media.tool_missing",
            Self::ToolFailed { .. } => "media.tool_failed",
            Self::Unsupported { .. } => "media.unsupported",
            Self::OutputInvalid { .. } => "media.output_invalid",
            Self::FingerprintInvalid { .. } => "media.fingerprint_invalid",
            Self::Io(_) => "media.io",
            Self::Storage(_) => "media.storage",
        }
    }
}

impl core::fmt::Display for MediaError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::ToolMissing { tool } => write!(formatter, "{tool} is not installed"),
            Self::ToolFailed { operation, detail } => {
                write!(formatter, "{operation} failed: {detail}")
            }
            Self::Unsupported { detail } => write!(formatter, "unsupported media: {detail}"),
            Self::OutputInvalid { detail } => write!(formatter, "invalid output: {detail}"),
            Self::FingerprintInvalid { detail } => {
                write!(formatter, "invalid audio fingerprint: {detail}")
            }
            Self::Io(error) => write!(formatter, "media I/O error: {error}"),
            Self::Storage(error) => write!(formatter, "storage error: {error}"),
        }
    }
}

impl core::error::Error for MediaError {}

impl From<std::io::Error> for MediaError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<StorageError> for MediaError {
    fn from(error: StorageError) -> Self {
        Self::Storage(error)
    }
}

/// Verified facts about one audio file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaFacts {
    /// Container/format name reported by the probe.
    pub container: String,
    /// Audio codec name.
    pub codec: String,
    /// Measured duration in milliseconds.
    pub duration_ms: u64,
    /// Nominal bitrate in kbps.
    pub bitrate_kbps: Option<u16>,
    /// Sample rate in Hz.
    pub sample_rate_hz: Option<u32>,
    /// Channel count.
    pub channel_count: Option<u8>,
    /// Measured byte size of the inspected file.
    pub byte_size: u64,
    /// Whether a bounded full decode succeeded.
    pub decode_verified: bool,
    /// Observed genre tag text (bounded source evidence, not canonical identity).
    pub genre: Option<String>,
}

impl MediaFacts {
    /// Whether the file is an MP3 that the policy preserves.
    #[must_use]
    pub fn is_mp3(&self) -> bool {
        // The codec is authoritative; a container token alone would mislabel a
        // stream whose codec is not MP3.
        self.codec == "mp3"
    }

    /// Whether the stored facts already match the accepted output profile.
    #[must_use]
    pub fn matches_target_profile(&self) -> bool {
        self.is_mp3()
            && self
                .bitrate_kbps
                .is_some_and(|rate| rate.abs_diff(TARGET_BITRATE_KBPS) <= 2)
            && self.sample_rate_hz == Some(TARGET_SAMPLE_RATE_HZ)
    }
}

/// What the policy decides to do with a source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preparation {
    /// A valid existing MP3: keep its bytes, do not re-encode.
    Preserve,
    /// Accepted non-MP3: normalize to the stored profile.
    Normalize,
    /// Not publishable audio.
    Reject,
}

/// Decide the media action from verified facts.
#[must_use]
pub fn plan(facts: &MediaFacts) -> Preparation {
    if !facts.decode_verified || facts.duration_ms == 0 {
        return Preparation::Reject;
    }
    // WMA Voice is speech/voice-over content, not a music source. It is
    // discovered and probed through `.wma`, then rejected here rather than
    // published as a music track.
    if facts.codec == VOICE_ONLY_CODEC {
        return Preparation::Reject;
    }
    if facts.is_mp3() {
        Preparation::Preserve
    } else {
        Preparation::Normalize
    }
}

fn run_tool_with_cancel<F>(
    command: Command,
    tool: &'static str,
    operation: &'static str,
    timeout: Duration,
    cancelled: &F,
) -> Result<Output, MediaError>
where
    F: Fn() -> bool,
{
    let bounded = crate::subprocess::run(
        command,
        crate::subprocess::OutputLimits {
            stdout: 4 * 1024 * 1024,
            stderr: 64 * 1024,
        },
        timeout,
        cancelled,
    )
    .map_err(|error| match error {
        crate::subprocess::BoundedError::Io(error)
            if error.kind() == std::io::ErrorKind::NotFound =>
        {
            MediaError::ToolMissing { tool }
        }
        crate::subprocess::BoundedError::Io(error) => MediaError::Io(error),
        crate::subprocess::BoundedError::Cancelled => MediaError::ToolFailed {
            operation,
            detail: "cancelled at a subprocess boundary".to_owned(),
        },
        crate::subprocess::BoundedError::Timeout => MediaError::ToolFailed {
            operation,
            detail: format!("subprocess exceeded {} ms", timeout.as_millis()),
        },
        crate::subprocess::BoundedError::DrainTimeout => MediaError::ToolFailed {
            operation,
            detail: "subprocess output pipe did not close".to_owned(),
        },
    })?;
    if bounded.truncated {
        return Err(MediaError::ToolFailed {
            operation,
            detail: "subprocess output exceeded the bounded retention limit".to_owned(),
        });
    }
    Ok(bounded.into_output())
}

/// Inspect a file with `ffprobe` and verify it decodes.
///
/// # Errors
/// Returns [`MediaError`] for a missing tool, unreadable/unprobeable input, or a
/// failed decode.
pub fn inspect(path: &Path) -> Result<MediaFacts, MediaError> {
    inspect_with_cancel(path, &|| false)
}

/// Inspect/decode with a cancellation predicate checked while the child runs.
///
/// # Errors
/// Returns [`MediaError`] for a missing tool, bad media, timeout or cancellation.
pub fn inspect_with_cancel<F>(path: &Path, cancelled: &F) -> Result<MediaFacts, MediaError>
where
    F: Fn() -> bool,
{
    inspect_with_cancel_mode(path, true, cancelled)
}

/// Probe tags and container facts without re-decoding bytes that an earlier
/// verified ingestion already decoded. The caller must confirm the stored
/// identity and compare the returned scalar facts before trusting them.
///
/// # Errors
/// Same as [`inspect_with_cancel`].
pub fn inspect_trusted_with_cancel<F>(path: &Path, cancelled: &F) -> Result<MediaFacts, MediaError>
where
    F: Fn() -> bool,
{
    inspect_with_cancel_mode(path, false, cancelled)
}

fn inspect_with_cancel_mode<F>(
    path: &Path,
    run_decode: bool,
    cancelled: &F,
) -> Result<MediaFacts, MediaError>
where
    F: Fn() -> bool,
{
    crate::metrics::WORK.record_media_probe(run_decode);
    let mut command = Command::new("ffprobe");
    command
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(path);
    let output = run_tool_with_cancel(command, "ffprobe", "inspect", INSPECT_TIMEOUT, cancelled)?;
    if !output.status.success() {
        return Err(MediaError::Unsupported {
            detail: stderr_tail(&output.stderr),
        });
    }
    let document: Value =
        serde_json::from_slice(&output.stdout).map_err(|error| MediaError::Unsupported {
            detail: format!("probe output is not JSON: {error}"),
        })?;
    let streams = document["streams"].as_array().cloned().unwrap_or_default();
    let audio = streams
        .iter()
        .find(|stream| stream["codec_type"] == "audio")
        .ok_or_else(|| MediaError::Unsupported {
            detail: "no audio stream".to_owned(),
        })?;
    let format = &document["format"];
    let duration_ms = format["duration"]
        .as_str()
        .and_then(|value| value.parse::<f64>().ok())
        .and_then(|seconds| std::time::Duration::try_from_secs_f64(seconds).ok())
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        });
    let bitrate_kbps = audio["bit_rate"]
        .as_str()
        .and_then(|value| value.parse::<u64>().ok())
        .or_else(|| {
            format["bit_rate"]
                .as_str()
                .and_then(|value| value.parse::<u64>().ok())
        })
        .and_then(|bits| u16::try_from((bits + 500) / 1_000).ok());
    let byte_size = std::fs::metadata(path)
        .map_err(|error| MediaError::io("stat media source", Some(path), &error))?
        .len();
    // The probe itself stays on the fixed short bound; only the full decode
    // scales with the content duration so long books and large DSD transfers are
    // not rejected solely by a wall-clock limit.
    let decode_bound = decode_timeout(duration_ms);
    let tags = &format["tags"];
    let genre = ["genre", "GENRE", "Genre"]
        .iter()
        .find_map(|key| tags[*key].as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.chars().take(200).collect::<String>());
    let facts = MediaFacts {
        container: format["format_name"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        codec: audio["codec_name"].as_str().unwrap_or_default().to_owned(),
        duration_ms,
        bitrate_kbps,
        sample_rate_hz: audio["sample_rate"]
            .as_str()
            .and_then(|value| value.parse::<u32>().ok()),
        channel_count: audio["channels"]
            .as_u64()
            .and_then(|value| u8::try_from(value).ok()),
        byte_size,
        decode_verified: if run_decode {
            verify_decode(path, cancelled, decode_bound)?
        } else {
            true
        },
        genre,
    };
    Ok(facts)
}

fn verify_decode<F>(path: &Path, cancelled: &F, timeout: Duration) -> Result<bool, MediaError>
where
    F: Fn() -> bool,
{
    let mut command = Command::new("ffmpeg");
    // Audio streams only. An attached cover picture is not audio, and a damaged
    // `mjpeg` attachment must never mark a perfectly decodable track as
    // `audio_invalid` (ADR-0078 V02).
    command
        .args(["-nostdin", "-v", "error", "-xerror", "-i"])
        .arg(path)
        .args(["-map", "0:a:0", "-f", "null", "-"]);
    let output = run_tool_with_cancel(command, "ffmpeg", "decode", timeout, cancelled)?;
    Ok(output.status.success())
}

/// Normalize a source to the accepted stored profile and verify the output.
///
/// # Errors
/// Returns [`MediaError`] when the tool fails or the output does not match the
/// accepted profile/duration.
pub fn normalize(source: &Path, destination: &Path) -> Result<MediaFacts, MediaError> {
    normalize_with_cancel(source, destination, &|| false)
}

/// Normalize with a cancellation predicate checked while the child runs.
///
/// # Errors
/// Returns [`MediaError`] for tool/profile/timeout/cancellation failures.
pub fn normalize_with_cancel<F>(
    source: &Path,
    destination: &Path,
    cancelled: &F,
) -> Result<MediaFacts, MediaError>
where
    F: Fn() -> bool,
{
    let source_facts = inspect(source)?;
    normalize_verified_with_cancel(source, &source_facts, destination, cancelled)
}

/// Normalize with already verified source facts.
///
/// The caller that already inspected the source (for example an ingestion
/// pipeline) reuses those facts so the same file is not probed and fully
/// decoded twice. The produced output is still independently inspected before it
/// can be published.
///
/// # Errors
/// Returns [`MediaError`] for tool/profile/timeout/cancellation failures.
pub fn normalize_verified_with_cancel<F>(
    source: &Path,
    source_facts: &MediaFacts,
    destination: &Path,
    cancelled: &F,
) -> Result<MediaFacts, MediaError>
where
    F: Fn() -> bool,
{
    let mut command = Command::new("ffmpeg");
    command
        .args(["-nostdin", "-v", "error", "-y", "-i"])
        .arg(source)
        .args([
            "-map",
            "0:a:0",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "320k",
            "-ar",
            "48000",
        ]);
    // MP3 carries at most two channels. Downmix a multichannel source instead of
    // failing the conversion; mono and stereo keep their layout.
    if source_facts
        .channel_count
        .is_some_and(|channels| channels > 2)
    {
        command.args(["-ac", "2"]);
    }
    command.arg(destination);
    let normalize_bound = normalization_timeout(source_facts.duration_ms);
    let output = run_tool_with_cancel(command, "ffmpeg", "normalize", normalize_bound, cancelled)?;
    if !output.status.success() {
        return Err(MediaError::ToolFailed {
            operation: "normalize",
            detail: stderr_tail(&output.stderr),
        });
    }
    let facts = inspect(destination)?;
    if !facts.matches_target_profile() {
        return Err(MediaError::OutputInvalid {
            detail: format!(
                "expected mp3 {TARGET_BITRATE_KBPS} kbps / {TARGET_SAMPLE_RATE_HZ} Hz, got {} kbps / {:?} Hz",
                facts.bitrate_kbps.unwrap_or(0),
                facts.sample_rate_hz
            ),
        });
    }
    if source_facts.duration_ms.abs_diff(facts.duration_ms) > duration_tolerance_ms(source_facts) {
        return Err(MediaError::OutputInvalid {
            detail: "output duration differs from the source".to_owned(),
        });
    }
    Ok(facts)
}

/// Duration tolerance for a source of the given facts.
///
/// DSD sources accept a wider window because the DSD-to-PCM filter and the MP3
/// encoder padding legitimately move the reported duration (ADR-0068). Every
/// other source keeps the strict window that catches truncated output.
#[must_use]
pub fn duration_tolerance_ms(source_facts: &MediaFacts) -> u64 {
    if is_dsd_codec(&source_facts.codec) {
        DSD_DURATION_TOLERANCE_MS
    } else {
        DURATION_TOLERANCE_MS
    }
}

/// Whether an `ffprobe` codec name is Direct Stream Digital.
///
/// `dst` is DST-compressed DSD inside a DSDIFF container; `FFmpeg` decodes it to
/// PCM through the same DSD path, so it gets the DSD duration window and
/// lossless lineage.
#[must_use]
pub fn is_dsd_codec(codec: &str) -> bool {
    matches!(
        codec,
        "dsd_lsbf" | "dsd_msbf" | "dsd_lsbf_planar" | "dsd_msbf_planar" | "dst"
    )
}

/// Publish a file's bytes through the storage boundary and return its facts.
///
/// # Errors
/// Returns [`MediaError`] for I/O, digest computation or storage failure.
pub fn publish_file(
    volume: &Volume,
    owner_epoch: u64,
    path: &Path,
    format: MediaFormat,
) -> Result<(PublishedObject, String), MediaError> {
    let digest = digest_of(path)?;
    let handle = File::open(path)?;
    let published = volume.publish(owner_epoch, &digest, format, handle)?;
    Ok((published, digest))
}

/// Lowercase SHA-256 hex of a file.
///
/// # Errors
/// Returns [`MediaError::Io`] when the file cannot be read.
pub fn digest_of(path: &Path) -> Result<String, MediaError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    let mut bytes_read = 0_u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        bytes_read = bytes_read.saturating_add(u64::try_from(read).unwrap_or(u64::MAX));
        hasher.update(&buffer[..read]);
    }
    crate::metrics::WORK.record_hash(bytes_read);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push(char::from(HEX[usize::from(byte >> 4)]));
        out.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    Ok(out)
}

/// Outcome of one media preparation/publish step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaStep {
    /// Verified facts of the source.
    pub source: MediaFacts,
    /// Verified facts of the published object.
    pub published_facts: MediaFacts,
    /// Published object reference.
    pub published: PublishedObject,
    /// Content digest of the published bytes.
    pub digest: String,
    /// Content digest of the inspected source (before any conversion).
    pub source_digest: String,
    /// Whether normalization ran (false means existing MP3 was preserved).
    pub normalized: bool,
    /// Measured wall time of the step in milliseconds.
    pub elapsed_ms: u64,
}

/// Inspect a source, apply the media policy and publish the verified result.
///
/// Existing valid MP3 is published without re-encoding; accepted non-MP3 is
/// normalized into `workspace` and then published. The result carries both source
/// and output facts plus the measured step duration for capture/metrics.
///
/// # Errors
/// Returns [`MediaError`] for unsupported/damaged input, tool or output failure,
/// or storage publication failure.
pub fn prepare_and_publish(
    volume: &Volume,
    owner_epoch: u64,
    source: &Path,
    workspace: &WorkDir,
) -> Result<MediaStep, MediaError> {
    prepare_and_publish_in(volume, owner_epoch, source, workspace.path())
}

/// Inspect, apply the media policy and publish using a plain workspace path.
///
/// This is the blocking core used by [`prepare_and_publish`] and the worker's
/// `spawn_blocking` boundary; the [`WorkDir`] owner remains responsible for
/// cleanup.
///
/// # Errors
/// Same as [`prepare_and_publish`].
pub fn prepare_and_publish_in(
    volume: &Volume,
    owner_epoch: u64,
    source: &Path,
    workspace: &Path,
) -> Result<MediaStep, MediaError> {
    let source_digest = digest_of(source)?;
    let source_facts = inspect(source)?;
    prepare_and_publish_verified_in(
        volume,
        owner_epoch,
        source,
        &source_facts,
        &source_digest,
        workspace,
    )
}

/// Publish using media facts and a source digest the caller already verified.
///
/// This is the single-pass form used by the ingestion pipeline: one digest read
/// and one probe/decode establish the source facts, and a preserved MP3 reuses
/// the source digest instead of hashing the same bytes again. Every publication
/// still verifies the written bytes against the presented digest inside the
/// storage boundary, so a source that changed after inspection is rejected. The
/// normalization profile still inspects its new output and revalidates the source
/// digest after encoding.
///
/// # Errors
/// Same as [`prepare_and_publish_in`].
pub fn prepare_and_publish_verified_in(
    volume: &Volume,
    owner_epoch: u64,
    source: &Path,
    source_facts: &MediaFacts,
    source_digest: &str,
    workspace: &Path,
) -> Result<MediaStep, MediaError> {
    let started = std::time::Instant::now();
    let (published, digest, published_facts, normalized) = match plan(source_facts) {
        Preparation::Reject => {
            return Err(MediaError::Unsupported {
                detail: "input is not publishable audio under the policy".to_owned(),
            });
        }
        Preparation::Preserve => {
            let handle = File::open(source)?;
            let published = volume.publish(owner_epoch, source_digest, MediaFormat::Mp3, handle)?;
            (
                published,
                source_digest.to_owned(),
                source_facts.clone(),
                false,
            )
        }
        Preparation::Normalize => {
            let output = workspace.join(scratch_name("normalized"));
            let published_facts =
                normalize_verified_with_cancel(source, source_facts, &output, &|| false)?;
            let (published, digest) = publish_file(volume, owner_epoch, &output, MediaFormat::Mp3)?;
            // The source bytes must not change between discovery and the report
            // that claims this digest; reject rather than mislabel lineage.
            if digest_of(source)? != source_digest {
                return Err(MediaError::Io(std::io::Error::other(
                    "source changed during normalization",
                )));
            }
            (published, digest, published_facts, true)
        }
    };
    Ok(MediaStep {
        source: source_facts.clone(),
        published_facts,
        published,
        digest,
        source_digest: source_digest.to_owned(),
        normalized,
        elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    })
}

fn join_error(operation: &'static str, error: &tokio::task::JoinError) -> MediaError {
    MediaError::Io(std::io::Error::other(format!(
        "blocking {operation} task failed: {error}"
    )))
}

/// Inspect a file on the blocking pool, observing cancellation.
///
/// # Errors
/// Same as [`inspect_with_cancel`] plus a blocking-task join failure.
pub async fn inspect_task(
    path: PathBuf,
    cancelled: CancellationToken,
) -> Result<MediaFacts, MediaError> {
    tokio::task::spawn_blocking(move || inspect_with_cancel(&path, &|| cancelled.is_cancelled()))
        .await
        .map_err(|error| join_error("media inspection", &error))?
}

/// Probe-only inspection for exact bytes already verified by an earlier
/// ingestion.
///
/// # Errors
/// Same as [`inspect_task`].
pub async fn inspect_task_trusted(
    path: PathBuf,
    cancelled: CancellationToken,
) -> Result<MediaFacts, MediaError> {
    tokio::task::spawn_blocking(move || {
        inspect_trusted_with_cancel(&path, &|| cancelled.is_cancelled())
    })
    .await
    .map_err(|error| join_error("media inspection", &error))?
}

/// Hash a file on the blocking pool.
///
/// # Errors
/// Same as [`digest_of`] plus a blocking-task join failure.
pub async fn digest_of_task(path: PathBuf) -> Result<String, MediaError> {
    tokio::task::spawn_blocking(move || digest_of(&path))
        .await
        .map_err(|error| join_error("digest", &error))?
}

/// Normalize a file on the blocking pool, observing cancellation.
///
/// # Errors
/// Same as [`normalize_with_cancel`] plus a blocking-task join failure.
pub async fn normalize_task(
    source: PathBuf,
    destination: PathBuf,
    cancelled: CancellationToken,
) -> Result<MediaFacts, MediaError> {
    tokio::task::spawn_blocking(move || {
        normalize_with_cancel(&source, &destination, &|| cancelled.is_cancelled())
    })
    .await
    .map_err(|error| join_error("normalization", &error))?
}

/// Normalize on the blocking pool using already verified source facts.
///
/// Avoids a second probe/decode of the same source while still verifying the
/// produced output.
///
/// # Errors
/// Same as [`normalize_verified_with_cancel`] plus a blocking-task join failure.
pub async fn normalize_task_verified(
    source: PathBuf,
    source_facts: MediaFacts,
    destination: PathBuf,
    cancelled: CancellationToken,
) -> Result<MediaFacts, MediaError> {
    tokio::task::spawn_blocking(move || {
        normalize_verified_with_cancel(&source, &source_facts, &destination, &|| {
            cancelled.is_cancelled()
        })
    })
    .await
    .map_err(|error| join_error("normalization", &error))?
}

/// Inspect, plan and publish on the blocking pool.
///
/// The async job task stays free to heartbeat its lease while hashing, probing,
/// decoding, normalizing and publishing happen here.
///
/// # Errors
/// Same as [`prepare_and_publish_in`] plus a blocking-task join failure.
pub async fn prepare_and_publish_task(
    volume: Volume,
    owner_epoch: u64,
    source: PathBuf,
    workspace: PathBuf,
) -> Result<MediaStep, MediaError> {
    tokio::task::spawn_blocking(move || {
        prepare_and_publish_in(&volume, owner_epoch, &source, &workspace)
    })
    .await
    .map_err(|error| join_error("media publication", &error))?
}

/// Publish on the blocking pool using facts and a digest already verified by the
/// caller (single-pass ingestion).
///
/// # Errors
/// Same as [`prepare_and_publish_verified_in`] plus a blocking-task join failure.
pub async fn prepare_and_publish_task_verified(
    volume: Volume,
    owner_epoch: u64,
    source: PathBuf,
    source_facts: MediaFacts,
    source_digest: String,
    workspace: PathBuf,
) -> Result<MediaStep, MediaError> {
    tokio::task::spawn_blocking(move || {
        prepare_and_publish_verified_in(
            &volume,
            owner_epoch,
            &source,
            &source_facts,
            &source_digest,
            &workspace,
        )
    })
    .await
    .map_err(|error| join_error("media publication", &error))?
}

/// A temporary media working directory that cleans itself up.
///
/// Each ingest/normalize operation owns its `WorkDir` exclusively (production
/// job handlers create one per job); normalization scratch names are unique
/// per call so operations that ever share a directory cannot clobber each
/// other's scratch files.
#[derive(Debug)]
pub struct WorkDir {
    path: PathBuf,
}

/// Collision-resistant scratch file name inside a [`WorkDir`].
fn scratch_name(prefix: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    format!("{prefix}-{}-{nanos:x}.mp3", std::process::id())
}

impl WorkDir {
    /// Create a unique working directory.
    ///
    /// # Errors
    /// Returns [`MediaError::Io`] when the directory cannot be created.
    pub fn create(tag: &str) -> Result<Self, MediaError> {
        let path = std::env::temp_dir().join(format!(
            "melodee-media-{tag}-{}-{}",
            std::process::id(),
            melodee_domain::public_id::PublicId::<melodee_domain::kind::StorageVolume>::generate()
        ));
        std::fs::create_dir_all(&path)?;
        Ok(Self { path })
    }

    /// The directory path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// A child path.
    #[must_use]
    pub fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn stderr_tail(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let trimmed = text.trim();
    trimmed
        .chars()
        .rev()
        .take(400)
        .collect::<String>()
        .chars()
        .rev()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(codec: &str, bitrate: u16, rate: u32, decoded: bool) -> MediaFacts {
        MediaFacts {
            container: "mp3".to_owned(),
            codec: codec.to_owned(),
            duration_ms: 2_000,
            bitrate_kbps: Some(bitrate),
            sample_rate_hz: Some(rate),
            channel_count: Some(2),
            byte_size: 4096,
            decode_verified: decoded,
            genre: None,
        }
    }

    #[test]
    fn policy_preserves_mp3_and_normalizes_other_formats() {
        assert_eq!(
            plan(&facts("mp3", 320, 48_000, true)),
            Preparation::Preserve
        );
        assert_eq!(
            plan(&facts("mp3", 128, 44_100, true)),
            Preparation::Preserve
        );
        let mut flac = facts("flac", 900, 44_100, true);
        flac.container = "flac".to_owned();
        assert_eq!(plan(&flac), Preparation::Normalize);
        assert_eq!(plan(&facts("mp3", 320, 48_000, false)), Preparation::Reject);
    }

    #[test]
    fn target_profile_is_explicit() {
        assert!(facts("mp3", 320, 48_000, true).matches_target_profile());
        assert!(!facts("mp3", 128, 48_000, true).matches_target_profile());
        assert!(!facts("flac", 320, 48_000, true).matches_target_profile());
    }

    #[test]
    fn dsd_sources_get_the_wider_duration_window() {
        // A real DSD64 to MP3 conversion moved the reported duration by 1214 ms
        // on a 4-minute track, which the strict 750 ms window rejected as
        // media.output_invalid. DSD keeps a wider window; everything else keeps
        // the strict one so truncated output is still caught.
        for codec in [
            "dsd_lsbf",
            "dsd_msbf",
            "dsd_lsbf_planar",
            "dsd_msbf_planar",
            "dst",
        ] {
            assert!(is_dsd_codec(codec), "{codec} must be recognized as DSD");
            assert_eq!(
                duration_tolerance_ms(&facts(codec, 5_645, 352_800, true)),
                DSD_DURATION_TOLERANCE_MS
            );
        }
        for codec in ["flac", "mp3", "wavpack", "pcm_s16le"] {
            assert!(!is_dsd_codec(codec));
            assert_eq!(
                duration_tolerance_ms(&facts(codec, 900, 44_100, true)),
                DURATION_TOLERANCE_MS
            );
        }
    }

    #[test]
    fn wma_voice_is_not_a_music_source() {
        // WMA Voice is speech/voice-over content, not music. It is discovered in
        // a `.wma` file but must be rejected instead of published as a music
        // track; ordinary WMA v1/v2/Pro remains convertible.
        assert_eq!(
            plan(&facts("wmavoice", 32, 8_000, true)),
            Preparation::Reject
        );
        assert_eq!(
            plan(&facts("wmav2", 192, 44_100, true)),
            Preparation::Normalize
        );
    }

    #[test]
    fn subprocess_bounds_scale_with_duration_and_are_capped() {
        assert_eq!(decode_timeout(0), Duration::from_mins(2));
        assert_eq!(decode_timeout(3_600_000), Duration::from_mins(3));
        assert_eq!(decode_timeout(36_000_000), Duration::from_mins(12));
        assert_eq!(decode_timeout(3_600_000_000), MAX_DECODE_TIMEOUT);

        assert_eq!(normalization_timeout(0), Duration::from_mins(5));
        assert_eq!(normalization_timeout(3_600_000), Duration::from_mins(7));
        assert_eq!(normalization_timeout(36_000_000), Duration::from_mins(25));
        assert_eq!(normalization_timeout(3_600_000_000), MAX_NORMALIZE_TIMEOUT);
    }
}

#[cfg(test)]
mod subprocess_tests {
    use super::*;

    #[test]
    fn cancelled_subprocess_is_killed_and_reported() {
        let mut command = Command::new("sleep");
        command.arg("30");
        let started = std::time::Instant::now();
        let error =
            run_tool_with_cancel(command, "sleep", "test", Duration::from_secs(30), &|| true)
                .expect_err("must cancel");
        assert!(matches!(
            error,
            MediaError::ToolFailed {
                operation: "test",
                ..
            }
        ));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn timed_out_subprocess_is_killed_and_reported() {
        let mut command = Command::new("sleep");
        command.arg("30");
        let started = std::time::Instant::now();
        let error =
            run_tool_with_cancel(command, "sleep", "test", Duration::from_millis(50), &|| {
                false
            })
            .expect_err("must time out");
        assert!(matches!(
            error,
            MediaError::ToolFailed {
                operation: "test",
                ..
            }
        ));
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
