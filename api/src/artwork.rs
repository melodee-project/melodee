//! Artwork import and precomputed delivery derivatives (S2-05/S2-03).
//!
//! The authoritative image and every derivative are published as auxiliary files
//! through the storage boundary; only digests, dimensions and relative paths are
//! stored in PostgreSQL. Derivative recipes are explicit and versioned so a size
//! can be regenerated and a stale URL cannot silently change bytes.

use std::fs;
use std::path::Path;
use std::process::Command;

use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::reporting::Timestamp;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::storage::{StorageError, Volume};
use crate::store::StoreError;

/// Derivative recipe identity.
pub const RECIPE: &str = "v1";
/// Supported square delivery sizes.
pub const SIZES: [u32; 3] = [100, 250, 500];
/// Maximum accepted source dimension.
const MAX_DIMENSION: u32 = 12_000;
/// Maximum accepted source pixels.
const MAX_PIXELS: u64 = 80_000_000;

/// Built-in Release/Track placeholder, derived from the legacy Melodee cover.
///
/// A client that asks for artwork for an owner without a registered image must
/// still receive an image rather than a 404; several players treat an image
/// failure as a fatal display error.
const DEFAULT_RELEASE_ARTWORK: &[u8] = include_bytes!("../assets/artwork/release.jpg");
/// Built-in Artist placeholder, derived from the legacy Melodee artist image.
const DEFAULT_ARTIST_ARTWORK: &[u8] = include_bytes!("../assets/artwork/artist.jpg");

/// Role of an artwork row within an owner's artwork set (ADR-0054).
///
/// `Primary` keeps the replace-current semantics every owner artwork had
/// before; `Additional` rows store extra ingested imagery (legacy multi-image
/// artist/release photos) without retiring or replacing anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtworkRole {
    /// The single primary artwork displayed and delivered for an owner.
    Primary,
    /// Additional ingested imagery; never replaces the primary artwork.
    Additional,
}

impl ArtworkRole {
    /// Stable storage value.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Additional => "additional",
        }
    }
}

/// Image purpose, independent of the storage role (primary or additional).
///
/// A purpose never authorizes replacement or deletion by itself. It narrows
/// discovery, exclusions and provider selection so a logo, back cover or disc
/// label cannot satisfy a front-cover or portrait requirement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtworkPurpose {
    /// Release front cover.
    Front,
    /// Release back cover.
    Back,
    /// Booklet or inlay page.
    Booklet,
    /// Digipack/package panel.
    Packaging,
    /// Disc face.
    Disc,
    /// Vinyl/CD label.
    Label,
    /// Matrix or runout scan.
    Matrix,
    /// Artist portrait or group photograph.
    ArtistPortrait,
    /// Artist logo or wordmark.
    ArtistLogo,
    /// Another visual type.
    Other,
    /// Not yet classified; retained for review.
    Unknown,
}

/// Parse a purpose accepted for managed artwork requests.
#[must_use]
pub fn approved_purpose(value: &str) -> Option<ArtworkPurpose> {
    ArtworkPurpose::parse(value).filter(|purpose| {
        matches!(
            purpose,
            ArtworkPurpose::Front | ArtworkPurpose::ArtistPortrait | ArtworkPurpose::ArtistLogo
        )
    })
}

impl ArtworkPurpose {
    /// Every accepted purpose in stable storage order.
    pub const ALL: [Self; 11] = [
        Self::Front,
        Self::Back,
        Self::Booklet,
        Self::Packaging,
        Self::Disc,
        Self::Label,
        Self::Matrix,
        Self::ArtistPortrait,
        Self::ArtistLogo,
        Self::Other,
        Self::Unknown,
    ];

    /// Stable storage value.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Front => "front",
            Self::Back => "back",
            Self::Booklet => "booklet",
            Self::Packaging => "packaging",
            Self::Disc => "disc",
            Self::Label => "label",
            Self::Matrix => "matrix",
            Self::ArtistPortrait => "artist_portrait",
            Self::ArtistLogo => "artist_logo",
            Self::Other => "other",
            Self::Unknown => "unknown",
        }
    }

    /// Parse a stable storage value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|purpose| purpose.as_str() == value)
    }

    /// The default purpose for an owner's primary artwork.
    #[must_use]
    pub fn primary_for(owner: OwnerKind) -> Self {
        match owner {
            OwnerKind::Artist => Self::ArtistPortrait,
            OwnerKind::Release => Self::Front,
            OwnerKind::Track | OwnerKind::Playlist | OwnerKind::Account | OwnerKind::Curation => {
                Self::Other
            }
        }
    }
}

/// Conditional publication expectation.
///
/// The check and the primary/additional swap happen under the same owner lock
/// and transaction. Preparation of original bytes and derivatives happens
/// before the lock so no database transaction spans file/network work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicationExpectation {
    /// Existing catalog behavior: replace the current primary (or append an
    /// additional image), used by explicit operator upload/fetch.
    Unconditional,
    /// Publish only when the owner has no current primary of the purpose.
    Missing,
    /// Replace exactly this current primary revision, or do nothing.
    ReplacePrimary {
        /// Expected current primary public id.
        public_id: PublicId<kind::Artwork>,
        /// Expected current primary revision.
        revision: i32,
    },
    /// Replace exactly this current additional revision, preserving the primary
    /// and every other additional image.
    ReplaceAdditional {
        /// Expected additional artwork public id.
        public_id: PublicId<kind::Artwork>,
        /// Expected additional revision.
        revision: i32,
    },
}

/// Outcome of a conditional publication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublicationOutcome {
    /// A new artwork revision was committed.
    Published(ArtworkRecord),
    /// A missing-only request found a current primary already present.
    AlreadySatisfied,
    /// The expected owner, lock, primary or additional revision changed.
    Stale {
        /// Stable safe reason code.
        reason: &'static str,
    },
}

/// Compact provenance persisted atomically with an artwork revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublicationProvenance<'a> {
    /// Provider or origin label (`cover_art_archive`, `fanart.tv`, `local`, ...).
    pub provider: &'a str,
    /// Typed external entity kind, when one was used.
    pub entity_kind: Option<&'a str>,
    /// External entity id, when one was used.
    pub external_id: Option<&'a str>,
    /// Provider-side image id.
    pub provider_image_id: Option<&'a str>,
    /// Safe source reference; credentials and query strings must be removed.
    pub source_reference: Option<&'a str>,
    /// Attribution text required by the provider or license.
    pub attribution: Option<&'a str>,
    /// Compact decision evidence (identity checks, rejected candidates).
    pub decision_evidence: Option<&'a str>,
    /// Policy version applied to the decision.
    pub policy_version: &'a str,
    /// Match confidence (`verified`, `corroborated`, `local`, ...).
    pub match_confidence: Option<&'a str>,
}
/// Built-in Playlist placeholder, derived from the legacy Melodee playlist image.
const DEFAULT_PLAYLIST_ARTWORK: &[u8] = include_bytes!("../assets/artwork/playlist.jpg");

type OwnerRevisions = std::collections::BTreeMap<(String, Uuid), (i32, Vec<(i64, i32)>)>;

/// Artwork owner kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerKind {
    /// Artist image.
    Artist,
    /// Release cover.
    Release,
    /// Track image.
    Track,
    /// Playlist cover.
    Playlist,
    /// Account avatar.
    Account,
    /// Curation cover override.
    Curation,
}

impl OwnerKind {
    /// Stable name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Artist => "artist",
            Self::Release => "release",
            Self::Track => "track",
            Self::Playlist => "playlist",
            Self::Account => "account",
            Self::Curation => "curation",
        }
    }

    /// Parse a stable owner name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "artist" => Some(Self::Artist),
            "release" => Some(Self::Release),
            "track" => Some(Self::Track),
            "playlist" => Some(Self::Playlist),
            "account" => Some(Self::Account),
            "curation" => Some(Self::Curation),
            _ => None,
        }
    }

    fn table(self) -> &'static str {
        match self {
            Self::Artist => "artist",
            Self::Release => "release",
            Self::Track => "track",
            Self::Playlist => "playlist",
            Self::Account => "account",
            Self::Curation => "curation",
        }
    }
}

/// Built-in placeholder bytes used when an owner has no registered artwork.
///
/// Track artwork falls back to the Release cover because a Track's visual
/// identity is its Release.
#[must_use]
pub fn default_artwork(kind: OwnerKind) -> &'static [u8] {
    match kind {
        OwnerKind::Artist | OwnerKind::Account => DEFAULT_ARTIST_ARTWORK,
        OwnerKind::Release | OwnerKind::Track => DEFAULT_RELEASE_ARTWORK,
        OwnerKind::Playlist | OwnerKind::Curation => DEFAULT_PLAYLIST_ARTWORK,
    }
}

/// Nearest served derivative size that does not exceed a client request.
///
/// The immutable derivative route only stores 100/250/500. Compatibility
/// clients may ask for any `size`/`maxHeight`; mapping it here prevents a
/// perfectly present cover from becoming a 404 for an unlisted width.
#[must_use]
pub fn delivery_size(requested: u32) -> u32 {
    SIZES
        .iter()
        .copied()
        .filter(|size| *size <= requested)
        .max()
        .unwrap_or(SIZES[0])
}

/// Artwork failure.
#[derive(Debug)]
pub enum ArtworkError {
    /// Invalid/unsupported image input.
    Invalid(String),
    /// Image processing failed.
    Process(String),
    /// Storage failure.
    Storage(StorageError),
    /// Database failure.
    Store(StoreError),
    /// Owner does not exist.
    NotFound,
}

impl core::fmt::Display for ArtworkError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Invalid(detail) => write!(formatter, "invalid image: {detail}"),
            Self::Process(detail) => write!(formatter, "image processing failed: {detail}"),
            Self::Storage(error) => write!(formatter, "{error}"),
            Self::Store(error) => write!(formatter, "{error}"),
            Self::NotFound => formatter.write_str("artwork owner not found"),
        }
    }
}

impl core::error::Error for ArtworkError {}

impl From<StorageError> for ArtworkError {
    fn from(error: StorageError) -> Self {
        Self::Storage(error)
    }
}

impl From<StoreError> for ArtworkError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<sqlx::Error> for ArtworkError {
    fn from(error: sqlx::Error) -> Self {
        Self::Store(StoreError::Database(error))
    }
}

/// One generated derivative.
#[derive(Debug, Clone)]
pub struct VariantBytes {
    /// Width and height (square).
    pub size: u32,
    /// Bytes.
    pub bytes: Vec<u8>,
    /// SHA-256 hex.
    pub digest: String,
}

/// Validated source and its derivatives.
#[derive(Debug, Clone)]
pub struct PreparedImage {
    /// Source width.
    pub width: u32,
    /// Source height.
    pub height: u32,
    /// Source digest.
    pub digest: String,
    /// Source media type.
    pub media_type: String,
    /// Source bytes.
    pub original: Vec<u8>,
    /// Generated variants.
    pub variants: Vec<VariantBytes>,
    /// Compact visual fingerprint (dHash + average RGB) for conservative
    /// duplicate/re-encode comparisons, when computable.
    pub visual_fingerprint: Option<String>,
}

/// Stored artwork identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtworkRecord {
    /// Public id.
    pub public_id: PublicId<kind::Artwork>,
    /// Revision.
    pub revision: i32,
    /// Source width.
    pub width: u32,
    /// Source height.
    pub height: u32,
    /// Available sizes.
    pub sizes: Vec<u32>,
    /// Purpose of this image.
    pub purpose: ArtworkPurpose,
    /// Storage role.
    pub role: ArtworkRole,
}

/// Stored derivative reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantRecord {
    /// Volume key.
    pub volume_id: i64,
    /// Relative path.
    pub relative_path: String,
    /// Digest.
    pub digest: String,
    /// Bytes.
    pub byte_size: u64,
}

fn sha256_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn process_error(step: &str, output: &std::process::Output) -> ArtworkError {
    let detail = String::from_utf8_lossy(&output.stderr);
    ArtworkError::Process(format!(
        "{step}: {}",
        detail.trim().chars().take(300).collect::<String>()
    ))
}

fn run_tool(command: Command, step: &str) -> Result<std::process::Output, ArtworkError> {
    let bounded = crate::subprocess::run(
        command,
        crate::subprocess::OutputLimits {
            stdout: 64 * 1024,
            stderr: 64 * 1024,
        },
        std::time::Duration::from_secs(30),
        &|| false,
    )
    .map_err(|error| ArtworkError::Process(format!("{step}: {error:?}")))?;
    if bounded.truncated {
        return Err(ArtworkError::Process(format!(
            "{step}: output exceeded the bounded retention limit"
        )));
    }
    Ok(bounded.into_output())
}

fn probe_dimensions(path: &Path) -> Result<(u32, u32), ArtworkError> {
    // ffprobe reports the coded dimensions and does not apply EXIF/display
    // orientation. Decode the first frame through the same autorotating
    // pipeline used for derivatives and take the post-filter dimensions.
    let mut command = Command::new("ffmpeg");
    command
        .args(["-v", "info", "-hide_banner", "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-vf", "showinfo", "-f", "null", "-"]);
    let output = run_tool(command, "ffmpeg-probe")?;
    if !output.status.success() {
        return Err(ArtworkError::Invalid(
            "image could not be decoded".to_owned(),
        ));
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let dimensions = stderr.lines().find_map(|line| {
        if !line.contains("Parsed_showinfo") {
            return None;
        }
        let start = line.find(" s:")?;
        let token = line[start + 3..].split_whitespace().next()?;
        let (width, height) = token.split_once('x')?;
        Some((width.parse::<u32>().ok()?, height.parse::<u32>().ok()?))
    });
    let Some((width, height)) = dimensions else {
        return Err(ArtworkError::Invalid(
            "image dimensions are missing".to_owned(),
        ));
    };
    if width == 0
        || height == 0
        || width > MAX_DIMENSION
        || height > MAX_DIMENSION
        || u64::from(width).saturating_mul(u64::from(height)) > MAX_PIXELS
    {
        return Err(ArtworkError::Invalid(
            "image dimensions exceed the accepted bounds".to_owned(),
        ));
    }
    Ok((width, height))
}

fn generate_variant(input: &Path, output: &Path, size: u32) -> Result<(), ArtworkError> {
    let filter =
        format!("scale={size}:{size}:force_original_aspect_ratio=increase,crop={size}:{size}");
    let mut command = Command::new("ffmpeg");
    command
        .args(["-v", "error", "-y", "-i"])
        .arg(input)
        .args(["-vf", &filter, "-frames:v", "1", "-q:v", "3"])
        .arg(output);
    let result = run_tool(command, "ffmpeg")?;
    if !result.status.success() {
        return Err(process_error("ffmpeg", &result));
    }
    Ok(())
}

/// Validate a source image for ingestion, account avatars or provider fetch.
///
/// These paths intentionally remain limited to JPEG and PNG (ADR-0049-C04);
/// catalog artwork uploads use [`prepare_catalog_upload`], which also accepts
/// WebP originals while producing the same JPEG delivery derivatives.
///
/// # Errors
/// Returns [`ArtworkError::Invalid`] for unsupported/corrupt/oversized images and
/// [`ArtworkError::Process`] when the media tool fails. Temporary files are
/// removed on both paths.
pub fn prepare(bytes: &[u8], declared_type: &str) -> Result<PreparedImage, ArtworkError> {
    prepare_with(bytes, declared_type, false, true)
}

/// Validate an account avatar.
///
/// Avatars are not catalog artwork: a small logo or flat-colour image is valid,
/// so the artwork placeholder/blank rejection does not apply.
///
/// # Errors
/// Returns [`ArtworkError`] for unsupported, corrupt or unsafe image bytes.
pub fn prepare_avatar(bytes: &[u8], declared_type: &str) -> Result<PreparedImage, ArtworkError> {
    prepare_with(bytes, declared_type, false, false)
}

/// Validate a catalog artwork upload and generate every configured derivative.
///
/// Artist, Release, Track and Playlist uploads accept JPEG, PNG or WebP source
/// bytes. The original is stored with its declared media type and a matching
/// extension; every delivery derivative is still generated as JPEG.
///
/// # Errors
/// Returns [`ArtworkError::Invalid`] for unsupported/corrupt/oversized images and
/// [`ArtworkError::Process`] when the media tool fails. Temporary files are
/// removed on both paths.
pub fn prepare_catalog_upload(
    bytes: &[u8],
    declared_type: &str,
) -> Result<PreparedImage, ArtworkError> {
    prepare_with(bytes, declared_type, true, true)
}

/// Detect the actual JPEG, PNG or WebP format from image bytes.
#[must_use]
pub fn sniff_image_media_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

fn prepare_with(
    bytes: &[u8],
    declared_type: &str,
    allow_webp: bool,
    reject_placeholder: bool,
) -> Result<PreparedImage, ArtworkError> {
    if bytes.len() < 64 {
        return Err(ArtworkError::Invalid(
            "image payload is too small".to_owned(),
        ));
    }
    let declared = declared_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let media_type = match declared.as_str() {
        "image/jpeg" => "image/jpeg",
        "image/png" => "image/png",
        "image/webp" if allow_webp => "image/webp",
        other => {
            let accepted = if allow_webp {
                "image/jpeg, image/png or image/webp"
            } else {
                "image/jpeg or image/png"
            };
            return Err(ArtworkError::Invalid(format!(
                "unsupported media type {other:?}; expected {accepted}"
            )));
        }
    };
    let Some(sniffed) = sniff_image_media_type(bytes) else {
        return Err(ArtworkError::Invalid(
            "image bytes are not a recognized JPEG, PNG or WebP payload".to_owned(),
        ));
    };
    if sniffed != media_type {
        return Err(ArtworkError::Invalid(
            "image bytes do not match the declared media type".to_owned(),
        ));
    }
    if reject_placeholder
        && [
            DEFAULT_RELEASE_ARTWORK,
            DEFAULT_ARTIST_ARTWORK,
            DEFAULT_PLAYLIST_ARTWORK,
        ]
        .contains(&bytes)
    {
        return Err(ArtworkError::Invalid(
            "image is one of the built-in placeholders".to_owned(),
        ));
    }
    let extension = image_extension(media_type);
    let nonce = PublicId::<kind::Artwork>::generate();
    let directory = std::env::temp_dir().join(format!("melodee-artwork-{nonce}"));
    fs::create_dir_all(&directory)
        .map_err(|error| ArtworkError::Process(format!("create temp directory: {error}")))?;
    let input = directory.join(format!("source.{extension}"));
    let result = (|| {
        fs::write(&input, bytes)
            .map_err(|error| ArtworkError::Process(format!("write source: {error}")))?;
        let (width, height) = probe_dimensions(&input)?;
        let mut variants = Vec::with_capacity(SIZES.len());
        for size in SIZES {
            let output = directory.join(format!("{size}.jpg"));
            generate_variant(&input, &output, size)?;
            let generated = fs::read(&output)
                .map_err(|error| ArtworkError::Process(format!("read variant: {error}")))?;
            variants.push(VariantBytes {
                size,
                digest: sha256_hex(&generated),
                bytes: generated,
            });
        }
        let visual = visual_fingerprint_file(&input);
        if reject_placeholder && visual.as_ref().is_some_and(|(_, uniform)| *uniform) {
            return Err(ArtworkError::Invalid(
                "image is blank or has no visible content".to_owned(),
            ));
        }
        let visual_fingerprint = visual.map(|(fingerprint, _)| fingerprint);
        Ok(PreparedImage {
            width,
            height,
            digest: sha256_hex(bytes),
            media_type: media_type.to_owned(),
            original: bytes.to_vec(),
            variants,
            visual_fingerprint,
        })
    })();
    let _ = fs::remove_dir_all(&directory);
    result
}

/// Compute the same visual fingerprint from in-memory source bytes.
#[must_use]
pub fn visual_fingerprint_bytes(bytes: &[u8], media_type: &str) -> Option<String> {
    let extension = image_extension(media_type);
    let directory = std::env::temp_dir().join(format!(
        "melodee-artwork-fp-{}",
        PublicId::<kind::Artwork>::generate()
    ));
    fs::create_dir_all(&directory).ok()?;
    let input = directory.join(format!("source.{extension}"));
    let fingerprint = fs::write(&input, bytes)
        .ok()
        .and_then(|()| visual_fingerprint_file(&input))
        .map(|(fingerprint, _)| fingerprint);
    let _ = fs::remove_dir_all(&directory);
    fingerprint
}

/// Compute a compact visual fingerprint: a 64-bit difference hash over a
/// 9x8 luminance grid plus the average RGB values. The RGB component keeps
/// solid-colour images distinct, which a purely structural dHash would not.
#[allow(clippy::chunks_exact_to_as_chunks)] // explicit branch order and input breadth
fn visual_fingerprint_file(path: &Path) -> Option<(String, bool)> {
    let mut command = Command::new("ffmpeg");
    command.args(["-v", "error", "-i"]).arg(path).args([
        "-vf",
        "scale=9:8,format=rgb24",
        "-frames:v",
        "1",
        "-f",
        "rawvideo",
        "-",
    ]);
    let output = run_tool(command, "ffmpeg-fingerprint").ok()?;
    if !output.status.success() || output.stdout.len() != 9 * 8 * 3 {
        return None;
    }
    let pixels = &output.stdout;
    let mut bits = 0_u64;
    let mut bit_index = 0_u8;
    for row in 0..8 {
        for column in 0..8 {
            let left = (row * 9 + column) * 3;
            let right = left + 3;
            let left_luma = (u32::from(pixels[left]) * 299
                + u32::from(pixels[left + 1]) * 587
                + u32::from(pixels[left + 2]) * 114)
                / 1000;
            let right_luma = (u32::from(pixels[right]) * 299
                + u32::from(pixels[right + 1]) * 587
                + u32::from(pixels[right + 2]) * 114)
                / 1000;
            if left_luma > right_luma {
                bits |= 1_u64 << bit_index;
            }
            bit_index = bit_index.saturating_add(1);
        }
    }
    let mut red = 0_u64;
    let mut green = 0_u64;
    let mut blue = 0_u64;
    let first = [pixels[0], pixels[1], pixels[2]];
    let mut uniform = true;
    for pixel in pixels.chunks_exact(3) {
        if pixel != first.as_slice() {
            uniform = false;
        }
        red += u64::from(pixel[0]);
        green += u64::from(pixel[1]);
        blue += u64::from(pixel[2]);
    }
    let count = 72_u64;
    let red = u8::try_from(red / count).unwrap_or(0);
    let green = u8::try_from(green / count).unwrap_or(0);
    let blue = u8::try_from(blue / count).unwrap_or(0);
    Some((
        format!("{bits:016x}:{red:02x}{green:02x}{blue:02x}"),
        uniform,
    ))
}

/// Measure high-frequency image detail on a fixed grayscale grid.
///
/// Comparing images on the same grid keeps resolution alone from looking like
/// detail: an upscaled low-detail copy scores no better than its source. The
/// score is the mean absolute Laplacian over interior pixels.
#[must_use]
#[allow(clippy::cast_precision_loss)] // explicit branch order and input breadth
pub fn detail_score_bytes(bytes: &[u8], media_type: &str) -> Option<f64> {
    let extension = image_extension(media_type);
    let directory = std::env::temp_dir().join(format!(
        "melodee-artwork-detail-{}",
        PublicId::<kind::Artwork>::generate()
    ));
    fs::create_dir_all(&directory).ok()?;
    let input = directory.join(format!("source.{extension}"));
    let score = fs::write(&input, bytes)
        .ok()
        .and_then(|()| detail_score_file(&input));
    let _ = fs::remove_dir_all(&directory);
    score
}

#[allow(clippy::cast_precision_loss)] // explicit branch order and input breadth
fn detail_score_file(path: &Path) -> Option<f64> {
    let mut command = Command::new("ffmpeg");
    command.args(["-v", "error", "-i"]).arg(path).args([
        "-vf",
        "scale=128:128:flags=area,format=gray",
        "-frames:v",
        "1",
        "-f",
        "rawvideo",
        "-",
    ]);
    let output = run_tool(command, "ffmpeg-detail").ok()?;
    if !output.status.success() || output.stdout.len() != 128 * 128 {
        return None;
    }
    let pixels = &output.stdout;
    let mut total = 0_u64;
    let mut count = 0_u64;
    for y in 1..127 {
        for x in 1..127 {
            let index = y * 128 + x;
            let center = i32::from(pixels[index]);
            let laplacian = (4 * center
                - i32::from(pixels[index - 1])
                - i32::from(pixels[index + 1])
                - i32::from(pixels[index - 128])
                - i32::from(pixels[index + 128]))
            .unsigned_abs();
            total += u64::from(laplacian);
            count += 1;
        }
    }
    Some(total as f64 / count as f64)
}

/// Conservative visual equality: close dHash and close average colour. It is
/// deliberately stricter than a single hash threshold so different covers with
/// similar geometry are not silently considered copies.
#[must_use]
pub fn visual_fingerprints_similar(left: &str, right: &str) -> bool {
    let parse = |value: &str| -> Option<(u64, [u8; 3])> {
        let (hash, rgb) = value.split_once(':')?;
        let hash = u64::from_str_radix(hash, 16).ok()?;
        if rgb.len() != 6 {
            return None;
        }
        let red = u8::from_str_radix(&rgb[0..2], 16).ok()?;
        let green = u8::from_str_radix(&rgb[2..4], 16).ok()?;
        let blue = u8::from_str_radix(&rgb[4..6], 16).ok()?;
        Some((hash, [red, green, blue]))
    };
    let (Some((left_hash, left_rgb)), Some((right_hash, right_rgb))) = (parse(left), parse(right))
    else {
        return false;
    };
    let distance = (left_hash ^ right_hash).count_ones();
    let color_close = left_rgb
        .iter()
        .zip(right_rgb.iter())
        .all(|(left, right)| left.abs_diff(*right) <= 24);
    distance <= 6 && color_close
}

fn image_extension(media_type: &str) -> &'static str {
    match media_type {
        "image/png" => "png",
        "image/webp" => "webp",
        _ => "jpg",
    }
}

/// Publish a prepared image and its variants, replacing the current selection.
///
/// This keeps the historical explicit-upload semantics: a primary import
/// retires the current primary. Automatic discovery and provider work use
/// [`import_classified`] with an explicit expectation instead.
///
/// # Errors
/// Returns [`ArtworkError`] for an unknown owner, storage or database failure.
#[allow(clippy::too_many_arguments)] // explicit storage/catalog inputs
pub async fn import(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    owner_kind: OwnerKind,
    owner_public_id: Uuid,
    prepared: &PreparedImage,
    source_kind: &str,
    role: ArtworkRole,
    now: Timestamp,
) -> Result<ArtworkRecord, ArtworkError> {
    let purpose = match role {
        ArtworkRole::Primary => ArtworkPurpose::primary_for(owner_kind),
        ArtworkRole::Additional => ArtworkPurpose::Other,
    };
    match import_classified(
        pool,
        volume,
        volume_id,
        owner_kind,
        owner_public_id,
        prepared,
        source_kind,
        role,
        purpose,
        PublicationExpectation::Unconditional,
        None,
        None,
        now,
    )
    .await?
    {
        PublicationOutcome::Published(record) => Ok(record),
        PublicationOutcome::AlreadySatisfied | PublicationOutcome::Stale { .. } => Err(
            ArtworkError::Invalid("unconditional publication did not publish".to_owned()),
        ),
    }
}

/// Publish a prepared image under an explicit purpose and conditional
/// expectation.
///
/// The owner lock, active-owner check, lock check, expected primary/additional
/// revision, retirement and insert are one database transaction. Original and
/// derivative bytes are prepared before the transaction and are reclaimed only
/// when no row references them.
///
/// # Errors
/// Returns [`ArtworkError`] for an unknown owner, storage or database failure.
#[allow(clippy::too_many_arguments)] // explicit storage/catalog inputs
#[allow(clippy::too_many_lines)] // publish/transaction boundary kept visible
pub async fn import_classified(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    owner_kind: OwnerKind,
    owner_public_id: Uuid,
    prepared: &PreparedImage,
    source_kind: &str,
    role: ArtworkRole,
    purpose: ArtworkPurpose,
    expectation: PublicationExpectation,
    provenance: Option<PublicationProvenance<'_>>,
    batch_public_id: Option<Uuid>,
    now: Timestamp,
) -> Result<PublicationOutcome, ArtworkError> {
    import_classified_with_fence(
        pool,
        volume,
        volume_id,
        owner_kind,
        owner_public_id,
        prepared,
        source_kind,
        role,
        purpose,
        expectation,
        provenance,
        batch_public_id,
        now,
        None,
        None,
    )
    .await
}

/// Conditional publication with an optional worker-attempt lease fence.
///
/// # Errors
/// Returns [`ArtworkError`] for invalid images, storage or database failure.
#[allow(clippy::too_many_arguments)] // explicit branch order and input breadth
#[allow(clippy::too_many_lines)] // explicit branch order and input breadth
pub async fn import_classified_with_fence(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    owner_kind: OwnerKind,
    owner_public_id: Uuid,
    prepared: &PreparedImage,
    source_kind: &str,
    role: ArtworkRole,
    purpose: ArtworkPurpose,
    expectation: PublicationExpectation,
    provenance: Option<PublicationProvenance<'_>>,
    batch_public_id: Option<Uuid>,
    now: Timestamp,
    fence: Option<&crate::store::jobs::AttemptFence>,
    expected_identity_evidence: Option<&str>,
) -> Result<PublicationOutcome, ArtworkError> {
    let extension = image_extension(&prepared.media_type);
    let original = volume.publish_auxiliary(
        volume.owner_epoch(),
        "artwork",
        extension,
        &prepared.digest,
        prepared.original.as_slice(),
    )?;
    let mut published = Vec::with_capacity(prepared.variants.len());
    for variant in &prepared.variants {
        let object = volume.publish_auxiliary(
            volume.owner_epoch(),
            "artwork",
            "jpg",
            &variant.digest,
            variant.bytes.as_slice(),
        )?;
        published.push((variant, object));
    }

    let mut tx = pool.begin().await?;
    let owner_table = owner_kind.table();
    let owner_lock = format!("artwork:{owner_table}:{owner_public_id}");
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(owner_lock)
        .execute(&mut *tx)
        .await?;

    // Recheck owner liveness under the same lock that serializes artwork writes.
    if let Some(batch) = batch_public_id {
        let cancelled: Option<(bool,)> = sqlx::query_as(
            "SELECT cancelled_at IS NOT NULL FROM artwork_search_batch \
             WHERE public_id = $1 FOR SHARE",
        )
        .bind(batch)
        .fetch_optional(&mut *tx)
        .await?;
        if cancelled.is_none_or(|(cancelled,)| cancelled) {
            tx.rollback().await?;
            reclaim_unreferenced(pool, volume, volume_id, &original.relative_path, &published)
                .await;
            return Ok(PublicationOutcome::Stale {
                reason: "artwork.batch.cancelled",
            });
        }
    }
    let owner_query =
        format!("SELECT 1 FROM {owner_table} WHERE public_id = $1 AND retired_at IS NULL");
    if owner_kind == OwnerKind::Account {
        // Accounts have no retirement column; the row is the owner.
        let live: Option<(i32,)> = sqlx::query_as("SELECT 1 FROM account WHERE public_id = $1")
            .bind(owner_public_id)
            .fetch_optional(&mut *tx)
            .await?;
        if live.is_none() {
            tx.rollback().await?;
            reclaim_unreferenced(pool, volume, volume_id, &original.relative_path, &published)
                .await;
            return Err(ArtworkError::NotFound);
        }
    } else {
        let live: Option<(i32,)> = sqlx::query_as(sqlx::AssertSqlSafe(owner_query))
            .bind(owner_public_id)
            .fetch_optional(&mut *tx)
            .await?;
        if live.is_none() {
            tx.rollback().await?;
            reclaim_unreferenced(pool, volume, volume_id, &original.relative_path, &published)
                .await;
            return Err(ArtworkError::NotFound);
        }
    }

    let locked: Option<(i32,)> = if matches!(owner_kind, OwnerKind::Artist | OwnerKind::Release) {
        sqlx::query_as(
            "SELECT 1 FROM artwork_lock WHERE owner_kind = $1 AND owner_public_id = $2 \
               AND purpose = $3 AND released_at IS NULL LIMIT 1",
        )
        .bind(owner_kind.as_str())
        .bind(owner_public_id)
        .bind(purpose.as_str())
        .fetch_optional(&mut *tx)
        .await?
    } else {
        None
    };
    let automatic_additional = matches!(source_kind, "auto_ingest" | "provider");
    if locked.is_some()
        && (automatic_additional || !matches!(expectation, PublicationExpectation::Unconditional))
    {
        tx.rollback().await?;
        reclaim_unreferenced(pool, volume, volume_id, &original.relative_path, &published).await;
        return Ok(PublicationOutcome::Stale {
            reason: "artwork.target.locked",
        });
    }

    let current: Option<(Uuid, i32)> = sqlx::query_as(
        "SELECT public_id, revision FROM artwork \
         WHERE owner_kind = $1 AND owner_public_id = $2 AND role = 'primary' \
           AND retired_at IS NULL",
    )
    .bind(owner_kind.as_str())
    .bind(owner_public_id)
    .fetch_optional(&mut *tx)
    .await?;

    match expectation {
        PublicationExpectation::Unconditional => {}
        PublicationExpectation::Missing => {
            if current.is_some() {
                tx.rollback().await?;
                reclaim_unreferenced(pool, volume, volume_id, &original.relative_path, &published)
                    .await;
                return Ok(PublicationOutcome::AlreadySatisfied);
            }
        }
        PublicationExpectation::ReplacePrimary {
            public_id,
            revision,
        } => {
            if current != Some((public_id.as_uuid(), revision)) {
                tx.rollback().await?;
                reclaim_unreferenced(pool, volume, volume_id, &original.relative_path, &published)
                    .await;
                return Ok(PublicationOutcome::Stale {
                    reason: "artwork.target.changed",
                });
            }
        }
        PublicationExpectation::ReplaceAdditional {
            public_id,
            revision,
        } => {
            let target: Option<(i32,)> = sqlx::query_as(
                "SELECT 1 FROM artwork WHERE public_id = $1 AND revision = $2 \
                   AND owner_kind = $3 AND owner_public_id = $4 AND role = 'additional' \
                   AND retired_at IS NULL",
            )
            .bind(public_id.as_uuid())
            .bind(revision)
            .bind(owner_kind.as_str())
            .bind(owner_public_id)
            .fetch_optional(&mut *tx)
            .await?;
            if target.is_none() {
                tx.rollback().await?;
                reclaim_unreferenced(pool, volume, volume_id, &original.relative_path, &published)
                    .await;
                return Ok(PublicationOutcome::Stale {
                    reason: "artwork.target.changed",
                });
            }
        }
    }

    if matches!(role, ArtworkRole::Additional) {
        let existing: Option<(Uuid, i32, i32, i32)> = sqlx::query_as(
            "SELECT public_id, revision, width, height FROM artwork \
             WHERE owner_kind = $1 AND owner_public_id = $2 \
               AND role = 'additional' AND retired_at IS NULL \
               AND content_digest = $3",
        )
        .bind(owner_kind.as_str())
        .bind(owner_public_id)
        .bind(&prepared.digest)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((_public_id, _revision, _width, _height)) = existing {
            tx.rollback().await?;
            reclaim_unreferenced(pool, volume, volume_id, &original.relative_path, &published)
                .await;
            return Ok(PublicationOutcome::AlreadySatisfied);
        }
    }

    let now_ms = i64::try_from(now.as_millis()).unwrap_or(i64::MAX);
    if matches!(role, ArtworkRole::Primary) {
        sqlx::query(
            "UPDATE artwork SET retired_at = to_timestamp($3::bigint / 1000.0) \
             WHERE owner_kind = $1 AND owner_public_id = $2 AND role = 'primary' \
               AND retired_at IS NULL",
        )
        .bind(owner_kind.as_str())
        .bind(owner_public_id)
        .bind(now_ms)
        .execute(&mut *tx)
        .await?;
    } else if let PublicationExpectation::ReplaceAdditional {
        public_id,
        revision,
    } = expectation
    {
        sqlx::query(
            "UPDATE artwork SET retired_at = to_timestamp($4::bigint / 1000.0) \
             WHERE public_id = $1 AND revision = $2 AND owner_kind = $3 \
               AND role = 'additional' AND retired_at IS NULL",
        )
        .bind(public_id.as_uuid())
        .bind(revision)
        .bind(owner_kind.as_str())
        .bind(now_ms)
        .execute(&mut *tx)
        .await?;
    }
    let revision: i32 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(revision), 0) + 1 FROM artwork \
         WHERE owner_kind = $1 AND owner_public_id = $2",
    )
    .bind(owner_kind.as_str())
    .bind(owner_public_id)
    .fetch_one(&mut *tx)
    .await?;
    let public_id = PublicId::<kind::Artwork>::generate();
    let (artwork_id,): (i64,) = sqlx::query_as(
        "INSERT INTO artwork (public_id, owner_kind, owner_public_id, revision, source_kind, \
            content_digest, width, height, media_type, storage_volume_id, relative_path, \
            byte_size, role, purpose, visual_fingerprint) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15) RETURNING id",
    )
    .bind(public_id.as_uuid())
    .bind(owner_kind.as_str())
    .bind(owner_public_id)
    .bind(revision)
    .bind(source_kind)
    .bind(&prepared.digest)
    .bind(i32::try_from(prepared.width).unwrap_or(i32::MAX))
    .bind(i32::try_from(prepared.height).unwrap_or(i32::MAX))
    .bind(&prepared.media_type)
    .bind(volume_id)
    .bind(&original.relative_path)
    .bind(i64::try_from(prepared.original.len()).unwrap_or(i64::MAX))
    .bind(role.as_str())
    .bind(purpose.as_str())
    .bind(prepared.visual_fingerprint.as_deref())
    .fetch_one(&mut *tx)
    .await?;
    if let Some(provenance) = provenance {
        sqlx::query(
            "INSERT INTO artwork_provenance (artwork_id, provider, entity_kind, external_id, \
                provider_image_id, source_reference, attribution, decision_evidence, \
                policy_version, match_confidence) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(artwork_id)
        .bind(provenance.provider)
        .bind(provenance.entity_kind)
        .bind(provenance.external_id)
        .bind(provenance.provider_image_id)
        .bind(provenance.source_reference)
        .bind(provenance.attribution)
        .bind(provenance.decision_evidence)
        .bind(provenance.policy_version)
        .bind(provenance.match_confidence)
        .execute(&mut *tx)
        .await?;
    }
    for (variant, object) in &published {
        sqlx::query(
            "INSERT INTO artwork_variant (artwork_id, recipe, width, height, format, \
                content_digest, storage_volume_id, relative_path, byte_size) \
             VALUES ($1, $2, $3, $3, 'jpeg', $4, $5, $6, $7)",
        )
        .bind(artwork_id)
        .bind(RECIPE)
        .bind(i32::try_from(variant.size).unwrap_or(i32::MAX))
        .bind(&variant.digest)
        .bind(volume_id)
        .bind(&object.relative_path)
        .bind(i64::try_from(variant.bytes.len()).unwrap_or(i64::MAX))
        .execute(&mut *tx)
        .await?;
    }
    if let Some(expected) = expected_identity_evidence {
        let current: Option<(String,)> = sqlx::query_as(
            "SELECT evidence FROM artwork_identity_resolution \
             WHERE owner_kind = $1 AND owner_public_id = $2 \
               AND expires_at > to_timestamp($3::bigint / 1000.0)",
        )
        .bind(owner_kind.as_str())
        .bind(owner_public_id)
        .bind(now_ms)
        .fetch_optional(&mut *tx)
        .await?;
        if current.as_ref().map(|(evidence,)| evidence.as_str()) != Some(expected) {
            tx.rollback().await?;
            reclaim_unreferenced(pool, volume, volume_id, &original.relative_path, &published)
                .await;
            return Ok(PublicationOutcome::Stale {
                reason: "artwork.identity.changed",
            });
        }
    }
    if let Some(fence) = fence {
        match fence.verify_running(&mut tx).await {
            Ok(()) => {}
            Err(crate::store::StoreError::StaleAttempt) => {
                tx.rollback().await?;
                reclaim_unreferenced(pool, volume, volume_id, &original.relative_path, &published)
                    .await;
                return Ok(PublicationOutcome::Stale {
                    reason: "artwork.attempt.lost",
                });
            }
            Err(error) => {
                tx.rollback().await?;
                reclaim_unreferenced(pool, volume, volume_id, &original.relative_path, &published)
                    .await;
                return Err(ArtworkError::Store(error));
            }
        }
    }
    tx.commit().await?;
    Ok(PublicationOutcome::Published(ArtworkRecord {
        public_id,
        revision,
        width: prepared.width,
        height: prepared.height,
        sizes: SIZES.to_vec(),
        purpose,
        role,
    }))
}

/// Remove newly prepared objects when a conditional publish did not commit.
/// Content-addressed objects are removed only when no row references them.
async fn reclaim_unreferenced(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    original: &str,
    published: &[(&VariantBytes, crate::storage::PublishedObject)],
) {
    let mut paths = vec![original.to_owned()];
    paths.extend(
        published
            .iter()
            .map(|(_, object)| object.relative_path.clone()),
    );
    for path in paths {
        if let Ok(false) = path_referenced_any(pool, volume_id, &path).await {
            let _ = remove_file(volume, &path);
        }
    }
}

/// Load one immutable derivative.
///
/// # Errors
/// Returns [`ArtworkError`] for database failure or [`ArtworkError::NotFound`] when
/// the artwork/revision/size does not exist.
pub async fn variant(
    pool: &PgPool,
    public_id: PublicId<kind::Artwork>,
    revision: i32,
    size: u32,
) -> Result<VariantRecord, ArtworkError> {
    let row: Option<(i64, String, String, i64)> = sqlx::query_as(
        "SELECT v.storage_volume_id, v.relative_path, v.content_digest, v.byte_size \
         FROM artwork_variant v JOIN artwork a ON a.id = v.artwork_id \
         WHERE a.public_id = $1 AND a.revision = $2 AND v.recipe = $3 AND v.width = $4",
    )
    .bind(public_id.as_uuid())
    .bind(revision)
    .bind(RECIPE)
    .bind(i32::try_from(size).unwrap_or(i32::MAX))
    .fetch_optional(pool)
    .await?;
    let Some((volume_id, relative_path, digest, byte_size)) = row else {
        return Err(ArtworkError::NotFound);
    };
    Ok(VariantRecord {
        volume_id,
        relative_path,
        digest,
        byte_size: u64::try_from(byte_size).unwrap_or(0),
    })
}

/// Whether an artwork owner exists in the catalog.
///
/// Distinguishes a real catalog entity with no picture (serve the placeholder)
/// from an invalid public id (still 404), so a typo never looks like a valid
/// object with default art.
///
/// # Errors
/// Returns [`ArtworkError`] for database failure.
pub async fn owner_exists(
    pool: &PgPool,
    owner_kind: OwnerKind,
    owner_public_id: Uuid,
) -> Result<bool, ArtworkError> {
    // An account has no retirement column; a live account row is the owner.
    let query = if owner_kind == OwnerKind::Account {
        "SELECT 1 FROM account WHERE public_id = $1".to_owned()
    } else {
        format!(
            "SELECT 1 FROM {} WHERE public_id = $1 AND retired_at IS NULL",
            owner_kind.table()
        )
    };
    let row: Option<(i32,)> = sqlx::query_as(sqlx::AssertSqlSafe(query))
        .bind(owner_public_id)
        .fetch_optional(pool)
        .await?;
    Ok(row.is_some())
}

/// Current original artwork source for an owner, if a current revision exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentSource {
    /// Storage Volume key holding the original bytes.
    pub volume_id: i64,
    /// Volume-relative path of the original bytes.
    pub relative_path: String,
    /// Stored media type (`image/jpeg`, `image/png` or, for catalog artwork, `image/webp`).
    pub media_type: String,
}

/// Load the owner's current original artwork bytes reference.
///
/// # Errors
/// Returns [`ArtworkError`] for database failure.
pub async fn current_source(
    pool: &PgPool,
    owner_kind: OwnerKind,
    owner_public_id: Uuid,
) -> Result<Option<CurrentSource>, ArtworkError> {
    let row: Option<(i64, String, String)> = sqlx::query_as(
        "SELECT storage_volume_id, relative_path, media_type FROM artwork \
         WHERE owner_kind = $1 AND owner_public_id = $2 AND role = 'primary' \
           AND retired_at IS NULL",
    )
    .bind(owner_kind.as_str())
    .bind(owner_public_id)
    .fetch_optional(pool)
    .await?;
    Ok(
        row.map(|(volume_id, relative_path, media_type)| CurrentSource {
            volume_id,
            relative_path,
            media_type,
        }),
    )
}

/// Delete every artwork revision (original and derivatives) for an owner.
///
/// The returned `(volume_id, relative_path)` pairs are objects that may now be
/// unreferenced. Callers must check [`path_referenced_any`] before removing a
/// file, because content-addressed objects can be shared by several owners.
///
/// # Errors
/// Returns [`ArtworkError`] for database failure.
pub async fn delete_owner(
    pool: &PgPool,
    owner_kind: OwnerKind,
    owner_public_id: Uuid,
) -> Result<Vec<(i64, String)>, ArtworkError> {
    let mut tx = pool.begin().await?;
    let variants: Vec<(i64, String)> = sqlx::query_as(
        "SELECT v.storage_volume_id, v.relative_path FROM artwork_variant v \
         JOIN artwork a ON a.id = v.artwork_id \
         WHERE a.owner_kind = $1 AND a.owner_public_id = $2",
    )
    .bind(owner_kind.as_str())
    .bind(owner_public_id)
    .fetch_all(&mut *tx)
    .await?;
    let originals: Vec<(i64, String)> = sqlx::query_as(
        "SELECT storage_volume_id, relative_path FROM artwork \
         WHERE owner_kind = $1 AND owner_public_id = $2",
    )
    .bind(owner_kind.as_str())
    .bind(owner_public_id)
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM artwork_variant WHERE artwork_id IN ( \
            SELECT id FROM artwork WHERE owner_kind = $1 AND owner_public_id = $2)",
    )
    .bind(owner_kind.as_str())
    .bind(owner_public_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM artwork WHERE owner_kind = $1 AND owner_public_id = $2")
        .bind(owner_kind.as_str())
        .bind(owner_public_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    let mut paths = originals;
    paths.extend(variants);
    Ok(paths)
}

/// Whether any artwork original or derivative still references a path.
///
/// # Errors
/// Returns [`ArtworkError`] for database failure.
pub async fn path_referenced_any(
    pool: &PgPool,
    volume_id: i64,
    relative_path: &str,
) -> Result<bool, ArtworkError> {
    let found: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM artwork WHERE storage_volume_id = $1 AND relative_path = $2 \
         UNION ALL \
         SELECT 1 FROM artwork_variant WHERE storage_volume_id = $1 AND relative_path = $2 \
         LIMIT 1",
    )
    .bind(volume_id)
    .bind(relative_path)
    .fetch_optional(pool)
    .await?;
    Ok(found.is_some())
}

/// Resolve any catalog/artwork public id to its artwork owner.
///
/// Compatibility clients receive owner public ids as `coverArt`/image tags, but
/// older clients may still hold an artwork public id. Both resolve here so an
/// image request never depends on which representation the client cached.
///
/// # Errors
/// Returns [`ArtworkError`] for database failure.
pub async fn resolve_owner(
    pool: &PgPool,
    public_id: Uuid,
) -> Result<Option<(OwnerKind, Uuid)>, ArtworkError> {
    let artwork_owner: Option<(String, Uuid)> =
        sqlx::query_as("SELECT owner_kind, owner_public_id FROM artwork WHERE public_id = $1")
            .bind(public_id)
            .fetch_optional(pool)
            .await?;
    if let Some((kind, owner)) = artwork_owner
        && let Some(kind) = OwnerKind::parse(&kind)
    {
        return Ok(Some((kind, owner)));
    }
    let owner: Option<(String, Uuid)> = sqlx::query_as(
        "SELECT 'artist', public_id FROM artist WHERE public_id = $1 AND retired_at IS NULL \
         UNION ALL SELECT 'release', public_id FROM release \
             WHERE public_id = $1 AND retired_at IS NULL \
         UNION ALL SELECT 'track', public_id FROM track \
             WHERE public_id = $1 AND retired_at IS NULL \
         UNION ALL SELECT 'playlist', public_id FROM playlist \
             WHERE public_id = $1 AND retired_at IS NULL \
         LIMIT 1",
    )
    .bind(public_id)
    .fetch_optional(pool)
    .await?;
    Ok(owner.and_then(|(kind, owner)| OwnerKind::parse(&kind).map(|kind| (kind, owner))))
}

/// Current artwork id for an owner, if any.
///
/// # Errors
/// Returns [`ArtworkError`] for database failure.
pub async fn current(
    pool: &PgPool,
    owner_kind: OwnerKind,
    owner_public_id: Uuid,
) -> Result<Option<ArtworkRecord>, ArtworkError> {
    let row: Option<(Uuid, i32, i32, i32, String)> = sqlx::query_as(
        "SELECT public_id, revision, width, height, purpose FROM artwork \
         WHERE owner_kind = $1 AND owner_public_id = $2 AND role = 'primary' \
           AND retired_at IS NULL",
    )
    .bind(owner_kind.as_str())
    .bind(owner_public_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(public_id, revision, width, height, purpose)| ArtworkRecord {
            public_id: PublicId::from_uuid(public_id),
            revision,
            width: u32::try_from(width).unwrap_or(0),
            height: u32::try_from(height).unwrap_or(0),
            sizes: SIZES.to_vec(),
            purpose: ArtworkPurpose::parse(&purpose).unwrap_or(ArtworkPurpose::Unknown),
            role: ArtworkRole::Primary,
        },
    ))
}

/// Read a derivative's bytes from its volume handle.
///
/// # Errors
/// Returns [`ArtworkError`] for storage or I/O failure.
pub fn read_variant(volume: &Volume, record: &VariantRecord) -> Result<Vec<u8>, ArtworkError> {
    volume
        .read_object(&record.relative_path)
        .map_err(|error| ArtworkError::Process(format!("read artwork object: {error}")))
}

/// Remove derivative rows for retired revisions older than the retained window.
///
/// The authoritative source row is retained; only delivery-cache variants are
/// pruned. Returned paths must be checked for shared references before the caller
/// removes files.
///
/// # Errors
/// Returns [`ArtworkError`] for invalid input or database failure.
pub async fn prune(pool: &PgPool, keep_revisions: i32) -> Result<Vec<(i64, String)>, ArtworkError> {
    // DEBUG
    if !(0..=100).contains(&keep_revisions) {
        return Err(ArtworkError::Invalid(
            "keepRevisions must be between 0 and 100".to_owned(),
        ));
    }
    let all: Vec<(i64, i32, String, Uuid)> =
        sqlx::query_as("SELECT id, revision, owner_kind, owner_public_id FROM artwork")
            .fetch_all(pool)
            .await?;
    let mut by_owner: OwnerRevisions = std::collections::BTreeMap::new();
    for (id, revision, kind, owner) in all {
        let entry = by_owner
            .entry((kind, owner))
            .or_insert((revision, Vec::new()));
        entry.0 = entry.0.max(revision);
        entry.1.push((id, revision));
    }
    let ids: Vec<i64> = by_owner
        .values()
        .flat_map(|(max, rows)| {
            rows.iter()
                .filter(|(_, revision)| {
                    *revision < *max && *revision <= max.saturating_sub(keep_revisions)
                })
                .map(|(id, _)| *id)
        })
        .collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut rows: Vec<(i64, String)> = Vec::new();
    for id in &ids {
        let part: Vec<(i64, String)> = sqlx::query_as(
            "SELECT storage_volume_id, relative_path FROM artwork_variant \
             WHERE artwork_id = $1",
        )
        .bind(id)
        .fetch_all(pool)
        .await?;
        rows.extend(part);
        sqlx::query("DELETE FROM artwork_variant WHERE artwork_id = $1")
            .bind(id)
            .execute(pool)
            .await?;
    }
    Ok(rows)
}

/// Whether another variant still references an auxiliary path.
///
/// # Errors
/// Returns [`ArtworkError`] for database failure.
pub async fn path_referenced(pool: &PgPool, relative_path: &str) -> Result<bool, ArtworkError> {
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM artwork_variant WHERE relative_path = $1")
            .bind(relative_path)
            .fetch_one(pool)
            .await?;
    Ok(count > 0)
}

/// Remove an unreferenced published derivative file.
///
/// # Errors
/// Returns [`ArtworkError`] for storage or I/O failure.
pub fn remove_file(volume: &Volume, relative_path: &str) -> Result<(), ArtworkError> {
    volume
        .remove_object(relative_path)
        .map(|_removed| ())
        .map_err(|error| ArtworkError::Process(format!("remove artwork derivative: {error}")))
}

/// Total distinct derivative-cache bytes across all artwork variants.
///
/// # Errors
/// Returns [`ArtworkError`] for database failure.
pub async fn cache_bytes(pool: &PgPool) -> Result<i64, ArtworkError> {
    let total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(byte_size), 0)::bigint FROM ( \
            SELECT DISTINCT storage_volume_id, relative_path, byte_size FROM artwork_variant \
         ) distinct_paths",
    )
    .fetch_one(pool)
    .await?;
    Ok(total)
}

/// Remove derivative variants of retired artwork revisions until the cache fits
/// `max_bytes`. Current revisions are never touched.
///
/// Returned paths must be shared-reference checked before file removal.
///
/// # Errors
/// Returns [`ArtworkError`] for negative budget/database failure.
pub async fn prune_variants_to_budget(
    pool: &PgPool,
    max_bytes: i64,
) -> Result<Vec<(i64, String)>, ArtworkError> {
    if max_bytes < 0 {
        return Err(ArtworkError::Invalid(
            "maxBytes must not be negative".to_owned(),
        ));
    }
    let mut total = cache_bytes(pool).await?;
    if total <= max_bytes {
        return Ok(Vec::new());
    }
    let candidates: Vec<(i64,)> = sqlx::query_as(
        "SELECT id FROM artwork WHERE retired_at IS NOT NULL ORDER BY created_at, id",
    )
    .fetch_all(pool)
    .await?;
    let mut removed = Vec::new();
    for (id,) in candidates {
        if total <= max_bytes {
            break;
        }
        let rows: Vec<(i64, String, i64)> = sqlx::query_as(
            "SELECT storage_volume_id, relative_path, byte_size FROM artwork_variant \
             WHERE artwork_id = $1",
        )
        .bind(id)
        .fetch_all(pool)
        .await?;
        if rows.is_empty() {
            continue;
        }
        sqlx::query("DELETE FROM artwork_variant WHERE artwork_id = $1")
            .bind(id)
            .execute(pool)
            .await?;
        for (volume_id, relative_path, _) in rows {
            removed.push((volume_id, relative_path));
        }
        total = cache_bytes(pool).await?;
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::{OwnerKind, default_artwork, delivery_size, prepare};

    #[test]
    fn prepare_rejects_webp_so_avatar_and_provider_paths_remain_jpeg_png_only() {
        let bytes = vec![0_u8; 128];
        let error = prepare(&bytes, "image/webp").expect_err("generic prepare stays JPEG/PNG");
        assert!(
            error
                .to_string()
                .contains("expected image/jpeg or image/png"),
            "{error}"
        );
    }

    #[test]
    fn prepare_rejects_bytes_that_disagree_with_declared_media_type() {
        let error = prepare(super::DEFAULT_RELEASE_ARTWORK, "image/png")
            .expect_err("JPEG bytes declared as PNG must be rejected");
        assert!(
            error.to_string().contains("do not match"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn delivery_size_maps_client_requests_to_a_stored_derivative() {
        assert_eq!(delivery_size(32), 100);
        assert_eq!(delivery_size(99), 100);
        assert_eq!(delivery_size(100), 100);
        assert_eq!(delivery_size(249), 100);
        assert_eq!(delivery_size(250), 250);
        assert_eq!(delivery_size(499), 250);
        assert_eq!(delivery_size(500), 500);
        assert_eq!(delivery_size(512), 500);
        assert_eq!(delivery_size(2048), 500);
    }

    #[test]
    fn default_artwork_is_a_jpeg_and_artist_release_differ() {
        let release = default_artwork(OwnerKind::Release);
        let artist = default_artwork(OwnerKind::Artist);
        let playlist = default_artwork(OwnerKind::Playlist);
        assert_eq!(&release[..2], &[0xFF, 0xD8]);
        assert_eq!(&artist[..2], &[0xFF, 0xD8]);
        assert_eq!(&playlist[..2], &[0xFF, 0xD8]);
        assert_ne!(release, artist);
        assert_ne!(release, playlist);
        assert_ne!(artist, playlist);
        assert_eq!(default_artwork(OwnerKind::Track), release);
    }
}
